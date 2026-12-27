// GPIOE port with the RF FPGA on its pins, for the Main (clean-room), see
// docs/FPGA-model-notes.md. Step 2 (FPGA) of docs/PRODUCT-TESTBENCH-PLAN.md:
// behaviour follows his/80-rf-fpga.md only, with no assumption about how a
// particular firmware drives the bus.
//
// Port: a full GPIO port (MODER, OTYPER, OSPEEDR, PUPDR, IDR, ODR, BSRR with set
// winning, LCKR, AFRL/AFRH); pin levels go to EXTI through outputs 0..15.
// Because the port computes IDR itself, the FPGA's data is read back on D0-D7
// whenever the MCU has those pins as inputs.
//
// FPGA (his/80): D0-D7 = PE0-PE7 (direction from MODER), CMD = PE8, STB = PE9,
// DRDY = PE10. A rising STB edge with CMD high latches a command byte; with CMD
// low it is a data write (D0-D7 outputs) or a data read (D0-D7 inputs).
//   0x00 loopback register: a written byte reads back
//   0x01 24-byte configuration frame: recorded (FrameHex, NcoWord(offset),
//        RateIndex = byte 18 bits 7:6, his/80 since his/next 4333c01a), logged at Info
//   0x02 status read: 7 bytes (flags + three 16-bit values), settable
//   0x03 TX I/Q write: bytes counted (TxBytes); with duc.fifo running, whole 6-byte samples fill the DUC FIFO
//        model (2026-12-19, model assumptions below); TX is not modelled further
//   0x04 RX I/Q read: two signed 24-bit values per sample (I then Q), 8/4/2/1
//        samples per DRDY for rate index 0-3; source: a complex tone, or with
//        the bench's rx.signal counter (2026-12-08, tb, T-B11-17) a sample index
//        n at the base rate of 384 kS/s: I = n mod 2^24, Q = 2^24 - 1 - I
//   0x08 version read: 3 bytes, settable (default 1.0.0)
//   0x05/0x06/0x09/0x0A: must not be sent (his/80); counted (ForbiddenCommands)
//        and logged as a warning
// DRDY: a rising edge per sample block at drdyRate in virtual time (his/80:
// about 48 kHz, MEDIUM).
// Service trace (2026-12-11, fw-m4's question through the coordinator): the hardware trace gets
//   {kind: "drdy_late", edge_t_us, delay_us, edges_missed, pc_edge, pc_read} when the image's first 0x04 command after
//   a DRDY edge comes more than DrdyLateLimitUs (31 us) after the oldest edge not yet served (edges_missed: the later
//   edges in that run); pc_edge is the core's PC when that edge was raised (at the emulator's timer granularity, not
//   the exact instruction), pc_read the PC at the 0x04 command;
//   {kind: "fpga_frame", len, hex, rate_index} at each 0x01 frame (rate_index = byte 23 & 3: the model's choice).
// At most TraceCap entries of each kind per reset; DrdyLateCount and FramesSeen count on beyond it.
// HYPOTHESIS (not in the HIS, documented): byte order of the 24-bit values
// (big-endian, as the 0x01 frame), status byte layout, the RX source.
using System;
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.Timers;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.GPIOPort
{
    public class G7250GpioeFpga : IDoubleWordPeripheral, IKnownSize, INumberedGPIOOutput
    {
        private uint moder, otyper, ospeedr, pupdr, odr, lckr, afrl, afrh;
        private readonly GPIO[] pins = new GPIO[16];
        private readonly Dictionary<int, IGPIO> conn = new Dictionary<int, IGPIO>();
        private readonly object sync = new object();
        private readonly LimitTimer drdy;
        private readonly List<byte> frame = new List<byte>();
        private byte[] lastFrame = new byte[0];
        private readonly byte[] version = { 1, 0, 0 };
        private readonly byte[] status = new byte[7];
        private int cmd = -1, readIdx;
        private bool stbPrev;
        private byte testReg, dataOut;
        private ulong sample;
        private int sampleByte;
        private ulong txBytes, forbidden, drdyCount;
        private ulong rxBlocks; private int rxBlockMin = int.MaxValue, rxBlockMax, rxBlockBytes;
        private readonly ulong[] cmdCount = new ulong[256];
        private double toneHz, amplitude;
        // rx.signal counter: n advances by 8 at every DRDY edge whatever the rate; the block of that edge starts at
        // cBlock with the step 1 << rate index latched there (8, 4, 2 or 1 samples a block at rate index 0 to 3);
        // not touched by a reset of the MCU (the FPGA keeps running), back to 0 at power-on (PowerOn restores the
        // fields as built)
        private bool counter;
        private ulong cBase, cBlock;
        private int cStep = 1, cIdx;
        private readonly double toneHzDefault, amplitudeDefault;
        private readonly IMachine machine;
        // rx.late (2026-12-10, tb's T-B11-18; B11.7, HIS 80 F4-Q6): each of the next lateLeft late services is a gap of
        // lateDelayUs in which no DRDY edge reaches PE10 while the FPGA's blocks run on (their samples lost), then one
        // edge (the late one: the image reads the newest block, HYPOTHESIS, HIS 80 F4-Q6 not known), then at least one
        // normal period before the next gap. The gap ends at the first DRDY tick at or after its end (whole periods).
        // Kept over an MCU reset (the FPGA side); ended by a power cycle (the fields as built) or by clear.
        private int lateLeft, lateFired;
        private ulong edgeCount;            // DRDY edges that reached PE10 (DrdyCount counts the FPGA's blocks)
        private ulong lateDelayUs, lateGapEndUs;
        private bool lateInGap, lateNeedNormal;
        // service trace: the oldest DRDY edge not yet served by a 0x04 command (edgeOpen), its time and the core's PC
        private const int TraceCap = 500;
        private bool edgeOpen;
        private double openEdgeUs;
        private ulong openEdgePc, openMissed, drdyLate, lateTraced, framesSeen, framesTraced;
        private readonly List<string> pendingEv = new List<string>();     // sent to the agent outside this model's lock
        // ---- DUC FIFO (duc.fifo, 2026-12-19, the coordinator for tb's T-B10-58, spec 0145 (c)) ----
        // MODEL ASSUMPTIONS, not hardware facts (HIS 80 gives no transmit FIFO, no DUC rate and no drain rule):
        //   depth DucDepth samples (5.46 s at 192 kS/s: generous, so the model never overflows first; a sample written
        //   into a full FIFO is counted as an overflow and dropped);
        //   one sample = 6 bytes of the TX I/Q write (two 24-bit values, HIS 80), whole samples only;
        //   drain from the key latch (the agent's key: chain A's latch with its key bit, as key.log) at ducRate samples
        //   per second (192000 by default: the protocol's DUC stream rate; the fixture may set another), not while unkeyed;
        //   empty while draining: one underflow counted, the drain holds, and resumes with the next sample written.
        // Only counts and drains: the image sees no difference (no status bit, no stall). Tracked from duc.fifo start to
        // stop; a power cycle ends it (the fields as built).
        public const ulong DucDepth = 1048576;
        private const int DucLogCap = 20000;
        private bool ducOn, ducDraining, ducEmpty;
        private double ducRate = 192000.0, ducDrained, ducLastUs, ducSnapUs = -1;
        private ulong ducWritten, ducUnder, ducOver;
        private int ducByte;
        private int ducLogDropped;
        private readonly List<string> ducLog = new List<string>();
        private ulong DucQueued() { return ducWritten - (ulong)Math.Floor(ducDrained + 1e-9); }
        private void DucLog(double t, string ev)
        {
            if(ducLog.Count >= DucLogCap) { ducLogDropped++; return; }
            ducLog.Add(string.Format(System.Globalization.CultureInfo.InvariantCulture,
                "{{\"t_us\": {0:F1}, \"event\": \"{1}\", \"queued\": {2}}}", t, ev, DucQueued()));
        }
        // the drain up to now (under sync): at the rate while keyed and not held empty; an empty FIFO is logged at the
        // moment it ran dry (the last sample's drain time), not at the call
        private void DucAdvance(double now)
        {
            if(ducDraining && !ducEmpty && now > ducLastUs)
            {
                double avail = ducWritten - ducDrained;
                double d = (now - ducLastUs) * ducRate / 1e6;
                if(d >= avail)
                {
                    double tEmpty = ducLastUs + avail * 1e6 / ducRate;
                    ducDrained = ducWritten; ducEmpty = true; ducUnder++;
                    DucLog(tEmpty, "underflow");
                }
                else ducDrained += d;
            }
            ducLastUs = now;
        }
        private void DucSample()
        {
            double now = NowUs();
            DucAdvance(now);
            if(DucQueued() >= DucDepth) { ducOver++; return; }
            ducWritten++;
            if(ducEmpty && ducDraining) { ducEmpty = false; DucLog(now, "resume"); }
            if(ducSnapUs < 0 || now - ducSnapUs >= 1000.0) { ducSnapUs = now; DucLog(now, "level"); }
        }
        // the agent's key latch change (true: keyed)
        public void DucKey(bool keyed)
        {
            lock(sync)
            {
                if(!ducOn || keyed == ducDraining) return;
                double now = NowUs();
                DucAdvance(now);
                ducDraining = keyed;
                ducEmpty = false;
                DucLog(now, keyed ? "drain_start" : "drain_stop");
            }
        }
        public string DucStart(double rateKsps, bool keyed)
        {
            lock(sync)
            {
                if(rateKsps <= 0 || rateKsps > 10000) return "err rate_ksps must be above 0 and at most 10000";
                ducOn = true; ducRate = rateKsps * 1000.0; ducDraining = keyed; ducEmpty = false;
                ducDrained = 0; ducWritten = ducUnder = ducOver = 0; ducByte = 0; ducSnapUs = -1;
                ducLog.Clear(); ducLogDropped = 0;
                ducLastUs = NowUs();
                DucLog(ducLastUs, keyed ? "start_keyed" : "start");
                return "ok " + DucState();
            }
        }
        private string DucState()
        {
            ulong q = DucQueued();
            return string.Format(System.Globalization.CultureInfo.InvariantCulture,
                "{{\"t_us\": {0:F1}, \"queued_samples\": {1}, \"queued_us\": {2:F1}, \"written_samples\": {3}, \"drained_samples\": {4}, "
                + "\"underflows\": {5}, \"overflows\": {6}, \"draining\": {7}, \"empty_hold\": {8}, \"rate_ksps\": {9}, \"depth_samples\": {10}, \"running\": {11}}}",
                NowUs(), q, q * 1e6 / ducRate, ducWritten, (ulong)Math.Floor(ducDrained + 1e-9), ducUnder, ducOver,
                ducDraining ? "true" : "false", ducEmpty ? "true" : "false", ducRate / 1000.0, DucDepth, ducOn ? "true" : "false");
        }
        public string DucRead()
        {
            lock(sync)
            {
                if(!ducOn) return "err not started";
                DucAdvance(NowUs());
                return "ok " + DucState();
            }
        }
        public string DucLogRead(int from)
        {
            lock(sync)
            {
                if(!ducOn && ducLog.Count == 0) return "err not started";
                DucAdvance(NowUs());
                from = Math.Max(0, Math.Min(from, ducLog.Count));
                int to = Math.Min(ducLog.Count, from + 5000);
                return "ok {\"t_us\": " + NowUs().ToString("F1", System.Globalization.CultureInfo.InvariantCulture) + ", \"count\": " + ducLog.Count
                    + ", \"dropped\": " + ducLogDropped + ", \"from\": " + from + ", \"next\": " + to
                    + ", \"entries\": [" + string.Join(", ", ducLog.GetRange(from, to - from)) + "]}";
            }
        }
        public string DucStop()
        {
            lock(sync)
            {
                if(!ducOn) return "err not started";
                DucAdvance(NowUs());
                DucLog(NowUs(), "stop");
                string s = DucState();
                ducOn = false; ducDraining = false;
                return "ok " + s.Replace("\"running\": true", "\"running\": false");
            }
        }
        public bool DucRunning { get { return ducOn; } }
        public double DrdyLateLimitUs { get; set; } = 31.0;
        // the image's last DRDY service (2026-12-27, fw-m4's rx WATCH log through the coordinator): the time of the
        // last 0x04 command that served an open edge, and that edge's time (-1 before the first); read by the bench
        // agent's write watch (G7250_CH394_SOCK_DIAG) by reflection
        private double lastServiceUs = -1, lastServiceEdgeUs = -1;
        public double LastServiceUs { get { lock(sync) return lastServiceUs; } }
        public double LastServiceEdgeUs { get { lock(sync) return lastServiceEdgeUs; } }
        public ulong DrdyLateCount { get { return drdyLate; } }
        public ulong FramesSeen { get { return framesSeen; } }
        // G7250_DRDY_LATCH_CHECK=1 (2026-12-27, fw-m4 through the coordinator: T-B11-18's single misses with the core
        // in WFE and nothing logged clearing line 10): right after each DRDY pulse, with EXTI CPU IMR1 bit 10 set, the
        // model reads EXTI CPU PR1. Bit 10 still clear after the pulse: a trace event {kind: "drdy_unlatched", pc,
        // halted, pr_before, pr_after, imr}; bit 10 already set before the pulse (the edge merges with one not yet
        // served): {kind: "drdy_merged", pc, halted}. A summary line in the emulator log once a second of emulated time
        // (edges checked, unlatched, merged). Diagnostics, off by default, never in a counted run; the image sees no
        // difference (two bus reads per edge, no write).
        private readonly bool latchCheck = Environment.GetEnvironmentVariable("G7250_DRDY_LATCH_CHECK") == "1";
        private ulong latchChecked, latchUnlatched, latchMerged, latchLastLogS;
        public ulong LatchChecked { get { return latchChecked; } }
        public ulong LatchUnlatched { get { return latchUnlatched; } }
        public ulong LatchMerged { get { return latchMerged; } }
        private uint LatchRead(ulong a)
        {
            try { return machine == null ? 0u : machine.SystemBus.ReadDoubleWord(a); } catch(Exception) { return 0u; }
        }
        private string CoreHalted()
        {
            try
            {
                foreach(var c in machine.SystemBus.GetCPUs())
                {
                    var p = c.GetType().GetProperty("IsHalted");
                    if(p != null) return ((bool)p.GetValue(c)) ? "true" : "false";
                }
            }
            catch(Exception) { }
            return "null";
        }
        private void LatchCheck(uint prBefore)
        {
            uint imr = LatchRead(0x58000080);
            if((imr & (1u << 10)) == 0) return;
            uint pr = LatchRead(0x58000088);
            latchChecked++;
            string ev = null;
            if((prBefore & (1u << 10)) != 0)
            {
                latchMerged++;
                ev = string.Format(System.Globalization.CultureInfo.InvariantCulture, "\"kind\": \"drdy_merged\", \"edge_t_us\": {0:F1}, \"pc\": \"0x{1:X8}\", \"halted\": {2}",
                                   NowUs(), CorePc(), CoreHalted());
            }
            else if((pr & (1u << 10)) == 0)
            {
                latchUnlatched++;
                ev = string.Format(System.Globalization.CultureInfo.InvariantCulture, "\"kind\": \"drdy_unlatched\", \"edge_t_us\": {0:F1}, \"pc\": \"0x{1:X8}\", \"halted\": {2}, \"pr_before\": \"0x{3:X8}\", \"pr_after\": \"0x{4:X8}\", \"imr\": \"0x{5:X8}\"",
                                   NowUs(), CorePc(), CoreHalted(), prBefore, pr, imr);
            }
            if(ev != null) TraceEvt(ev);
            ulong sNow = (ulong)(NowUs() / 1e6);
            if(sNow != latchLastLogS)
            {
                latchLastLogS = sNow;
                this.Log(LogLevel.Warning, "FPGA: drdy latch check: {0} edges checked, {1} unlatched, {2} merged", latchChecked, latchUnlatched, latchMerged);
            }
        }
        private ulong CorePc()
        {
            if(machine == null) return 0;
            foreach(var c in machine.SystemBus.GetCPUs()) return (ulong)c.PC;
            return 0;
        }
        private void FlushEvents()
        {
            List<string> evs;
            lock(sync) { if(pendingEv.Count == 0) return; evs = new List<string>(pendingEv); pendingEv.Clear(); }
            foreach(var e in evs) TraceEvt(e);
        }
        private double NowUs() { return machine == null ? 0 : machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds; }

        public G7250GpioeFpga(IMachine machine, long drdyRate = 48000, double rxToneHz = 1000.0, double rxAmplitude = 0.01)
        {
            this.machine = machine;
            // the late threshold of the service trace from the environment (2026-12-12, fw-m4's question (c): one
            // DRDY period, 20.8 us, for a probe run; default 31 us); a value outside 1 to 100000 us is ignored
            double lim;
            var env = Environment.GetEnvironmentVariable("G7250_DRDY_LATE_US");
            if(env != null && double.TryParse(env, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out lim)
               && lim >= 1 && lim <= 100000) DrdyLateLimitUs = lim;
            for(int i = 0; i < 16; i++) { pins[i] = new GPIO(); conn[i] = pins[i]; }
            Connections = conn;
            toneHz = toneHzDefault = rxToneHz;
            amplitude = amplitudeDefault = rxAmplitude;
            drdy = new LimitTimer(machine.ClockSource, (ulong)drdyRate, this, "drdy", 1,
                                  direction: Direction.Descending, enabled: true,
                                  workMode: WorkMode.Periodic, eventEnabled: true);
            drdy.LimitReached += () =>
            {
                bool edge = true;
                string ev = null;
                lock(sync)
                {
                    drdyCount++; cBlock = cBase; cBase += 8; cStep = 1 << RateIndex; cIdx = 0;
                    if(lateInGap)
                    {
                        if((ulong)NowUs() >= lateGapEndUs) { lateInGap = false; lateFired++; lateLeft--; lateNeedNormal = true; }
                        else edge = false;
                    }
                    else if(lateNeedNormal) lateNeedNormal = false;
                    else if(lateLeft > 0)
                    {
                        lateInGap = true; lateGapEndUs = (ulong)NowUs() + lateDelayUs; edge = false;
                        ev = "\"kind\": \"rx_late\", \"delay_us\": " + lateDelayUs;
                    }
                }
                if(ev != null) TraceEvt(ev);
                if(edge)
                {
                    lock(sync)
                    {
                        edgeCount++;
                        if(edgeOpen) openMissed++;
                        else { edgeOpen = true; openEdgeUs = NowUs(); openEdgePc = CorePc(); openMissed = 0; }
                    }
                    uint prBefore = latchCheck ? LatchRead(0x58000088) : 0;
                    pins[10].Set(true); pins[10].Set(false);
                    if(latchCheck) LatchCheck(prBefore);
                }
                FlushEvents();
            };
            Reset();
        }

        public long Size { get { return 0x400; } }

        // rx.late: arm, read, clear (the fixture server through the agent)
        public string RxLateArm(int count, int delayUs)
        {
            lock(sync)
            {
                if(lateLeft > 0) return "err rx.late is armed already (clear it first)";
                if(count < 1 || count > 100) return "err count must be 1 to 100";
                if(delayUs < 1 || delayUs > 1000000) return "err delay_us must be 1 to 1000000";
                lateLeft = count; lateFired = 0; lateDelayUs = (ulong)delayUs; lateInGap = false; lateNeedNormal = false;
                return "ok " + (ulong)NowUs();
            }
        }
        public string RxLateRead() { lock(sync) return "{\"armed\": " + (lateLeft > 0 ? "true" : "false") + ", \"fired\": " + lateFired + "}"; }
        public string RxLateClear()
        {
            lock(sync) { string was = lateLeft > 0 ? "armed" : "not armed"; lateLeft = 0; lateInGap = false; lateNeedNormal = false; return was; }
        }

        private void TraceEvt(string body)
        {
            IPeripheral ag;
            if(machine == null || !machine.TryGetByName("sysbus.spi1.agent", out ag)) return;
            var m = ag.GetType().GetMethod("ExternalEvent");
            if(m == null) return;
            try { m.Invoke(ag, new object[] { body, false }); }
            catch(Exception) { }
        }
        public IReadOnlyDictionary<int, IGPIO> Connections { get; private set; }

        // ---- harness / test-bench access (interface observations only) ----
        public string FrameHex { get { return BitConverter.ToString(lastFrame).Replace("-", ""); } }
        public uint NcoWord(int offset)
        {
            if(offset < 0 || offset + 4 > lastFrame.Length) return 0;
            return ((uint)lastFrame[offset] << 24) | ((uint)lastFrame[offset + 1] << 16) | ((uint)lastFrame[offset + 2] << 8) | lastFrame[offset + 3];
        }
        public int RateIndex { get { return lastFrame.Length >= 24 ? (lastFrame[18] >> 6) & 3 : 0; } }
        // the samples the image read per 0x04 command (a block closes at the next command): "blocks min max"
        public string RxBlockStats { get { lock(sync) { return rxBlocks + " " + (rxBlocks > 0 ? rxBlockMin : 0) + " " + rxBlockMax; } } }
        public void RxBlockStatsClear() { lock(sync) { rxBlocks = 0; rxBlockMin = int.MaxValue; rxBlockMax = 0; rxBlockBytes = 0; } }
        public ulong TxBytes { get { return txBytes; } }
        public ulong ForbiddenCommands { get { return forbidden; } }
        public ulong CommandCount(int code) { return code >= 0 && code < 256 ? cmdCount[code] : 0; }
        public ulong DrdyCount { get { return drdyCount; } }
        public ulong EdgeCount { get { return edgeCount; } }
        public void SetVersion(int major, int minor, int patch) { version[0] = (byte)major; version[1] = (byte)minor; version[2] = (byte)patch; }
        public void SetStatusByte(int index, int value) { if(index >= 0 && index < status.Length) status[index] = (byte)value; }
        public void SetRxTone(double hz, double fullScaleFraction) { toneHz = hz; amplitude = fullScaleFraction; }
        // the bench's fpga.rx clear (2026-11-30): the tone the platform set; the tone outlives a reset (the signal at
        // the antenna is outside the radio), the recorded frame does not
        public void ResetRxTone() { toneHz = toneHzDefault; amplitude = amplitudeDefault; }
        public double RxToneHz { get { return toneHz; } }
        public double RxLevel { get { return amplitude; } }
        // the bench's rx.signal: counter on or off (off: the tone again)
        public void SetRxCounter(bool on) { lock(sync) counter = on; }
        public bool RxCounter { get { return counter; } }
        public ulong RxCounterBase { get { return cBase; } }

        // The power-on reset (2026-12-02, the in-process reset study): G7250BenchAgent.PowerOn puts every field back as
        // built, the data-ready timer included (enabled, at its constructor value); Reset then sets the registers as at
        // power-on, and the 16 pins go low as built (their level is the GPIO's, not a field).
        public void PowerOnDone()
        {
            Reset();
            foreach(var p in pins) p.Unset();
        }

        public void Reset()
        {
            lock(sync)
            {
                otyper = ospeedr = pupdr = odr = lckr = afrl = afrh = 0;
                moder = 0xFFFFFFFFu;            // RM0468 reset value of GPIOE: every pin analog
                cmd = -1; readIdx = 0; stbPrev = false; testReg = dataOut = 0;
                frame.Clear(); lastFrame = new byte[0];
                sample = 0; sampleByte = 0; txBytes = forbidden = drdyCount = 0;
                edgeOpen = false; openMissed = 0; drdyLate = lateTraced = framesSeen = framesTraced = 0;
                lastServiceUs = lastServiceEdgeUs = -1;
                Array.Clear(cmdCount, 0, cmdCount.Length);
                rxBlocks = 0; rxBlockMin = int.MaxValue; rxBlockMax = 0; rxBlockBytes = 0;
                busLowPrev = busDrivenPrev = busStbHighPrev = false;   // the counters below run on over resets (deltas only)
            }
        }

        // The FPGA bus's state for the flash layer (2026-12-22, the coordinator for T-B5-22, review 249's flash-work hold):
        // after every MODER, ODR or BSRR write. "low held": CMD (PE8) and STB (PE9) both outputs driven low; "driven": any
        // of PE0 to PE10 an output; a bus cycle: STB an output going high (the edge that latches a command or moves a
        // byte). Counters of the falls of "low held", the rises of "driven" and the bus cycles; G7250FlashTiming takes
        // them at an operation's start and end (by reflection, as the agent reads DrdyCount).
        private bool busLowPrev, busDrivenPrev, busStbHighPrev;
        private ulong busLowBreaks, busDriveStarts, busCycles;
        // returns the events of this write (1 a fall of "low held", 2 a bus cycle, 4 a rise of "driven"; 0 none) and the
        // state before it in busEvBefore (bit 0 low held, bit 1 driven), for BusProbe
        private int busEvBefore;
        private int BusState()
        {
            bool low = IsOutput(8) && IsOutput(9) && ((odr >> 8) & 3u) == 0;
            bool driven = false;
            for(int i = 0; i <= 10; i++) if(IsOutput(i)) { driven = true; break; }
            bool stbHigh = IsOutput(9) && ((odr >> 9) & 1u) != 0;
            int ev = 0;
            if(busLowPrev && !low) { busLowBreaks++; ev |= 1; }
            if(!busStbHighPrev && stbHigh) { busCycles++; ev |= 2; }
            if(!busDrivenPrev && driven) { busDriveStarts++; ev |= 4; }
            busEvBefore = (busLowPrev ? 1 : 0) | (busDrivenPrev ? 2 : 0);
            busLowPrev = low; busDrivenPrev = driven; busStbHighPrev = stbHigh;
            return ev;
        }
        // The per-word field (2026-12-22, the coordinator: one flash.log entry per word program): G7250FlashTiming sets
        // this by reflection and gets every bus event with the state before it, called outside this model's lock
        public Action<int, int> BusProbe { get; set; }
        public bool BusLowHeld { get { lock(sync) return busLowPrev; } }
        public bool BusDriven { get { lock(sync) return busDrivenPrev; } }
        public ulong BusLowBreaks { get { lock(sync) return busLowBreaks; } }
        public ulong BusDriveStarts { get { lock(sync) return busDriveStarts; } }
        public ulong BusCycles { get { lock(sync) return busCycles; } }

        private bool IsOutput(int pin) { return ((moder >> (2 * pin)) & 3u) == 1u; }

        private uint PinLevel(int pin)
        {
            if(IsOutput(pin)) return (odr >> pin) & 1u;
            if(pin < 8) return (uint)((dataOut >> pin) & 1);          // the FPGA drives D0-D7
            return ((pupdr >> (2 * pin)) & 3u) == 1u ? 1u : 0u;      // pull-up reads 1
        }

        private uint Idr()
        {
            uint v = 0;
            for(int i = 0; i < 16; i++) v |= PinLevel(i) << i;
            return v;
        }

        private int SamplesPerDrdy() { return 8 >> RateIndex; }

        private byte RxByte()
        {
            if(counter)
            {
                ulong n = cBlock + (ulong)cIdx * (ulong)cStep;
                int iv = (int)(n & 0xFFFFFF), qv = 0xFFFFFF - iv;
                int cv = sampleByte < 3 ? iv : qv;
                byte cb = (byte)(cv >> (16 - 8 * (sampleByte % 3)));   // big-endian, as the tone's
                if(++sampleByte == 6) { sampleByte = 0; sample++; cIdx++; }
                return cb;
            }
            double fs = 384000.0 / (1 << RateIndex);
            double ph = 2 * Math.PI * toneHz * sample / fs;
            double full = 8388607.0 * amplitude;
            int v = (int)Math.Round((sampleByte < 3 ? Math.Cos(ph) : Math.Sin(ph)) * full) & 0xFFFFFF;
            int shift = 16 - 8 * (sampleByte % 3);                 // big-endian (HYPOTHESIS)
            byte b = (byte)(v >> shift);
            if(++sampleByte == 6) { sampleByte = 0; sample++; }
            return b;
        }

        private byte NextReadByte()
        {
            switch(cmd)
            {
                case 0x00: return testReg;
                case 0x02: return status[(readIdx++) % status.Length];
                case 0x04: rxBlockBytes++; return RxByte();
                case 0x08: return version[(readIdx++) % 3];
                default: return 0;
            }
        }

        private void ProcessBus()
        {
            bool stb = ((odr >> 9) & 1u) != 0;
            bool cmdPin = ((odr >> 8) & 1u) != 0;
            if(stb && !stbPrev)
            {
                if(cmdPin)
                {
                    FlushFrame();
                    if(cmd == 0x04)
                    {
                        int k = rxBlockBytes / 6;
                        rxBlocks++; if(k < rxBlockMin) rxBlockMin = k; if(k > rxBlockMax) rxBlockMax = k;
                    }
                    rxBlockBytes = 0;
                    cmd = (int)(odr & 0xFF); readIdx = 0;
                    cmdCount[cmd]++;
                    ducByte = 0;                  // DUC FIFO: a sample is 6 bytes of one TX I/Q write (no carry across commands)
                    if(cmd == 0x04)
                    {
                        sampleByte = 0;           // the counter's place in its block runs on (an image may read sample by sample)
                        if(edgeOpen)
                        {
                            double d = NowUs() - openEdgeUs;
                            if(d > DrdyLateLimitUs)
                            {
                                drdyLate++;
                                if(lateTraced < TraceCap)
                                {
                                    lateTraced++;
                                    pendingEv.Add(string.Format(System.Globalization.CultureInfo.InvariantCulture,
                                        "\"kind\": \"drdy_late\", \"edge_t_us\": {0:F1}, \"delay_us\": {1:F1}, \"edges_missed\": {2}, \"pc_edge\": \"0x{3:X8}\", \"pc_read\": \"0x{4:X8}\"",
                                        openEdgeUs, d, openMissed, openEdgePc, CorePc()));
                                }
                            }
                            edgeOpen = false;
                            lastServiceUs = NowUs(); lastServiceEdgeUs = openEdgeUs;
                        }
                    }
                    if(cmd == 0x05 || cmd == 0x06 || cmd == 0x09 || cmd == 0x0A)
                    {
                        forbidden++;
                        this.Log(LogLevel.Warning, "FPGA: command 0x{0:X2} received (his/80: must not be sent)", cmd);
                    }
                }
                else if(IsOutput(0))
                {
                    byte d = (byte)(odr & 0xFF);
                    if(cmd == 0x00) { testReg = d; dataOut = d; }
                    else if(cmd == 0x01 && frame.Count < 64) frame.Add(d);
                    else if(cmd == 0x03)
                    {
                        txBytes++;
                        if(ducOn && ++ducByte == 6) { ducByte = 0; DucSample(); }
                    }
                }
                else dataOut = NextReadByte();
            }
            stbPrev = stb;
        }

        private void FlushFrame()
        {
            if(cmd == 0x01 && frame.Count > 0)
            {
                lastFrame = frame.ToArray();
                this.Log(LogLevel.Info, "FPGA cmd 0x01 frame {0} B: {1}", lastFrame.Length, FrameHex);
                framesSeen++;
                if(framesTraced < TraceCap)
                {
                    framesTraced++;
                    pendingEv.Add("\"kind\": \"fpga_frame\", \"len\": " + lastFrame.Length + ", \"hex\": \"" + FrameHex
                                  + "\", \"rate_index\": " + (lastFrame.Length >= 24 ? RateIndex.ToString() : "null"));
                }
            }
            frame.Clear();
        }

        public uint ReadDoubleWord(long offset)
        {
            lock(sync)
            {
                switch(offset)
                {
                    case 0x00: return moder;
                    case 0x04: return otyper;
                    case 0x08: return ospeedr;
                    case 0x0C: return pupdr;
                    case 0x10: return Idr();
                    case 0x14: return odr;
                    case 0x1C: return lckr;
                    case 0x20: return afrl;
                    case 0x24: return afrh;
                    default: return 0;
                }
            }
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            int evNow = 0, evBefore = 0;
            lock(sync)
            {
                switch(offset)
                {
                    case 0x00: moder = value; break;
                    case 0x04: otyper = value; break;
                    case 0x08: ospeedr = value; break;
                    case 0x0C: pupdr = value; break;
                    case 0x14: odr = value & 0xFFFF; ProcessBus(); break;
                    case 0x18:                                        // BSRR: set wins over reset
                        odr &= ~(value >> 16);
                        odr |= value & 0xFFFF;
                        ProcessBus(); break;
                    case 0x1C: lckr = value; break;
                    case 0x20: afrl = value; break;
                    case 0x24: afrh = value; break;
                }
                if(offset == 0x00 || offset == 0x14 || offset == 0x18) { evNow = BusState(); evBefore = busEvBefore; }
            }
            if(evNow != 0) { var pr = BusProbe; if(pr != null) pr(evNow, evBefore); }
            FlushEvents();
        }
    }
}
