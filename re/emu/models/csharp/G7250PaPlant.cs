// PA bias DAC and PA plant for the Main, at bus and pin level (clean-room; see
// docs/PA-plant-model.md). Step 2 (PA) of docs/PRODUCT-TESTBENCH-PLAN.md.
//
// 1. Bias DAC on SPI2 (8-channel 10-bit serial DAC of the BU2506FV type, word
//    format per the Rohm datasheet and his/85-rf-control.md): 4-bit address
//    (bit-reversed channel) << 2 | value bits 9..8, then bits 7..0; LD rising
//    edge (PB12) latches; RESET low (PB14) forces all outputs to 0.
// 2. PA plant: drain current Idd from the bias codes (static current plus, per
//    bias stage, gain x (code - dead zone) above the dead zone; monotonic, zero
//    extra current at code 0).
// 3. Analog outputs: the plant sets the input voltages of the ADC1 channels
//    whose pins his/85 names (PA1_C INP1 supply, PF11 INP2 forward, PA6 INP3
//    reflected, PC4 INP4 Idd, PB1 INP5 PA NTC, PC5 INP8 EALC, PA2 INP14 ALC) on
//    the generic ADC model (sysbus.adc12). Nothing is written into RAM; the
//    firmware reads the values through its own ADC and DMA set-up.
// Board scaling (volts at the pin per ampere or volt) and all plant values are
// HYPOTHESIS placeholders until measured on the radio.
using System;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals;

namespace Antmicro.Renode.Peripherals.SPI
{
    public class G7250PaPlant : ISPIPeripheral, Antmicro.Renode.Core.IGPIOReceiver
    {
        // HYPOTHESIS: placeholder plant parameters
        private const double StaticIdd = 0.05;                      // A
        private static readonly int[] BiasCh = { 2, 8, 7 };          // driver, final 1, final 2
        private static readonly int[] DeadZone = { 450, 800, 800 };  // DAC codes, below the 10-bit clamp
        private static readonly double[] Gain = { 0.5 / 150, 0.9 / 150, 0.9 / 150 }; // A per code
        private const double SupplyVolts = 13.8;
        // HYPOTHESIS: board scaling to the ADC pin (3.3 V full scale)
        private const double PinVoltsPerAmpIdd = 3.3 / 4095 / 0.008059;
        private const double PinVoltsPerVoltSupply = 3.3 / 4095 / 0.004835;
        private const double NtcPinVolts25C = 3.3 * 2047 / 4095;

        private readonly IMachine machine;
        private readonly int[] dac = new int[9];
        private readonly bool[] written = new bool[9];
        private readonly byte[] word = new byte[2];
        private int nbytes;
        private bool ldPrev, rstPrev = true, warned;
        private double forward, reflected, ealc, alc, supply = SupplyVolts, ntc = NtcPinVolts25C;

        public G7250PaPlant(IMachine machine)
        {
            this.machine = machine;
            Reset();
        }

        // The power-on reset (2026-12-02, the in-process reset study): G7250BenchAgent.PowerOn puts every field back as
        // built; Reset then publishes the plant's voltages to the ADC's inputs again, as at a start.
        public void PowerOnDone() { Reset(); }

        public void Reset()
        {
            for(int i = 0; i < dac.Length; i++) { dac[i] = 0; written[i] = false; held[i] = false; }
            nbytes = 0;
            sinceLatch = 0; spiBlocked = false; failDiscard = false;   // failWatch kept (an unfired pa_dac.fail arm)
            Publish();
        }

        // test-bench fixture hooks (sensor.set), in plant units
        public void SetSupplyVolts(double v) { supply = v; Publish(); }
        public void SetNtcPinVolts(double v) { ntc = v; Publish(); }
        public void SetRfPinVolts(double fwd, double rev) { forward = fwd; reflected = rev; Publish(); }
        // a bias channel (2, 7, 8) latched non-zero by the image since power-on (2026-12-08, tb, T-A1-104): a
        // field, so the power-on reset's restore of the fields as built clears it, an MCU reset does not
        public bool BiasNonzeroEver { get; private set; }
        public int GetDacCode(int channel) { return channel >= 1 && channel <= 8 ? dac[channel] : -1; }
        // last latched word value per channel, -1 if never written since reset
        public int GetDacWord(int channel) { return channel >= 1 && channel <= 8 && written[channel] ? dac[channel] : -1; }

        // dac.force (format v1.8): the emulator writes a channel's output register as a
        // simulated firmware fault (T-A3-61), as if the image had latched that word
        // value < 0: release, the channel takes the word the image last wrote again
        public void ForceDac(int channel, int value) { ForceDac(channel, value, false); }

        // hold (2026-12-06, T-A1-109): the forced word stays until released, the image's later latches of that channel
        // are kept as its own (imageDac) but not applied: a stuck output word rather than one wrong write
        public void ForceDac(int channel, int value, bool hold)
        {
            if(channel < 1 || channel > 8) return;
            if(value < 0) { dac[channel] = imageDac[channel]; written[channel] = imageWritten[channel]; held[channel] = false; }
            else { dac[channel] = value & 0x3FF; written[channel] = true; held[channel] = hold; }
            Publish();
        }
        private readonly bool[] held = new bool[9];
        private readonly int[] imageDac = new int[9];
        private readonly bool[] imageWritten = new bool[9];
        public double Idd { get { return ComputeIdd(); } }

