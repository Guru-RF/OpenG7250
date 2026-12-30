// Generic STM32H72x ADC1 (ADC1/ADC2 block at 0x40022000), clean-room from ST
// RM0468 (public). See docs/ADC-model.md. Replaces Renode 1.17's STM32H7_ADC,
// which returned wrong raw values. Modelled as the hardware behaves:
//   - ADC1 registers ISR, IER, CR, CFGR, CFGR2, SMPR1/2, PCSEL, LTR/HTR, SQR1-4,
//     DR, JSQR, OFR1-4, JDR1-4, AWD2CR/AWD3CR, DIFSEL, CALFACT; ADC2 registers are
//     kept but do not convert; common registers CSR, CCR, CDR at +0x300
//   - power-up: DEEPPWD, ADVREGEN (LDORDY), ADCAL (completes at once), ADEN
//     (ADRDY), ADDIS, ADSTART, ADSTP
//   - regular sequence of up to 16 ranks (SQR1-4), single and continuous mode,
//     resolution 16/14/12/10/8 bit (RES, both RM0468 encodings), left alignment
//     (LSHIFT) not modelled
//   - raw = round(V / Vref * (2^bits - 1)) from per-channel input voltages set by
//     the harness or a plant (SetChannelVoltage); unset channels read 0 V; a raw
//     result set per channel (SetChannelRaw, the bench's sensor.raw) takes
//     precedence as given, unclamped, until cleared or a power-on (an MCU reset keeps it)
//   - EOC, EOS, OVR (DR not read before the next result, DMNGT = 0), with the
//     interrupt line from IER; DR read clears EOC
//   - DMA: a request edge per conversion when DMNGT is one-shot (01) or
//     circular (11)
//   - conversion time (2026-12-20) from the image's ADC clock (the clock model's
//     adc_ker_ck_input or adc_sclk, ADC_CCR CKMODE and PRESC, the analog block's
//     /2), the channel's sampling time (SMPR1/2) and T_SAR by resolution, as
//     RM0468 gives it (ConversionUs); with no ADC clock known, 1 / conversionRate
// Not modelled: BOOST and the ADC clock limit, external triggers (a sequence
// started with EXTEN != 0 runs at the same timing and logs that once), injected conversions, oversampling, offsets, analog watchdogs,
// differential inputs, dual mode, ADC2 conversions, calibration values.
using System;
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.Timers;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Analog
{
    public class G7250Adc : IDoubleWordPeripheral, IWordPeripheral, IKnownSize
    {
        // ISR / IER bits
        private const uint ADRDY = 1u << 0, EOSMP = 1u << 1, EOC = 1u << 2, EOS = 1u << 3, OVR = 1u << 4,
                           LDORDY = 1u << 12;
        // CR bits
        private const uint ADEN = 1u << 0, ADDIS = 1u << 1, ADSTART = 1u << 2, ADSTP = 1u << 4,
                           ADVREGEN = 1u << 28, DEEPPWD = 1u << 29, ADCAL = 1u << 31;
        private const uint CONT = 1u << 13;

        private readonly IMachine machine;
        private readonly object sync = new object();
        private readonly uint[] adc1 = new uint[0x100 / 4], adc2 = new uint[0x100 / 4], common = new uint[0x10 / 4];
        private readonly double[] volts = new double[20];
        // sensor.raw (2026-11-30, tb's fixture): a conversion result set as given per channel, -1 = none; it takes
        // precedence over the voltage, is not clamped to the resolution. It stands for the sensor's voltage, which an
        // MCU reset does not change: kept over Reset (a software or watchdog reset, 2026-12-28, tb's T-B8-13 through the
        // coordinator), cleared only at a power-on (PowerOnDone: power.cycle, the restart after power.cut)
        private readonly long[] raws = new long[20];
        // sensor.set while_keyed (2026-12-01): a raw result that reads only while RF is on (the probe, registered by
        // the bench agent: the TX levels off their safe levels), else 0; -1 = none
        private readonly long[] rawsKeyed = new long[20];
        private Func<bool> rfOn;
        // sensor.set while_keyed with follow_drive false (2026-12-15, the coordinator for T-A3-73: a fault case, power
        // that does not follow the drive): that channel's keyed value reads while RF is held (the probe rfHeld: key and
        // bias on, whatever the drive), else 0
        private readonly bool[] keyedHold = new bool[20];
        private Func<bool> rfHeld;
        private readonly LimitTimer timer;
        private readonly double vref;
        private uint isr, dr;
        private int rank;
        private bool running, triggerNoted;
        private ulong conversions;
        // conversion trace (2026-12-13, fw-m3's T-A3-73 question through the coordinator): with G7250_ADC_TRACE=1 in the
        // emulator's environment, every conversion as a hw.trace event {kind: "adc_conv", channel, sq1_at_start, rank,
        // value, written, keyed_only} plus the bench agent's RF-on state at that moment (rf_on, key, bias_nonzero,
        // chain_a_last); at most ConvTraceCap per reset, ConvTraced counts them. Off by default (counted runs unchanged)
        private const int ConvTraceCap = 20000;
        private readonly bool convTrace = Environment.GetEnvironmentVariable("G7250_ADC_TRACE") == "1";
        private ulong convTraced;
        private int startChannel = -1;
        private string lastConvEvent = "";
        public ulong ConvTraced { get { return convTraced; } }

        // ---- adc.stall (2026-12-30, gate through the coordinator, for fw-m4's ADC wait finding): an ADC1 conversion that
        // never ends, on demand. Armed with a channel (or any), a start (at a time, and optionally only while RF is on:
        // keyed) and sticky (every later matching conversion hangs too) or once. At the first matching conversion after
        // the start the conversion is held: ADSTART stays 1, EOC and EOS are never set, DR keeps its old value, no
        // interrupt and no DMA request. ADSTP or ADDIS ends it the chip's way (ADSTART reads 0, no result); after that a
        // sticky arm hangs the next matching conversion again, and a once arm is spent. {clear} ends a stall at once:
        // the held conversion then completes as usual. An MCU reset ends a hold and drops the arm unless keep_over_reset;
        // a power-on drops both always (PowerOnDone clears keep_over_reset first).
        private bool stArmed, stSticky, stKeyed, stHeld, stKeep;
        private int stChannel = -1, stHeldChannel = -1;
        private double stAtUs, stArmedAtUs = -1, stHeldAtUs = -1, stEndedAtUs = -1;
        private string stEndBy = "";
        private ulong stCount;
        private double NowUs() { return machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds; }
        public string AdcStallArm(int channel, bool keyed, double atUs, bool sticky, bool keep)
        {
            lock(sync)
            {
                if(stHeld) return "err a conversion is held: {clear: true} first";
                if(channel < -1 || channel > 19) return "err channel 0 to 19, or -1 for any";
                stArmed = true; stSticky = sticky; stKeyed = keyed; stChannel = channel; stAtUs = atUs; stKeep = keep;
                stArmedAtUs = NowUs(); stHeldAtUs = -1; stEndedAtUs = -1; stEndBy = ""; stCount = 0; stHeldChannel = -1;
                return "ok " + stArmedAtUs.ToString("F0", System.Globalization.CultureInfo.InvariantCulture);
            }
        }
        public string AdcStallClear()
        {
            string was;
            lock(sync)
            {
                was = stHeld ? "held" : stArmed ? "armed" : "none";
                bool resume = stHeld && running;
                if(stHeld) { stHeld = false; stEndedAtUs = NowUs(); stEndBy = "clear"; }
                stArmed = false;
                if(resume) { ArmNext(); timer.Enabled = true; }
            }
            return "ok " + was;
        }
        public string AdcStallRecord()
        {
            lock(sync)
            {
                string st = stHeld ? "held" : stArmed ? "armed" : stCount > 0 ? "ended" : "none";
                Func<double, string> t = x => x < 0 ? "null" : x.ToString("F0", System.Globalization.CultureInfo.InvariantCulture);
                return "{\"state\": \"" + st + "\", \"channel\": " + stChannel + ", \"keyed\": " + (stKeyed ? "true" : "false")
                    + ", \"at_us\": " + t(stAtUs) + ", \"sticky\": " + (stSticky ? "true" : "false") + ", \"keep_over_reset\": " + (stKeep ? "true" : "false")
                    + ", \"armed_at_us\": " + t(stArmedAtUs)
                    + ", \"held_channel\": " + stHeldChannel + ", \"held_at_us\": " + t(stHeldAtUs) + ", \"ended_at_us\": " + t(stEndedAtUs)
                    + ", \"end_by\": " + (stEndBy == "" ? "null" : "\"" + stEndBy + "\"") + ", \"holds\": " + stCount
                    + ", \"adstart\": " + ((Cr & ADSTART) != 0 ? 1 : 0) + "}";
            }
        }
        // under the lock: does this conversion hang?
        private bool StallHere(int ch)
        {
            if(!stArmed || (stChannel >= 0 && ch != stChannel)) return false;
            if(stKeyed && (rfOn == null || !rfOn())) return false;
            if(NowUs() < stAtUs) return false;
            stHeld = true; stHeldChannel = ch; stHeldAtUs = NowUs(); stEndedAtUs = -1; stEndBy = ""; stCount++;
            if(!stSticky) stArmed = false;
            return true;
        }
        // under the lock: ADSTP or ADDIS while held
        private void StallEnded(string by)
        {
            if(!stHeld) return;
            stHeld = false; stEndedAtUs = NowUs(); stEndBy = by;
        }
        public string LastConvEvent { get { return lastConvEvent; } }

        public G7250Adc(IMachine machine, double referenceVoltage = 3.3, long conversionRate = 20000)
        {
            this.machine = machine;
            vref = referenceVoltage;
            IRQ = new GPIO();
            DmaRequest = new GPIO();
            // the timer ticks at TickHz; each conversion's ticks come from ConvTicks (2026-12-20): the image's ADC clock and
            // sampling time where the clock model knows the clock, else the platform's fixed rate (conversionRate a second)
            fixedTicks = (ulong)Math.Max(1L, TickHz / Math.Max(1L, conversionRate));
            timer = new LimitTimer(machine.ClockSource, (ulong)TickHz, this, "conversion", fixedTicks,
                                   direction: Direction.Descending, enabled: false,
                                   workMode: WorkMode.Periodic, eventEnabled: true);
            timer.LimitReached += Conversion;
            ClearRawWords();
            Reset();
        }

        // the bench's raw words (sensor.raw, sensor.set, with while_keyed and follow_drive) back to none
        private void ClearRawWords()
        {
            lock(sync) for(int i = 0; i < raws.Length; i++) { raws[i] = -1; rawsKeyed[i] = -1; keyedHold[i] = false; }
        }

        // ---- conversion time (2026-12-20, the coordinator for fw-m4) from the image's own ADC setting, RM0468 28.4.3,
        // 28.4.13, 28.4.17, table 228:
        //   ADC clock in: CKMODE (ADC_CCR bits 17:16) 00: adc_ker_ck_input (RCC ADCSEL) / PRESC (ADC_CCR bits 21:18:
        //   1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256); 01, 10, 11: adc_sclk / 1, 2, 4; in both cases the clock
        //   of the analog block is that divided by 2 (f_ADC);
        //   T_CONV = T_SMPL + T_SAR: T_SMPL from SMPx (SMPR1 channels 0-9, SMPR2 10-19, 3 bits each): 1.5, 2.5, 8.5,
        //   16.5, 32.5, 64.5, 387.5, 810.5 cycles; T_SAR by RES: 16 bit 8.5, 14 bit 7.5, 12 bit 6.5, 10 bit 5.5,
        //   8 bit 4.5 cycles; T_CONV / f_ADC of virtual time per conversion.
        // Not modelled: BOOST and the datasheet's ADC clock limit (an over-fast clock converts at that speed), the
        // conversion-to-conversion delay, oversampling. With no ADC clock known (a PLL off or not set), the fixed rate.
        private const long TickHz = 100000000;          // 10 ns resolution
        private readonly ulong fixedTicks;
        private long adcKerHz, adcSclkHz;
        private bool clockNoted;
        private static readonly double[] SmpCycles = { 1.5, 2.5, 8.5, 16.5, 32.5, 64.5, 387.5, 810.5 };
        private static readonly int[] PrescDiv = { 1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256 };
        public void SetAdcClocks(long kerHz, long sclkHz) { lock(sync) { adcKerHz = kerHz; adcSclkHz = sclkHz; } }
        public double AdcClockHz()
        {
            lock(sync)
            {
                uint ccr = common[0x08 / 4];
                uint ck = (ccr >> 16) & 3, pre = (ccr >> 18) & 0xF;
                double fin = ck == 0 ? (pre < PrescDiv.Length ? adcKerHz / (double)PrescDiv[pre] : 0) : adcSclkHz / (double)(1 << (int)(ck - 1));
                return fin / 2.0;
            }
        }
        private double SarCycles()
        {
            switch(Bits()) { case 16: return 8.5; case 14: return 7.5; case 12: return 6.5; case 10: return 5.5; default: return 4.5; }
        }
        public double ConversionUs(int ch)
        {
            double f = AdcClockHz();
            if(f <= 0 || ch < 0 || ch > 19) return -1;
            uint reg = ch < 10 ? adc1[0x14 / 4] : adc1[0x18 / 4];
            int smp = (int)((reg >> (3 * (ch % 10))) & 7);
            return (SmpCycles[smp] + SarCycles()) / f * 1e6;
        }
        private ulong ConvTicks(int ch)
        {
            double us = ConversionUs(ch);
            if(us <= 0)
            {
                if(!clockNoted) { clockNoted = true; this.Log(LogLevel.Warning, "ADC: no ADC clock known (kernel {0} Hz, sclk {1} Hz): the fixed conversion rate", adcKerHz, adcSclkHz); }
                return fixedTicks;
            }
            return (ulong)Math.Max(1.0, Math.Round(us * TickHz / 1e6));
        }
        private void ArmNext()
        {
            ulong t = ConvTicks(SeqChannel(rank));
            timer.Limit = t;
            timer.Value = t;
        }

        public GPIO IRQ { get; private set; }
        public GPIO DmaRequest { get; private set; }
        public long Size { get { return 0x400; } }

        // input voltage of channel INPx (harness, fixture or plant model)
        public void SetChannelVoltage(int channel, double value)
        {
            if(channel < 0 || channel >= volts.Length) return;
            lock(sync) volts[channel] = value;
        }

        public double GetChannelVoltage(int channel)
        {
            return channel >= 0 && channel < volts.Length ? volts[channel] : 0.0;
        }

        // the result the next conversions of channel INPx give, as given (no scaling, no clamp); -1 clears it
        public void SetChannelRaw(int channel, long value)
        {
            if(channel < 0 || channel >= raws.Length) return;
            lock(sync) { raws[channel] = value < 0 ? -1 : value; rawsKeyed[channel] = -1; keyedHold[channel] = false; }
        }

        // the same, read only while RF is on (rfOn), else 0; -1 clears it. Setting one form clears the other
        public void SetChannelRawKeyed(int channel, long value)
        {
            if(channel < 0 || channel >= raws.Length) return;
            lock(sync) { rawsKeyed[channel] = value < 0 ? -1 : value; raws[channel] = -1; keyedHold[channel] = false; }
        }

        // the same, read while RF is held (rfHeld: key and bias on, the drive not looked at), else 0; -1 clears it
        public void SetChannelRawKeyedHold(int channel, long value)
        {
            if(channel < 0 || channel >= raws.Length) return;
            lock(sync) { rawsKeyed[channel] = value < 0 ? -1 : value; raws[channel] = -1; keyedHold[channel] = value >= 0; }
        }

        // the bench agent's "RF held" (key and bias on, whatever the drive); without one, a held value reads 0
        public void SetRfHeldProbe(Func<bool> probe) { rfHeld = probe; }

        // the bench agent's "RF on" (it follows the TX level outputs); without one, a keyed value reads 0
        public void SetRfOnProbe(Func<bool> probe) { rfOn = probe; }

        // every channel's raw result cleared: the voltages apply again
        public void ClearChannelRaws()
        {
            lock(sync) for(int i = 0; i < raws.Length; i++) { raws[i] = -1; rawsKeyed[i] = -1; keyedHold[i] = false; }
        }

        public long GetChannelRaw(int channel)
        {
            return channel >= 0 && channel < raws.Length ? raws[channel] : -1;
        }

        public ulong Conversions { get { return conversions; } }

        // The power-on reset (2026-12-02, the in-process reset study): the conversion timer stops; G7250BenchAgent.PowerOn
        // puts every field back as built (the registers, the raw readings from sensor.set, the input voltages as the
        // PA plant published them at the start); Reset then drops the interrupt and DMA lines.
        public void PowerOnCleanup() { lock(sync) timer.Enabled = false; }
        public void PowerOnDone() { ClearRawWords(); lock(sync) stKeep = false; Reset(); }

        public void Reset()
        {
            lock(sync)
            {
                Array.Clear(adc1, 0, adc1.Length);
                Array.Clear(adc2, 0, adc2.Length);
                Array.Clear(common, 0, common.Length);
                adc1[0x08 / 4] = DEEPPWD;     // CR reset value: deep power-down
                adc2[0x08 / 4] = DEEPPWD;
                isr = 0; dr = 0; rank = 0; running = false; conversions = 0; convTraced = 0; startChannel = -1;
                // an MCU reset ends a hold (the converter resets); keep_over_reset keeps the arm for the next boot's conversions
                if(stHeld || stArmed) { bool had = stHeld; stHeld = false; if(!stKeep) stArmed = false; if(had) { stEndedAtUs = NowUs(); stEndBy = "reset"; } }
                // the bench's raw words are the sensors' voltages: an MCU reset keeps them (ClearRawWords at power-on)
                timer.Enabled = false;
            }
            IRQ.Unset(); DmaRequest.Unset();
        }

        private uint Cr { get { return adc1[0x08 / 4]; } set { adc1[0x08 / 4] = value; } }
        private uint Cfgr { get { return adc1[0x0C / 4]; } }

        private int Bits()
        {
            switch((Cfgr >> 2) & 7)
            {
                case 0: return 16;
                case 1: case 5: return 14;
                case 2: case 6: return 12;
                case 3: return 10;
                case 7: return 8;
                default: return 12;
            }
        }

        private int SeqLength() { return (int)(adc1[0x30 / 4] & 0xF) + 1; }

        private int SeqChannel(int r)
        {
            // SQ1..SQ4 in SQR1 (bits 6, 12, 18, 24), SQ5..SQ9 in SQR2, SQ10..SQ14 in SQR3, SQ15..SQ16 in SQR4
            uint reg; int pos;
            if(r < 4) { reg = adc1[0x30 / 4]; pos = 6 + 6 * r; }
            else if(r < 9) { reg = adc1[0x34 / 4]; pos = 6 * (r - 4); }
            else if(r < 14) { reg = adc1[0x38 / 4]; pos = 6 * (r - 9); }
            else { reg = adc1[0x3C / 4]; pos = 6 * (r - 14); }
            return (int)((reg >> pos) & 0x1F);
        }

        private uint Convert(int ch)
        {
            if(ch >= 0 && ch < raws.Length && raws[ch] >= 0)
                return (uint)Math.Min(raws[ch], (long)uint.MaxValue);
            if(ch >= 0 && ch < raws.Length && rawsKeyed[ch] >= 0)
            {
                var probe = keyedHold[ch] ? rfHeld : rfOn;
                return probe != null && probe() ? (uint)Math.Min(rawsKeyed[ch], (long)uint.MaxValue) : 0u;
            }
            int bits = Bits();
            double full = (1u << bits) - 1;
            double v = ch < volts.Length ? volts[ch] : 0.0;
            double raw = Math.Round(v / vref * full);
            if(raw < 0) raw = 0;
            if(raw > full) raw = full;
            return (uint)raw;
        }

        // one conversion per timer event (virtual time)
        private void Conversion()
        {
            bool dma = false, stop = false, held = false;
            string pend = null;
            lock(sync)
            {
                if(!running || stHeld) { timer.Enabled = false; return; }
                int n = SeqLength();
                int ch = SeqChannel(rank);
                if(StallHere(ch))
                {
                    timer.Enabled = false;
                    // the held conversion: no result, no flag, no request (its hw.trace event outside the lock)
                    pend = "\"kind\": \"adc_stall\", \"channel\": " + ch + ", \"rank\": " + rank + ", \"sticky\": " + (stSticky ? "true" : "false");
                    held = true;
                }
                else
                {
                    uint dmngt = Cfgr & 3;
                    uint res = Convert(ch);
                    bool written = true;
                    if((isr & EOC) != 0 && dmngt == 0)
                    {
                        isr |= OVR;
                        if((Cfgr & (1u << 12)) != 0) dr = res;           // OVRMOD = 1: overwrite
                        else written = false;
                    }
                    else dr = res;
                    if(convTrace && convTraced < ConvTraceCap)
                    {
                        convTraced++;
                        pend = "\"kind\": \"adc_conv\", \"channel\": " + ch + ", \"sq1_at_start\": " + startChannel + ", \"rank\": " + rank
                            + ", \"value\": " + res + ", \"written\": " + (written ? "true" : "false")
                            + ", \"keyed_only\": " + (ch >= 0 && ch < raws.Length && raws[ch] < 0 && rawsKeyed[ch] >= 0 ? "true" : "false");
                    }
                    isr |= EOC | EOSMP;
                    conversions++;
                    rank++;
                    if(rank >= n)
                    {
                        rank = 0;
                        isr |= EOS;
                        if((Cfgr & CONT) == 0)
                        {
                            running = false;
                            Cr &= ~ADSTART;
                            timer.Enabled = false;
                            stop = true;
                        }
                    }
                    dma = dmngt == 1 || dmngt == 3;
                    if(running) ArmNext();
                }
            }
            if(pend != null) TraceConv(pend);
            if(held) return;
            if(dma) { DmaRequest.Unset(); DmaRequest.Set(); }
            UpdateIrq();
            if(stop) UpdateIrq();
        }

        // the conversion event with the bench agent's RF-on state, handed to the agent outside this model's lock (the
        // agent sends it only while hw.trace runs); without an agent the event is kept in LastConvEvent only
        private void TraceConv(string body)
        {
            IPeripheral ag = null;
            if(machine != null) machine.TryGetByName("sysbus.spi1.agent", out ag);
            if(ag != null)
            {
                try
                {
                    var st = ag.GetType().GetMethod("RfState");
                    if(st != null) body += ", " + (string)st.Invoke(ag, new object[0]);
                    lastConvEvent = body;
                    var m = ag.GetType().GetMethod("ExternalEvent");
                    if(m != null) m.Invoke(ag, new object[] { body, false });
                    return;
                }
                catch(Exception) { }
            }
            lastConvEvent = body;
        }

        public ushort ReadWord(long offset) { return (ushort)ReadDoubleWord(offset & ~3L); }
        public void WriteWord(long offset, ushort value) { WriteDoubleWord(offset & ~3L, value); }

        public uint ReadDoubleWord(long offset)
        {
            uint v;
            bool irq = false;
            lock(sync)
            {
                if(offset >= 0x300)
                {
                    long c = offset - 0x300;
                    if(c == 0x00) v = (isr & 0x7F);                 // CSR: ADC1 flags in the master bits
                    else if(c == 0x0C) v = dr;                       // CDR (single mode: master data)
                    else v = c < 0x10 ? common[c / 4] : 0u;
                }
                else if(offset >= 0x100) v = offset - 0x100 < 0x100 ? adc2[(offset - 0x100) / 4] : 0u;
                else if(offset == 0x00) v = isr;
                else if(offset == 0x40)
                {
                    v = dr;
                    if((isr & EOC) != 0) { isr &= ~EOC; irq = true; }
                }
                else v = adc1[offset / 4];
            }
            if(irq) UpdateIrq();
            return v;
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            lock(sync)
            {
                if(offset >= 0x300) { long c = offset - 0x300; if(c < 0x10 && c != 0x00 && c != 0x0C) common[c / 4] = value; return; }
                if(offset >= 0x100) { if(offset - 0x100 < 0x100) adc2[(offset - 0x100) / 4] = value; return; }
                switch(offset)
                {
                    case 0x00: isr &= ~value; break;                  // ISR: write 1 to clear
                    case 0x08: WriteCr(value); break;
                    case 0x40: break;                                   // DR is read-only
                    default: adc1[offset / 4] = value; break;
                }
            }
            UpdateIrq();
        }

        private void WriteCr(uint value)
        {
            uint cr = Cr;
            // DEEPPWD / ADVREGEN / BOOST and the other configuration bits as written
            uint keep = value & ~(ADEN | ADDIS | ADSTART | ADSTP | ADCAL | (1u << 3) | (1u << 5));
            cr = (cr & (ADEN | ADSTART)) | keep;
            if((cr & ADVREGEN) != 0 && (cr & DEEPPWD) == 0) isr |= LDORDY; else isr &= ~LDORDY;
            if((value & ADCAL) != 0) { /* calibration completes at once: ADCAL reads 0 */ }
            if((value & ADEN) != 0 && (cr & ADVREGEN) != 0) { cr |= ADEN; isr |= ADRDY; }
            if((value & ADDIS) != 0) { cr &= ~(ADEN | ADSTART); running = false; timer.Enabled = false; StallEnded("disable"); }
            if((value & ADSTP) != 0) { cr &= ~ADSTART; running = false; timer.Enabled = false; StallEnded("stop"); }
            if((value & ADSTART) != 0 && (cr & ADEN) != 0 && !running)
            {
                cr |= ADSTART;
                running = true;
                rank = 0;
                startChannel = SeqChannel(0);
                if(((Cfgr >> 10) & 3) != 0 && !triggerNoted)
                {
                    triggerNoted = true;
                    this.Log(LogLevel.Warning, "not modelled: ADC1/CFGR EXTEN (external trigger); conversions run at the fixed rate");
                }
                ArmNext();
                timer.Enabled = true;
            }
            Cr = cr;
        }

        private void UpdateIrq()
        {
            bool on;
            lock(sync) on = (isr & adc1[0x04 / 4] & 0x7FF) != 0;
            IRQ.Set(on);
        }
    }
}