        // pa_dac.fail (2026-12-08, T-A3-79): with the watch on, the first byte of each word (the first byte after a latch
        // edge, a failed word or a reset) goes to the bench agent, which may fire the arm on it: then SPI2 is shut (as
        // MODF shuts it: no later byte reaches the DAC until the agent ends MODF) and the word is not latched, even if the
        // latch line pulses. The watch is kept over an MCU reset (an unfired arm is), the fields as built at power-on.
        private bool failWatch, spiBlocked, failDiscard;
        private int sinceLatch;
        public void SetFailWatch(bool on) { failWatch = on; }
        public void SetSpiBlocked(bool on) { spiBlocked = on; }

        public byte Transmit(byte data)
        {
            if(spiBlocked) return 0;
            if(failDiscard) { failDiscard = false; sinceLatch = 0; }   // a new word after the failed one
            bool first = sinceLatch == 0;
            word[nbytes & 1] = data;   // keep the last two bytes of the word
            nbytes++;
            sinceLatch++;
            if(first && failWatch && AgentFirstByte(data)) { failWatch = false; failDiscard = true; spiBlocked = true; }
            return 0;
        }

        private object Agent()
        {
            IPeripheral ag;
            return machine != null && machine.TryGetByName("sysbus.spi1.agent", out ag) ? ag : null;
        }

        private bool AgentFirstByte(byte data)
        {
            var ag = Agent();
            var m = ag == null ? null : ag.GetType().GetMethod("PaDacFirstByte");
            if(m == null) return false;
            try { return (bool)m.Invoke(ag, new object[] { (int)data }); }
            catch(Exception) { return false; }
        }

        public void FinishTransmission() { }

        private static int Reverse4(int v)
        {
            return ((v & 1) << 3) | ((v & 2) << 1) | ((v & 4) >> 1) | ((v & 8) >> 3);
        }

        // GPIO 0 = LD (PB12, rising edge latches), GPIO 1 = RESET (PB14, low clears)
        public void OnGPIO(int number, bool value)
        {
            if(number == 0)
            {
                if(value && !ldPrev && (failDiscard || spiBlocked))
                {
                    // the failed word: not latched (pa_dac.fail)
                    failDiscard = false; sinceLatch = 0;
                    var ag = Agent();
                    var m = ag == null ? null : ag.GetType().GetMethod("PaDacFailLatch");
                    if(m != null) { try { m.Invoke(ag, new object[0]); } catch(Exception) { } }
                }
                else if(value && !ldPrev && nbytes >= 2)
                {
                    byte hi = word[(nbytes - 2) & 1], lo = word[(nbytes - 1) & 1];
                    int ch = Reverse4((hi >> 2) & 0xF);
                    int val = ((hi & 3) << 8) | lo;
                    if(ch >= 1 && ch <= 8)
                    {
                        if(!held[ch]) { dac[ch] = val; written[ch] = true; }
                        imageDac[ch] = val; imageWritten[ch] = true;
                        if(val != 0 && (ch == 2 || ch == 7 || ch == 8)) BiasNonzeroEver = true;
                        // raw (2026-12-08, tb): the two bytes as shifted in, before the decode
                        TraceEvent("\"kind\": \"pa_dac\", \"channel\": " + ch + ", \"value\": " + val
                                   + ", \"raw\": \"" + hi.ToString("X2") + lo.ToString("X2") + "\"");
                    }
                    this.Log(LogLevel.Debug, "DAC ch {0} = {1}, Idd {2:F3} A", ch, val, ComputeIdd());
                    nbytes = 0;
                    sinceLatch = 0;
                    Publish();
                }
                ldPrev = value;
            }
            else if(number == 1)
            {
                if(!value && rstPrev) { for(int i = 0; i < dac.Length; i++) dac[i] = 0; Publish(); TraceEvent("\"kind\": \"pa_dac_reset\""); }
                rstPrev = value;
            }
        }

        // hw.trace (2026-12-01, tb's 0088): every latched DAC word as {kind: "pa_dac", channel, value} and the DAC reset
        // as {kind: "pa_dac_reset"}, through the bench agent, which adds the emulated time (the latch edge's, exact)
        private void TraceEvent(string body)
        {
            IPeripheral ag;
            if(machine == null || !machine.TryGetByName("sysbus.spi1.agent", out ag)) return;
            var m = ag.GetType().GetMethod("ExternalEvent");
            if(m == null) return;
            try { m.Invoke(ag, new object[] { body, false }); }
            catch(Exception) { }
        }

        private double ComputeIdd()
        {
            double i = StaticIdd;
            for(int k = 0; k < BiasCh.Length; k++)
            {
                int above = dac[BiasCh[k]] - DeadZone[k];
                if(above > 0) i += Gain[k] * above;
            }
            return i;
        }

        // push the analog values to the ADC inputs (the ADC model may be loaded
        // after this plant; then the first publish is retried by the runner)
        public void Publish()
        {
            IPeripheral adc;
            if(machine == null || !machine.TryGetByName("sysbus.adc12", out adc))
            {
                if(!warned && machine != null) { warned = true; this.Log(LogLevel.Debug, "no sysbus.adc12 yet"); }
                return;
            }
            var set = adc.GetType().GetMethod("SetChannelVoltage");
            if(set == null) return;
            Action<int, double> v = (ch, volts) => set.Invoke(adc, new object[] { ch, volts });
            v(1, supply * PinVoltsPerVoltSupply);
            v(2, forward);
            v(3, reflected);
            v(4, ComputeIdd() * PinVoltsPerAmpIdd);
            v(5, ntc);
            v(8, ealc);
            v(14, alc);
        }
    }
}
