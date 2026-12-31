// Test-bench agent for product runs (clean-room), see docs/PRODUCT-RUNNER.md.
// Observes the Main's RF control interface as his/85-rf-control.md describes it
// and serves the runner's fixtures hw.observe, hw.trace and hw.input:
//   - SPI1 slave (transmit-only bus): one trace event per transfer (cs null);
//     latch inputs (GPIO) 0 = PA11 chain A (8 bit), 1 = PH12 chain B (24 bit),
//     2 = PD13, 3 = PG2, 4 = PG5 ATU latches (the CS line is the latch); a rising
//     edge latches the last 1 or 3 bytes
//   - pin levels read from the GPIO port registers (output: ODR, input: IDR)
//   - PA DAC words from the PA plant model (sysbus.spi2.pa), if present
//   - hw.input: drives a GPIO port input (OnGPIO on the port)
//   - emulated time in microseconds
// Line protocol over a local TCP link to the runner (agentPort):
//   "time" -> "time <us>"; "observe" -> one JSON line; "trace start [pins]" /
//   "trace stop" -> "ok"; while a trace runs, events are sent as "ev <json>";
//   "input <pin> <0|1>" -> "ok" or "err <text>".
// Pin changes in a trace are sampled every 1 / sampleRate of emulated time
// (default 20 kHz: 50 us resolution); latch edges and SPI words are exact.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Net.Sockets;
using System.Reflection;
using System.Text;
using System.Threading;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals;
using Antmicro.Renode.Peripherals.Timers;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.SPI
{
    public class G7250BenchAgent : ISPIPeripheral, IGPIOReceiver
    {
        private static readonly string[] LatchPins = { "PA11", "PH12", "PD13", "PG2", "PG5" };
        // the HIS 85 safe pins, plus PH9 (held high in the firmware's safe state; added on request)
        private static readonly string[] SafePins = { "PF4", "PF6", "PC7", "PH11", "PA10", "PH10", "PB14", "PB10", "PD12", "PB5", "PD5", "PH9" };
        private static readonly string[] InputPins = { "PH6", "PH3", "PH4" };

        private readonly IMachine machine;
        private readonly object sync = new object();
        private readonly List<byte> shifted = new List<byte>();
        private readonly StringBuilder transfer = new StringBuilder();
        private readonly bool[] latchLevel = new bool[5];
        private int chainA = -1;
        private string chainB;
        private readonly int[] atuWrites = new int[3];
        private readonly int[] atuLast = { -1, -1, -1 };
        private readonly int agentPort;
        private TcpClient link;
        private NetworkStream stream;
        private bool tracing;
        private ulong seq, dropped;
        private static readonly string[] WatchedPins = Concat(SafePins, LatchPins);
        private static string[] Concat(string[] a, string[] b) { var r = new string[a.Length + b.Length]; a.CopyTo(r, 0); b.CopyTo(r, a.Length); return r; }
        private string[] tracePins = WatchedPins;
        private readonly Dictionary<string, int> lastLevel = new Dictionary<string, int>();
        private readonly Dictionary<string, int> drivenLevel = new Dictionary<string, int>();
        private readonly Dictionary<string, string> lastState = new Dictionary<string, string>();
        private readonly LimitTimer sampler;

        public G7250BenchAgent(IMachine machine, int agentPort = 0, long sampleRate = 20000, string consoleTimedPath = "")
        {
            this.machine = machine;
            this.agentPort = agentPort;
            timedPath = consoleTimedPath;
            sampler = new LimitTimer(machine.ClockSource, (ulong)sampleRate, this, "sample", 1,
                                     direction: Direction.Descending, enabled: false,
                                     workMode: WorkMode.Periodic, eventEnabled: true);
            sampler.LimitReached += Sample;
            if(agentPort > 0) new Thread(Serve) { IsBackground = true, Name = "bench-agent" }.Start();
            insnLogPath = Environment.GetEnvironmentVariable("G7250_INSN_LOG") ?? "";
            if(insnLogPath != "") new Thread(InsnSampler) { IsBackground = true, Name = "insn-sampler" }.Start();
            HookConsole();
            ArmBootHook();
            if(Environment.GetEnvironmentVariable("G7250_NO_PORT_HOOKS") != "1") HookPorts();
            HookIdr();
            machine.MachineReset += _ => OnMachineReset();
        }

        public void Reset()
        {
            lock(sync) { rofReadSinceKey = false; cwKeyerFed = false; cwMarkOn = false; shifted.Clear(); chainA = -1; chainB = null; Array.Clear(atuWrites, 0, 3); atuLast[0] = atuLast[1] = atuLast[2] = -1; }
        }

        // ---- SPI1 ----
        // every byte also as its own trace event {kind: "spi_byte", bus: "SPI1", data} (2026-12-13, ek18's T-A3-73): Renode's
        // SPI1 model calls FinishTransmission only when CR2 TSIZE is non-zero and reached, so a TSIZE 0 transfer (the
        // image's chain A frames) left no "spi" event though its bytes arrived here
        public byte Transmit(byte data)
        {
            lock(sync)
            {
                shifted.Add(data); if(shifted.Count > 64) shifted.RemoveAt(0);
                transfer.Append(data.ToString("x2"));
                if(tracing) Send("ev " + Event("\"kind\": \"spi_byte\", \"bus\": \"SPI1\", \"data\": \"" + data.ToString("x2") + "\""));
            }
            return 0;
        }

        // the emulator's RF-on state as the ADC's conversion trace gives it (2026-12-13): RF on (RfOn: key.log's key with a
        // bias channel non-zero), the key (chain A's last latched frame has bit 7 set and PA10 is low), the bias state and
        // chain A's last latched frame (null before the first latch)
        public string RfState()
        {
            int k, ca;
            bool rof;
            lock(sync) { k = KeyNow(); ca = chainA; rof = rofReadSinceKey; }
            bool b = BiasNonzero(), dr = DacNonzero(1);
            return "\"rf_on\": " + (RfOn() ? "true" : "false") + ", \"rf_held\": " + (RfHeld() ? "true" : "false") + ", \"key\": " + k + ", \"bias_nonzero\": " + (b ? "true" : "false")
                + ", \"drive_nonzero\": " + (dr ? "true" : "false") + ", \"rf_off_read\": " + (rof ? "true" : "false")
                + ", \"cw_keyer_fed\": " + (cwKeyerFed ? "true" : "false") + ", \"cw_mark\": " + (cwMarkOn ? 1 : 0)
                + ", \"chain_a_last\": " + (ca < 0 ? "null" : ca.ToString(CultureInfo.InvariantCulture));
        }

        // end of one SPI1 transfer: a trace event with its bytes (SPI1 has no chip select)
        public void FinishTransmission()
        {
            string ev = null;
            lock(sync)
            {
                if(tracing && transfer.Length > 0)
                    ev = Event("\"kind\": \"spi\", \"bus\": \"SPI1\", \"cs\": null, \"data\": \"" + transfer + "\"");
                transfer.Clear();
                if(ev != null) Send("ev " + ev);
            }
        }

        public void OnGPIO(int number, bool value)
        {
            if(number < 0 || number >= LatchPins.Length) return;
            string ev = null;
            lock(sync)
            {
                bool rising = value && !latchLevel[number];
                latchLevel[number] = value;
                if(tracing)
                {
                    // the port write hook may have given this change already
                    var st = State(LatchPins[number]);
                    string key = st.Level + "/" + st.Mode + "/" + st.Pull, prev;
                    if(!(lastState.TryGetValue(LatchPins[number], out prev) && prev == key))
                    {
                        lastState[LatchPins[number]] = key; stateGen++;
                        ev = GpioState(LatchPins[number]);
                    }
                }
                if(rising && shifted.Count > 0)
                {
                    int n = number == 1 ? Math.Min(3, shifted.Count) : 1;
                    var sb = new StringBuilder();
                    for(int i = shifted.Count - n; i < shifted.Count; i++) sb.Append(shifted[i].ToString("x2"));
                    if(number == 0)
                    {
                        int prevA = chainA;
                        chainA = shifted[shifted.Count - 1];
                        if((chainA & 0x80) != 0) rofReadSinceKey = false;
                        CwKeyEdge(prevA, chainA);
                    }
                    else if(number == 1) chainB = sb.ToString();
                    else { atuWrites[number - 2]++; atuLast[number - 2] = shifted[shifted.Count - 1]; }
                }
                if(ev != null) Send("ev " + ev);
            }
            if(number == 0 && (keyLogOn || pdfMode == 1 || ducKeyOn)) KeyCheck();
            if(number == 0 && rfLogOn) RfCheck();
        }

        // ---- key.log (format v1.6): key = chain A's latched frame has bit 7 set and its
        // output enable PA10 is low; every change with the T/R levels and the bias state ----
        private const int KeyCap = 100000;
        private readonly List<string> keyLog = new List<string>();
        private volatile bool keyLogOn;
        private int keyLogDropped;
        private int lastKey = -1;

        private int KeyNow()
        {
            string m, pl;
            string pa10 = ShadowLive(0) ? ShadowLevel(0, 10, out m, out pl) : Level("PA10");
            return (chainA >= 0 && (chainA & 0x80) != 0 && pa10 == "0") ? 1 : 0;
        }

        // RF on (sensor.set while_keyed, 2026-12-01): the TX levels off their safe levels while key.log reports key 1
        // (chain A's key output active with its enable), a bias output is above 0, AND (2026-12-15, the coordinator for
        // fw-m3 after ek35's T-A3-13: a forward reading at a key latch before RF was driven made the image fault) the
        // drive is above 0 (RF commanded) and the image has not read the RF-off word since the key was latched. Back to
        // the safe level at the first of key 0, bias 0, drive 0, or an RF-off word read.
        private bool rofReadSinceKey;
        // a keyer-fed key (2026-12-29, the coordinator for fw-m4's T-A3-11 break-in case: in the hang delay after an
        // element's end the key, the bias and the drive stay up with no element, and forward power read with no RF): once
        // the image has stored a CW element word (cw.log's word, emu-keys builds) since the key latched, RF on and RF held
        // also need the last stored mark to be 1 (inside an element). The mark is the image's own record of its keyer:
        // the emulator has no FPGA keyer or TX-enable model, so this follows what the image keys, not an independent RF
        // detector. Keys with no element word (PTT, DUC I&Q, every other build) keep the rule as it was.
        private bool cwKeyerFed, cwMarkOn;
        private bool CwElementGate()
        {
            lock(sync) return !cwKeyerFed || cwMarkOn;
        }

        // under sync: a new key (chain A bit 7 rising) is keyer-fed only once the image stores a CW element word for it
        private void CwKeyEdge(int prevA, int newA)
        {
            if((newA & 0x80) != 0 && (prevA < 0 || (prevA & 0x80) == 0)) { cwKeyerFed = false; cwMarkOn = false; }
        }

        // for the self-check (cw_log_check.py, no boot, no PA model): the key-edge rule with chain A's frame going from
        // prev to next, and the gate's state
        public void CwKeyLatchForTest(int prev, int next) { lock(sync) CwKeyEdge(prev, next); }
        public string CwGateState()
        {
            lock(sync) return "keyer_fed " + (cwKeyerFed ? 1 : 0) + " mark " + (cwMarkOn ? 1 : 0) + " gate " + ((!cwKeyerFed || cwMarkOn) ? 1 : 0);
        }
        private bool RfOn()
        {
            int k;
            bool rof;
            lock(sync) { k = KeyNow(); rof = rofReadSinceKey; }
            return k == 1 && !rof && CwElementGate() && BiasNonzero() && DacNonzero(1);
        }

        // RF held (sensor.set while_keyed with follow_drive false, 2026-12-15, the coordinator for T-A3-73: a fault case,
        // power that does not follow the drive): as RF on but without the drive: key 1, a bias output above 0, and no
        // RF-off word read since the key latch. Unkeyed it is off, so a held level never reads while not keyed.
        private bool RfHeld()
        {
            int k;
            bool rof;
            lock(sync) { k = KeyNow(); rof = rofReadSinceKey; }
            return k == 1 && !rof && CwElementGate() && BiasNonzero();
        }

        private bool DacNonzero(int ch)
        {
            IPeripheral pa;
            if(!machine.TryGetByName("sysbus.spi2.pa", out pa)) return false;
            var mi = pa.GetType().GetMethod("GetDacWord");
            return mi != null && (int)mi.Invoke(pa, new object[] { ch }) > 0;
        }

        private bool BiasNonzero()
        {
            IPeripheral pa;
            if(!machine.TryGetByName("sysbus.spi2.pa", out pa)) return false;
            var mi = pa.GetType().GetMethod("GetDacWord");
            if(mi == null) return false;
            foreach(int ch in new[] { 2, 7, 8 })
                if((int)mi.Invoke(pa, new object[] { ch }) > 0) return true;
            return false;
        }

        // ---- rf.log (2026-12-06, tb's first tier: key, tr, send, rf; shapes agreed through the coordinator) ----
        // events {t_us, kind, value} at the moment the image commands each change (the port write or the latch edge),
        // emulated us since power-on, the clock of hw.trace and key.log. Kinds:
        //   key       1, 0: key.log's key (chain A's latched bit 7 with its output enable PA10 low)
        //   tr_lines  0..15: the T/R lines at their transmit levels as a mask (bit 0 PF4 low, bit 1 PF6 high, bit 2 PC7
        //             high, bit 3 PH11 high; HIS 85 "Keying", PROBABLE), at each change. The HIS does not say which
        //             line is the rear SEND output (HYPOTHESIS), so there is no kind "send": the bench takes it from
        //             this mask once the radio check names the line.
        //   tr        1 when all four lines are at their transmit levels, 0 when all four are at their receive levels
        //             (a mixed state keeps the last value)
        //   rf        1 while key is 1 and the PA drive word (DAC channel 1) is non-zero; 0 when either ends (an
        //             emulator choice: no DUC output to watch, the FPGA bus stays closed; HIS 85: "the drive goes
        //             first"). A change the bench makes (dac.force, gpio.force) shows at the image's next command.
        //   relay_word 0..127: chain A's latched bits 0-6 (the TX low-pass bank, HIS 85) as the raw word, at each
        //             latch edge that changes them (2026-12-08, tb's later kinds); the latch alone, its output enable
        //             not looked at; none before the first latch of this emulator start
        //   standby   at each console line "p2: session of <ip:port> ended (Watchdog)" (the image's watchdog session
        //             end, B5.6; 2026-12-08, the coordinator's choice A with tb's port rule), stamped at the line's first
        //             character; value the emulated us since the last datagram from that ip:port written into an open
        //             socket's receive buffer at radio ports 1024..1027 (the chip model's arrival, not the image's own
        //             receive clock), null when there is none since this emulator start
        // When several change at one command: rf 0 first, then relay_word, key, tr_lines, tr, then rf 1.
        private const int RfCap = 100000;
        private readonly List<string> rfLog = new List<string>();
        private volatile bool rfLogOn;
        private int rfLogDropped;
        private int rfKey = -1, rfMask = -1, rfTr = -1, rfRf = -1, rfRelay = -1;
        private static readonly int[] RfPorts = { 0, 2, 5, 7 };

        private static bool RfPort(int pn) { return pn == 0 || pn == 2 || pn == 5 || pn == 7; }

        private string PinNow(int port, int bit)
        {
            string m, pl;
            return ShadowLive(port) ? ShadowLevel(port, bit, out m, out pl) : Level("P" + (char)('A' + port) + bit);
        }

        // A port's shadow is kept up to date only while its write hook applies writes (PortWrite's condition: the boot
        // phase, key.log or a key-mode pa_dac.fail on port A, rf.log on the RF ports); otherwise it is stale from the
        // last of those and the bus has the level (2026-12-13: after the boot phase the key read PA10 from a port A
        // shadow left at its safe level, so RF on and sensor.set while_keyed never saw a key in T-A3-73, ek19)
        private bool ShadowLive(int port)
        {
            return shadow.ContainsKey(port) && portsHooked
                && (portHooksActive || ((keyLogOn || pdfMode == 1 || ducKeyOn) && port == 0) || ((rfLogOn || storeHooks) && RfPort(port)));
        }

        private int TrMask()
        {
            int mask = 0;
            if(PinNow(5, 4) == "0") mask |= 1;     // PF4 low
            if(PinNow(5, 6) == "1") mask |= 2;     // PF6 high
            if(PinNow(2, 7) == "1") mask |= 4;     // PC7 high
            if(PinNow(7, 11) == "1") mask |= 8;    // PH11 high
            return mask;
        }

        private bool DriveNonzero()
        {
            IPeripheral pa;
            if(!machine.TryGetByName("sysbus.spi2.pa", out pa)) return false;
            var mi = pa.GetType().GetMethod("GetDacWord");
            return mi != null && (int)mi.Invoke(pa, new object[] { 1 }) > 0;
        }

        // CPU thread: after a port A, C, F or H write, a chain A latch edge or a PA DAC latch
        private void RfCheck()
        {
            if(!rfLogOn) return;
            bool drive = DriveNonzero();
            lock(sync)
            {
                if(!rfLogOn) return;
                int k = KeyNow(), mask = TrMask();
                int tr = mask == 15 ? 1 : mask == 0 ? 0 : rfTr;
                int rf = (k == 1 && drive) ? 1 : 0;
                int relay = chainA < 0 ? -1 : chainA & 0x7F;
                if(k == rfKey && mask == rfMask && tr == rfTr && rf == rfRf && relay == rfRelay) return;
                ulong t = NowUs();
                var evs = new List<string>();
                if(rf != rfRf && rf == 0) evs.Add(RfEvent(t, "rf", 0));
                if(relay != rfRelay && relay >= 0) evs.Add(RfEvent(t, "relay_word", relay));
                if(k != rfKey) evs.Add(RfEvent(t, "key", k));
                if(mask != rfMask) evs.Add(RfEvent(t, "tr_lines", mask));
                if(tr != rfTr) evs.Add(RfEvent(t, "tr", tr));
                if(rf != rfRf && rf == 1) evs.Add(RfEvent(t, "rf", 1));
                rfKey = k; rfMask = mask; rfTr = tr; rfRf = rf; rfRelay = relay;
                foreach(var e in evs)
                {
                    if(rfLog.Count >= RfCap) { rfLogDropped++; continue; }
                    rfLog.Add(e);
                }
            }
        }

        private static readonly System.Text.RegularExpressions.Regex StandbyLine =
            new System.Text.RegularExpressions.Regex(@"session of (\d+\.\d+\.\d+\.\d+:\d+) ended \(Watchdog\)");

        // CPU thread (the console's character): a watchdog session end as rf.log's standby
        private void RfStandby(string line, ulong t)
        {
            var m = StandbyLine.Match(line);
            if(!m.Success) return;
            long last = -1;
            var ch = Ch394();
            var mi = ch == null ? null : ch.GetType().GetMethod("CcLastBefore");
            if(mi != null) last = (long)mi.Invoke(ch, new object[] { m.Groups[1].Value, t });
            string e = "{\"t_us\": " + t + ", \"kind\": \"standby\", \"value\": " + (last < 0 ? "null" : ((ulong)t - (ulong)last).ToString())
                + ", \"peer\": \"" + m.Groups[1].Value + "\"}";
            lock(sync)
            {
                if(!rfLogOn) return;
                if(rfLog.Count >= RfCap) { rfLogDropped++; return; }
                rfLog.Add(e);
            }
        }

        private static string RfEvent(ulong t, string kind, int value)
        {
            return "{\"t_us\": " + t + ", \"kind\": \"" + kind + "\", \"value\": " + value + "}";
        }

        // rflog start|read|stop [from]: start clears the list and takes the present state as the base (no event for it);
        // the start answer gives the base relay word (relay_word_base, null before the first latch of this emulator start)
        private string RfLogCommand(string[] w)
        {
            string act = w.Length > 1 ? w[1] : "";
            int from = w.Length > 2 ? int.Parse(w[2], CultureInfo.InvariantCulture) : 0;
            if(act == "start")
            {
                var v = new Dictionary<int, uint[]>();
                foreach(int pn in RfPorts)
                {
                    ulong b = 0x58020000UL + 0x400UL * (ulong)pn;
                    v[pn] = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                         machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                }
                bool drive = DriveNonzero();
                lock(sync)
                {
                    foreach(var kv in v) shadow[kv.Key] = kv.Value;
                    rfLog.Clear(); rfLogDropped = 0;
                    rfKey = KeyNow(); rfMask = TrMask();
                    rfTr = rfMask == 15 ? 1 : 0;
                    rfRf = (rfKey == 1 && drive) ? 1 : 0;
                    rfRelay = chainA < 0 ? -1 : chainA & 0x7F;
                    rfLogOn = true;
                    return "ok {\"t_us\": " + NowUs() + ", \"relay_word_base\": " + (rfRelay < 0 ? "null" : rfRelay.ToString()) + "}";
                }
            }
            if(act != "read" && act != "stop") return "err rf.log action";
            if(act == "stop") rfLogOn = false;
            lock(sync)
            {
                from = Math.Max(0, Math.Min(from, rfLog.Count));
                int to = Math.Min(rfLog.Count, from + 5000);
                return "ok {\"t_us\": " + NowUs() + ", \"count\": " + rfLog.Count + ", \"dropped\": " + rfLogDropped
                    + ", \"from\": " + from + ", \"next\": " + to + ", \"events\": [" + string.Join(", ", rfLog.GetRange(from, to - from)) + "]}";
            }
        }

        // key.log's rf list (2026-12-20, the coordinator for tb's T-A3-81 and spec f4b990b6, tb's option 1): every change of
        // the image's RF state as the model sees it, {t_us, on}: on 1 when key.log's key is 1 and the drive output (PA DAC
        // channel 1) is above 0, on 0 at the first of the drive back to 0 (the image's RF off) or the key back to 0; the
        // same RF state as rf.log's rf. Checked at each chain A latch edge, port A write and PA DAC latch or reset while
        // key.log runs; start takes the present state as the base (no entry for it). Shares key.log's cap and dropped.
        private readonly List<string> keyRf = new List<string>();
        private int keyRfState = -1;

        private void KeyRfCheck()
        {
            if(!keyLogOn) return;
            bool drive = DriveNonzero();
            lock(sync)
            {
                if(!keyLogOn) return;
                int rf = (KeyNow() == 1 && drive) ? 1 : 0;
                if(rf == keyRfState) return;
                keyRfState = rf;
                if(keyRf.Count >= KeyCap) { keyLogDropped++; return; }
                keyRf.Add("{\"t_us\": " + NowUs() + ", \"on\": " + rf + "}");
            }
        }

        // CPU thread: after a chain A latch edge or a port A write
        private void KeyCheck()
        {
            KeyRfCheck();
            int k;
            lock(sync) k = KeyNow();
            if(k == lastKey) return;
            string tr = "{\"PF4\": " + Level("PF4") + ", \"PF6\": " + Level("PF6") + ", \"PC7\": " + Level("PC7") + ", \"PH11\": " + Level("PH11") + "}";
            bool bias = BiasNonzero();
            if(ducKeyOn) DucFpgaKey(k == 1);
            lock(sync)
            {
                if(k == 1) { PdfKey(); RofKey(); }
                lastKey = k;
                if(!keyLogOn) return;
                if(keyLog.Count >= KeyCap) { keyLogDropped++; return; }
                keyLog.Add("{\"t_us\": " + NowUs() + ", \"on\": " + k + ", \"tr\": " + tr + ", \"bias_nonzero\": " + (bias ? "true" : "false") + "}");
            }
        }

        private object Ch394() { IPeripheral c; return machine.TryGetByName("sysbus.spi6.ch394", out c) ? c : null; }

        // The model state dump (2026-12-02, the in-process reset study): every instance field of a peripheral by
        // reflection, so a power-on reset that misses a field shows in a compare. Values: numbers, bools, strings and
        // enums as text; arrays and collections as their count and a hash of their elements; LimitTimers as
        // enabled, limit and value; references to the machine, other peripherals, locks, delegates, threads and
        // streams by kind only (not state of this model).
        public static string ModelState(object o) { return ModelState(o, null); }

        public static string ModelState(object o, ICollection<string> skip)
        {
            var sb = new StringBuilder();
            for(var ty = o.GetType(); ty != null && ty != typeof(object); ty = ty.BaseType)
                foreach(var fi in ty.GetFields(BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.DeclaredOnly))
                {
                    if(skip != null && skip.Contains(fi.Name)) continue;
                    object v = null;
                    try { v = fi.GetValue(o); } catch(Exception) { }
                    sb.Append(ty.Name).Append('.').Append(fi.Name).Append('=').Append(StateValue(v)).Append(';');
                }
            return sb.ToString();
        }

        private static string StateValue(object v)
        {
            if(v == null) return "null";
            var t = v.GetType();
            if(t.IsPrimitive || t.IsEnum || v is string || v is decimal) return Convert.ToString(v, CultureInfo.InvariantCulture).Replace(";", ",");
            if(v is LimitTimer lt) return string.Format(CultureInfo.InvariantCulture, "timer(en={0},lim={1},val={2})", lt.Enabled, lt.Limit, lt.Value);
            // an output line by its level (2026-12-02: before, a GPIO was a reference only, so a line left high after a
            // power-on reset would not show; the image would see it)
            if(v is IGPIO g) return "gpio(" + g.IsSet + ")";
            if(t.IsGenericType && t.GetGenericTypeDefinition() == typeof(KeyValuePair<,>))
                return "[" + StateValue(t.GetProperty("Key").GetValue(v)) + "," + StateValue(t.GetProperty("Value").GetValue(v)) + "]";
            if(v is Delegate || v is Thread || v is System.IO.Stream || v is System.IO.TextWriter || v is IMachine || v is IPeripheral
               || t == typeof(object) || v is System.Diagnostics.Stopwatch || v is System.Net.Sockets.Socket || v is System.Net.Sockets.TcpListener)
                return "<" + t.Name + ">";
            if(v is System.Collections.IEnumerable en)
            {
                // FNV-1a over the elements' text: stable across processes (string.GetHashCode is not)
                int n = 0; ulong h = 14695981039346656037UL;
                foreach(var x in en)
                {
                    n++;
                    foreach(var ch in (x == null ? "null" : StateValue(x)) + "|") { h ^= ch; h *= 1099511628211UL; }
                }
                return string.Format(CultureInfo.InvariantCulture, "n{0}h{1:x}", n, h);
            }
            if(t.IsValueType) return v.ToString().Replace(";", ",");
            return "<" + t.Name + ">";
        }

        // The power-on reset of a model (2026-12-02, the in-process reset study; used only under G7250_RESET_IN_PROCESS,
        // which comes later). Before the machine first starts (ArmBootHook) the agent keeps a copy of each listed
        // model's fields as built: values, a copy of arrays and of collections' elements, and timers' enabled, limit
        // and value. PowerOn calls the model's PowerOnCleanup (what it installed on the bus or clock) and puts every
        // field back. model.state after it must equal a fresh Renode's (T-EMU-51).
        // A model may name fields its power-on reset keeps (PowerOnKeep: a live link that a real restart also makes again,
        // such as the CH394's bridge connection) and a step after the fields are back (PowerOnDone: outputs such as an
        // IRQ line set from the restored registers).
        private static readonly string[] PowerOnModels = { "sysbus.flashtiming", "sysbus.spi6.ch394", "sysbus.pwr", "sysbus.watchdog",
            // models without timers or bus hooks: no cleanup, every field back as built (group 1, 2026-12-02)
            "sysbus.clocks", "sysbus.dbgmcu", "sysbus.dwt",
            // group 2, the DMA controllers: their PowerOnDone runs Reset, which drops their interrupt lines
            "sysbus.bdma", "sysbus.dma1", "sysbus.dma2", "sysbus.mdma",
            // group 3: USART2 (Reset drops its lines; the CharReceived subscribers kept) and the PA plant (Reset publishes
            // its voltages to the ADC's inputs again). The LTDC stub is only in control_run and slip_run, not a product run
            "sysbus.usart2", "sysbus.spi2.pa",
            // with timers, one commit each: the ADC (its conversion timer stopped; Reset after the restore drops its
            // lines). After the PA plant, so the ADC's inputs end as built
            "sysbus.adc12",
            // group 4: the 24C EEPROM on I2C1 (no timers, no bus hooks, no lines): every field back as built
            "sysbus.i2c1.ee_func",
            // GPIOE with the FPGA bus (its data-ready timer back to its constructor state; PowerOnDone: Reset, the pins low)
            "sysbus.gpioPortE",
            // SPI6, the CH394's bus (its wake timer stopped, its free-running reference clock back as built; PowerOnDone:
            // Reset, its interrupt and DMA lines low)
            "sysbus.spi6",
            // the timers (G7250Tim; the tick stopped; PowerOnDone: Reset, the update line low)
            "sysbus.timer2", "sysbus.timer3", "sysbus.timer4", "sysbus.timer5", "sysbus.timer12", "sysbus.timer13",
            "sysbus.timer14",
            // the agent itself, last (its PowerOnKeep: the bench link, the copies themselves; its cleanup: its CPU hooks
            // and timers)
            "sysbus.spi1.agent" };

        // The agent's own power-on reset (2026-12-02): a new emulator has a new agent, so everything it holds goes
        // back as built (the driven inputs and IDR forces, the logs and traces, the armed fault, cut and schedule), but
        // not what makes it the agent of this run: the machine, its port and bench link, the timed console path, and the
        // pristine copies it restores from. Its CPU hooks (a fault injection's, an armed boot hook) and its timers go in
        // the cleanup; the pacer is the run's setting, back as captured. The next boot's hook comes from ArmBootHook.
        public string[] PowerOnKeep { get { return new[] { "machine", "sync", "agentPort", "link", "stream", "timedPath", "pristine" }; } }

        public void PowerOnCleanup()
        {
            RemoveFaultHooks();
            if(bootHookPc != 0)
                foreach(var cpu in machine.SystemBus.GetCPUs())
                {
                    var remove = cpu.GetType().GetMethod("RemoveHooksAt");
                    if(remove != null) remove.Invoke(cpu, new object[] { bootHookPc });
                }
            bootHookPc = 0;
            if(stState != "none") StallLog("power-on: state {0} dropped", stState);
            DutyPowerOn();
            PcGapPowerOn();
            foreach(var t in new[] { sampler, schedTimer, bootPhaseEnd, faultTimer, lockupTimer, cutTimer, stTimer, stRelTimer, stPostTimer, ipTimer })
                if(t != null) t.Enabled = false;
            try { IpRemoveHooks(); } catch(Exception) { }
        }

        private static ICollection<string> KeepOf(object p)
        {
            var pk = p.GetType().GetProperty("PowerOnKeep");
            var v = pk == null ? null : pk.GetValue(p) as string[];
            var k = v == null ? new HashSet<string>() : new HashSet<string>(v);
            k.Add("timeBaseUs");       // the time base is the cycle's to set, never the copy's
            return k;
        }
        private readonly Dictionary<string, Tuple<object, List<Tuple<FieldInfo, object>>, string>> pristine =
            new Dictionary<string, Tuple<object, List<Tuple<FieldInfo, object>>, string>>();

        // An element of a collection, copied so that the pristine copy is not the model's own: arrays deep, a dictionary
        // entry with an array value (the agent's shadow: port -> registers) with its array copied (2026-12-02: T-EMU-63
        // found the entries' arrays shared, so they kept what the run wrote)
        private static object CopyItem(object x)
        {
            if(x is Array arr) return DeepClone(arr);
            if(x != null)
            {
                var t = x.GetType();
                if(t.IsGenericType && t.GetGenericTypeDefinition() == typeof(KeyValuePair<,>))
                {
                    var v = t.GetProperty("Value").GetValue(x);
                    if(v is Array va) return Activator.CreateInstance(t, t.GetProperty("Key").GetValue(x), DeepClone(va));
                }
            }
            return x;
        }

        private static Array DeepClone(Array a)
        {
            var c = (Array)a.Clone();
            if(a.GetType().GetElementType().IsArray)
                for(int i = 0; i < a.Length; i++) { var x = a.GetValue(i) as Array; c.SetValue(x == null ? null : DeepClone(x), i); }
            return c;
        }

        private static void CopyInto(Array from, Array to)
        {
            if(from.GetType().GetElementType().IsArray)
            {
                for(int i = 0; i < from.Length; i++)
                {
                    var f = from.GetValue(i) as Array; var t = to.GetValue(i) as Array;
                    if(f != null && t != null && f.Length == t.Length) CopyInto(f, t); else to.SetValue(f == null ? null : DeepClone(f), i);
                }
            }
            else Array.Copy(from, to, from.Length);
        }

        private void CapturePristine()
        {
            foreach(var name in PowerOnModels)
            {
                IPeripheral p;
                if(pristine.ContainsKey(name) || !machine.TryGetByName(name, out p)) continue;
                var keep = new List<Tuple<FieldInfo, object>>();
                var skip = KeepOf(p);
                for(var ty = p.GetType(); ty != null && ty != typeof(object); ty = ty.BaseType)
                    foreach(var fi in ty.GetFields(BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.DeclaredOnly))
                    {
                        if(skip.Contains(fi.Name)) continue;
                        object v = fi.GetValue(p), c = v;
                        if(v is Array arr) c = DeepClone(arr);
                        else if(v is LimitTimer lt) c = Tuple.Create(lt.Enabled, lt.Limit, lt.Value);
                        else if(v is System.Collections.IEnumerable en && !(v is string))
                        {
                            var items = new List<object>();
                            foreach(var x in en) items.Add(CopyItem(x));
                            c = items;
                        }
                        keep.Add(Tuple.Create(fi, c));
                    }
                pristine[name] = Tuple.Create((object)p, keep, ModelState(p, skip));
            }
        }

        private string PowerOn(string name)
        {
            Tuple<object, List<Tuple<FieldInfo, object>>, string> pr;
            if(!pristine.TryGetValue(name, out pr)) return "err no pristine copy of " + name;
            var p = pr.Item1;
            var cl = p.GetType().GetMethod("PowerOnCleanup");
            if(cl != null) cl.Invoke(p, null);
            foreach(var t in pr.Item2)
            {
                var fi = t.Item1; var c = t.Item2; var cur = fi.GetValue(p);
                if(cur is LimitTimer lt && c is Tuple<bool, ulong, ulong> tv)
                {
                    lt.Enabled = false; lt.Limit = tv.Item2; lt.Value = tv.Item3; lt.Enabled = tv.Item1;
                }
                else if(c is List<object> items && cur != null && !(cur is Array) && ReferenceEquals(cur, fi.GetValue(p)) && cur.GetType().GetMethod("Clear") != null)
                {
                    cur.GetType().GetMethod("Clear").Invoke(cur, null);
                    var ty = cur.GetType();
                    if(cur is System.Collections.IDictionary d)
                        foreach(var x in items) { var xt = x.GetType(); d[xt.GetProperty("Key").GetValue(x)] = CopyItem(xt.GetProperty("Value").GetValue(x)); }
                    else
                    {
                        var add = ty.GetMethod("Add") ?? ty.GetMethod("Enqueue") ?? ty.GetMethod("Push");
                        foreach(var x in items) add.Invoke(cur, new[] { CopyItem(x) });
                    }
                }
                else if(c is Array arr)
                {
                    // in place where the model holds the same array (readonly buffers, arrays of arrays: a shallow
                    // copy would leave the inner buffers as written, as T-EMU-52 found for the CH394's txbuf and rxbuf)
                    if(cur is Array ca && ca.Length == arr.Length && ca.GetType() == arr.GetType()) CopyInto(arr, ca);
                    else fi.SetValue(p, DeepClone(arr));
                }
                else fi.SetValue(p, c);
            }
            var done = p.GetType().GetMethod("PowerOnDone");
            if(done != null) done.Invoke(p, null);
            var now = ModelState(p, KeepOf(p));
            if(now == pr.Item3) return "ok same";
            var a = pr.Item3.Split(';'); var b = now.Split(';');
            var diff = new List<string>();
            var bs = new HashSet<string>(b);
            foreach(var x in a) if(!bs.Contains(x)) diff.Add(x);
            return "ok differs " + string.Join(" ", diff.Count > 8 ? diff.GetRange(0, 8) : diff);
        }

        private string ModelStateOf(string name)
        {
            IPeripheral p;
            if(!machine.TryGetByName(name, out p)) return "err no peripheral " + name;
            // read with the emulation paused (2026-12-14, the coordinator after p18 and p21: T-EMU-61's model.state of
            // SPI6 failed with "Collection was modified" while the image's requests moved SPI6's FIFOs on the
            // emulation thread during the enumeration)
            using(machine.ObtainPausedState())
                return "ok " + ModelState(p);
        }

        // cpu.timebase (2026-12-30, tb's T-A3-83 through the coordinator): the DWT's cycle counter held from a time.
        // "cyctb stop <at_us> <keep 0|1>" (at_us in the agent's emulated us; keep: the stop stays over an MCU reset),
        // "cyctb clear", "cyctb read" (not "timebase", the model time-base command). The DWT model (sysbus.dwt) holds the state; a power-on drops it.
        // adc.stall (2026-12-30, gate through the coordinator): "adcstall arm <channel|-1> <keyed 0|1> <at_us> <sticky 0|1> <keep 0|1>",
        // "adcstall clear", "adcstall read". The ADC1 model (sysbus.adc12) holds the state; an MCU reset drops it.
        private string AdcStallCommand(string[] w)
        {
            IPeripheral adc;
            if(!machine.TryGetByName("sysbus.adc12", out adc)) return "err no ADC1 model";
            var t = adc.GetType();
            if(w.Length == 2 && w[1] == "read") { var m = t.GetMethod("AdcStallRecord"); return m == null ? "err no adc.stall in the ADC1 model" : "ok " + (string)m.Invoke(adc, new object[0]); }
            if(w.Length == 2 && w[1] == "clear") { var m = t.GetMethod("AdcStallClear"); return m == null ? "err no adc.stall in the ADC1 model" : (string)m.Invoke(adc, new object[0]); }
            if(w.Length == 7 && w[1] == "arm")
            {
                int ch; double at;
                if(!int.TryParse(w[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out ch)) return "err channel";
                if(!double.TryParse(w[4], NumberStyles.Float, CultureInfo.InvariantCulture, out at) || at < 0) return "err at_us";
                bool keyed = w[3] == "1", sticky = w[5] == "1", keep = w[6] == "1";
                if(keyed)
                {
                    var pr = t.GetMethod("SetRfOnProbe");
                    if(pr == null) return "err no RF-on probe in the ADC1 model";
                    pr.Invoke(adc, new object[] { (Func<bool>)RfOn });
                }
                var m = t.GetMethod("AdcStallArm");
                if(m == null) return "err no adc.stall in the ADC1 model";
                return (string)m.Invoke(adc, new object[] { ch, keyed, at, sticky, keep });
            }
            return "err usage: adcstall arm <channel|-1> <keyed 0|1> <at_us> <sticky 0|1> <keep 0|1> | clear | read";
        }

        private string TimebaseCommand(string[] w)
        {
            IPeripheral d;
            if(!machine.TryGetByName("sysbus.dwt", out d)) return "err no DWT model";
            var t = d.GetType();
            if(w.Length == 2 && w[1] == "read") return "ok " + (string)t.GetMethod("TimebaseRecord").Invoke(d, null);
            if(w.Length == 2 && w[1] == "clear") return (string)t.GetMethod("TimebaseClear").Invoke(d, null);
            double at;
            if(w.Length == 4 && w[1] == "stop" && double.TryParse(w[2], NumberStyles.Float, CultureInfo.InvariantCulture, out at) && (w[3] == "0" || w[3] == "1"))
                return (string)t.GetMethod("TimebaseStop").Invoke(d, new object[] { at, w[3] == "1" });
            return "err usage: cyctb stop <at_us> <keep 0|1> | clear | read";
        }

        private string Call(object o, string method, params object[] args)
        {
            if(o == null) return null;
            var mi = o.GetType().GetMethod(method);
            return mi == null ? null : mi.Invoke(o, args) as string;
        }

        // ---- cw.log (2026-12-15, fw-m3's CW element word in the emu-keys build, fw/v2-m3 685de7c1; spec c8e72a5e Annex P
        // 'Emulator keying build'): the image stores one aligned word at PWR offset 0x3F4 (undefined space, below the
        // RF-off and identity words) at each CW element start and end, behind its identity check: bit 31 = 1 start, 0 end;
        // bits 30..24 the element number mod 128 from the image's start; bits 23..0 the firmware's us uptime mod 2^24 (a
        // cross-check only). Each store the CPU makes is logged with the emulator's radio time, the evidence; the
        // emulator reads nothing the firmware reads back, and the word reads 0 as before. Logged while cw.log runs,
        // at most 20000 entries (dropped counted beyond).
        private readonly List<string> cwLog = new List<string>();
        private volatile bool cwLogOn;
        private int cwLogDropped;
        private bool cwHooked;

        private bool CwHook()
        {
            if(cwHooked) return true;
            IPeripheral pwr;
            if(!machine.TryGetByName("sysbus.pwr", out pwr)) return false;
            var bp = pwr as Antmicro.Renode.Peripherals.Bus.IBusPeripheral;
            if(bp == null) return false;
            machine.SystemBus.SetHookBeforePeripheralWrite<uint>(bp, (value, offset) => { if(offset == 0x3F4) CwStore(value); return value; });
            cwHooked = true;
            return true;
        }

        private void CwStore(uint v)
        {
            lock(sync) { cwKeyerFed = true; cwMarkOn = (v >> 31) == 1; }   // the RF-on gate for a keyer-fed key (RfOn)
            if(!cwLogOn) return;
            string e = "{\"t_us\": " + NowUs() + ", \"mark\": " + (v >> 31) + ", \"n\": " + ((v >> 24) & 0x7F) + ", \"fw_us\": " + (v & 0xFFFFFF)
                + ", \"resets\": " + resetCount + "}";
            lock(sync)
            {
                if(cwLog.Count >= 20000) { cwLogDropped++; return; }
                cwLog.Add(e);
            }
        }

        // for the self-check (cw_log_check.py), which runs no boot: the hook a boot installs, and the command
        public bool CwWordHook() { return CwHook(); }
        public string CwLog(string action, int from) { return CwLogCommand(new[] { "cwlog", action, from.ToString(CultureInfo.InvariantCulture) }); }

        private string CwLogCommand(string[] w)
        {
            string act = w.Length > 1 ? w[1] : "";
            int fr = w.Length > 2 ? int.Parse(w[2], CultureInfo.InvariantCulture) : 0;
            CwHook();
            lock(sync)
            {
                if(act == "start") { cwLog.Clear(); cwLogDropped = 0; cwLogOn = true; return "ok {\"t_us\": " + NowUs() + "}"; }
                if(act != "read" && act != "stop") return "err cw.log action";
                if(act == "stop") cwLogOn = false;
                fr = Math.Max(0, Math.Min(fr, cwLog.Count));
                int to = Math.Min(cwLog.Count, fr + 5000);
                return "ok {\"t_us\": " + NowUs() + ", \"count\": " + cwLog.Count + ", \"dropped\": " + cwLogDropped + ", \"next\": " + to
                    + ", \"entries\": [" + string.Join(", ", cwLog.GetRange(fr, to - fr)) + "]}";
            }
        }

        // ---- bus.load (2026-12-15, the coordinator for fw-m4): the network chip's bus (SPI6) busy share over a window
        // of radio time: start takes the model's carried frame time; read gives the time carried since, the window and
        // their ratio. Only with SPI6 timing (G7250_SPI6_TIMED=1); otherwise refused, never a 0 that reads as an idle bus.
        private double blStartNs;
        private ulong blStartUs;
        private bool blOn;

        private string BusLoadCommand(string[] w)
        {
            string act = w.Length > 1 ? w[1] : "";
            if(act != "start" && act != "read") return "err bus.load action";
            IPeripheral s;
            if(!machine.TryGetByName("sysbus.spi6", out s)) return "err no SPI6 model";
            var ty = s.GetType();
            var tp = ty.GetProperty("Timed");
            var bp = ty.GetProperty("BusyTotalNs");
            if(tp == null || bp == null) return "err no SPI6 timing in the model";
            if(!(bool)tp.GetValue(s)) return "err the network bus is not timed (G7250_SPI6_TIMED=1 needed)";
            double b = (double)bp.GetValue(s);
            ulong now = NowUs();
            lock(sync)
            {
                if(act == "start") { blStartNs = b; blStartUs = now; blOn = true; return "ok {\"t_us\": " + now + "}"; }
                if(!blOn) return "err not started";
                double busy = (b - blStartNs) / 1000.0;
                ulong win = now - blStartUs;
                return string.Format(CultureInfo.InvariantCulture, "ok {{\"t_us\": {0}, \"window_us\": {1}, \"net_bus_busy_us\": {2:F1}, \"share\": {3:F4}}}",
                                     now, win, busy, win > 0 ? busy / win : 0.0);
            }
        }

        // for the self-check (key_rf_check.py), which runs no boot: the key.log command from the monitor
        public string KeyLog(string action, int fromKey, int fromHp, int fromRf)
        {
            return KeyLogCommand(new[] { "keylog", action, fromKey.ToString(CultureInfo.InvariantCulture),
                                         fromHp.ToString(CultureInfo.InvariantCulture), fromRf.ToString(CultureInfo.InvariantCulture) });
        }

        private string KeyLogCommand(string[] w)
        {
            var ch = Ch394();
            string act = w.Length > 1 ? w[1] : "";
            int fk = w.Length > 2 ? int.Parse(w[2], CultureInfo.InvariantCulture) : 0;
            int fh = w.Length > 3 ? int.Parse(w[3], CultureInfo.InvariantCulture) : 0;
            int fr = w.Length > 4 ? int.Parse(w[4], CultureInfo.InvariantCulture) : 0;
            if(act == "start")
            {
                // port A shadow from the bus first (outside the lock), then exact hooks on port A
                ulong b = 0x58020000UL;
                var v = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                     machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                bool drive = DriveNonzero();
                Call(ch, "HpLogStart");
                lock(sync)
                {
                    shadow[0] = v;
                    keyLog.Clear(); keyLogDropped = 0; keyRf.Clear();
                    lastKey = KeyNow();
                    keyRfState = (lastKey == 1 && drive) ? 1 : 0;
                    keyLogOn = true;
                    return "ok {\"t_us\": " + NowUs() + "}";
                }
            }
            if(act != "read" && act != "stop") return "err key.log action";
            if(act == "stop") { keyLogOn = false; Call(ch, "HpLogStop"); }
            string hp = Call(ch, "HpLogRead", fh) ?? "{\"count\": 0, \"dropped\": 0, \"hp\": []}";
            lock(sync)
            {
                fk = Math.Max(0, Math.Min(fk, keyLog.Count));
                int to = Math.Min(keyLog.Count, fk + 5000);
                // hp page: take its fields from the CH394 answer
                string hpList = hp.Substring(hp.IndexOf("\"hp\": [") + 6);
                hpList = hpList.Substring(0, hpList.Length - 1);
                string hpCount = Field(hp, "count"), hpDropped = Field(hp, "dropped"), hpNext = Field(hp, "next");
                fr = Math.Max(0, Math.Min(fr, keyRf.Count));
                int tr = Math.Min(keyRf.Count, fr + 5000);
                return "ok {\"t_us\": " + NowUs() + ", \"count_key\": " + keyLog.Count + ", \"count_hp\": " + hpCount
                    + ", \"count_rf\": " + keyRf.Count
                    + ", \"dropped\": " + (keyLogDropped + int.Parse(hpDropped, CultureInfo.InvariantCulture))
                    + ", \"next_key\": " + to + ", \"next_hp\": " + hpNext + ", \"next_rf\": " + tr
                    + ", \"key\": [" + string.Join(", ", keyLog.GetRange(fk, to - fk)) + "], \"hp\": " + hpList
                    + ", \"rf\": [" + string.Join(", ", keyRf.GetRange(fr, tr - fr)) + "]}";
            }
        }

        private static string Field(string json, string name)
        {
            int i = json.IndexOf("\"" + name + "\": ");
            if(i < 0) return "0";
            i += name.Length + 4;
            int j = i;
            while(j < json.Length && (char.IsDigit(json[j]) || json[j] == '-')) j++;
            return j > i ? json.Substring(i, j - i) : "0";
        }

        // eth.log (format v1.6): ethlog start|read|stop|runner [from]
        private string EthLogCommand(string[] w)
        {
            var ch = Ch394();
            if(ch == null) return "err no CH394";
            string act = w.Length > 1 ? w[1] : "";
            int from = w.Length > 2 ? int.Parse(w[2], CultureInfo.InvariantCulture) : 0;
            string r = act == "start" ? Call(ch, "EthLogStart") : act == "read" ? Call(ch, "EthLogRead", from)
                     : act == "runner" ? Call(ch, "EthRunRead", from)
                     : act == "stop" ? Call(ch, "EthLogStop", from) : null;
            return r == null ? "err eth.log action" : "ok " + r;
        }

        private string NetLogCommand(string[] w)
        {
            var ch = Ch394();
            if(ch == null) return "err no CH394";
            string act = w.Length > 1 ? w[1] : "";
            int from = w.Length > 2 ? int.Parse(w[2], CultureInfo.InvariantCulture) : 0;
            string r = act == "start" ? Call(ch, "NetLogStart") : act == "read" ? Call(ch, "NetLogRead", from)
                     : act == "runner" ? Call(ch, "RunLogRead", from)
                     : act == "stop" ? Call(ch, "NetLogStop", from) : null;
            return r == null ? "err net.log action" : "ok " + r;
        }

        // ---- exact scheduling in emulated time (gpio.force, dac.force) ----
        private readonly List<Tuple<ulong, Action>> schedule = new List<Tuple<ulong, Action>>();
        private LimitTimer schedTimer;

        // runs act at emulated now + delayUs on the emulation thread; returns that time
        private ulong ScheduleAt(ulong delayUs, Action act)
        {
            ulong at = 0;
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                at = NowUs() + delayUs;
                lock(schedule) { schedule.Add(Tuple.Create(at, act)); schedule.Sort((a, b) => a.Item1.CompareTo(b.Item1)); }
                ArmSchedule();
                done.Set();
            });
            done.Wait(30000);
            return at;
        }

        // from the emulation thread itself (a scheduled action scheduling another)
        private void ScheduleFromEmulation(ulong at, Action act)
        {
            lock(schedule) { schedule.Add(Tuple.Create(at, act)); schedule.Sort((a, b) => a.Item1.CompareTo(b.Item1)); }
        }

        private void ArmSchedule()
        {
            ulong head;
            lock(schedule) { if(schedule.Count == 0) return; head = schedule[0].Item1; }
            if(schedTimer == null)
            {
                schedTimer = new LimitTimer(machine.ClockSource, 1000000, this, "agentsched", 1UL << 40,
                    direction: Direction.Ascending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
                schedTimer.LimitReached += OnSchedule;
            }
            ulong now = NowUs();
            schedTimer.Enabled = false;
            if(head <= now) { OnSchedule(); return; }
            schedTimer.Value = (1UL << 40) - (head - now);
            schedTimer.Enabled = true;
        }

        private void OnSchedule()
        {
            var due = new List<Action>();
            lock(schedule)
            {
                if(schedTimer != null) schedTimer.Enabled = false;
                ulong now = NowUs();
                while(schedule.Count > 0 && schedule[0].Item1 <= now) { due.Add(schedule[0].Item2); schedule.RemoveAt(0); }
            }
            foreach(var a in due) { try { a(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: scheduled action: {0}", e.Message); } }
            ArmSchedule();
        }

        // ---- gpio.force (format v1.8): idr held (read hook), odr and moder written once ----
        private readonly Dictionary<int, uint> idrForceMask = new Dictionary<int, uint>();
        private readonly Dictionary<int, uint> idrForceVal = new Dictionary<int, uint>();
        private bool idrHooked;

        private void HookIdr()
        {
            if(idrHooked) return;
            for(int port = 0; port < 11; port++)
            {
                IPeripheral gp;
                if(!machine.TryGetByName("sysbus.gpioPort" + (char)('A' + port), out gp) || !(gp is Antmicro.Renode.Peripherals.Bus.IBusPeripheral)) continue;
                int pn = port;
                machine.SystemBus.SetHookAfterPeripheralRead<uint>((Antmicro.Renode.Peripherals.Bus.IBusPeripheral)gp, (value, offset) =>
                {
                    if(offset != 0x10) return value;
                    if(!firstIdrSeen && (pn == 0 || pn == 1 || pn == 2 || pn == 5 || pn == 7))
                    {
                        firstIdrSeen = true; firstIdrReadUs = NowUs(); firstIdrPort = "GPIO" + (char)('A' + pn);
                    }
                    lock(idrForceMask)
                    {
                        uint m;
                        if(!idrForceMask.TryGetValue(pn, out m) || m == 0) return value;
                        return (value & ~m) | (idrForceVal[pn] & m);
                    }
                });
            }
            idrHooked = true;
        }

        // a force from power-on: the runner puts this into the next emulator's start-up script,
        // before the core's first instruction (gpio.force at_power_on)
        public void ForceIdrAtBoot(string pin, int level)
        {
            int port, bit;
            if(!ParsePin(pin, out port, out bit)) return;
            HookIdr();
            ApplyForce(port, bit, pin, "idr", level.ToString(), false, null);
        }

        // the first read of a TX-path port's input register after each boot (GPIOA, B, C, F, H):
        // the emulator's view of when the image's first TX path check runs
        private ulong firstIdrReadUs, firstIdrBootUs;
        private string firstIdrPort;
        private bool firstIdrSeen = true;

        private void ForceEvent(string pin, string target, string val, string kind)
        {
            lock(sync) if(tracing) Send("ev " + Event("\"kind\": \"" + kind + "\", \"pin\": \"" + pin + "\", \"target\": \"" + target + "\", \"value\": " + val));
        }

        private void ApplyForce(int port, int bit, string pin, string target, string val, bool release, uint[] saved)
        {
            ulong b = 0x58020000UL + 0x400UL * (ulong)port;
            if(target == "idr")
            {
                lock(idrForceMask)
                {
                    uint m; idrForceMask.TryGetValue(port, out m);
                    uint v; idrForceVal.TryGetValue(port, out v);
                    if(release || val == "null") { m &= ~(1u << bit); }
                    else { m |= 1u << bit; v = val == "1" ? v | (1u << bit) : v & ~(1u << bit); }
                    idrForceMask[port] = m; idrForceVal[port] = v;
                }
            }
            else if(target == "odr")
            {
                uint odr = machine.SystemBus.ReadDoubleWord(b + 0x14);
                if(saved != null) saved[0] = (odr >> bit) & 1u;
                int lv = release ? (int)saved[0] : (val == "1" ? 1 : 0);
                machine.SystemBus.WriteDoubleWord(b + 0x18, lv == 1 ? (1u << bit) : (1u << (bit + 16)));
            }
            else if(target == "moder")
            {
                uint moder = machine.SystemBus.ReadDoubleWord(b);
                if(saved != null) saved[0] = (moder >> (2 * bit)) & 3u;
                uint m = release ? saved[0] : (val == "input" ? 0u : val == "output" ? 1u : val == "af" ? 2u : 3u);
                machine.SystemBus.WriteDoubleWord(b, (moder & ~(3u << (2 * bit))) | (m << (2 * bit)));
            }
            ForceEvent(pin, target, val == "null" || release ? "null" : (target == "moder" ? "\"" + val + "\"" : val), release || val == "null" ? "release" : "force");
        }

        // force <pin> <idr|odr|moder> <value> <from_us> <duration_us|-> -> ok <t_us>
        private string ForceCommand(string[] w)
        {
            if(w.Length < 6) return "err force arguments";
            int port, bit;
            if(!ParsePin(w[1], out port, out bit)) return "err bad pin " + w[1];
            string target = w[2], val = w[3];
            if(target != "idr" && target != "odr" && target != "moder") return "err target must be idr|odr|moder";
            if(target == "idr") HookIdr();
            ulong from = ulong.Parse(w[4], CultureInfo.InvariantCulture);
            var saved = new uint[1];
            long dur = w[5] == "-" ? -1 : long.Parse(w[5], CultureInfo.InvariantCulture);
            ulong at = ScheduleAt(from, () =>
            {
                ApplyForce(port, bit, w[1], target, val, false, saved);
                // the release exactly duration_us after the force itself (on the emulation thread)
                if(dur >= 0) ScheduleFromEmulation(NowUs() + (ulong)dur, () => ApplyForce(port, bit, w[1], target, val, true, saved));
            });
            return "ok " + at;
        }

        // dacforce <channel> <value> <from_us> -> ok <t_us>
        private string DacForceCommand(string[] w)
        {
            if(w.Length < 4) return "err dacforce arguments";
            int ch = int.Parse(w[1], CultureInfo.InvariantCulture), val = int.Parse(w[2], CultureInfo.InvariantCulture);
            IPeripheral pa;
            if(!machine.TryGetByName("sysbus.spi2.pa", out pa)) return "err no PA DAC model";
            bool hold = w.Length > 4 && w[4] == "hold";       // dac.force hold: true (2026-12-06)
            var mi = pa.GetType().GetMethod("ForceDac", new[] { typeof(int), typeof(int), typeof(bool) });
            if(mi == null) return "err no ForceDac";
            ulong at = ScheduleAt(ulong.Parse(w[3], CultureInfo.InvariantCulture), () =>
            {
                mi.Invoke(pa, new object[] { ch, val, hold });
                lock(sync) if(tracing) Send("ev " + Event("\"kind\": \"dac_force\", \"channel\": " + ch + ", \"value\": " + val + (hold ? ", \"hold\": true" : "")));
            });
            return "ok " + at;
        }

        // adcraw <channel|all> <value|-1> [keyed|keyedhold]: sensor.raw (2026-11-30), sensor.set (keyed: only while RfOn;
        // keyedhold, 2026-12-15: only while RfHeld, the drive not looked at), the
        // ADC1 conversion result of INP<channel> as given
        // from now on (value -1, or "all -1": back to the voltages), in the nearest synced state; "ok <t_us>"
        private string AdcRawCommand(string[] w) { return AdcRawCommand(w, false); }

        // for the self-check (rf_on_check.py), which runs no emulation between the command and the reads: the same
        // command applied at once instead of in the nearest synced state ("ok now")
        public string AdcRawNow(string channel, long value, string form)
        {
            var w = string.IsNullOrEmpty(form) ? new[] { "adcraw", channel, value.ToString(CultureInfo.InvariantCulture) }
                                               : new[] { "adcraw", channel, value.ToString(CultureInfo.InvariantCulture), form };
            return AdcRawCommand(w, true);
        }

        private string AdcRawCommand(string[] w, bool now)
        {
            if(w.Length < 3) return "err adcraw arguments";
            IPeripheral adc;
            if(!machine.TryGetByName("sysbus.adc12", out adc)) return "err no ADC1 model";
            long val = long.Parse(w[2], CultureInfo.InvariantCulture);
            bool all = w[1] == "all";
            bool hold = w.Length > 3 && w[3] == "keyedhold";   // sensor.set while_keyed, follow_drive false
            bool keyed = hold || (w.Length > 3 && w[3] == "keyed");      // sensor.set while_keyed
            if(w.Length > 3 && !keyed) return "err adcraw: keyed or keyedhold";
            int ch = all ? -1 : int.Parse(w[1], CultureInfo.InvariantCulture);
            var mi = all ? adc.GetType().GetMethod("ClearChannelRaws")
                         : adc.GetType().GetMethod(hold ? "SetChannelRawKeyedHold" : keyed ? "SetChannelRawKeyed" : "SetChannelRaw");
            if(mi == null) return "err no raw setter in the ADC1 model";
            if(all && val >= 0) return "err all takes -1 only";
            if(keyed)
            {
                var pr = adc.GetType().GetMethod("SetRfOnProbe");
                if(pr == null) return "err no RF-on probe in the ADC1 model";
                pr.Invoke(adc, new object[] { (Func<bool>)RfOn });
                if(hold)
                {
                    var ph = adc.GetType().GetMethod("SetRfHeldProbe");
                    if(ph == null) return "err no RF-held probe in the ADC1 model";
                    ph.Invoke(adc, new object[] { (Func<bool>)RfHeld });
                }
            }
            Action apply = () =>
            {
                mi.Invoke(adc, all ? new object[0] : new object[] { ch, val });
                lock(sync) if(tracing) Send("ev " + Event("\"kind\": \"adc_raw\", \"channel\": " + ch + ", \"value\": " + val));
            };
            if(now) { apply(); return "ok now"; }
            ulong at = ScheduleAt(0, apply);
            return "ok " + at;
        }

        // fpga frame | fpga rx <hz> <level> | fpga rxdefault (2026-11-30, the bench's fpga.frame and fpga.rx): the
        // FPGA model on GPIOE, in the nearest synced state. frame: "ok <0x01 writes> <hex or ->"; rx: "ok"
        private string FpgaCommand(string[] w)
        {
            if(w.Length < 2) return "err fpga arguments";
            IPeripheral f;
            if(!machine.TryGetByName("sysbus.gpioPortE", out f)) return "err no FPGA model";
            var ty = f.GetType();
            if(ty.GetMethod("ResetRxTone") == null) return "err the GPIOE port is not the FPGA model";
            string result = "err fpga " + w[1];
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try
                {
                    if(w[1] == "frame")
                    {
                        var hex = (string)ty.GetProperty("FrameHex").GetValue(f, null);
                        var n = (ulong)ty.GetMethod("CommandCount").Invoke(f, new object[] { 1 });
                        result = "ok " + n + " " + (string.IsNullOrEmpty(hex) ? "-" : hex);
                    }
                    else if(w[1] == "rx" && w.Length >= 4)
                    {
                        double hz = double.Parse(w[2], CultureInfo.InvariantCulture), lv = double.Parse(w[3], CultureInfo.InvariantCulture);
                        ty.GetMethod("SetRxTone").Invoke(f, new object[] { hz, lv });
                        result = "ok";
                    }
                    else if(w[1] == "rxdefault")
                    {
                        ty.GetMethod("ResetRxTone").Invoke(f, new object[0]);
                        result = "ok";
                    }
                    else if(w[1] == "signal" && w.Length >= 3 && (w[2] == "counter" || w[2] == "off"))
                    {
                        var sc = ty.GetMethod("SetRxCounter");
                        if(sc == null) result = "err the FPGA model has no rx counter";
                        else { sc.Invoke(f, new object[] { w[2] == "counter" }); result = "ok " + ty.GetProperty("RxCounterBase").GetValue(f, null); }
                    }
                }
                catch(Exception e) { result = "err " + e.Message; }
                done.Set();
            });
            done.Wait(30000);
            return result;
        }

        // advance_on / advance_off: Renode's GLOBAL advance-immediately (the master and every
        // machine's time source, as the monitor's "emulation SetGlobalAdvanceImmediately");
        // the fixture server switches it on, polls the emulated time to the target and
        // switches it off, so other fixture calls are answered during an advance
        // the 50 us pin sampler gives the clock an event every 50 us, so no idle time could be
        // skipped: it pauses during an advance and samples once at its end
        private bool samplerBeforeAdvance;

        // The time-scale pacer (G7250_TIME_SCALE, 2026-12-02; uncounted studies only, off by default: with TimeScale
        // never set none of this runs). Renode 1.17 has no time scale, only AdvanceImmediately (unpaced). With a scale
        // s > 1 the run keeps AdvanceImmediately on, and a timer on the machine's clock every 5 ms of emulated time
        // sleeps the emulation while emulated time is ahead of s times the host time since the pacer's base. Where the
        // emulation lags by more than 50 ms the base moves up, so it runs at s or slower, never in bursts. During a
        // time.advance the pacer stands aside; at its end the base is taken afresh.
        private LimitTimer pacer;
        private double paceScale;
        private bool pacing, advancing;
        private double paceBaseEmuUs;
        private readonly System.Diagnostics.Stopwatch paceHost = new System.Diagnostics.Stopwatch();
        private long paceSleeps, paceRebases;

        public double TimeScale
        {
            get { return paceScale; }
            set
            {
                if(pacer != null || value <= 1.0) return;     // set once per boot; 1 or less leaves real time alone
                paceScale = value;
                pacer = new LimitTimer(machine.ClockSource, 1000000, this, "pace", 5000,
                                       direction: Direction.Descending, enabled: true,
                                       workMode: WorkMode.Periodic, eventEnabled: true);
                pacer.LimitReached += Pace;
                SetAdvanceImmediately(true);
                PaceRebase();
                pacing = true;
                this.Log(LogLevel.Warning, "agent: time scale {0} (pacer on; an uncounted study)", value);
            }
        }

        public string PaceStats { get { return string.Format(CultureInfo.InvariantCulture, "scale={0} sleeps={1} rebases={2}", paceScale, paceSleeps, paceRebases); } }

        private void PaceRebase()
        {
            paceBaseEmuUs = machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds;
            paceHost.Restart();
        }

        private void Pace()
        {
            if(!pacing || advancing) return;
            double emuUs = machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds - paceBaseEmuUs;
            double hostUs = paceHost.Elapsed.TotalMilliseconds * 1000.0;
            double aheadUs = emuUs / paceScale - hostUs;
            if(aheadUs > 1000) { paceSleeps++; Thread.Sleep((int)(aheadUs / 1000)); }
            else if(aheadUs < -50000) { paceRebases++; PaceRebase(); }
        }

        private void SetAdvanceImmediately(bool on)
        {
            var emu = Antmicro.Renode.Core.EmulationManager.Instance.CurrentEmulation;
            var setGlobal = emu.GetType().GetMethod("SetGlobalAdvanceImmediately");
            if(setGlobal != null) setGlobal.Invoke(emu, new object[] { on });
            else emu.MasterTimeSource.AdvanceImmediately = on;
            var lts = machine.LocalTimeSource;
            var pr = lts.GetType().GetProperty("AdvanceImmediately");
            if(pr != null && pr.CanWrite) pr.SetValue(lts, on);
        }

        // After an advance the emulated time is ahead of the host time the time source paces
        // against (its stopwatches), and in normal mode Renode would stall until the host
        // caught up. The stopwatches are moved forward by the time gained, so the emulation
        // goes on at real time from where the advance ended.
        private void CatchUpHostClock()
        {
            var mts = Antmicro.Renode.Core.EmulationManager.Instance.CurrentEmulation.MasterTimeSource;
            double virtUs = mts.ElapsedVirtualTime.TotalMicroseconds;
            for(var ty = mts.GetType(); ty != null && ty != typeof(object); ty = ty.BaseType)
                foreach(var fi in ty.GetFields(BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public))
                {
                    if(fi.FieldType != typeof(System.Diagnostics.Stopwatch)) continue;
                    var sw = fi.GetValue(mts) as System.Diagnostics.Stopwatch;
                    if(sw == null) continue;
                    double aheadUs = virtUs - sw.Elapsed.TotalMilliseconds * 1000.0;
                    if(aheadUs <= 0) continue;
                    long add = (long)(aheadUs * 1e-6 * System.Diagnostics.Stopwatch.Frequency);
                    var ef = typeof(System.Diagnostics.Stopwatch).GetField("_elapsed", BindingFlags.Instance | BindingFlags.NonPublic)
                          ?? typeof(System.Diagnostics.Stopwatch).GetField("elapsed", BindingFlags.Instance | BindingFlags.NonPublic);
                    if(ef == null) { this.Log(LogLevel.Warning, "agent: cannot move the host stopwatch (no elapsed field)"); continue; }
                    ef.SetValue(sw, (long)ef.GetValue(sw) + add);
                }
        }

        private string Advance(bool on)
        {
            if(on) { samplerBeforeAdvance = sampler.Enabled; sampler.Enabled = false; }
            else if(samplerBeforeAdvance) { sampler.Enabled = true; Sample(); }
            if(!on) CatchUpHostClock();
            if(pacing)
            {
                // the pacer keeps AdvanceImmediately on; an advance only sets it aside
                advancing = on;
                if(!on) PaceRebase();
                return "ok " + NowUs() + " paced " + PaceStats;
            }
            var emu = Antmicro.Renode.Core.EmulationManager.Instance.CurrentEmulation;
            var setGlobal = emu.GetType().GetMethod("SetGlobalAdvanceImmediately");
            if(setGlobal != null) setGlobal.Invoke(emu, new object[] { on });
            else emu.MasterTimeSource.AdvanceImmediately = on;
            // the machine's own time source as well (a slave of the master)
            var lts = machine.LocalTimeSource;
            var pr = lts.GetType().GetProperty("AdvanceImmediately");
            if(pr != null && pr.CanWrite) pr.SetValue(lts, on);
            return "ok " + NowUs() + " global=" + (setGlobal != null) + " master=" + emu.MasterTimeSource.AdvanceImmediately
                + " local=" + (pr != null ? pr.GetValue(lts) : "n/a") + " localtype=" + lts.GetType().Name;
        }

        // ---- events from other models (CH394 link) ----
        private string lastLink;           // replayed at every trace start, after the boot phase

        public void ExternalEvent(string body, bool remember)
        {
            lock(sync)
            {
                string b = "\"t_us\": " + NowUs() + ", " + body;
                if(remember) lastLink = b;
                if(tracing) Send("ev {\"seq\": " + (seq++) + ", " + b + "}");
            }
            if(rfLogOn && body.Contains("\"pa_dac")) RfCheck();     // a PA DAC latch or reset (rf.log)
            if(keyLogOn && body.Contains("\"pa_dac")) KeyRfCheck(); // the same for key.log's rf list
            if(body.Contains("\"pa_dac_reset\"")) StallPb14Low();   // cpu.stall: the first PB14 low after S
        }

        // ---- pins ----
        private static bool ParsePin(string pin, out int port, out int bit)
        {
            port = bit = -1;
            if(pin == null || pin.Length < 3 || pin[0] != 'P') return false;
            port = pin[1] - 'A';
            return int.TryParse(pin.Substring(2), out bit) && port >= 0 && port < 11 && bit >= 0 && bit < 16;
        }

        // pin state per format v1.4: mode (output/input/af/analog), pull, and the
        // electrical level: 0/1 when driven (output, pull, or hw.input), "z" when
        // nothing drives it, null for an alternate-function pin the emulator does
        // not model at pin level
        private struct PinState { public string Mode, Pull, Level; }

        private PinState State(string pin)
        {
            var st = new PinState { Mode = "?", Pull = "none", Level = "null" };
            int port, bit;
            if(!ParsePin(pin, out port, out bit)) return st;
            ulong b = 0x58020000UL + 0x400UL * (ulong)port;
            var bus = machine.SystemBus;
            uint moder = (bus.ReadDoubleWord(b + 0x00) >> (2 * bit)) & 3u;
            uint otyper = (bus.ReadDoubleWord(b + 0x04) >> bit) & 1u;
            uint pupdr = (bus.ReadDoubleWord(b + 0x0C) >> (2 * bit)) & 3u;
            st.Mode = moder == 0 ? "input" : moder == 1 ? "output" : moder == 2 ? "af" : "analog";
            st.Pull = pupdr == 1 ? "up" : pupdr == 2 ? "down" : "none";
            int driven;
            bool byBench;
            lock(sync) byBench = drivenLevel.TryGetValue(pin, out driven);
            if(moder == 1)
            {
                uint odr = (bus.ReadDoubleWord(b + 0x14) >> bit) & 1u;
                if(otyper == 1 && odr == 1)      // open drain released
                    st.Level = pupdr == 1 ? "1" : pupdr == 2 ? "0" : (byBench ? driven.ToString() : "\"z\"");
                else st.Level = odr.ToString();
            }
            else if(moder == 0)
            {
                if(byBench) st.Level = driven.ToString();
                else st.Level = pupdr == 1 ? "1" : pupdr == 2 ? "0" : "\"z\"";
            }
            else if(moder == 3) st.Level = "\"z\"";
            else st.Level = "null";              // alternate function: driven by a peripheral the emulator does not model at pin level
            return st;
        }

        private string Level(string pin) { return State(pin).Level; }

        private string PinJson(string pin)
        {
            var s = State(pin);
            return "{\"level\": " + s.Level + ", \"mode\": \"" + s.Mode + "\", \"pull\": \"" + s.Pull + "\"}";
        }

        private string Input(string pin, int level)
        {
            if(Array.IndexOf(InputPins, pin) < 0) return "err pin not offered: " + pin;
            int port, bit;
            ParsePin(pin, out port, out bit);
            IPeripheral p;
            string name = "sysbus.gpioPort" + (char)('A' + port);
            if(!machine.TryGetByName(name, out p) || !(p is IGPIOReceiver)) return "err no port " + name;
            ((IGPIOReceiver)p).OnGPIO(bit, level != 0);
            lock(sync) drivenLevel[pin] = level != 0 ? 1 : 0;
            // One change gives one event: the 50 us sampler (emulation thread) reports the same pin.
            // The state is read outside the lock (bus reads: the CPU thread takes it at every GPIO
            // write); compared with lastState and sent inside it. If another path sent in between
            // (stateGen moved), the read may be stale: read again.
            for(int i = 0; i < 20; i++)
            {
                long g;
                lock(sync) { if(!tracing) break; g = stateGen; }
                var st = State(pin);
                lock(sync)
                {
                    if(!tracing) break;
                    if(stateGen != g) continue;
                    string key = st.Level + "/" + st.Mode + "/" + st.Pull, prev;
                    if(!(lastState.TryGetValue(pin, out prev) && prev == key))
                    {
                        lastState[pin] = key; stateGen++;
                        Send("ev " + GpioStateFrom(pin, st));
                    }
                    break;
                }
            }
            return "ok";
        }

        // The time base (2026-12-02, the in-process reset study): emulated time as this model reads it starts at 0 again
        // after a power cycle in the process, as at a new emulator. 0 unless the agent sets it; never copied, restored or
        // compared by the power-on reset (G7250BenchAgent.KeepOf).
        private double timeBaseUs;
        public double TimeBaseUs { get { return timeBaseUs; } set { timeBaseUs = value; } }

        private ulong NowUs()
        {
            return (ulong)Math.Max(0.0, machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds - timeBaseUs);
        }

        // "timebase now|<us>|0": the time base of every listed model and the agent; "now" takes the machine's emulated time
        // as it is, so each model's clock reads 0 from here. Answers the base in us.
        private string SetTimeBase(string arg)
        {
            double b;
            if(arg == "now") b = machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds;
            else if(!double.TryParse(arg, NumberStyles.Float, CultureInfo.InvariantCulture, out b) || b < 0) return "err timebase now|<us>";
            foreach(var name in PowerOnModels)
            {
                IPeripheral p;
                if(!machine.TryGetByName(name, out p)) continue;
                var pr = p.GetType().GetProperty("TimeBaseUs");
                if(pr != null && pr.CanWrite) pr.SetValue(p, b);
            }
            timeBaseUs = b;
            return string.Format(CultureInfo.InvariantCulture, "ok {0:F0}", b);
        }

        private string Event(string body) { return "{\"seq\": " + (seq++) + ", \"t_us\": " + NowUs() + ", " + body + "}"; }
        private string Gpio(string pin, int level) { return Event("\"kind\": \"gpio\", \"pin\": \"" + pin + "\", \"level\": " + level); }
        private string GpioState(string pin) { return GpioStateFrom(pin, State(pin)); }
        private string GpioStateFrom(string pin, PinState s)
        {
            return Event("\"kind\": \"gpio\", \"pin\": \"" + pin + "\", \"level\": " + s.Level + ", \"mode\": \"" + s.Mode + "\", \"pull\": \"" + s.Pull + "\"");
        }

        private void Sample()
        {
            List<string> evs = null;
            string[] pins;
            long g;
            lock(sync) { if(!tracing) return; pins = tracePins; g = stateGen; }
            // bus reads outside the lock (the CPU thread takes it at every GPIO write)
            var states = new PinState[pins.Length];
            for(int i = 0; i < pins.Length; i++) states[i] = State(pins[i]);
            lock(sync)
            {
                if(!tracing) return;
                if(stateGen != g) return;          // hw.input sent in between: these reads may be stale; the next sample reports
                for(int i = 0; i < pins.Length; i++)
                {
                    var s = states[i];
                    string key = s.Level + "/" + s.Mode + "/" + s.Pull, prev;
                    if(lastState.TryGetValue(pins[i], out prev) && prev == key) continue;
                    lastState[pins[i]] = key; stateGen++;
                    (evs = evs ?? new List<string>()).Add(GpioStateFrom(pins[i], s));
                }
                if(evs != null) foreach(var e in evs) Send("ev " + e);
            }
        }

        private string DacWords(out string resetLevel)
        {
            string unused;
            return DacWords(out resetLevel, out unused);
        }

        private string DacWords(out string resetLevel, out string biasEver)
        {
            resetLevel = Level("PB14");
            biasEver = "null";
            IPeripheral pa;
            var parts = new string[8];
            for(int i = 0; i < 8; i++) parts[i] = "null";
            if(machine.TryGetByName("sysbus.spi2.pa", out pa))
            {
                var m = pa.GetType().GetMethod("GetDacWord");
                if(m != null)
                    for(int ch = 1; ch <= 8; ch++) { int v = (int)m.Invoke(pa, new object[] { ch }); if(v >= 0) parts[ch - 1] = v.ToString(); }
                var be = pa.GetType().GetProperty("BiasNonzeroEver");
                if(be != null) biasEver = (bool)be.GetValue(pa) ? "true" : "false";
            }
            return string.Join(", ", parts);
        }

        private string Observe()
        {
            string rst, biasEver;
            string dac = DacWords(out rst, out biasEver);
            // pin states from the bus first, outside the lock (the CPU thread takes it at every GPIO write)
            string tr = ", \"tr_lines\": {\"PF4\": " + Level("PF4") + ", \"PF6\": " + Level("PF6") + ", \"PC7\": " + Level("PC7") + ", \"PH11\": " + Level("PH11") + "}";
            string oeA = Level("PA10"), oeB = Level("PH10"), pb10 = Level("PB10"), pd12 = Level("PD12");
            string pins = string.Join(", ", Array.ConvertAll(WatchedPins, x => "\"" + x + "\": " + PinJson(x)));
            lock(sync)
            {
                return "{\"t_us\": " + NowUs()
                    + tr
                    + ", \"spi1_a\": {\"oe_PA10\": " + oeA + ", \"last_frame\": " + (chainA < 0 ? "null" : chainA.ToString()) + "}"
                    + ", \"spi1_b\": {\"oe_PH10\": " + oeB + ", \"last_frame\": " + (chainB == null ? "null" : "\"" + chainB + "\"") + "}"
                    + ", \"atu_latch_writes\": {\"PD13\": " + atuWrites[0] + ", \"PG2\": " + atuWrites[1] + ", \"PG5\": " + atuWrites[2] + "}"
                    + ", \"pa_dac\": {\"reset_PB14\": " + rst + ", \"ch\": [" + dac + "], \"bias_nonzero_ever\": " + biasEver + "}"
                    + ", \"codec_reset_PB10\": " + pb10 + ", \"PD12\": " + pd12
                    + ", \"pins\": {" + pins + "}}";
            }
        }

        // ---- exact pin changes: write hooks on the GPIO ports ----
        // Each write to MODER/OTYPER/PUPDR/ODR/BSRR of a port is applied to a shadow
        // of that port, and every watched pin whose state changes gives a gpio event
        // at that instant. "since_boot_us" is the time since the boot event from
        // the executed instruction count at the core clock (one instruction a cycle:
        // an estimate; flash wait states and dual issue are not modelled).
        private readonly Dictionary<int, uint[]> shadow = new Dictionary<int, uint[]>();   // port -> MODER, OTYPER, PUPDR, ODR
        private long stateGen;             // moves at every lastState change (under sync): a read outside the lock is stale if it moved
        private readonly List<string> bootPhase = new List<string>();   // events of the first 100 ms after a boot
        private ulong bootInstr, bootUs;
        // during the boot phase each instruction is its own translation block, so the
        // executed-instruction count is exact at every port write (restored after 10 ms)
        private Antmicro.Renode.Peripherals.Timers.LimitTimer bootPhaseEnd;
        private object savedBlockSize;

        private void SetBlockSize(object value)
        {
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var p = cpu.GetType().GetProperty("MaximumBlockSize");
                if(p == null) continue;
                if(value == null) { if(savedBlockSize == null) savedBlockSize = p.GetValue(cpu); p.SetValue(cpu, Convert.ChangeType(1, p.PropertyType)); }
                else p.SetValue(cpu, value);
            }
        }

        private void StartBootPhase()
        {
            SetBlockSize(null);
            portHooksActive = true;
            if(bootPhaseEnd == null)
            {
                bootPhaseEnd = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "bootphase", 1UL << 40,
                    direction: Direction.Ascending, enabled: false, workMode: Antmicro.Renode.Time.WorkMode.Periodic, eventEnabled: true);
                bootPhaseEnd.LimitReached += () =>
                {
                    bootPhaseEnd.Enabled = false;
                    portHooksActive = false;
                    if(savedBlockSize != null) SetBlockSize(savedBlockSize);
                    this.Log(LogLevel.Debug, "agent: boot phase ended, block size {0}", savedBlockSize);
                };
            }
            bootPhaseEnd.Enabled = false;
            bootPhaseEnd.Value = (1UL << 40) - 10000;
            bootPhaseEnd.Enabled = true;
        }
        private bool portsHooked;
        // exact events only in the boot phase (spec 0045); afterwards the 50 us sampler
        // reports changes, because the handler at every GPIO write slows emulation ~10x
        private volatile bool portHooksActive;
        // G7250_STORE_HOOKS=1 (2026-12-27, gate's T-A3-81 order question through the coordinator; diagnostics, never in a
        // counted run): ports A, C, F and H hooked at the store for the whole run, as rf.log hooks them while it runs, so
        // hw.trace gives the T/R and SEND lines (PF4, PF6, PC7, PH11) and PA10 in the MCU's store order in a row that never
        // starts rf.log (T-A3-81). Port B (PB14) and the other ports stay with the 50 us sampler.
        private static readonly bool storeHooks = Environment.GetEnvironmentVariable("G7250_STORE_HOOKS") == "1";

        private void HookPorts()
        {
            if(portsHooked) return;
            for(int port = 0; port < 11; port++)
            {
                IPeripheral gp;
                string name = "sysbus.gpioPort" + (char)('A' + port);
                if(!machine.TryGetByName(name, out gp) || !(gp is Antmicro.Renode.Peripherals.Bus.IBusPeripheral)) continue;
                int pn = port;
                ulong b = 0x58020000UL + 0x400UL * (ulong)port;
                shadow[pn] = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                          machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                machine.SystemBus.SetHookBeforePeripheralWrite<uint>((Antmicro.Renode.Peripherals.Bus.IBusPeripheral)gp,
                    (value, offset) => { if(portHooksActive || ((keyLogOn || pdfMode == 1 || ducKeyOn) && pn == 0) || ((rfLogOn || storeHooks) && RfPort(pn))) PortWrite(pn, offset, value); return value; });
            }
            portsHooked = true;
        }

        private string ShadowLevel(int port, int bit, out string mode, out string pull)
        {
            var s = shadow[port];
            uint m = (s[0] >> (2 * bit)) & 3u, ot = (s[1] >> bit) & 1u, pu = (s[2] >> (2 * bit)) & 3u, od = (s[3] >> bit) & 1u;
            mode = m == 0 ? "input" : m == 1 ? "output" : m == 2 ? "af" : "analog";
            pull = pu == 1 ? "up" : pu == 2 ? "down" : "none";
            string pin = "P" + (char)('A' + port) + bit;
            int driven;
            bool bench = drivenLevel.TryGetValue(pin, out driven);
            if(m == 1) return (ot == 1 && od == 1) ? (pu == 1 ? "1" : pu == 2 ? "0" : (bench ? driven.ToString() : "\"z\"")) : od.ToString();
            if(m == 0) return bench ? driven.ToString() : pu == 1 ? "1" : pu == 2 ? "0" : "\"z\"";
            return m == 3 ? "\"z\"" : "null";
        }

        private ulong Instructions()
        {
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var p = cpu.GetType().GetProperty("ExecutedInstructions");
                if(p != null) return Convert.ToUInt64(p.GetValue(cpu));
            }
            return 0;
        }

        // Diagnostics only (2026-12-06, the clock-slowdown watch item; T-EMU-68): with G7250_INSN_LOG set (never in a
        // counted run), every 250 ms of host time one line "<unix ms> <emulated us> <executed instructions>" is appended
        // to that file, the emulated time raw (no time base). Reads only: the guest and its clock are not touched. Per
        // interval: emulated us per host ms is the clock's rate; instructions per emulated us is the guest's work
        // (the same at a slow stretch: the host; more: the guest).
        private string insnLogPath = "";

        private void InsnSampler()
        {
            try
            {
                using(var f = new System.IO.StreamWriter(insnLogPath, true))
                {
                    f.WriteLine("# boot " + DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());
                    while(true)
                    {
                        var vt = (ulong)Math.Max(0.0, machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds);
                        f.WriteLine(DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() + " " + vt + " " + Instructions());
                        f.Flush();
                        Thread.Sleep(250);
                    }
                }
            }
            catch(Exception) { }
        }

        private double CoreMhz()
        {
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var p = cpu.GetType().GetProperty("PerformanceInMips");
                if(p != null) return Math.Max(1.0, Convert.ToDouble(p.GetValue(cpu)));
            }
            return 64.0;
        }

        private void PortWrite(int port, long offset, uint value)
        {
            PortWriteInner(port, offset, value);
            if(port == 0 && (keyLogOn || pdfMode == 1 || ducKeyOn)) KeyCheck();
            if(rfLogOn && RfPort(port)) RfCheck();
        }

        private void PortWriteInner(int port, long offset, uint value)
        {
            var s = shadow[port];
            string[] watchedNow = tracePins;
            var bits = new List<int>();
            for(int bit = 0; bit < 16; bit++)
            {
                string pn = "P" + (char)('A' + port) + bit;
                if(Array.IndexOf(WatchedPins, pn) >= 0 || Array.IndexOf(watchedNow, pn) >= 0) bits.Add(bit);
            }
            if(bits.Count == 0)
            {
                lock(sync)
                {
                    switch(offset)
                    {
                        case 0x00: s[0] = value; break;
                        case 0x04: s[1] = value; break;
                        case 0x0C: s[2] = value; break;
                        case 0x14: s[3] = value & 0xFFFF; break;
                        case 0x18: s[3] = (s[3] & ~(value >> 16)) | (value & 0xFFFF); break;
                    }
                }
                return;
            }
            var before = new Dictionary<int, string>();
            foreach(int bit in bits) { string m, pl; before[bit] = ShadowLevel(port, bit, out m, out pl) + "/" + m + "/" + pl; }
            switch(offset)
            {
                case 0x00: s[0] = value; break;
                case 0x04: s[1] = value; break;
                case 0x0C: s[2] = value; break;
                case 0x14: s[3] = value & 0xFFFF; break;
                case 0x18: s[3] = (s[3] & ~(value >> 16)) | (value & 0xFFFF); break;
                default: return;
            }
            // instruction count since the boot event at the core clock: excludes time in
            // WFI/WFE, so given only within 10 ms (emulated) of the boot event
            double since = (Instructions() - bootInstr) / CoreMhz();
            bool early = lastBoot != null && NowUs() - bootUs < 10000;
            var evs = new List<string>();
            lock(sync)
            {
                foreach(int bit in bits)
                {
                    string pin = "P" + (char)('A' + port) + bit;
                    string m, pl, lv = ShadowLevel(port, bit, out m, out pl);
                    if(lv + "/" + m + "/" + pl == before[bit]) continue;
                    string prevKey;
                    bool given = lastState.TryGetValue(pin, out prevKey) && prevKey == lv + "/" + m + "/" + pl;   // hw.input gave it already
                    lastState[pin] = lv + "/" + m + "/" + pl; stateGen++;
                    string body = string.Format(CultureInfo.InvariantCulture,
                        "\"t_us\": {0}, " + (early ? "\"since_boot_us\": {1:F3}, " : "") + "\"kind\": \"gpio\", \"pin\": \"{2}\", \"level\": {3}, \"mode\": \"{4}\", \"pull\": \"{5}\"",
                        NowUs(), since, pin, lv, m, pl);
                    if(early && bootPhase.Count < 512) bootPhase.Add(body);
                    if(tracing && !given) evs.Add("{\"seq\": " + (seq++) + ", " + body + "}");
                }
                foreach(var e in evs) Send("ev " + e);
            }
        }

        // ---- boot event (spec 0045): the core executes its first instruction ----
        private string lastBoot;           // the last boot event body, re-emitted at every trace start
        private ulong bootHookPc;

        private uint BootAddress()
        {
            IPeripheral wd;
            if(machine.TryGetByName("sysbus.watchdog", out wd))
            {
                var f = wd.GetType().GetField("bootAddress", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                if(f != null) return (uint)f.GetValue(wd);
            }
            return 0x08020000;
        }

        // the runner calls it after the image is loaded (sysbus.spi1.agent ArmBootHook)
        public void ArmBootHook()
        {
            CapturePristine();   // before the machine first starts: the models as built (the power-on reset)
            uint vt = BootAddress();
            uint pc = machine.SystemBus.ReadDoubleWord(vt + 4) & ~1u;
            if(pc == 0 || pc == 0xFFFFFFFE) return;
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var add = cpu.GetType().GetMethod("AddHook");
                var remove = cpu.GetType().GetMethod("RemoveHooksAt");
                if(add == null) continue;
                if(bootHookPc != 0 && remove != null) remove.Invoke(cpu, new object[] { bootHookPc });
                bootHookPc = pc;
                var dt = add.GetParameters()[1].ParameterType;
                var mi = GetType().GetMethod("OnBootFetch", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                var del = Delegate.CreateDelegate(dt, this, mi);
                add.Invoke(cpu, new object[] { (ulong)pc, del });
            }
        }

        private void OnBootFetch(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb cpu, ulong pc)
        {
            string ev;
            lock(sync)
            {
                bootInstr = Instructions();
                bootUs = NowUs();
                firstIdrSeen = false; firstIdrBootUs = bootUs; firstIdrPort = null;
                if(lastLink == null)
                {
                    // the link as the CH394 reports it from power-on (later changes come
                    // from the model: link.set, a reset of the chip)
                    var ch = Ch394();
                    var pr = ch == null ? null : ch.GetType().GetProperty("LinkSpeed");
                    if(pr != null)
                    {
                        int sp = (int)pr.GetValue(ch);
                        lastLink = "\"t_us\": " + bootUs + ", \"kind\": \"link\", \"up\": " + (sp > 0 ? 1 : 0) + ", \"speed\": " + sp;
                    }
                }
                StartBootPhase();
                bootPhase.Clear();
                lastBoot = string.Format(CultureInfo.InvariantCulture,
                    "\"t_us\": {0}, \"kind\": \"boot\", \"at\": \"0x{1:X8}\", \"pc\": \"0x{2:X8}\"", NowUs(), BootAddress(), pc);
                ev = tracing ? "{\"seq\": " + (seq++) + ", " + lastBoot + "}" : null;
                if(ev != null) Send("ev " + ev);
            }
            // only the first instruction after a reset: remove until the next reset
            var remove = cpu.GetType().GetMethod("RemoveHooksAt");
            if(remove != null) remove.Invoke(cpu, new object[] { pc });
            bootHookPc = 0;
            FaultOnBoot();
            RcOnBoot();
            try { SrInstall(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: AIRCR watch: {0}", e.Message); }
            try { ExtiDiagInstall(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: EXTI10 mask watch: {0}", e.Message); }
            try { PcLogInstall(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: pc hooks: {0}", e.Message); }
            try { WdtSnapInstall(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: watchdog snapshot: {0}", e.Message); }
            // after WdtSnapInstall: the probe chains onto the BeforeWatchdogReset it set
            try { IrqProbeInstall(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: irq probe: {0}", e.Message); }
            // the RF-off word's read hook at every boot (2026-12-15, while_keyed: an RF-off word read ends RF on); before,
            // only with rf_off.fail armed
            try { RofHook(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: RF-off word hook: {0}", e.Message); }
            try { CwHook(); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: CW element word hook: {0}", e.Message); }
        }

        // G7250_CH394_SOCK_DIAG's EXTI10 part (2026-12-15, the coordinator for fw-m4's DDC0 stall; off by default): every
        // image write to the EXTI CPU interrupt mask register 1 inside the window goes to the same file as
        // {t_us, ev: "exti10_mask", v: bit 10 as written, changed, imr: the whole word written (hex), chg: the bits it
        // changed against the word written before (hex; all bits at the first write)}. Re-installed at every boot, as
        // the AIRCR watch.
        private const ulong ExtiImr1 = 0x58000080UL;
        private readonly List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>> exHooks =
            new List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>>();
        private string exFile;
        private ulong exFrom, exTo;
        private int exLast = -1;
        private long exLastWord = -1;     // the whole IMR1 word last written (-1: none yet)

        private void ExtiDiagInstall()
        {
            foreach(var t in exHooks) { try { machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2); } catch(Exception) { } }
            exHooks.Clear();
            var w = (Environment.GetEnvironmentVariable("G7250_CH394_SOCK_DIAG") ?? "").Split(',');
            if(exPcTimer != null) { exPcTimer.Enabled = false; exPcTimer = null; }
            if(w.Length < 4 || w[0].Length == 0 || !ulong.TryParse(w[2], out exFrom) || !ulong.TryParse(w[3], out exTo)) return;
            // optional 5th field: a PC sample every that many us of emulated time inside the window (0 or absent: none);
            // optional 6th field <hex address>:<bytes>: every image write into that range inside the window, with value and PC
            if(w.Length > 4 && ulong.TryParse(w[4], out var pcUs) && pcUs > 0)
            {
                exPcTimer = new LimitTimer(machine.ClockSource, 1000000, this, "diagpc", pcUs,
                    direction: Direction.Ascending, enabled: true, workMode: WorkMode.Periodic, eventEnabled: true);
                exPcTimer.LimitReached += ExtiDiagPc;
            }
            // since 2026-12-27 (fw-m4 through the coordinator, T-B11-18's swallowed DRDY edges): up to 8 such ranges joined
            // by '+' (e.g. 58000080:12+E000E104:4+E000E184:4+E000E284:4: EXTI IMR1 to PR1, NVIC ISER1, ICER1, ICPR1);
            // a malformed range is left out, the others kept
            if(w.Length > 5)
                foreach(var rng0 in w[5].Split(new[] { '+' }, 8))
                {
                    // a range starting with 'r' (2026-12-27, fw-m4's PE10 level question) watches reads instead of
                    // writes: each image read logged as watch_read with the value read, PC, LR and the last DRDY service
                    bool rd = rng0.StartsWith("r", StringComparison.OrdinalIgnoreCase);
                    var rng = rd ? rng0.Substring(1) : rng0;
                    var aw = rng.Split(':');
                    if(aw.Length == 2 && ulong.TryParse(aw[0].Replace("0x", ""), System.Globalization.NumberStyles.HexNumber, null, out var wa)
                       && int.TryParse(aw[1], out var wn) && wn > 0 && wn <= 64)
                        foreach(var width in new[] { Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Byte, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Word,
                                                     Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.DoubleWord })
                            for(int o = 0; o < wn; o++)
                            {
                                ulong a = wa + (ulong)o;
                                Antmicro.Renode.Peripherals.Bus.BusHookDelegate wh = rd ? (Antmicro.Renode.Peripherals.Bus.BusHookDelegate)((c, ad, wd, v) => ExtiDiagWatch(ad, wd, v, "watch_read"))
                                                                                        : (c, ad, wd, v) => ExtiDiagWatch(ad, wd, v);
                                machine.SystemBus.AddWatchpointHook(a, width, rd ? Antmicro.Renode.Peripherals.Bus.Access.Read : Antmicro.Renode.Peripherals.Bus.Access.Write, wh);
                                exHooks.Add(Tuple.Create(a, wh));
                            }
                    else
                        this.Log(LogLevel.Warning, "agent: G7250_CH394_SOCK_DIAG watch range {0} left out (want <hex addr>:<1 to 64 bytes>)", rng);
                }
            exFile = w[0];
            Antmicro.Renode.Peripherals.Bus.BusHookDelegate h = (c, ad, wd, v) => ExtiDiagWrite(v);
            machine.SystemBus.AddWatchpointHook(ExtiImr1, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.DoubleWord,
                                               Antmicro.Renode.Peripherals.Bus.Access.Write, h);
            exHooks.Add(Tuple.Create(ExtiImr1, h));
        }

        // G7250_PC_HOOKS=<file>,<from_us>,<to_us>,<hex addr>[:<label>][,...] (2026-12-27, fw-m4 through the coordinator:
        // the time driver's handler and its critical section around T-B11-18's single misses; diagnostics, off by
        // default, never in a counted run): a code hook at each listed address (up to 32; Thumb bit cleared); every
        // execution inside the window of emulated time appends one JSON line to the file: {t_us, ev: "pc", pc, label,
        // lr, primask, ipsr, exti10_pending (EXTI CPU PR1 bit 10), irq40_pending (NVIC ISPR1 bit 8), svc_us,
        // svc_edge_us (the FPGA model's last DRDY service and its edge)}. A code hook costs host time at each hit: list
        // addresses that run rarely (a timer handler's entry and return, its critical section), not a hot loop.
        // Re-installed at every boot.
        private readonly List<ulong> pcHooked = new List<ulong>();
        private readonly Dictionary<ulong, string> pcLabels = new Dictionary<ulong, string>();
        private string pcFile;
        private ulong pcFrom, pcTo;
        private int pcPmIdx = -2;

        private void PcLogInstall()
        {
            var cpu = Core();
            if(cpu == null) return;
            var remove = cpu.GetType().GetMethod("RemoveHooksAt");
            if(remove != null) foreach(var h in pcHooked) { if(h != bootHookPc) try { remove.Invoke(cpu, new object[] { h }); } catch(Exception) { } }
            pcHooked.Clear(); pcLabels.Clear(); pcFile = null;
            var w = (Environment.GetEnvironmentVariable("G7250_PC_HOOKS") ?? "").Split(',');
            if(w.Length < 4 || w[0].Length == 0 || !ulong.TryParse(w[1], out pcFrom) || !ulong.TryParse(w[2], out pcTo) || pcFrom >= pcTo)
            {
                if(w.Length > 1) this.Log(LogLevel.Warning, "agent: G7250_PC_HOOKS must be <file>,<from_us>,<to_us>,<hex addr>[:<label>][,...]: off");
                return;
            }
            var add = cpu.GetType().GetMethod("AddHook");
            if(add == null) return;
            var dt = add.GetParameters()[1].ParameterType;
            var mi = GetType().GetMethod("PcLogHit", BindingFlags.Instance | BindingFlags.NonPublic);
            for(int i = 3; i < w.Length && pcHooked.Count < 32; i++)
            {
                var al = w[i].Split(new[] { ':' }, 2);
                ulong a;
                if(!ulong.TryParse(al[0].Replace("0x", "").Replace("0X", ""), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out a))
                { this.Log(LogLevel.Warning, "agent: G7250_PC_HOOKS address {0} left out", w[i]); continue; }
                a &= ~1UL;
                if(a == bootHookPc || pcHooked.Contains(a)) continue;
                add.Invoke(cpu, new object[] { a, Delegate.CreateDelegate(dt, this, mi) });
                pcHooked.Add(a);
                pcLabels[a] = al.Length > 1 ? al[1].Replace("\"", "") : "";
            }
            pcFile = w[0];
        }

        private void PcLogHit(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            try
            {
                ulong t = NowUs();
                if(pcFile == null || t < pcFrom || t > pcTo) return;
                var cpu = Core();
                string lr = "null", pm = "null";
                if(lrIndex == -2) { try { lrIndex = RegIndex(cpu, "LR"); } catch(Exception) { lrIndex = -1; } }
                if(pcPmIdx == -2) { try { pcPmIdx = RegIndex(cpu, "PRIMASK"); } catch(Exception) { pcPmIdx = -1; } }
                if(lrIndex >= 0) lr = "\"0x" + (CpuRegister(cpu, lrIndex) & 0xFFFFFFFF).ToString("X8") + "\"";
                if(pcPmIdx >= 0) pm = (CpuRegister(cpu, pcPmIdx) & 1).ToString(CultureInfo.InvariantCulture);
                ulong ipsr = Xpsr(cpu) & 0x1FF;
                uint pr = machine.SystemBus.ReadDoubleWord(0x58000088);
                uint ispr1 = machine.SystemBus.ReadDoubleWord(0xE000E204);
                string lab;
                pcLabels.TryGetValue(pc & ~1UL, out lab);
                string svc = "null", svcEdge = "null";
                try
                {
                    if(exGpioe == null)
                    {
                        IPeripheral g;
                        if(machine.TryGetByName("sysbus.gpioPortE", out g))
                        { exGpioe = g; exSvcProp = g.GetType().GetProperty("LastServiceUs"); exSvcEdgeProp = g.GetType().GetProperty("LastServiceEdgeUs"); }
                    }
                    if(exSvcProp != null)
                    {
                        double a = (double)exSvcProp.GetValue(exGpioe), e = (double)exSvcEdgeProp.GetValue(exGpioe);
                        if(a >= 0) svc = a.ToString("F1", CultureInfo.InvariantCulture);
                        if(e >= 0) svcEdge = e.ToString("F1", CultureInfo.InvariantCulture);
                    }
                }
                catch(Exception) { }
                System.IO.File.AppendAllText(pcFile, "{\"t_us\": " + t + ", \"ev\": \"pc\", \"pc\": \"0x" + (pc & ~1UL).ToString("X8") + "\", \"label\": \"" + (lab ?? "")
                    + "\", \"lr\": " + lr + ", \"primask\": " + pm + ", \"ipsr\": " + ipsr + ", \"exti10_pending\": " + ((pr >> 10) & 1)
                    + ", \"irq40_pending\": " + ((ispr1 >> 8) & 1) + ", \"svc_us\": " + svc + ", \"svc_edge_us\": " + svcEdge + "}\n");
            }
            catch(Exception) { }
        }

        // hw.pcgap (2026-12-30, gate and tb through the coordinator: tb's T-A3-82 (f) tick-gap point, judged on the
        // emulator): one code hook at an address from the image's ELF; between from and to (emulated us) each hit's time,
        // the gaps between consecutive hits, the longest and its start, and counts over 2, 5 and 19 ms. With keyed, only
        // a gap whose two ends both came while RF is on counts (RfOn: key 1, bias on, drive nonzero). The hook stays over
        // an MCU reset (the gap across a reset counts like any other); a power-on, {clear} or the end removes it. A hook
        // ends the translation block at its address at each hit and costs host time there; no emulated time.
        //   "pcgap arm <hex addr> <from_us> <to_us|0 none> <keyed 0|1>", "pcgap clear", "pcgap read"
        private ulong pgAddr, pgFrom, pgTo, pgFirst, pgLast, pgCount, pgLongest, pgLongestFrom, pgOver2, pgOver5, pgOver19;
        private bool pgArmed, pgKeyed, pgLastKeyed, pgLongestKeyed, pgHooked, pgEnded, pgCleared, pgReadEnded;
        private string PcGapCommand(string[] w)
        {
            if(w.Length == 2 && w[1] == "read")
            {
                // the window's end at the read as well (2026-12-31, hds27a at load 88 through the coordinator: the end
                // was taken only at a hit after until_us, so a read with no hit after it, the image reset or its edges
                // stopped, said running for ever): once the emulated time is past until_us the measure ends here; the hits
                // up to until_us are counted as before (one in flight with its time at or before until_us still counts),
                // none after it, and the gap from the last hit to until_us is not a gap (as at a hit's end)
                ulong now = NowUs();
                bool end = false; string r;
                lock(sync)
                {
                    if(pgArmed && pgTo != 0 && now > pgTo) { pgArmed = false; pgEnded = true; pgReadEnded = true; end = true; }
                    r = PcGapRecord();
                }
                if(end) PcGapUnhook();
                return "ok " + r;
            }
            if(w.Length == 2 && w[1] == "clear")
            {
                string was;
                lock(sync) { was = pgArmed ? (pgCount > 0 ? "running" : "armed") : "none"; if(pgArmed) pgCleared = true; pgArmed = false; pgReadEnded = false; }
                PcGapUnhook();
                return "ok " + was;
            }
            if(w.Length == 6 && w[1] == "arm")
            {
                ulong a, fr, to;
                if(!ulong.TryParse(w[2].Replace("0x", "").Replace("0X", ""), NumberStyles.HexNumber, CultureInfo.InvariantCulture, out a)) return "err address";
                if(!ulong.TryParse(w[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out fr)) return "err from_us";
                if(!ulong.TryParse(w[4], NumberStyles.Integer, CultureInfo.InvariantCulture, out to)) return "err until_us";
                lock(sync)
                {
                    if(pgArmed) return "err a gap measure runs: {clear: true} first";
                    a &= ~1UL;
                    if(a == bootHookPc) return "err that address is the boot hook's";
                }
                var cpu = Core();
                var add = cpu == null ? null : cpu.GetType().GetMethod("AddHook");
                if(add == null) return "err no code hooks on this core";
                var mi = GetType().GetMethod("PcGapHit", BindingFlags.Instance | BindingFlags.NonPublic);
                PcGapUnhook();
                lock(sync)
                {
                    pgAddr = a & ~1UL; pgFrom = fr; pgTo = to; pgKeyed = w[5] == "1"; pgArmed = true; pgEnded = false; pgCleared = false; pgReadEnded = false;
                    pgFirst = pgLast = pgCount = pgLongest = pgLongestFrom = pgOver2 = pgOver5 = pgOver19 = 0;
                    pgLastKeyed = pgLongestKeyed = false;
                }
                add.Invoke(cpu, new object[] { pgAddr, Delegate.CreateDelegate(add.GetParameters()[1].ParameterType, this, mi) });
                lock(sync) pgHooked = true;
                return "ok " + NowUs();
            }
            return "err usage: pcgap arm <hex addr> <from_us> <until_us|0> <keyed 0|1> | clear | read";
        }
        private void PcGapUnhook()
        {
            ulong a; bool h;
            lock(sync) { a = pgAddr; h = pgHooked; pgHooked = false; }
            if(!h) return;
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var remove = cpu.GetType().GetMethod("RemoveHooksAt");
                if(remove != null) try { remove.Invoke(cpu, new object[] { a }); } catch(Exception) { }
            }
        }
        private void PcGapHit(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            try
            {
                ulong t = NowUs();
                bool k = RfOn(), end = false;
                lock(sync)
                {
                    if(!(pgArmed || (pgReadEnded && t <= pgTo)) || t < pgFrom) return;
                    if(pgTo != 0 && t > pgTo) { if(pgArmed) { pgArmed = false; pgEnded = true; end = true; } }
                    else
                    {
                        if(pgCount > 0)
                        {
                            ulong g = t - pgLast;
                            if(!pgKeyed || (k && pgLastKeyed))
                            {
                                if(g > pgLongest) { pgLongest = g; pgLongestFrom = pgLast; pgLongestKeyed = k && pgLastKeyed; }
                                if(g > 2000) pgOver2++;
                                if(g > 5000) pgOver5++;
                                if(g > 19000) pgOver19++;
                            }
                        }
                        else pgFirst = t;
                        pgCount++; pgLast = t; pgLastKeyed = k;
                    }
                }
                if(end) PcGapUnhook();
            }
            catch(Exception) { }
        }
        // under the lock
        private string PcGapRecord()
        {
            string st = pgArmed ? (pgCount > 0 ? "running" : "armed") : (pgEnded ? "ended" : (pgCleared ? "cleared" : "none"));
            Func<ulong, string> u = x => x.ToString(CultureInfo.InvariantCulture);
            return "{\"state\": \"" + st + "\", \"address\": \"0x" + pgAddr.ToString("X8") + "\", \"from_us\": " + u(pgFrom)
                + ", \"until_us\": " + (pgTo == 0 ? "null" : u(pgTo)) + ", \"keyed\": " + (pgKeyed ? "true" : "false")
                + ", \"count\": " + u(pgCount) + ", \"first_us\": " + (pgCount > 0 ? u(pgFirst) : "null")
                + ", \"last_us\": " + (pgCount > 0 ? u(pgLast) : "null") + ", \"longest_gap_us\": " + (pgCount > 1 ? u(pgLongest) : "null")
                + ", \"longest_from_us\": " + (pgLongest > 0 ? u(pgLongestFrom) : "null") + ", \"longest_keyed\": " + (pgLongestKeyed ? "true" : "false")
                + ", \"gaps_over_us\": {\"2000\": " + u(pgOver2) + ", \"5000\": " + u(pgOver5) + ", \"19000\": " + u(pgOver19) + "}}";
        }
        private void PcGapPowerOn()
        {
            lock(sync) { pgArmed = false; pgEnded = false; pgCleared = false; pgCount = 0; pgReadEnded = false; }
            PcGapUnhook();
        }

        private LimitTimer exPcTimer;
        private int lrIndex = -2;          // the core's LR register index, looked up once (-2: not yet, -1: none)

        private void ExtiDiagLine(string body)
        {
            ulong now = NowUs();
            if(exFile == null || now < exFrom || now > exTo) return;
            try { System.IO.File.AppendAllText(exFile, "{\"t_us\": " + now + ", " + body + "}\n"); }
            catch(Exception) { }
        }

        // a PC sample: since 2026-12-21 (the coordinator for fw-m4's keyed profile) also LR (hex, null if unreadable) and
        // the running exception number (IPSR, xPSR bits 8:0; 0 = thread mode)
        private void ExtiDiagPc()
        {
            var cpu = Core();
            if(cpu == null) return;
            string lr = "null", ipsr = "null";
            if(lrIndex == -2) { try { lrIndex = RegIndex(cpu, "LR"); } catch(Exception) { lrIndex = -1; } }
            try { if(lrIndex >= 0) lr = "\"0x" + CpuRegister(cpu, lrIndex).ToString("X8") + "\""; } catch(Exception) { }
            try { ipsr = (Xpsr(cpu) & 0x1FF).ToString(CultureInfo.InvariantCulture); } catch(Exception) { }
            ExtiDiagLine("\"ev\": \"pc\", \"pc\": \"0x" + ((ulong)cpu.PC).ToString("X8") + "\", \"lr\": " + lr + ", \"ipsr\": " + ipsr);
        }

        // G7250_WDT_SNAPSHOT=1 (2026-12-21, the coordinator for fw-m4's DDC0 hang: where the image sits when the watchdog
        // fires, without a PC sample that changes the timing; diagnostics only, off by default, never in a counted run):
        // at a watchdog expiry (the IWDG counter at 0, or the fixture reset.wdt), before the reset, the hardware trace gets
        // {kind: "wdt_snapshot", pc, lr, sp, xpsr, ipsr, stack: the 64 words above SP (hex), stack_code: the code-like words
        // among them (Thumb addresses in the main flash, bit 0 cleared, at most 16)}. Installed through the watchdog
        // model's BeforeWatchdogReset hook at every boot; with the variable unset the hook stays unset.
        private void WdtSnapInstall()
        {
            IPeripheral wd;
            if(!machine.TryGetByName("sysbus.watchdog", out wd)) return;
            var p = wd.GetType().GetProperty("BeforeWatchdogReset");
            if(p == null) return;
            bool on = Environment.GetEnvironmentVariable("G7250_WDT_SNAPSHOT") == "1";
            p.SetValue(wd, on ? (Action)WdtSnapshot : null);
            var q = wd.GetType().GetProperty("PreWatchdogExpiry");
            if(q != null) q.SetValue(wd, on ? (Action)WdtPre : null);
            lock(sync) { wdtRing.Clear(); wdtPreDrdy = -1; wdtPreUs = 0; }
            if(wdtRingTimer != null) wdtRingTimer.Enabled = false;
        }

        // ---- G7250_IRQ_PROBE=<file>[,<from_us>,<to_us>] (2026-12-22, the coordinator for fw-m4's T-B6-09 hang: H1
        // EXTI15_10 pending again after each exit, H2 slower entries, H3 TIM6 frozen or not nesting). Diagnostics only,
        // off by default, never in a counted run: unset, nothing is installed (no hook, no timer). A malformed value
        // (not one or three comma-separated parts, a bound that is not an integer, from_us not below to_us) turns the
        // probe off with a warning, so a typo never gives a heavy run. Set, at each boot: inside the window (emulated us
        // since the time base, as the agent's other times; without the bounds the whole run) hooks at the handler
        // entries of exception 56 (EXTI15_10) and 70 (TIM6) read from the vector table at VTOR (installed at the first
        // sample where VTOR is not 0 and both entries are in the main flash; re-read at every sample, moved when they
        // change; removed when the window ends) and a sample every 1 ms. Before the window one timer event at from_us
        // (nothing else); after it no timer. JSON lines appended to the file: "window" begin and end, one "bucket" line
        // per 100 ms, and at a watchdog expiry (chained before the snapshot's hook; also after the window: what the
        // rings hold) or on "irqprobe dump" the last 2 s of entries ("ring_entry") and samples ("ring_sample"). The
        // rings keep raw values (formatted only at a dump); the file is written per bucket, window edge or dump, never
        // per entry. Reads only (EXTI CPUPR1, NVIC IABR1, TIM6 CNT, DWT CYCCNT, VTOR and the vector table).
        // 0eb6e41a's first version (whole run, 100 us samples, a string per entry) took ~13 min host for 16 s emulated.
        // 2026-12-24 (the coordinator): samples every 1370 us, a period that does not divide a 1 ms timer period, so a
        // counter such as TIM6 CNT is not read at the same phase each time (1000 us gave TIM6 CNT 623 in every sample).
        // G7250_IRQ_PROBE_WORDS=<addr>[,<addr>...] (up to 8 RAM words, hex): read at each sample; per bucket first, last,
        // min and max of each. At each exception return (the core's interrupt-end hook, where Renode offers one) the
        // EXTI CPU pending bits 10 and 13, counted per bucket for the returns of exception 56 (fw-m4, gate 281 N3).
        // 2026-12-25 (fw-m4's (b), through the coordinator: e9z showed the entry and return hooks slow the emulator 330 to
        // 1700 times inside the window at ~48 k entries a second): G7250_IRQ_PROBE_LIGHT=1 installs neither the handler
        // entry hooks nor the return hook (entries and returns are null) and closes a bucket every 10 ms. In both modes
        // each bucket gives the GPIOE model's DRDY edges that reached PE10 and its DRDY blocks (deltas), the samples in
        // exception 71 (IPSR, and IRQ 55 active), and the EXTI CPU IMR1 and RTSR1 and NVIC ISER1 as first and last with
        // the samples where they changed. Up to 12 words (PER_DRDY beside fw-m4's eight).
        private const ulong IpSampleUs = 1370, IpRingUs = 2000000;
        private const int IpWordsMax = 12;
        private ulong ipBucketUs = 100000;
        private bool ipLight;
        // G7250_IRQ_PROBE_FRAME=1 (2026-12-27, fw-m4 through the coordinator, T-B11-18's late DRDY services: masked late
        // entry against a slow bus read): at each exception 56 entry also LR (EXC_RETURN), the stack pointer the
        // frame went to (MSP, or PSP when EXC_RETURN bit 2 is set), the stacked return address and xPSR (frame +24,
        // +28), BASEPRI and PRIMASK; and the rings are dumped once when the window ends (why "window end").
        // Full probe only (no effect with G7250_IRQ_PROBE_LIGHT=1). Diagnostics, never in a counted run.
        private bool ipFrame;
        private int ipLrIdx = -2, ipMspIdx = -2, ipPspIdx = -2, ipBpIdx = -2, ipPmIdx = -2;
        private PropertyInfo ipEdgeProp, ipBlockProp;
        private object ipGpioe;
        private const int IpRingMax = 200000;
        private readonly object ipSync = new object();
        private string ipFile;
        private ulong ipFrom, ipTo;              // ipTo 0: no window (the whole run)
        private int ipWin;                       // 0 before the window, 1 inside, 2 after
        private LimitTimer ipTimer;
        private ulong ipH56, ipH70, ipVtor;
        private readonly List<ulong> ipHooked = new List<ulong>();
        private PropertyInfo ipInstrProp;
        private object ipInstrCpu;
        private struct IpEntry { public ulong T, Instr; public int Exc; public bool B10, B13, Act56, Frame; public ulong Lr, Sp, SPc, SXpsr, Bp, Pm; }
        private struct IpSampleRec { public ulong T, Pc, Tim, Cyc, Instr, Ipsr, Edges, Blocks; public uint Imr, Rtsr, Iser, Ispr; public int Pm, Bp; public bool B10, B13, A56, A70, A71; public uint[] W; }
        // PRIMASK at each sample (2026-12-28, fw-m4 through the coordinator, T-B11-18's long no-service gap: IPSR 0 with
        // PRIMASK set = a masked section): the core's register index, looked up once (-1: none, Pm -1 in the record)
        private int ipSPmIdx = -2, ipSBpIdx = -2;
        private ulong ipSPm, ipS0Pm, ipSBp, ipSIspr40;   // BASEPRI not 0; NVIC ISPR1 bit 8 (IRQ 40 pending)
        private ulong[] ipWords = new ulong[0];
        private uint[] ipWFirst = new uint[0], ipWLast = new uint[0], ipWMin = new uint[0], ipWMax = new uint[0];
        private bool ipRetHooked;
        private ulong ipR56, ipR56b10, ipR56b13, ipRAll;
        private readonly SortedSet<ulong> ipRArgs = new SortedSet<ulong>();     // the hook's arguments seen in the bucket (up to 8)
        private readonly SortedSet<ulong> ipRIpsr = new SortedSet<ulong>();     // IPSR read at the hook in the bucket (up to 8)
        private readonly Queue<IpEntry> ipRingE = new Queue<IpEntry>();
        private readonly Queue<IpSampleRec> ipRingS = new Queue<IpSampleRec>();
        private readonly StringBuilder ipOut = new StringBuilder();
        // the bucket's counts
        private ulong ipBucketT0, ipE56, ipE70, ipE70in56, ipS56, ipS70, ipS0, ipSo, ipInstr0, ipCyc0, ipTimFirst, ipTimLast,
                      ipTimChanges, ipSb10, ipSb13, ipE56b10, ipE56b13, ipNs, ipBuckets, ipS71, ipSa71, ipEdge0, ipBlock0,
                      ipEdgeLast, ipBlockLast, ipImrCh, ipRtsrCh, ipIserCh;
        private uint ipImrFirst, ipImrLast, ipRtsrFirst, ipRtsrLast, ipIserFirst, ipIserLast;
        private bool ipBucketOpen;

        private void IrqProbeInstall()
        {
            IpRemoveHooks();
            if(ipTimer != null) ipTimer.Enabled = false;
            ipFile = null; ipFrom = ipTo = 0; ipWin = 0;
            var v = Environment.GetEnvironmentVariable("G7250_IRQ_PROBE");
            if(string.IsNullOrEmpty(v)) return;
            var parts = v.Split(',');
            ulong from = 0, to = 0;
            if(parts.Length == 3)
            {
                if(!ulong.TryParse(parts[1].Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out from)
                   || !ulong.TryParse(parts[2].Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out to) || from >= to)
                {
                    this.Log(LogLevel.Warning, "agent: irq probe OFF: G7250_IRQ_PROBE '{0}' has a malformed window (want <file>,<from_us>,<to_us>, from below to)", v);
                    return;
                }
            }
            else if(parts.Length != 1)
            {
                this.Log(LogLevel.Warning, "agent: irq probe OFF: G7250_IRQ_PROBE '{0}' is malformed (want <file> or <file>,<from_us>,<to_us>)", v);
                return;
            }
            if(parts[0].Trim().Length == 0) { this.Log(LogLevel.Warning, "agent: irq probe OFF: G7250_IRQ_PROBE '{0}' names no file", v); return; }
            ulong now = NowUs();
            lock(ipSync)
            {
                ipFile = parts[0].Trim(); ipFrom = from; ipTo = to;
                ipLight = Environment.GetEnvironmentVariable("G7250_IRQ_PROBE_LIGHT") == "1";
                ipFrame = !ipLight && Environment.GetEnvironmentVariable("G7250_IRQ_PROBE_FRAME") == "1";
                ipBucketUs = ipLight ? 10000UL : 100000UL;
                ipGpioe = null; ipEdgeProp = ipBlockProp = null;
                IPeripheral gp;
                if(machine.TryGetByName("sysbus.gpioPortE", out gp))
                {
                    ipGpioe = gp; ipEdgeProp = gp.GetType().GetProperty("EdgeCount"); ipBlockProp = gp.GetType().GetProperty("DrdyCount");
                }
                ipWords = IpParseWords(Environment.GetEnvironmentVariable("G7250_IRQ_PROBE_WORDS"));
                int nw = ipWords.Length;
                ipWFirst = new uint[nw]; ipWLast = new uint[nw]; ipWMin = new uint[nw]; ipWMax = new uint[nw];
                ipH56 = ipH70 = ipVtor = 0;
                ipRingE.Clear(); ipRingS.Clear(); ipOut.Clear();
                ipBucketOpen = false;
                ipInstrProp = null; ipInstrCpu = null;
                var cpu = Core();
                if(cpu != null) { ipInstrProp = cpu.GetType().GetProperty("ExecutedInstructions"); ipInstrCpu = cpu; }
                if(cpu != null && !ipRetHooked && !ipLight)
                {
                    var addEnd = cpu.GetType().GetMethod("AddHookAtInterruptEnd");
                    if(addEnd != null)
                    {
                        try { addEnd.Invoke(cpu, new object[] { new Action<ulong>(IpOnReturn) }); ipRetHooked = true; }
                        catch(Exception e) { this.Log(LogLevel.Warning, "agent: irq probe: no exception-return hook: {0}", e.Message); }
                    }
                }
                ipOut.AppendFormat(CultureInfo.InvariantCulture, "{{\"kind\": \"boot\", \"t_us\": {0}, \"instructions_counter\": {1}, \"from_us\": {2}, \"to_us\": {3}, \"sample_us\": {4}, \"words\": [{5}], \"return_hook\": {6}, \"light\": {7}, \"bucket_us\": {8}, \"edge_count\": {9}}}\n",
                                   now, ipInstrProp != null ? "true" : "false", ipTo == 0 ? "null" : ipFrom.ToString(CultureInfo.InvariantCulture),
                                   ipTo == 0 ? "null" : ipTo.ToString(CultureInfo.InvariantCulture), IpSampleUs,
                                   string.Join(", ", Array.ConvertAll(ipWords, a => "\"0x" + a.ToString("X8") + "\"")), ipRetHooked ? "true" : "false",
                                   ipLight ? "true" : "false", ipBucketUs, ipEdgeProp != null ? "true" : "false");
            }
            // chained onto the watchdog model's BeforeWatchdogReset as WdtSnapInstall left it (the snapshot or none)
            IPeripheral wd;
            if(machine.TryGetByName("sysbus.watchdog", out wd))
            {
                var p = wd.GetType().GetProperty("BeforeWatchdogReset");
                if(p != null)
                {
                    var prev = p.GetValue(wd) as Action;
                    p.SetValue(wd, (Action)(() =>
                    {
                        try { IrqProbeDump("watchdog"); } catch(Exception e) { this.Log(LogLevel.Warning, "agent: irq probe dump: {0}", e.Message); }
                        if(prev != null) prev();
                    }));
                }
            }
            IpFlush();                // the boot line at once: a run that ends before from_us still leaves it
            if(ipTo != 0 && now >= ipTo)
            {
                ipWin = 2;           // a boot after the window (a reset): no timer, only the dump at an expiry
                lock(ipSync) ipOut.Append("{\"kind\": \"window\", \"edge\": \"over\", \"t_us\": " + now + "}\n");
                IpFlush();
            }
            else if(ipTo != 0 && now < ipFrom) IpNewTimer(ipFrom - now);            // one event at from_us
            else IpNewTimer(1);                                                     // the window begins now
            this.Log(LogLevel.Warning, "agent: irq probe on, to {0}, window {1} (diagnostics only)", ipFile,
                     ipTo == 0 ? "the whole run" : ipFrom + " to " + ipTo + " us");
        }

        private ulong[] IpParseWords(string v)
        {
            var list = new List<ulong>();
            if(string.IsNullOrEmpty(v)) return list.ToArray();
            foreach(var x in v.Split(','))
            {
                var h = x.Trim(); if(h.StartsWith("0x") || h.StartsWith("0X")) h = h.Substring(2);
                ulong a;
                if(!ulong.TryParse(h, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out a) || a < 0x20000000 || a >= 0x40000000 || (a & 3) != 0 || list.Count == IpWordsMax)
                { this.Log(LogLevel.Warning, "agent: irq probe: word '{0}' left out (want up to 12 aligned RAM addresses, hex)", x); continue; }
                list.Add(a);
            }
            return list.ToArray();
        }

        // the core's interrupt-end hook (an exception return): the pending bits as the handler leaves, for exception 56
        // (the hook's argument is the exception number; IRQ 40 = exception 56)
        private void IpOnReturn(ulong n)
        {
            if(ipWin != 1) return;
            try
            {
                // this Renode passes no exception number (ulong.MaxValue, seen 2026-12-24): then the exception is the
                // IPSR the core holds at the hook, the handler's own until the return completes
                ulong ipsr = 0;
                try { ipsr = Xpsr(Core()) & 0x1FF; } catch(Exception) { }
                ulong num = n >= 16 && n < 512 ? n : ipsr;
                bool is56 = num == 56;
                uint pr = is56 ? machine.SystemBus.ReadDoubleWord(0x58000088) : 0;
                lock(ipSync)
                {
                    ipRAll++;
                    if(ipRArgs.Count < 8) ipRArgs.Add(n);
                    if(ipRIpsr.Count < 8) ipRIpsr.Add(ipsr);
                    if(is56) { ipR56++; if((pr & (1u << 10)) != 0) ipR56b10++; if((pr & (1u << 13)) != 0) ipR56b13++; }
                }
            }
            catch(Exception) { }
        }

        // a new timer each time (a descending LimitTimer's Limit is not raised in place)
        private void IpNewTimer(ulong delta)
        {
            if(ipTimer != null) { ipTimer.Enabled = false; ipTimer.LimitReached -= IpSample; }
            ipTimer = new LimitTimer(machine.ClockSource, 1000000, this, "irqprobe", Math.Max(delta, 1),
                                     direction: Direction.Descending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
            ipTimer.LimitReached += IpSample;
            ipTimer.Enabled = true;
        }

        private ulong IpInstr()
        {
            try { return ipInstrProp == null ? 0 : Convert.ToUInt64(ipInstrProp.GetValue(ipInstrCpu), CultureInfo.InvariantCulture); }
            catch(Exception) { return 0; }
        }

        private static bool InMainFlash(ulong a) { return a >= 0x08000000 && a < 0x08200000; }

        private void IpRemoveHooks()
        {
            if(ipHooked.Count == 0) return;
            var cpu = Core();
            var remove = cpu == null ? null : cpu.GetType().GetMethod("RemoveHooksAt");
            if(remove != null) foreach(var h in ipHooked) remove.Invoke(cpu, new object[] { h });
            ipHooked.Clear();
            ipVtor = ipH56 = ipH70 = 0;
        }

        // under ipSync, on the core's thread (the sampler, inside the window): (re)install the two hooks when VTOR or
        // the entries changed
        private void IpCheckHooks()
        {
            ulong vtor = machine.SystemBus.ReadDoubleWord(0xE000ED08);
            if(vtor == 0) return;
            ulong h56 = machine.SystemBus.ReadDoubleWord(vtor + 4 * 56) & ~1UL;
            ulong h70 = machine.SystemBus.ReadDoubleWord(vtor + 4 * 70) & ~1UL;
            if(!InMainFlash(h56) || !InMainFlash(h70)) return;
            if(vtor == ipVtor && h56 == ipH56 && h70 == ipH70 && ipHooked.Count > 0) return;
            IpRemoveHooks();
            var cpu = Core();
            var add = cpu == null ? null : cpu.GetType().GetMethod("AddHook");
            if(add == null) return;
            var dt = add.GetParameters()[1].ParameterType;
            var mi = GetType().GetMethod("IpOnEntry", BindingFlags.Instance | BindingFlags.NonPublic);
            foreach(var h in h56 == h70 ? new[] { h56 } : new[] { h56, h70 })
            {
                if(h == bootHookPc) continue;
                add.Invoke(cpu, new object[] { h, Delegate.CreateDelegate(dt, this, mi) });
                ipHooked.Add(h);
            }
            ipVtor = vtor; ipH56 = h56; ipH70 = h70;
            ipOut.AppendFormat(CultureInfo.InvariantCulture, "{{\"kind\": \"hooks\", \"t_us\": {0}, \"vtor\": \"0x{1:X8}\", \"h56\": \"0x{2:X8}\", \"h70\": \"0x{3:X8}\"}}\n",
                               NowUs(), vtor, h56, h70);
        }

        // a hook at a handler's first instruction: an entry (also a tail-chained one: the PC goes there either way; also
        // any other jump to that address, which a handler entry point does not normally get). Raw values only.
        private void IpOnEntry(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            if(ipWin != 1) return;
            try
            {
                var e = new IpEntry { T = NowUs(), Instr = IpInstr() };
                uint pr = machine.SystemBus.ReadDoubleWord(0x58000088);
                uint iabr1 = machine.SystemBus.ReadDoubleWord(0xE000E304);       // IRQ 32..63: 40 bit 8, 54 bit 22
                e.B10 = (pr & (1u << 10)) != 0; e.B13 = (pr & (1u << 13)) != 0; e.Act56 = (iabr1 & (1u << 8)) != 0;
                e.Exc = pc == ipH56 ? 56 : pc == ipH70 ? 70 : 0;
                if(ipFrame && e.Exc == 56) IpReadFrame(ref e);
                lock(ipSync)
                {
                    if(e.Exc == 56) { ipE56++; if(e.B10) ipE56b10++; if(e.B13) ipE56b13++; }
                    else if(e.Exc == 70) { ipE70++; if(e.Act56) ipE70in56++; }
                    ipRingE.Enqueue(e);
                    while(ipRingE.Count > 0 && (ipRingE.Peek().T + IpRingUs < e.T || ipRingE.Count > IpRingMax)) ipRingE.Dequeue();
                }
            }
            catch(Exception) { }
        }

        // the entry's registers and its stacked frame (G7250_IRQ_PROBE_FRAME=1); any part the core does not name is left 0
        private void IpReadFrame(ref IpEntry e)
        {
            var cpu = Core();
            if(cpu == null) return;
            if(ipLrIdx == -2) { ipLrIdx = RegIndex(cpu, "LR"); ipMspIdx = RegIndex(cpu, "MSP"); ipPspIdx = RegIndex(cpu, "PSP");
                                ipBpIdx = RegIndex(cpu, "BASEPRI"); ipPmIdx = RegIndex(cpu, "PRIMASK"); }
            if(ipLrIdx < 0) return;
            e.Lr = CpuRegister(cpu, ipLrIdx) & 0xFFFFFFFF;
            int spIdx = (e.Lr & 4) != 0 ? ipPspIdx : ipMspIdx;
            e.Sp = spIdx >= 0 ? CpuRegister(cpu, spIdx) & 0xFFFFFFFF : CpuRegister(cpu, 13) & 0xFFFFFFFF;
            e.SPc = machine.SystemBus.ReadDoubleWord(e.Sp + 24);
            e.SXpsr = machine.SystemBus.ReadDoubleWord(e.Sp + 28);
            if(ipBpIdx >= 0) e.Bp = CpuRegister(cpu, ipBpIdx) & 0xFF;
            if(ipPmIdx >= 0) e.Pm = CpuRegister(cpu, ipPmIdx) & 1;
            e.Frame = true;
        }

        private void IpSample()
        {
            if(ipFile == null || ipWin == 2) { if(ipTimer != null) ipTimer.Enabled = false; return; }
            try
            {
                ulong t = NowUs();
                if(ipWin == 0)
                {
                    // the event at from_us (or at once without a window): the window begins, sampling every 1 ms
                    ipWin = 1;
                    lock(ipSync) ipOut.Append("{\"kind\": \"window\", \"edge\": \"begin\", \"t_us\": " + t + "}\n");
                    IpNewTimer(IpSampleUs);
                    this.Log(LogLevel.Warning, "agent: irq probe window begins at {0} us", t);
                }
                var cpu = Core();
                ulong ins = IpInstr();
                uint pr = machine.SystemBus.ReadDoubleWord(0x58000088);
                uint iabr1 = machine.SystemBus.ReadDoubleWord(0xE000E304);
                var r = new IpSampleRec
                {
                    T = t, Instr = ins, Ipsr = Xpsr(cpu) & 0x1FF, Pc = (ulong)cpu.PC,
                    Tim = machine.SystemBus.ReadDoubleWord(0x40001024) & 0xFFFF, Cyc = machine.SystemBus.ReadDoubleWord(0xE0001004),
                    B10 = (pr & (1u << 10)) != 0, B13 = (pr & (1u << 13)) != 0, A56 = (iabr1 & (1u << 8)) != 0, A70 = (iabr1 & (1u << 22)) != 0,
                    A71 = (iabr1 & (1u << 23)) != 0,                                     // IRQ 55 = exception 71
                    Imr = machine.SystemBus.ReadDoubleWord(0x58000080),                // EXTI CPUIMR1
                    Rtsr = machine.SystemBus.ReadDoubleWord(0x58000000),               // EXTI RTSR1
                    Iser = machine.SystemBus.ReadDoubleWord(0xE000E104),               // NVIC ISER1 (IRQ 32..63)
                    Edges = IpCount(ipEdgeProp), Blocks = IpCount(ipBlockProp),
                    W = new uint[ipWords.Length]
                };
                if(ipSPmIdx == -2) { try { ipSPmIdx = RegIndex(cpu, "PRIMASK"); } catch(Exception) { ipSPmIdx = -1; } }
                r.Pm = ipSPmIdx >= 0 ? (int)(CpuRegister(cpu, ipSPmIdx) & 1) : -1;
                if(ipSBpIdx == -2) { try { ipSBpIdx = RegIndex(cpu, "BASEPRI"); } catch(Exception) { ipSBpIdx = -1; } }
                r.Bp = ipSBpIdx >= 0 ? (int)(CpuRegister(cpu, ipSBpIdx) & 0xFF) : -1;
                r.Ispr = machine.SystemBus.ReadDoubleWord(0xE000E204);           // NVIC ISPR1 (IRQ 32..63)
                for(int i = 0; i < ipWords.Length; i++) r.W[i] = machine.SystemBus.ReadDoubleWord(ipWords[i]);
                lock(ipSync)
                {
                    if(ipTo != 0 && t >= ipTo)
                    {
                        // the window ends: the open bucket, the end line, no hooks and no timer from here
                        if(ipBucketOpen) { ipEdgeLast = r.Edges; ipBlockLast = r.Blocks; IpBucketLine(t, ins, r.Cyc); ipBucketOpen = false; }
                        ipOut.Append("{\"kind\": \"window\", \"edge\": \"end\", \"t_us\": " + t + "}\n");
                        IpRemoveHooks();
                        ipWin = 2;
                        ipTimer.Enabled = false;
                        if(ipFrame || ipLight) IrqProbeDump("window end");   // light too since 2026-12-28
                    }
                    else
                    {
                        if(!ipLight) IpCheckHooks();
                        // the closing sample's counts end this bucket and begin the next, so no edge falls between two
                        if(ipBucketOpen && t >= ipBucketT0 + ipBucketUs) { ipEdgeLast = r.Edges; ipBlockLast = r.Blocks; IpBucketLine(t, ins, r.Cyc); ipBucketOpen = false; }
                        if(!ipBucketOpen)
                        {
                            ipBucketOpen = true; ipBucketT0 = t; ipInstr0 = ins; ipCyc0 = r.Cyc;
                            ipE56 = ipE70 = ipE70in56 = ipS56 = ipS70 = ipS0 = ipSo = ipTimChanges = ipSb10 = ipSb13 = ipE56b10 = ipE56b13 = ipNs = 0;
                            ipTimFirst = ipTimLast = r.Tim;
                            ipR56 = ipR56b10 = ipR56b13 = ipRAll = 0; ipRArgs.Clear(); ipRIpsr.Clear();
                            ipS71 = ipSa71 = ipImrCh = ipRtsrCh = ipIserCh = ipSPm = ipS0Pm = ipSBp = ipSIspr40 = 0;
                            ipEdge0 = ipEdgeLast = r.Edges; ipBlock0 = ipBlockLast = r.Blocks;
                            ipImrFirst = ipImrLast = r.Imr; ipRtsrFirst = ipRtsrLast = r.Rtsr; ipIserFirst = ipIserLast = r.Iser;
                            for(int i = 0; i < r.W.Length; i++) { ipWFirst[i] = ipWLast[i] = ipWMin[i] = ipWMax[i] = r.W[i]; }
                        }
                        for(int i = 0; i < r.W.Length; i++) { ipWLast[i] = r.W[i]; if(r.W[i] < ipWMin[i]) ipWMin[i] = r.W[i]; if(r.W[i] > ipWMax[i]) ipWMax[i] = r.W[i]; }
                        ipNs++;
                        if(r.Ipsr == 56) ipS56++; else if(r.Ipsr == 70) ipS70++; else if(r.Ipsr == 0) ipS0++; else ipSo++;
                        if(r.Ipsr == 71) ipS71++;
                        if(r.Pm == 1) { ipSPm++; if(r.Ipsr == 0) ipS0Pm++; }
                        if(r.Bp > 0) ipSBp++;
                        if((r.Ispr & (1u << 8)) != 0) ipSIspr40++;
                        if(r.A71) ipSa71++;
                        if(r.Imr != ipImrLast) ipImrCh++;
                        if(r.Rtsr != ipRtsrLast) ipRtsrCh++;
                        if(r.Iser != ipIserLast) ipIserCh++;
                        ipImrLast = r.Imr; ipRtsrLast = r.Rtsr; ipIserLast = r.Iser; ipEdgeLast = r.Edges; ipBlockLast = r.Blocks;
                        if(r.Tim != ipTimLast) ipTimChanges++;
                        ipTimLast = r.Tim;
                        if(r.B10) ipSb10++;
                        if(r.B13) ipSb13++;
                        ipRingS.Enqueue(r);
                        while(ipRingS.Count > 0 && (ipRingS.Peek().T + IpRingUs < t || ipRingS.Count > IpRingMax)) ipRingS.Dequeue();
                    }
                }
            }
            catch(Exception e) { lock(ipSync) ipOut.Append("{\"kind\": \"error\", \"t_us\": " + NowUs() + ", \"error\": \"" + e.Message.Replace("\"", "'") + "\"}\n"); }
            IpFlush();
        }

        // an entry count: null in the light mode (no entry hooks)
        private string IpN(ulong v) { return ipLight ? "null" : v.ToString(CultureInfo.InvariantCulture); }

        private ulong IpCount(PropertyInfo p)
        {
            try { return p == null ? 0 : Convert.ToUInt64(p.GetValue(ipGpioe), CultureInfo.InvariantCulture); }
            catch(Exception) { return 0; }
        }

        private void IpFlush()
        {
            string flush = null;
            lock(ipSync) if(ipOut.Length > 0) { flush = ipOut.ToString(); ipOut.Clear(); }
            if(flush != null) IpWrite(flush);
        }

        // under ipSync: the bucket's line into the buffer (written by the sampler right after)
        private void IpBucketLine(ulong t, ulong ins, ulong cyc)
        {
            ipBuckets++;
            ipOut.AppendFormat(CultureInfo.InvariantCulture,
                "{{\"kind\": \"bucket\", \"t0_us\": {0}, \"t1_us\": {1}, \"samples\": {2}, \"entries56\": {3}, \"entries70\": {4}, \"entries70_inside56\": {5}, " +
                "\"samples_ipsr56\": {6}, \"samples_ipsr70\": {7}, \"samples_ipsr0\": {8}, \"samples_other\": {9}, \"instr_delta\": {10}, \"cyccnt_delta\": {11}, " +
                "\"tim6_cnt_first\": {12}, \"tim6_cnt_last\": {13}, \"tim6_cnt_changes\": {14}, \"samples_b10\": {15}, \"samples_b13\": {16}, " +
                "\"entries56_b10\": {17}, \"entries56_b13\": {18}, \"returns\": {19}, \"returns56\": {20}, \"returns56_b10\": {21}, \"returns56_b13\": {22}, \"return_args\": [{24}], \"return_ipsr\": [{26}], \"core_mips\": {25}, " +
                "\"pe10_edges\": {27}, \"drdy_blocks\": {28}, \"samples_ipsr71\": {29}, \"samples_act71\": {30}, " +
                "\"exti_imr1\": [\"0x{31:X8}\", \"0x{32:X8}\", {33}], \"exti_rtsr1\": [\"0x{34:X8}\", \"0x{35:X8}\", {36}], \"nvic_iser1\": [\"0x{37:X8}\", \"0x{38:X8}\", {39}], \"samples_primask\": {40}, \"samples_ipsr0_primask\": {41}, \"samples_basepri\": {42}, \"samples_ispr40\": {43}, \"words\": [{23}]}}\n",
                ipBucketT0, t, ipNs, IpN(ipE56), IpN(ipE70), IpN(ipE70in56), ipS56, ipS70, ipS0, ipSo, ins - ipInstr0, (uint)((uint)cyc - (uint)ipCyc0),
                ipTimFirst, ipTimLast, ipTimChanges, ipSb10, ipSb13, IpN(ipE56b10), IpN(ipE56b13),
                ipRetHooked ? ipRAll.ToString(CultureInfo.InvariantCulture) : "null", ipRetHooked ? ipR56.ToString(CultureInfo.InvariantCulture) : "null",
                ipRetHooked ? ipR56b10.ToString(CultureInfo.InvariantCulture) : "null", ipRetHooked ? ipR56b13.ToString(CultureInfo.InvariantCulture) : "null",
                IpWordsJson(), string.Join(", ", ipRArgs), CoreMhz().ToString("0.###", CultureInfo.InvariantCulture), string.Join(", ", ipRIpsr),
                ipEdgeProp != null ? (ipEdgeLast - ipEdge0).ToString(CultureInfo.InvariantCulture) : "null",
                ipBlockProp != null ? (ipBlockLast - ipBlock0).ToString(CultureInfo.InvariantCulture) : "null",
                ipS71, ipSa71, ipImrFirst, ipImrLast, ipImrCh, ipRtsrFirst, ipRtsrLast, ipRtsrCh, ipIserFirst, ipIserLast, ipIserCh,
                ipSPmIdx >= 0 ? ipSPm.ToString(CultureInfo.InvariantCulture) : "null", ipSPmIdx >= 0 ? ipS0Pm.ToString(CultureInfo.InvariantCulture) : "null",
                ipSBpIdx >= 0 ? ipSBp.ToString(CultureInfo.InvariantCulture) : "null", ipSIspr40);
        }

        private string IpWordsJson()
        {
            var sb = new StringBuilder();
            for(int i = 0; i < ipWords.Length; i++)
                sb.AppendFormat(CultureInfo.InvariantCulture, "{0}{{\"addr\": \"0x{1:X8}\", \"first\": {2}, \"last\": {3}, \"min\": {4}, \"max\": {5}}}",
                                i == 0 ? "" : ", ", ipWords[i], ipWFirst[i], ipWLast[i], ipWMin[i], ipWMax[i]);
            return sb.ToString();
        }

        private void IpWrite(string text)
        {
            try { System.IO.File.AppendAllText(ipFile, text); }
            catch(Exception e) { this.Log(LogLevel.Warning, "agent: irq probe write: {0}", e.Message); }
        }

        private void IrqProbeDump(string why)
        {
            if(ipFile == null) return;
            var sb = new StringBuilder();
            lock(ipSync)
            {
                sb.Append(ipOut.ToString()); ipOut.Clear();
                sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"kind\": \"dump\", \"why\": \"{0}\", \"t_us\": {1}, \"window\": \"{2}\", \"entries\": {3}, \"samples\": {4}}}\n",
                                why, NowUs(), ipWin == 0 ? "before" : ipWin == 1 ? "inside" : "after", ipRingE.Count, ipRingS.Count);
                foreach(var e in ipRingE)
                {
                    sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"kind\": \"ring_entry\", \"t_us\": {0}, \"exc\": {1}, \"instr\": {2}, \"b10\": {3}, \"b13\": {4}, \"act56\": {5}",
                                    e.T, e.Exc, e.Instr, e.B10 ? 1 : 0, e.B13 ? 1 : 0, e.Act56 ? 1 : 0);
                    if(e.Frame)
                        sb.AppendFormat(CultureInfo.InvariantCulture, ", \"lr\": \"0x{0:X8}\", \"sp\": \"0x{1:X8}\", \"stacked_pc\": \"0x{2:X8}\", \"stacked_xpsr\": \"0x{3:X8}\", \"basepri\": {4}, \"primask\": {5}",
                                        e.Lr, e.Sp, e.SPc, e.SXpsr, e.Bp, e.Pm);
                    sb.Append("}\n");
                }
                foreach(var r in ipRingS)
                    sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"kind\": \"ring_sample\", \"t_us\": {0}, \"ipsr\": {1}, \"pc\": \"0x{2:X8}\", \"tim6_cnt\": {3}, \"cyccnt\": {4}, \"instr\": {5}, \"b10\": {6}, \"b13\": {7}, \"act56\": {8}, \"act70\": {9}, \"w\": [{10}], \"act71\": {11}, \"pe10_edges\": {12}, \"drdy_blocks\": {13}, \"exti_imr1\": \"0x{14:X8}\", \"exti_rtsr1\": \"0x{15:X8}\", \"nvic_iser1\": \"0x{16:X8}\", \"primask\": {17}, \"basepri\": {18}, \"nvic_ispr1\": \"0x{19:X8}\"}}\n",
                                    r.T, r.Ipsr, r.Pc, r.Tim, r.Cyc, r.Instr, r.B10 ? 1 : 0, r.B13 ? 1 : 0, r.A56 ? 1 : 0, r.A70 ? 1 : 0,
                                    r.W == null ? "" : string.Join(", ", Array.ConvertAll(r.W, x => x.ToString(CultureInfo.InvariantCulture))),
                                    r.A71 ? 1 : 0, r.Edges, r.Blocks, r.Imr, r.Rtsr, r.Iser, r.Pm < 0 ? "null" : r.Pm.ToString(CultureInfo.InvariantCulture),
                                    r.Bp < 0 ? "null" : r.Bp.ToString(CultureInfo.InvariantCulture), r.Ispr);
            }
            IpWrite(sb.ToString());
        }

        // irqprobe dump: the rings now (and the pending lines); irqprobe alone: on or off, the window and the counts so far
        private string IrqProbeCommand(string[] w)
        {
            if(w.Length >= 2 && w[1] == "dump")
            {
                if(ipFile == null) return "err G7250_IRQ_PROBE not set (or refused as malformed)";
                IrqProbeDump("request");
                return "ok dumped";
            }
            lock(ipSync)
                return string.Format(CultureInfo.InvariantCulture, "ok {{\"on\": {0}, \"window\": \"{1}\", \"hooks\": {2}, \"buckets\": {3}, \"ring_entries\": {4}, \"ring_samples\": {5}, \"light\": {6}}}",
                                     ipFile != null ? "true" : "false", ipWin == 0 ? "before" : ipWin == 1 ? "inside" : "after", ipHooked.Count, ipBuckets, ipRingE.Count, ipRingS.Count, ipLight ? "true" : "false");
        }

        // the extra expiry state (2026-12-22, the coordinator's go): from 2 ms before the expiry (the watchdog model's
        // PreWatchdogExpiry, which fires only when the image has stopped refreshing) a sample of PC, LR and IPSR every
        // 100 us into a short ring, and the FPGA model's DRDY count at that moment; the snapshot then adds the ring, the
        // DRDY count and rate over those 2 ms, the EXTI CPU pending register 1 and the NVIC active bits.
        private const ulong WdtRingUs = 100;
        private readonly List<string> wdtRing = new List<string>();
        private LimitTimer wdtRingTimer;
        private long wdtPreDrdy = -1;
        private ulong wdtPreUs;

        private long FpgaDrdyCount()
        {
            IPeripheral g;
            if(!machine.TryGetByName("sysbus.gpioPortE", out g)) return -1;
            var p = g.GetType().GetProperty("DrdyCount");
            if(p == null) return -1;
            try { return Convert.ToInt64(p.GetValue(g), CultureInfo.InvariantCulture); } catch(Exception) { return -1; }
        }

        private void WdtPre()
        {
            lock(sync) { wdtRing.Clear(); wdtPreDrdy = FpgaDrdyCount(); wdtPreUs = NowUs(); }
            if(wdtRingTimer == null)
            {
                wdtRingTimer = new LimitTimer(machine.ClockSource, 1000000, this, "wdtring", WdtRingUs,
                    direction: Direction.Ascending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
                wdtRingTimer.LimitReached += WdtRingSample;
            }
            wdtRingTimer.Value = 0;
            wdtRingTimer.Enabled = true;
            WdtRingSample();
        }

        private void WdtRingSample()
        {
            var cpu = Core();
            if(cpu == null) return;
            string lr = "null", ipsr = "null";
            if(lrIndex == -2) { try { lrIndex = RegIndex(cpu, "LR"); } catch(Exception) { lrIndex = -1; } }
            try { if(lrIndex >= 0) lr = "\"0x" + CpuRegister(cpu, lrIndex).ToString("X8") + "\""; } catch(Exception) { }
            try { ipsr = (Xpsr(cpu) & 0x1FF).ToString(CultureInfo.InvariantCulture); } catch(Exception) { }
            string e = "{\"t_us\": " + NowUs() + ", \"pc\": \"0x" + ((ulong)cpu.PC).ToString("X8") + "\", \"lr\": " + lr + ", \"ipsr\": " + ipsr + "}";
            lock(sync) { wdtRing.Add(e); if(wdtRing.Count > 40) wdtRing.RemoveAt(0); }
        }

        // ---- cpu.stall (2026-12-22, agreed with tb and the coordinator, for spec's T-A3-82 and fw-m4's KH1) ----
        // From S the image's thread mode (or one handler, mode handler with its exception number) makes no progress
        // while interrupts and timers run on: at a time event the core's PC is saved and set to the branch-to-self in
        // cpu.fault's stub memory (FaultStub + 2, B .); nothing else changes. Interrupts preempt the loop and return
        // into it. The mode is sampled every 10 us from S up to within_us (missed after that). S is at_us (emulated us
        // since boot) or the moment after the image's n-th read of a port 1027 datagram since the arm (on_hp, from the
        // CH394 model's RECV command) plus delay_us. A release puts the saved PC back once the core is at the loop
        // again (polled every 10 us): on PB14 low plus release_after_us, at release_at_us, for_us after S, or at once.
        // The record keeps the first PB14 low after S (the PA plant's DAC reset edge) and the FPGA model's command
        // counts from then (per code) up to the reset or the read. One arm, one stall: an MCU reset ends it (fired if
        // it stalled, missed if it never did); a new arm needs no emulator restart; a power cycle drops it (the agent's
        // power-on puts these fields back as built). While stalled a 1 ms sample counts the samples with IPSR not 0.
        private readonly object stallSync = new object();
        private string stState = "none";         // none, armed, stalled, released, missed, fired
        private string stMode = "thread", stTrig = "at", stRel = "none";
        private int stExc = -1, stHpN, stHpSeen;
        private ulong stAtUs, stDelayUs, stWithinUs, stRelArg, stSampleFromUs, stUntilUs, stStallUs, stThreadPc, stStallIpsr,
                      stReleaseDueUs, stReleaseUs, stPb14Us, stResetUs, stLastHpUs, stHpBeforeS, stSamples, stHandlerSamples, stArmedUs;
        private ulong[] stFpgaBase, stFpgaEnd;
        private LimitTimer stTimer, stRelTimer;
        // The loop (2026-12-22, after 3bb1a4f5 on m5: the PC went back at the release, the thread never answered again):
        // not a branch-to-self but two branches that jump to each other, in the stub's second half (cpu.fault's own
        // bytes at the start stay as they are). A one-instruction B . may be taken by the emulator's core as an idle
        // loop and put it to sleep, a state a PC write does not end; a two-block cycle is never such a loop. At
        // StallLoop B.N StallLoop2 (0xE002), UDF between, at StallLoop2 B.N StallLoop (0xE7FA). uint, as FaultStub.
        public const uint StallLoop = FaultStub + 0x800;
        public const uint StallLoop2 = FaultStub + 0x808;
        private static readonly byte[] StallLoopBytes = { 0x02, 0xE0, 0x00, 0xDE, 0x00, 0xDE, 0x00, 0xDE, 0xFA, 0xE7 };
        private static bool AtStallLoop(ulong pc) { return pc == StallLoop || pc == StallLoop2; }
        public const ulong StallSampleUs = 1000;

        private string StallCommand(string[] w)
        {
            if(w.Length >= 2 && w[1] == "read") return "ok " + StallRecord();
            if(w.Length >= 2 && w[1] == "duty") return DutyArm(w);
            if(w.Length >= 2 && w[1] == "clear")
            {
                string was;
                lock(stallSync) { was = stState; if(stState == "armed") { StallTimersOff(); stState = "none"; } }
                lock(dtSync) { if(dtState == "armed") { DtTimersOff(); dtState = "none"; if(was == "none") was = "armed"; } }
                return "ok " + was;
            }
            if(w.Length >= 2 && w[1] == "release")
            {
                var dr = DutyReleaseCommand();
                if(dr != null) return dr;
                // in a synced state, as the arm (2026-12-22: the release timer started from this command thread let the
                // PC write race the running core; on m5 the thread never ran again after {release: true})
                string rr = null;
                var rdone = new ManualResetEventSlim(false);
                machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
                {
                    try { lock(stallSync)
                    {
                        if(stState != "stalled") rr = "ok " + stState;
                        else { stReleaseDueUs = NowUs(); StallLog("release command at {0} us", stReleaseDueUs); rr = "ok release"; }
                    } }
                    catch(Exception e) { rr = "err " + e.Message; }
                    rdone.Set();
                    if(rr == "ok release") StallSyncedRelease("command");
                });
                rdone.Wait(30000);
                return rr ?? "err not released (no synced state within 30 s)";
            }
            // stall arm <thread|handler> <exception|-1> <within_us> <at:<us>|hp:<n>:<delay_us>> <none|pb14:<after_us>|rat:<us>|for:<us>>
            if(w.Length != 7 || w[1] != "arm") return "err usage: stall arm <thread|handler> <exception|-1> <within_us> <at:<us>|hp:<n>:<delay_us>> <none|pb14:<us>|rat:<us>|for:<us>> | read | clear | release";
            string mode = w[2];
            int exc = int.Parse(w[3], CultureInfo.InvariantCulture);
            ulong within = ulong.Parse(w[4], CultureInfo.InvariantCulture);
            if(mode != "thread" && mode != "handler") return "err mode must be thread or handler";
            if(mode == "handler" && (exc < 2 || exc > 16 + 162)) return "err exception: an exception number 2 to 178 with mode handler";
            if(mode == "thread" && exc != -1) return "err exception: only with mode handler";
            var tr = w[5].Split(':');
            var rl = w[6].Split(':');
            string trig = tr[0], rel = rl[0];
            ulong at = 0, delay = 0, relArg = 0;
            int hpN = 0;
            if(trig == "at" && tr.Length == 2) at = ulong.Parse(tr[1], CultureInfo.InvariantCulture);
            else if(trig == "hp" && tr.Length == 3) { hpN = int.Parse(tr[1], CultureInfo.InvariantCulture); delay = ulong.Parse(tr[2], CultureInfo.InvariantCulture); }
            else return "err trigger: at:<us> or hp:<n>:<delay_us>";
            if(trig == "hp" && hpN < 1) return "err on_hp: n is 1 or more";
            if(rel == "none" && rl.Length == 1) { }
            else if((rel == "pb14" || rel == "rat" || rel == "for") && rl.Length == 2) relArg = ulong.Parse(rl[1], CultureInfo.InvariantCulture);
            else return "err release: none, pb14:<us>, rat:<us> or for:<us>";
            if(PowerOff) return "err the supply is cut";
            string res = null;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try { lock(stallSync)
                {
                    // the loop's bytes (written again at the stall itself, in case cpu.fault refilled the stub since)
                    machine.SystemBus.WriteBytes(StallLoopBytes, StallLoop);
                    StallTimersOff();
                    ulong now = NowUs();
                    stMode = mode; stExc = exc; stWithinUs = within; stTrig = trig; stRel = rel; stRelArg = relArg;
                    stHpN = hpN; stHpSeen = 0; stDelayUs = delay; stAtUs = trig == "at" ? Math.Max(at, now) : 0;
                    stSampleFromUs = stUntilUs = stStallUs = stThreadPc = stStallIpsr = stReleaseDueUs = stReleaseUs = 0;
                    stPb14Us = stResetUs = stHpBeforeS = stSamples = stHandlerSamples = 0;
                    stFpgaBase = stFpgaEnd = null;
                    stArmedUs = now;
                    stEntryQueued = stRelQueued = false;
                    stPost.Clear(); stPostN = 0; stRewrites = 0;
                    if(stPostTimer != null) stPostTimer.Enabled = false;
                    stRelTries = 0; stRelPath = null;
                    stState = "armed";
                    StallLog("armed at {0} us: {1} {2} within {3}, trigger {4}, release {5}", now, mode, exc, within, w[5], w[6]);
                    if(trig == "at") NewStallTimer(stAtUs > now ? stAtUs - now : 1);
                    res = "ok " + (trig == "at" ? stAtUs : now);
                } }
                catch(Exception e) { res = "err " + e.Message; }
                done.Set();
            });
            done.Wait(30000);
            return res ?? "err not armed (no synced state within 30 s)";
        }

        // a new timer per phase (a raised Limit of a descending LimitTimer is refused against its old value); under stallSync
        private void NewStallTimer(ulong delta)
        {
            if(stTimer != null) { stTimer.Enabled = false; stTimer.LimitReached -= OnStallTime; }
            stTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpustall", delta,
                                     direction: Direction.Descending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
            stTimer.LimitReached += OnStallTime;
            stTimer.Enabled = true;
        }

        private void NewStallRelTimer(ulong delta)
        {
            if(stRelTimer != null) { stRelTimer.Enabled = false; stRelTimer.LimitReached -= OnStallRelease; }
            stRelTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpustall-release", delta,
                                        direction: Direction.Descending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
            stRelTimer.LimitReached += OnStallRelease;
            stRelTimer.Enabled = true;
        }

        private void StallTimersOff()
        {
            if(stTimer != null) stTimer.Enabled = false;
            if(stRelTimer != null) stRelTimer.Enabled = false;
        }

        // the CH394 model at every RECV command on a port 1027 socket (the image's read of a datagram); t is the CH394's
        // own time (its time base may differ), so the record keeps the agent's time of the call
        public void HpRead(ulong t)
        {
            DutyHpRead();
            lock(stallSync)
            {
                stLastHpUs = NowUs();
                if(stState != "armed" || stTrig != "hp" || stSampleFromUs != 0) return;
                if(++stHpSeen == stHpN) NewStallTimer(stDelayUs > 0 ? stDelayUs : 1);
            }
        }

        // The PC is read and written only in a synced state (2026-12-22, after 03ec8bdf on m5: the hook at the loop never
        // ran, and before it a release PC write from a timer left the thread dead): there the core is outside its
        // execution loop, so the PC read is exact and the write is where it resumes, as a PC set with the machine
        // paused. The timers only sample the mode (an IPSR read) and queue that synced action. Each step writes one
        // log line "agent: cpu.stall: ..." (renode.log), so a run shows which step did or did not happen.
        private bool stEntryQueued, stRelQueued;
        private int stRelTries;
        private string stRelPath;

        private void StallLog(string f, params object[] a)
        {
            this.Log(LogLevel.Warning, "agent: cpu.stall: " + string.Format(CultureInfo.InvariantCulture, f, a));
        }

        // the core's state for the log (2026-12-22, the coordinator after 3bb1a4f5: the PC is back after a release, yet
        // the thread answers nothing): xPSR (T bit 24, ITSTATE bits 26-25 and 15-10, IPSR), SP, LR, the masks, CONTROL,
        // the executed-instruction counter, IsHalted and any member of the core named like wfi, wfe, sleep or halt
        private string StallCoreState(Antmicro.Renode.Peripherals.CPU.ICPU cpu)
        {
            var sb = new StringBuilder();
            ulong x = 0;
            try { x = Xpsr(cpu); } catch(Exception) { }
            sb.AppendFormat(CultureInfo.InvariantCulture, "pc 0x{0:X8} xpsr 0x{1:X8} (T {2}, it 0x{3:X2}, ipsr {4})", (ulong)cpu.PC, x, (x >> 24) & 1,
                            ((x >> 25) & 3) | (((x >> 10) & 0x3F) << 2), x & 0x1FF);
            foreach(var n in new[] { "SP", "LR", "PRIMASK", "BASEPRI", "FAULTMASK", "CONTROL" })
            {
                int i = RegIndex(cpu, n);
                string v = "?";
                if(i >= 0) try { v = "0x" + CpuRegister(cpu, i).ToString("X8", CultureInfo.InvariantCulture); } catch(Exception) { }
                sb.Append(" " + n.ToLowerInvariant() + " " + v);
            }
            sb.AppendFormat(CultureInfo.InvariantCulture, " instr {0} halted {1}", Instructions(), cpu.IsHalted);
            try
            {
                const BindingFlags bf = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
                for(var t = cpu.GetType(); t != null && t != typeof(object); t = t.BaseType)
                {
                    foreach(var pr in t.GetProperties(bf | BindingFlags.DeclaredOnly))
                    {
                        var ln = pr.Name.ToLowerInvariant();
                        if((ln.Contains("wfi") || ln.Contains("wfe") || ln.Contains("sleep") || (ln.Contains("halt") && ln != "ishalted"))
                           && pr.GetIndexParameters().Length == 0 && (pr.PropertyType == typeof(bool) || pr.PropertyType.IsEnum))
                            sb.Append(" " + pr.Name + " " + pr.GetValue(cpu));
                    }
                    foreach(var fi in t.GetFields(bf | BindingFlags.DeclaredOnly))
                    {
                        var ln = fi.Name.ToLowerInvariant();
                        if((ln.Contains("wfi") || ln.Contains("wfe") || ln.Contains("sleep") || ln.Contains("halt"))
                           && (fi.FieldType == typeof(bool) || fi.FieldType.IsEnum))
                            sb.Append(" " + fi.Name + " " + fi.GetValue(cpu));
                    }
                }
            }
            catch(Exception e) { sb.Append(" (members: " + e.Message + ")"); }
            return sb.ToString();
        }

        // 5 samples 200 us apart after a release: PC, IPSR, the instruction counter, IsHalted; a sample that finds the core
        // at the loop in thread mode (or the held handler's exception) means the PC write did not take: the release is
        // written again in a synced state (logged)
        private LimitTimer stPostTimer;
        private int stPostN, stRewrites;
        private readonly List<string> stPost = new List<string>();
        private ulong stPostInstr;

        private void StallPostStart()
        {
            stPostN = 0; stPost.Clear(); stPostInstr = Instructions();
            if(stPostTimer != null) { stPostTimer.Enabled = false; stPostTimer.LimitReached -= OnStallPost; }
            stPostTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpustall-post", 200,
                                         direction: Direction.Descending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
            stPostTimer.LimitReached += OnStallPost;
            stPostTimer.Enabled = true;
        }

        private void OnStallPost()
        {
            try
            {
                lock(stallSync)
                {
                    var cpu = Core();
                    ulong pc = (ulong)cpu.PC, ipsr = Xpsr(cpu) & 0x1FF, ins = Instructions();
                    stPostN++;
                    string e = string.Format(CultureInfo.InvariantCulture, "{{\"t_us\": {0}, \"pc\": \"0x{1:X8}\", \"ipsr\": {2}, \"instr_since_release\": {3}, \"halted\": {4}}}",
                                             NowUs(), pc, ipsr, ins - stPostInstr, cpu.IsHalted ? "true" : "false");
                    stPost.Add(e);
                    StallLog("after release, sample {0}: {1}", stPostN, StallCoreState(cpu));
                    bool stuck = AtStallLoop(pc) && (stMode == "thread" ? ipsr == 0 : (int)ipsr == stExc);
                    if(stuck && stState == "released" && stRewrites < 3)
                    {
                        stRewrites++;
                        StallLog("after release, sample {0}: the core is at the loop again: the PC write did not take; written again in a synced state ({1})", stPostN, stRewrites);
                        machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
                        {
                            lock(stallSync)
                            {
                                var c2 = Core();
                                if(AtStallLoop((ulong)c2.PC)) { c2.PC = (uint)stThreadPc; StallLog("rewritten: {0}", StallCoreState(c2)); }
                                else StallLog("rewrite not needed: {0}", StallCoreState(c2));
                            }
                        });
                    }
                    if(stPostN >= 5) stPostTimer.Enabled = false;
                }
            }
            catch(Exception e) { StallLog("after release sample error: {0}", e.Message); if(stPostTimer != null) stPostTimer.Enabled = false; }
        }

        private void OnStallTime()
        {
            string ev = null;
            try
            {
                lock(stallSync)
                {
                    var cpu = Core();
                    ulong now = NowUs();
                    ulong ipsr = Xpsr(cpu) & 0x1FF;
                    if(stState == "stalled") { stSamples++; if(ipsr != 0) stHandlerSamples++; return; }
                    if(stState != "armed") { stTimer.Enabled = false; return; }
                    if(stSampleFromUs == 0) { stSampleFromUs = now; stUntilUs = now + stWithinUs; stHpBeforeS = stLastHpUs; }
                    bool hit = stMode == "thread" ? ipsr == 0 : (int)ipsr == stExc;
                    if(!hit)
                    {
                        if(now >= stUntilUs) { stTimer.Enabled = false; stState = "missed"; ev = "\"kind\": \"stall\", \"result\": \"missed\""; StallLog("missed at {0} us", now); }
                        else stTimer.Limit = 10;
                    }
                    else if(!stEntryQueued)
                    {
                        // the mode asked for: the stall itself in the nearest synced state (sampling paused till then)
                        stTimer.Enabled = false;
                        stEntryQueued = true;
                        StallLog("mode seen at {0} us (ipsr {1}), entry queued for the synced state", now, ipsr);
                        machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => StallSyncedEntry());
                    }
                }
            }
            catch(Exception e) { lock(stallSync) { stState = "error: " + e.Message.Replace("\"", "'"); StallTimersOff(); } StallLog("sample error: {0}", e.Message); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        private void StallSyncedEntry()
        {
            string ev = null;
            try
            {
                lock(stallSync)
                {
                    stEntryQueued = false;
                    if(stState != "armed") { StallLog("synced entry: state {0}, nothing done", stState); return; }
                    var cpu = Core();
                    ulong now = NowUs();
                    ulong ipsr = Xpsr(cpu) & 0x1FF;
                    bool hit = stMode == "thread" ? ipsr == 0 : (int)ipsr == stExc;
                    if(!hit)
                    {
                        // the mode has passed by the synced state: sample on (or missed)
                        if(now >= stUntilUs) { stState = "missed"; ev = "\"kind\": \"stall\", \"result\": \"missed\""; StallLog("synced entry: mode gone (ipsr {0}), missed", ipsr); }
                        else { NewStallTimer(10); StallLog("synced entry: mode gone (ipsr {0}), sampling on", ipsr); }
                    }
                    else
                    {
                        stThreadPc = (ulong)cpu.PC;
                        stStallIpsr = ipsr;
                        machine.SystemBus.WriteBytes(StallLoopBytes, StallLoop);
                        cpu.PC = StallLoop;
                        stStallUs = now;
                        stState = "stalled";
                        stRelTries = 0; stRelPath = null;
                        NewStallTimer(StallSampleUs);
                        if(stRel == "rat") stReleaseDueUs = Math.Max(stRelArg, now + 1);
                        else if(stRel == "for") stReleaseDueUs = now + Math.Max(stRelArg, 1);
                        if(stReleaseDueUs != 0) NewStallRelTimer(stReleaseDueUs - now);
                        StallLog("stalled at {0} us: pc 0x{1:X8} saved, ipsr {2}, PC now 0x{3:X8} (read back 0x{4:X8}); release {5} due {6}",
                                 now, stThreadPc, ipsr, StallLoop, (ulong)cpu.PC, stRel, stReleaseDueUs);
                        StallLog("stalled: core {0}", StallCoreState(cpu));
                        ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"stall\", \"result\": \"stalled\", \"pc\": \"0x{0:X8}\", \"ipsr\": {1}", stThreadPc, ipsr);
                    }
                }
            }
            catch(Exception e) { lock(stallSync) { stState = "error: " + e.Message.Replace("\"", "'"); StallTimersOff(); } StallLog("synced entry error: {0}", e.Message); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // a release is due (release_at_us, for_us, PB14 low + release_after_us; the release command queues it directly)
        private void OnStallRelease()
        {
            try
            {
                lock(stallSync)
                {
                    stRelTimer.Enabled = false;
                    StallLog("release timer at {0} us, state {1}", NowUs(), stState);
                    if(stState == "stalled") StallQueueRelease("timer");
                }
            }
            catch(Exception e) { lock(stallSync) { stState = "error: " + e.Message.Replace("\"", "'"); StallTimersOff(); } StallLog("release timer error: {0}", e.Message); }
        }

        // under stallSync
        private void StallQueueRelease(string by)
        {
            if(stRelQueued) return;
            stRelQueued = true;
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => StallSyncedRelease(by));
        }

        // in a synced state: the core at the loop (not in an interrupt that preempted it) gets the saved PC back;
        // else again 10 us later
        private void StallSyncedRelease(string by)
        {
            string ev = null;
            try
            {
                lock(stallSync)
                {
                    stRelQueued = false;
                    if(stState != "stalled") { StallLog("synced release ({0}): state {1}, nothing done", by, stState); return; }
                    var cpu = Core();
                    ulong pc = (ulong)cpu.PC;
                    stRelTries++;
                    if(!AtStallLoop(pc))
                    {
                        if(stRelTries <= 3 || stRelTries % 1000 == 0)
                            StallLog("synced release ({0}) try {1}: pc 0x{2:X8}, not the loop (an interrupt runs); again in 10 us", by, stRelTries, pc);
                        NewStallRelTimer(10);
                        return;
                    }
                    StallLog("release: core before {0}", StallCoreState(cpu));
                    cpu.PC = (uint)stThreadPc;
                    stReleaseUs = NowUs();
                    stState = "released";
                    stRelPath = "synced";
                    StallTimersOff();
                    stRewrites = 0;
                    StallPostStart();
                    StallLog("released at {0} us ({1}, try {2}): PC 0x{3:X8} (read back 0x{4:X8})", stReleaseUs, by, stRelTries, stThreadPc, (ulong)cpu.PC);
                    ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"stall\", \"result\": \"released\", \"pc\": \"0x{0:X8}\"", stThreadPc);
                }
            }
            catch(Exception e) { lock(stallSync) { stState = "error: " + e.Message.Replace("\"", "'"); StallTimersOff(); } StallLog("synced release error: {0}", e.Message); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // the first PB14 low (the PA DAC reset edge) after S
        private void StallPb14Low()
        {
            lock(stallSync)
            {
                if((stState != "stalled" && stState != "released") || stPb14Us != 0) return;
                stPb14Us = NowUs();
                stFpgaBase = FpgaCommandCounts();
                if(stState == "stalled" && stRel == "pb14")
                {
                    stReleaseDueUs = stPb14Us + stRelArg;
                    NewStallRelTimer(stRelArg > 0 ? stRelArg : 1);
                }
            }
        }

        // ---- cpu.stall duty form (2026-12-28, the coordinator's go for gate's item 8: a keyed run under a DRDY storm at the
        // DL1 floor) ----
        // From S, in each period of period_us (period k = [S + k P, S + (k+1) P)), the first entry into the exception's
        // handler is held for duty_us: a hook at the handler's first instruction (its vector entry at VTOR, read at S)
        // sends the core, still in that handler (IPSR the exception, its frame stacked), to a stub in the emulator's
        // stub memory that saves r0 and r1, spins on a flag word, restores them and jumps to the handler's first
        // instruction; the release timer writes the flag after duty_us (a bus write, no PC write), and the handler runs
        // on as entered. Interrupts of higher priority preempt the stub as they would the handler; the same and lower
        // wait, the exception's own pendings merge. The thread gets what is left. The hook is on the core's thread (a PC
        // write from a hook, as InjectWatch does), so the entry is exact. Ends at release_at_us, for_us after S, on
        // {release: true}, or at an MCU reset (fired); a power-on drops it. A 50 us sampler inside the window counts the
        // samples in the exception and in thread mode. Separate from the one-shot stall (its own fields, stub and timers).
        public const uint DutyStub = FaultStub + 0xC00;
        public const uint DutyFlag = FaultStub + 0xD00;
        public const ulong DutySampleUs = 50;
        // push {r0, r1}; ldr r1, [pc, #12] (the flag's address); loop: ldr r0, [r1]; cmp r0, #0; beq loop; pop {r0, r1};
        // ldr.w pc, [pc, #4] (the handler | 1); .word DutyFlag; .word handler (filled at S)
        private static readonly byte[] DutyStubBytes = { 0x03, 0xB4, 0x03, 0x49, 0x08, 0x68, 0x00, 0x28, 0xFC, 0xD0, 0x03, 0xBC,
                                                         0xDF, 0xF8, 0x04, 0xF0, 0x00, 0x0D, 0xFF, 0x0F, 0x00, 0x00, 0x00, 0x00 };
        private readonly object dtSync = new object();
        private string dtState = "none";          // none, armed, running, ended, missed, fired
        private string dtTrig = "at", dtRel = "none", dtEndBy, dtMissReason;
        private int dtExc = -1, dtHpN, dtHpSeen;
        private ulong dtDutyUs, dtPeriodUs, dtAtUs, dtDelayUs, dtRelArg, dtArmedUs, dtStartUs, dtEndUs, dtEndDueUs, dtHandler;
        private ulong dtHolds, dtHoldSum, dtHoldMin, dtHoldMax, dtHoldStart, dtEntries, dtSamples, dtSamplesExc, dtSamplesThread;
        private long dtLastHoldPeriod = -1;
        private bool dtHolding, dtHooked, dtStartQueued, dtJumpBack;   // dtJumpBack: the stub's jump to the handler, not an entry
        private Delegate dtHookDel;
        private LimitTimer dtTimer, dtRelTimer, dtEndTimer, dtSampler;

        private LimitTimer DtTimer(string name, ulong delta, Action a)
        {
            var t = new LimitTimer(machine.ClockSource, 1000000, this, name, Math.Max(1UL, delta),
                                   direction: Direction.Descending, enabled: false, workMode: WorkMode.Periodic, eventEnabled: true);
            t.LimitReached += a;
            t.Enabled = true;
            return t;
        }

        private void DtTimersOff()
        {
            foreach(var t in new[] { dtTimer, dtRelTimer, dtEndTimer, dtSampler }) if(t != null) t.Enabled = false;
        }

        // stall duty <exception> <duty_us> <period_us> <at:<us>|hp:<n>:<delay_us>> <none|rat:<us>|for:<us>>
        private string DutyArm(string[] w)
        {
            const string usage = "err usage: stall duty <exception> <duty_us> <period_us> <at:<us>|hp:<n>:<delay_us>> <none|rat:<us>|for:<us>>";
            if(w.Length != 7) return usage;
            int exc; ulong duty, period;
            if(!int.TryParse(w[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out exc) || exc < 2 || exc > 178)
                return "err exception: an exception number 2 to 178";
            if(!ulong.TryParse(w[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out duty) ||
               !ulong.TryParse(w[4], NumberStyles.Integer, CultureInfo.InvariantCulture, out period)) return usage;
            if(period < 100 || period > 1000000) return "err period_us must be 100 to 1000000";
            if(duty < 1 || duty >= period) return "err duty_us must be 1 to period_us - 1";
            var tr = w[5].Split(':');
            var rl = w[6].Split(':');
            ulong at = 0, delay = 0, relArg = 0;
            int hpN = 0;
            if(tr[0] == "at" && tr.Length == 2) at = ulong.Parse(tr[1], CultureInfo.InvariantCulture);
            else if(tr[0] == "hp" && tr.Length == 3) { hpN = int.Parse(tr[1], CultureInfo.InvariantCulture); delay = ulong.Parse(tr[2], CultureInfo.InvariantCulture); }
            else return "err trigger: at:<us> or hp:<n>:<delay_us>";
            if(tr[0] == "hp" && hpN < 1) return "err on_hp: n is 1 or more";
            if(rl[0] == "none" && rl.Length == 1) { }
            else if((rl[0] == "rat" || rl[0] == "for") && rl.Length == 2) relArg = ulong.Parse(rl[1], CultureInfo.InvariantCulture);
            else return "err end: none, rat:<us> or for:<us>";
            if(PowerOff) return "err the supply is cut";
            string res = null;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try { lock(dtSync)
                {
                    if(dtState == "running") { res = "err a duty stall runs: {release: true} first"; return; }
                    DtTimersOff();
                    DtUnhook();
                    ulong now = NowUs();
                    dtExc = exc; dtDutyUs = duty; dtPeriodUs = period; dtTrig = tr[0]; dtRel = rl[0]; dtRelArg = relArg;
                    dtHpN = hpN; dtHpSeen = 0; dtDelayUs = delay; dtAtUs = tr[0] == "at" ? Math.Max(at, now) : 0;
                    dtArmedUs = now; dtStartUs = dtEndUs = dtEndDueUs = dtHandler = 0; dtEndBy = dtMissReason = null;
                    dtHolds = dtHoldSum = dtHoldMax = dtHoldStart = dtEntries = dtSamples = dtSamplesExc = dtSamplesThread = 0;
                    dtHoldMin = ulong.MaxValue; dtLastHoldPeriod = -1; dtHolding = false; dtStartQueued = false; dtJumpBack = false;
                    dtState = "armed";
                    StallLog("duty armed at {0} us: exception {1}, {2} us of each {3} us, trigger {4}, end {5}", now, exc, duty, period, w[5], w[6]);
                    if(dtTrig == "at") dtTimer = DtTimer("cpustall-duty", dtAtUs > now ? dtAtUs - now : 1, OnDutyStartTime);
                    res = "ok " + (dtTrig == "at" ? dtAtUs : now);
                } }
                catch(Exception e) { res = "err " + e.Message; }
                finally { done.Set(); }
            });
            done.Wait(30000);
            return res ?? "err not armed (no synced state within 30 s)";
        }

        // the start timer (at_us, or on_hp's n-th read plus delay_us): the start itself in a synced state
        private void OnDutyStartTime()
        {
            lock(dtSync)
            {
                if(dtTimer != null) dtTimer.Enabled = false;
                if(dtState != "armed" || dtStartQueued) return;
                dtStartQueued = true;
            }
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => DutyStart());
        }

        private void DutyStart()
        {
            string ev = null;
            try
            {
                lock(dtSync)
                {
                    dtStartQueued = false;
                    if(dtState != "armed") return;
                    var cpu = Core();
                    ulong now = NowUs();
                    ulong vtor = machine.SystemBus.ReadDoubleWord(0xE000ED08);
                    ulong h = machine.SystemBus.ReadDoubleWord(vtor + 4 * (ulong)dtExc) & ~1UL;
                    var add = cpu == null ? null : cpu.GetType().GetMethod("AddHook");
                    if(!InMainFlash(h) || add == null)
                    {
                        dtState = "missed"; dtMissReason = add == null ? "no hook support" : string.Format(CultureInfo.InvariantCulture, "vector entry 0x{0:X8} (VTOR 0x{1:X8}) not in the main flash", h, vtor);
                        StallLog("duty missed at {0} us: {1}", now, dtMissReason);
                        ev = "\"kind\": \"stall\", \"result\": \"missed\", \"form\": \"duty\"";
                    }
                    else
                    {
                        var stub = (byte[])DutyStubBytes.Clone();
                        BitConverter.GetBytes((uint)(h | 1)).CopyTo(stub, 20);
                        machine.SystemBus.WriteBytes(stub, DutyStub);
                        machine.SystemBus.WriteDoubleWord(DutyFlag, 1);
                        if(dtHookDel == null)
                            dtHookDel = Delegate.CreateDelegate(add.GetParameters()[1].ParameterType, this,
                                                                GetType().GetMethod("DutyOnEntry", BindingFlags.Instance | BindingFlags.NonPublic));
                        add.Invoke(cpu, new object[] { h, dtHookDel });
                        dtHandler = h; dtHooked = true;
                        dtStartUs = now; dtState = "running";
                        if(dtRel == "rat") dtEndDueUs = Math.Max(dtRelArg, now + 1);
                        else if(dtRel == "for") dtEndDueUs = now + Math.Max(dtRelArg, 1);
                        if(dtEndDueUs != 0) dtEndTimer = DtTimer("cpustall-duty-end", dtEndDueUs - now, OnDutyEndTime);
                        dtSampler = DtTimer("cpustall-duty-sample", DutySampleUs, OnDutySample);
                        StallLog("duty running at {0} us: handler 0x{1:X8} (VTOR 0x{2:X8}), end due {3}", now, h, vtor, dtEndDueUs);
                        ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"stall\", \"result\": \"duty_start\", \"exception\": {0}, \"handler\": \"0x{1:X8}\", \"duty_us\": {2}, \"period_us\": {3}",
                                           dtExc, h, dtDutyUs, dtPeriodUs);
                    }
                }
            }
            catch(Exception e) { lock(dtSync) { dtState = "error: " + e.Message.Replace("\"", "'"); DtTimersOff(); } StallLog("duty start error: {0}", e.Message); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // the hook at the handler's first instruction (an entry, a tail-chained one too, and the stub's jump back)
        private void DutyOnEntry(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            try
            {
                lock(dtSync)
                {
                    if(dtState != "running" || pc != dtHandler) return;
                    if(dtJumpBack) { dtJumpBack = false; return; }
                    ulong now = NowUs();
                    long k = (long)((now - dtStartUs) / dtPeriodUs);
                    if(dtHolding || k == dtLastHoldPeriod) { dtEntries++; return; }
                    var cpu = Core();
                    if((Xpsr(cpu) & 0x1FF) != (ulong)dtExc) { dtEntries++; return; }   // a jump there from elsewhere, not an entry
                    machine.SystemBus.WriteDoubleWord(DutyFlag, 0);
                    dtHolding = true; dtLastHoldPeriod = k; dtHoldStart = now;
                    cpu.PC = DutyStub;
                    if(dtRelTimer == null) dtRelTimer = DtTimer("cpustall-duty-release", dtDutyUs, OnDutyRelease);
                    else { dtRelTimer.Enabled = false; dtRelTimer.Limit = dtDutyUs; dtRelTimer.Value = dtDutyUs; dtRelTimer.Enabled = true; }
                }
            }
            catch(Exception e) { StallLog("duty entry error: {0}", e.Message); }
        }

        // under dtSync: the flag written, the hold counted
        private void DutyReleaseHold()
        {
            if(!dtHolding) return;
            machine.SystemBus.WriteDoubleWord(DutyFlag, 1);
            ulong d = NowUs() - dtHoldStart;
            dtHolding = false; dtJumpBack = true; dtHolds++; dtHoldSum += d;
            if(d < dtHoldMin) dtHoldMin = d;
            if(d > dtHoldMax) dtHoldMax = d;
        }

        private void OnDutyRelease()
        {
            try { lock(dtSync) { if(dtRelTimer != null) dtRelTimer.Enabled = false; DutyReleaseHold(); } }
            catch(Exception e) { StallLog("duty release error: {0}", e.Message); }
        }

        private void OnDutySample()
        {
            try
            {
                lock(dtSync)
                {
                    if(dtState != "running") { if(dtSampler != null) dtSampler.Enabled = false; return; }
                    ulong ipsr = Xpsr(Core()) & 0x1FF;
                    dtSamples++;
                    if(ipsr == (ulong)dtExc) dtSamplesExc++;
                    else if(ipsr == 0) dtSamplesThread++;
                }
            }
            catch(Exception) { }
        }

        private void OnDutyEndTime()
        {
            lock(dtSync) { if(dtEndTimer != null) dtEndTimer.Enabled = false; }
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => DutyEnd(dtRel == "rat" ? "release_at_us" : "for_us"));
        }

        // a synced state: the hook off, a hold in progress released (the stub then jumps to the handler)
        private void DutyEnd(string by)
        {
            string ev = null;
            try
            {
                lock(dtSync)
                {
                    if(dtState != "running") return;
                    DutyReleaseHold();
                    DtTimersOff();
                    DtUnhook();
                    dtEndUs = NowUs(); dtEndBy = by; dtState = "ended";
                    StallLog("duty ended at {0} us ({1}): {2} holds", dtEndUs, by, dtHolds);
                    ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"stall\", \"result\": \"duty_end\", \"by\": \"{0}\", \"holds\": {1}", by, dtHolds);
                }
            }
            catch(Exception e) { lock(dtSync) { dtState = "error: " + e.Message.Replace("\"", "'"); DtTimersOff(); } StallLog("duty end error: {0}", e.Message); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // under dtSync
        private void DtUnhook()
        {
            if(!dtHooked) return;
            dtHooked = false;
            var cpu = Core();
            var rm = cpu == null || dtHookDel == null ? null : cpu.GetType().GetMethod("RemoveHook", new[] { typeof(ulong), dtHookDel.GetType() });
            if(rm != null) rm.Invoke(cpu, new object[] { dtHandler, dtHookDel });
        }

        // {release: true} while a duty stall runs: ends it (a synced state); null when none runs
        private string DutyReleaseCommand()
        {
            lock(dtSync) { if(dtState != "running") return null; }
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => { try { DutyEnd("release"); } finally { done.Set(); } });
            done.Wait(30000);
            return "ok release";
        }

        private void DutyHpRead()
        {
            lock(dtSync)
            {
                if(dtState != "armed" || dtTrig != "hp" || dtTimer != null && dtTimer.Enabled) return;
                if(++dtHpSeen == dtHpN) dtTimer = DtTimer("cpustall-duty", dtDelayUs > 0 ? dtDelayUs : 1, OnDutyStartTime);
            }
        }

        // an MCU reset: running -> fired (the hook off, the vector table may move), armed -> missed
        private void DutyAtReset()
        {
            string ev = null;
            lock(dtSync)
            {
                if(dtState != "running" && dtState != "armed") return;
                DtTimersOff();
                if(dtState == "running")
                {
                    dtHolding = false; dtJumpBack = false;
                    DtUnhook();
                    dtEndUs = NowUs(); dtEndBy = "reset"; dtState = "fired";
                    ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"stall\", \"result\": \"fired\", \"form\": \"duty\", \"holds\": {0}", dtHolds);
                }
                else { dtState = "missed"; dtMissReason = "MCU reset before the start"; ev = "\"kind\": \"stall\", \"result\": \"missed\", \"form\": \"duty\", \"by\": \"reset\""; }
                StallLog("duty: MCU reset, state {0}", dtState);
            }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        private void DutyPowerOn()
        {
            lock(dtSync)
            {
                if(dtState != "none") StallLog("power-on: duty state {0} dropped", dtState);
                DtTimersOff();
                try { DtUnhook(); } catch(Exception) { }
                dtState = "none"; dtHolding = false; dtStartQueued = false; dtJumpBack = false;
                dtTimer = dtRelTimer = dtEndTimer = dtSampler = null;
            }
        }

        private string DutyRecord()
        {
            lock(dtSync)
            {
                if(dtState == "none") return "null";
                ulong now = NowUs();
                ulong win = dtStartUs == 0 ? 0 : (dtEndUs != 0 ? dtEndUs : now) - dtStartUs;
                ulong held = dtHoldSum + (dtHolding ? now - dtHoldStart : 0);
                var sb = new StringBuilder();
                sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"state\": \"{0}\", \"exception\": {1}, \"duty_us\": {2}, \"period_us\": {3}, \"armed_at_us\": {4}",
                                dtState, dtExc, dtDutyUs, dtPeriodUs, dtArmedUs);
                if(dtTrig == "at") sb.AppendFormat(CultureInfo.InvariantCulture, ", \"at_us\": {0}", dtAtUs);
                else sb.AppendFormat(CultureInfo.InvariantCulture, ", \"on_hp\": {0}, \"delay_us\": {1}, \"hp_seen\": {2}", dtHpN, dtDelayUs, dtHpSeen);
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"end\": \"{0}\", \"end_arg_us\": {1}, \"start_t_us\": {2}, \"end_due_us\": {3}, \"end_t_us\": {4}, \"end_by\": {5}",
                                dtRel, dtRel == "none" ? "null" : dtRelArg.ToString(CultureInfo.InvariantCulture), Num(dtStartUs), Num(dtEndDueUs), Num(dtEndUs),
                                dtEndBy == null ? "null" : "\"" + dtEndBy + "\"");
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"handler\": {0}, \"missed_reason\": {1}",
                                dtHandler == 0 ? "null" : "\"0x" + dtHandler.ToString("X8", CultureInfo.InvariantCulture) + "\"",
                                dtMissReason == null ? "null" : "\"" + dtMissReason.Replace("\"", "'") + "\"");
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"window_us\": {0}, \"periods\": {1}, \"holds\": {2}, \"holding\": {3}",
                                win, dtPeriodUs == 0 ? 0 : win / dtPeriodUs, dtHolds, dtHolding ? "true" : "false");
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"hold_us_min\": {0}, \"hold_us_max\": {1}, \"hold_us_mean\": {2}, \"held_share\": {3}",
                                dtHolds == 0 ? "null" : dtHoldMin.ToString(CultureInfo.InvariantCulture), dtHolds == 0 ? "null" : dtHoldMax.ToString(CultureInfo.InvariantCulture),
                                dtHolds == 0 ? "null" : ((double)dtHoldSum / dtHolds).ToString("0.0", CultureInfo.InvariantCulture),
                                win == 0 ? "null" : ((double)held / win).ToString("0.0000", CultureInfo.InvariantCulture));
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"entries_unheld\": {0}, \"sample_us\": {1}, \"samples\": {2}, \"samples_exception\": {3}, \"samples_thread\": {4}, \"sampled_exception_share\": {5}, \"stub\": \"0x{6:X8}\"}}",
                                dtEntries, DutySampleUs, dtSamples, dtSamplesExc, dtSamplesThread,
                                dtSamples == 0 ? "null" : ((double)dtSamplesExc / dtSamples).ToString("0.0000", CultureInfo.InvariantCulture), DutyStub);
                return sb.ToString();
            }
        }

        private ulong[] FpgaCommandCounts()
        {
            IPeripheral g;
            if(!machine.TryGetByName("sysbus.gpioPortE", out g)) return null;
            var m = g.GetType().GetMethod("CommandCount");
            if(m == null) return null;
            var c = new ulong[256];
            try { for(int i = 0; i < 256; i++) c[i] = Convert.ToUInt64(m.Invoke(g, new object[] { i }), CultureInfo.InvariantCulture); }
            catch(Exception) { return null; }
            return c;
        }

        // an MCU reset: one arm, one stall
        private void StallAtReset()
        {
            string ev = null;
            lock(stallSync)
            {
                if(stState == "none" || stState == "missed" || stState == "fired") return;
                StallLog("MCU reset at {0} us in state {1}: {2}", NowUs(), stState, stState == "armed" ? "missed" : "fired");
                StallTimersOff();
                if(stState == "armed") { stState = "missed"; ev = "\"kind\": \"stall\", \"result\": \"missed\", \"by\": \"reset\""; }
                else
                {
                    stResetUs = NowUs();
                    if(stPb14Us != 0 && stFpgaEnd == null) stFpgaEnd = FpgaCommandCounts();
                    stState = "fired";
                    ev = "\"kind\": \"stall\", \"result\": \"fired\"";
                }
            }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        private static string Num(ulong v) { return v == 0 ? "null" : v.ToString(CultureInfo.InvariantCulture); }

        private string StallRecord()
        {
            lock(stallSync)
            {
                var sb = new StringBuilder();
                sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"state\": \"{0}\", \"mode\": \"{1}\", \"exception\": {2}, \"armed_at_us\": {3}",
                                stState, stMode, stExc < 0 ? "null" : stExc.ToString(CultureInfo.InvariantCulture), Num(stArmedUs));
                if(stTrig == "at") sb.AppendFormat(CultureInfo.InvariantCulture, ", \"at_us\": {0}", stAtUs);
                else sb.AppendFormat(CultureInfo.InvariantCulture, ", \"on_hp\": {0}, \"delay_us\": {1}, \"hp_seen\": {2}", stHpN, stDelayUs, stHpSeen);
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"within_us\": {0}, \"release\": \"{1}\", \"release_arg_us\": {2}", stWithinUs, stRel,
                                stRel == "none" ? "null" : stRelArg.ToString(CultureInfo.InvariantCulture));
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"sampling_from_us\": {0}, \"stall_t_us\": {1}, \"thread_pc\": {2}, \"stall_ipsr\": {3}",
                                Num(stSampleFromUs), Num(stStallUs), stThreadPc == 0 ? "null" : "\"0x" + stThreadPc.ToString("X8", CultureInfo.InvariantCulture) + "\"",
                                stStallUs == 0 ? "null" : stStallIpsr.ToString(CultureInfo.InvariantCulture));
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"last_hp_read_t_us\": {0}, \"release_due_us\": {1}, \"release_t_us\": {2}, \"pb14_low_t_us\": {3}, \"reset_t_us\": {4}",
                                Num(stStallUs != 0 || stSampleFromUs != 0 ? stHpBeforeS : stLastHpUs), Num(stReleaseDueUs), Num(stReleaseUs), Num(stPb14Us), Num(stResetUs));
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"sample_us\": {0}, \"samples_during\": {1}, \"handler_samples_during\": {2}", StallSampleUs, stSamples, stHandlerSamples);
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"release_tries\": {0}, \"release_path\": {1}", stRelTries, stRelPath == null ? "null" : "\"" + stRelPath + "\"");
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"after_release\": [{0}], \"release_rewrites\": {1}", string.Join(", ", stPost), stRewrites);
                var end = stFpgaEnd ?? (stFpgaBase != null ? FpgaCommandCounts() : null);
                if(stFpgaBase != null && end != null)
                {
                    var parts = new List<string>();
                    for(int i = 0; i < 256; i++)
                        if(end[i] > stFpgaBase[i]) parts.Add(string.Format(CultureInfo.InvariantCulture, "\"0x{0:X2}\": {1}", i, end[i] - stFpgaBase[i]));
                    sb.AppendFormat(CultureInfo.InvariantCulture, ", \"fpga_cmds_after_pb14\": {{{0}}}, \"fpga_reads_after_pb14\": {1}",
                                    string.Join(", ", parts), end[4] - stFpgaBase[4]);
                }
                else sb.Append(", \"fpga_cmds_after_pb14\": null, \"fpga_reads_after_pb14\": null");
                sb.Append(", \"duty\": " + DutyRecord());
                sb.AppendFormat(CultureInfo.InvariantCulture, ", \"stub\": \"0x{0:X8}\"}}", StallLoop);
                return sb.ToString();
            }
        }

        private void WdtSnapshot()
        {
            var cpu = Core();
            if(cpu == null) return;
            string Hex(string s) { ulong x; return ulong.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out x) ? "\"0x" + x.ToString("X8") + "\"" : "null"; }
            ulong pc = (ulong)cpu.PC;
            string lr = RegJson(cpu, "LR"), sp = RegJson(cpu, "SP");
            ulong xpsr = 0;
            try { xpsr = Xpsr(cpu); } catch(Exception) { }
            var stack = new List<string>();
            var code = new List<string>();
            ulong spv;
            if(ulong.TryParse(sp, NumberStyles.Integer, CultureInfo.InvariantCulture, out spv))
                for(ulong a = spv; a < spv + 256; a += 4)
                {
                    uint w = machine.SystemBus.ReadDoubleWord(a);
                    stack.Add("\"0x" + w.ToString("X8") + "\"");
                    if((w & 1) == 1 && w >= 0x08000000u && w < 0x08100000u && code.Count < 16) code.Add("\"0x" + (w & ~1u).ToString("X8") + "\"");
                }
            if(wdtRingTimer != null) wdtRingTimer.Enabled = false;
            // the extra expiry state: EXTI CPU pending register 1 (0x58000088), the NVIC active bits (IABR0..7), the DRDY
            // count and rate since the pre-expiry moment, and the 100 us ring (null fields when the pre-expiry did not fire,
            // e.g. the fixture reset.wdt)
            uint pr1 = 0;
            var iabr = new List<string>();
            try
            {
                pr1 = machine.SystemBus.ReadDoubleWord(0x58000088UL);
                for(ulong k = 0; k < 8; k++) iabr.Add("\"0x" + machine.SystemBus.ReadDoubleWord(0xE000E300UL + 4 * k).ToString("X8") + "\"");
            }
            catch(Exception) { }
            long drdyNow = FpgaDrdyCount();
            ulong now = NowUs();
            string extra;
            lock(sync)
            {
                string drdy = wdtPreDrdy >= 0 && drdyNow >= 0 && now > wdtPreUs
                    ? string.Format(CultureInfo.InvariantCulture, "\"drdy_window_us\": {0}, \"drdy_in_window\": {1}, \"drdy_per_s\": {2}",
                                    now - wdtPreUs, drdyNow - wdtPreDrdy, (drdyNow - wdtPreDrdy) * 1000000L / (long)(now - wdtPreUs))
                    : "\"drdy_window_us\": null, \"drdy_in_window\": null, \"drdy_per_s\": null";
                extra = string.Format(CultureInfo.InvariantCulture,
                    ", \"exti_cpupr1\": \"0x{0:X8}\", \"nvic_active\": [{1}], \"drdy_count\": {2}, {3}, \"ring\": [{4}]",
                    pr1, string.Join(", ", iabr), drdyNow, drdy, string.Join(", ", wdtRing));
                wdtRing.Clear();
                wdtPreDrdy = -1;
            }
            string ev = null;
            lock(sync)
            {
                if(tracing)
                    ev = Event(string.Format(CultureInfo.InvariantCulture,
                        "\"kind\": \"wdt_snapshot\", \"pc\": \"0x{0:X8}\", \"lr\": {1}, \"sp\": {2}, \"xpsr\": \"0x{3:X8}\", \"ipsr\": {4}, " +
                        "\"stack\": [{5}], \"stack_code\": [{6}]",
                        pc, Hex(lr), Hex(sp), xpsr, xpsr & 0x1FF, string.Join(", ", stack), string.Join(", ", code)) + extra);
                if(ev != null) Send("ev " + ev);
            }
        }

        // since 2026-12-27 (fw-m4's rx WATCH log): also LR (hex, null if unreadable) and the FPGA model's last DRDY service
        // (svc_us: the image's last 0x04 command that served an edge, svc_edge_us: that edge; null before the first)
        private PropertyInfo exSvcProp, exSvcEdgeProp;
        private object exGpioe;
        private void ExtiDiagWatch(ulong ad, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth wd, ulong v, string evName = "watch_write")
        {
            var cpu = Core();
            string lr = "null";
            try
            {
                if(lrIndex == -2) { try { lrIndex = RegIndex(cpu, "LR"); } catch(Exception) { lrIndex = -1; } }
                if(cpu != null && lrIndex >= 0) lr = "\"0x" + (CpuRegister(cpu, lrIndex) & 0xFFFFFFFF).ToString("X8") + "\"";
            }
            catch(Exception) { }
            string svc = "null", svcEdge = "null";
            try
            {
                if(exGpioe == null)
                {
                    IPeripheral g;
                    if(machine.TryGetByName("sysbus.gpioPortE", out g))
                    { exGpioe = g; exSvcProp = g.GetType().GetProperty("LastServiceUs"); exSvcEdgeProp = g.GetType().GetProperty("LastServiceEdgeUs"); }
                }
                if(exSvcProp != null)
                {
                    double a = (double)exSvcProp.GetValue(exGpioe), e = (double)exSvcEdgeProp.GetValue(exGpioe);
                    if(a >= 0) svc = a.ToString("F1", CultureInfo.InvariantCulture);
                    if(e >= 0) svcEdge = e.ToString("F1", CultureInfo.InvariantCulture);
                }
            }
            catch(Exception) { }
            ExtiDiagLine("\"ev\": \"" + evName + "\", \"addr\": \"0x" + ad.ToString("X8") + "\", \"width\": \"" + wd + "\", \"v\": " + v
                + ", \"pc\": \"0x" + (cpu == null ? 0UL : (ulong)cpu.PC).ToString("X8") + "\", \"lr\": " + lr
                + ", \"svc_us\": " + svc + ", \"svc_edge_us\": " + svcEdge);
        }

        private void ExtiDiagWrite(ulong v)
        {
            ulong now = NowUs();
            int b = (int)((v >> 10) & 1);
            bool changed = b != exLast;
            exLast = b;
            // the whole word and the bits this write changed (2026-12-20, the coordinator for fw-m4: bit 13, the CH394
            // INT, beside bit 10); chg is the XOR with the word written before, all bits at the first write
            uint word = (uint)(v & 0xFFFFFFFFUL);
            uint chg = exLastWord < 0 ? 0xFFFFFFFFu : (word ^ (uint)exLastWord);
            exLastWord = word;
            if(exFile == null || now < exFrom || now > exTo) return;
            try { System.IO.File.AppendAllText(exFile, "{\"t_us\": " + now + ", \"ev\": \"exti10_mask\", \"v\": " + b + ", \"changed\": " + (changed ? "true" : "false")
                + ", \"imr\": \"0x" + word.ToString("X8") + "\", \"chg\": \"0x" + chg.ToString("X8") + "\"}\n"); }
            catch(Exception) { }
        }

        // a reset of the MCU while the emulator keeps running (watchdog, software)
        private int resetCount;     // MCU resets in this emulator process ("resets")

        // The software-reset request (2026-12-12, fw-m3's panic on the emu-keys build, through the coordinator): a
        // 32-bit write to the SCB's AIRCR (0xE000ED0C) with VECTKEY 0x05FA and SYSRESETREQ is caught by a bus
        // watchpoint; the core's PC, LR and SP at that store and the code-like words on the stack (Thumb addresses in
        // the main flash, the first 8 of the 64 words above SP) go into the next reset event of the hardware trace as
        // req_pc, req_lr, req_sp, stack_code. Re-installed at every boot (an MCU reset takes bus watchpoints away).
        private readonly List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>> srHooks =
            new List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>>();
        private string srLast;       // the captured request, for the next reset event (null: none)
        private const ulong Aircr = 0xE000ED0CUL;

        private void SrInstall()
        {
            SrRemove();
            Antmicro.Renode.Peripherals.Bus.BusHookDelegate h = (c, ad, wd, v) => SrWrite(v);
            machine.SystemBus.AddWatchpointHook(Aircr, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.DoubleWord,
                                               Antmicro.Renode.Peripherals.Bus.Access.Write, h);
            srHooks.Add(Tuple.Create(Aircr, h));
        }

        private void SrRemove()
        {
            foreach(var t in srHooks) { try { machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2); } catch(Exception) { } }
            srHooks.Clear();
        }

        private void SrWrite(ulong v)
        {
            if(((v >> 16) & 0xFFFF) != 0x05FA || (v & 4) == 0) return;
            try
            {
                var cpu = Core();
                ulong pc = (ulong)cpu.PC;
                string lr = RegJson(cpu, "LR"), sp = RegJson(cpu, "SP");
                var code = new List<string>();
                ulong spv;
                if(ulong.TryParse(sp, NumberStyles.Integer, CultureInfo.InvariantCulture, out spv))
                    for(ulong a = spv; a < spv + 256 && code.Count < 8; a += 4)
                    {
                        uint w = machine.SystemBus.ReadDoubleWord(a);
                        if((w & 1) == 1 && w >= 0x08000000u && w < 0x08100000u) code.Add("\"0x" + (w & ~1u).ToString("X8") + "\"");
                    }
                string Hex(string s) { ulong x; return ulong.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out x) ? "\"0x" + x.ToString("X8") + "\"" : "null"; }
                lock(sync)
                    srLast = string.Format(CultureInfo.InvariantCulture,
                        "\"req_pc\": \"0x{0:X8}\", \"req_lr\": {1}, \"req_sp\": {2}, \"stack_code\": [{3}], \"req_t_us\": {4}",
                        pc, Hex(lr), Hex(sp), string.Join(", ", code), NowUs());
            }
            catch(Exception e) { this.Log(LogLevel.Warning, "agent: software-reset capture: {0}", e.Message); }
        }

        private void OnMachineReset()
        {
            System.Threading.Interlocked.Increment(ref resetCount);
            FaultAtReset();
            StallAtReset();
            DutyAtReset();
            RcAtReset();
            PdfAtReset();
            string cause = "software";
            IPeripheral wd;
            if(machine.TryGetByName("sysbus.watchdog", out wd))
            {
                var pr = wd.GetType().GetProperty("LastResetCause");
                if(pr != null) cause = (string)pr.GetValue(wd);
            }
            string ev = null;
            lock(sync)
            {
                drivenLevel.Clear();
                string req = cause == "software" && srLast != null ? ", " + srLast : "";
                srLast = null;
                if(tracing) { ev = Event("\"kind\": \"reset\", \"cause\": \"" + cause + "\"" + req); lastState.Clear(); }
                if(ev != null) Send("ev " + ev);
            }
            // after the reset event: port shadows back to the reset values, boot hook re-armed
            try
            {
                for(int port = 0; port < 11; port++)
                {
                    if(!shadow.ContainsKey(port)) continue;
                    ulong b = 0x58020000UL + 0x400UL * (ulong)port;
                    var v = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                         machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                    lock(sync) shadow[port] = v;
                }
                ArmBootHook();
                // ch394.silent counts MCU boots: the CH394 learns of each reset here
                IPeripheral ch;
                if(machine.TryGetByName("sysbus.spi6.ch394", out ch))
                {
                    var m = ch.GetType().GetMethod("McuBoot");
                    if(m != null) m.Invoke(ch, null);
                }
            }
            catch(Exception e) { this.Log(LogLevel.Warning, "agent: boot hook after reset: {0}", e.Message); }
        }

        // ---- cpu.fault (0075, way (a)): an undefined instruction at a chosen emulated time ----
        // At a time event (between translated blocks) the core's PC is set to a UDF kept in the
        // emulator's own stub memory (FaultStub, not a part of the chip), when the mode the bench asks
        // for runs: thread (IPSR 0), handler (IPSR not 0, or the one exception number given) or any.
        // Until then the mode is sampled every 10 us of emulated time, up to within_us. The core then
        // takes the fault as the chip does for an undefined instruction (HardFault with HFSR FORCED, or
        // UsageFault when the image enabled it); its first vector entry is recorded. The stacked PC
        // names the stub, not the image's code; registers and stack are the image's.
        public const uint FaultStub = 0x0FFF0000;
        private LimitTimer faultTimer;
        private readonly object faultSync = new object();
        private string faultState = "none";      // none, armed, injected, entered, missed, dropped
        private string faultMode = "any";
        private int faultExc = -1;
        private ulong faultAtUs, faultUntilUs, faultInjUs, faultInjPc, faultInjXpsr, faultSamples;
        // condition faultmask 1 (mode handler): a sample in the mode asked for injects only while FAULTMASK
        // is 1; faultHeld counts the samples in that mode held back by FAULTMASK 0
        private bool faultNeedFm;
        private int faultFmIndex = -1;           // the core's FAULTMASK register index, looked up at the arm
        private ulong faultHeld;
        // mode thread (2026-12-01, the coordinator's fair fixture): a thread-mode sample with FAULTMASK 1 does not
        // inject (a fault there cannot be taken: lockup, 0075 point 5's residual); sampling goes on until FAULTMASK
        // is 0, within within_us. faultHeldSet counts those samples, faultFirstHoldUs is the first one's time
        private ulong faultHeldSet, faultFirstHoldUs;
        private string faultEntry;               // JSON of the first vector entry after the injection
        private string faultInjMasks = "";       // FAULTMASK, BASEPRI, PRIMASK and the running priority at the injection
        public const uint FaultStubSize = 0x1000;
        // a UDF that does not trap (a fault the core cannot take: LOCKUP on the chip) runs on to the
        // branch-to-self after it: the core stays in the stub, the state becomes "lockup"
        public const ulong LockupCheckUs = 1000;
        public const ulong LockupPc = 0xEFFFFFFE;
        private readonly List<ulong> faultHooks = new List<ulong>();
        private int xpsrIndex = -1;

        private ulong CpuRegister(Antmicro.Renode.Peripherals.CPU.ICPU cpu, int index)
        {
            var v = cpu.GetType().GetMethod("GetRegister", new[] { typeof(int) }).Invoke(cpu, new object[] { index });
            return Convert.ToUInt64(v.GetType().GetProperty("RawValue").GetValue(v), CultureInfo.InvariantCulture);
        }

        private Antmicro.Renode.Peripherals.CPU.ICPU Core()
        {
            foreach(var c in machine.SystemBus.GetCPUs()) return c;
            return null;
        }

        private ulong Xpsr(Antmicro.Renode.Peripherals.CPU.ICPU cpu)
        {
            if(xpsrIndex < 0)
            {
                xpsrIndex = 25;                  // Renode's Cortex-M index, unless the core names it otherwise
                var regs = cpu.GetType().GetMethod("GetRegisters");
                if(regs != null)
                    foreach(var r in (System.Collections.IEnumerable)regs.Invoke(cpu, null))
                    {
                        var al = r.GetType().GetProperty("Aliases");
                        var names = al == null ? null : al.GetValue(r) as string[];
                        if(names != null && Array.Exists(names, n => string.Equals(n, "XPSR", StringComparison.OrdinalIgnoreCase)))
                            xpsrIndex = Convert.ToInt32(r.GetType().GetProperty("Index").GetValue(r), CultureInfo.InvariantCulture);
                    }
            }
            return CpuRegister(cpu, xpsrIndex);
        }

        private int RegIndex(Antmicro.Renode.Peripherals.CPU.ICPU cpu, string name)
        {
            var regs = cpu.GetType().GetMethod("GetRegisters");
            if(regs == null) return -1;
            foreach(var r in (System.Collections.IEnumerable)regs.Invoke(cpu, null))
            {
                var al = r.GetType().GetProperty("Aliases");
                var names = al == null ? null : al.GetValue(r) as string[];
                if(names != null && Array.Exists(names, n => string.Equals(n, name, StringComparison.OrdinalIgnoreCase)))
                    return Convert.ToInt32(r.GetType().GetProperty("Index").GetValue(r), CultureInfo.InvariantCulture);
            }
            return -1;
        }

        private string RegJson(Antmicro.Renode.Peripherals.CPU.ICPU cpu, string name)
        {
            int i = RegIndex(cpu, name);
            if(i < 0) return "null";
            try { return CpuRegister(cpu, i).ToString(CultureInfo.InvariantCulture); } catch(Exception) { return "null"; }
        }

        // the priority of the running exception (IPSR): NMI -2, HardFault -1, system handlers SHPR,
        // interrupts NVIC_IPR (the raw byte); thread mode null
        private string RunningPriority(ulong ipsr)
        {
            if(ipsr == 0) return "null";
            if(ipsr == 2) return "-2";
            if(ipsr == 3) return "-1";
            if(ipsr < 16) return machine.SystemBus.ReadByte(0xE000ED18 + (ipsr - 4)).ToString(CultureInfo.InvariantCulture);
            return machine.SystemBus.ReadByte(0xE000E400 + (ipsr - 16)).ToString(CultureInfo.InvariantCulture);
        }

        private string FaultCommand(string[] w)
        {
            if(w.Length >= 2 && w[1] == "read") return "ok " + FaultRecord();
            if(w.Length >= 2 && w[1] == "clear")
            {
                // cpu.fault {clear: true}: the state before it in the answer; after an injection it does not
                // undo the fault, it only stops a later sample
                string was;
                lock(faultSync) { was = faultState; if(faultTimer != null) faultTimer.Enabled = false; RemoveFaultHooks(); FaultExtOff(); faultState = "none"; }
                return "ok " + was;
            }
            if(w.Length >= 2 && (w[1] == "armw" || w[1] == "armn")) return FaultArmExt(w);
            if((w.Length != 6 && w.Length != 7) || w[1] != "arm") return "err usage: fault arm <at_us> <any|thread|handler> <exception|-1> <within_us> [faultmask1] | read | clear";
            bool needFm = w.Length == 7;
            if(needFm && w[6] != "faultmask1") return "err the condition word is faultmask1";
            ulong at = ulong.Parse(w[2], CultureInfo.InvariantCulture), within = ulong.Parse(w[5], CultureInfo.InvariantCulture);
            string mode = w[3];
            int exc = int.Parse(w[4], CultureInfo.InvariantCulture);
            if(mode != "any" && mode != "thread" && mode != "handler") return "err mode must be any, thread or handler";
            if(exc != -1 && (mode != "handler" || exc < 2 || exc > 16 + 162)) return "err exception: only with mode handler, 2 to 178";
            if(needFm && mode != "handler") return "err faultmask: only with mode handler";
            int fmIndex = needFm || mode == "thread" ? RegIndex(Core(), "FAULTMASK") : -1;
            if((needFm || mode == "thread") && fmIndex < 0) return "err faultmask: the core names no FAULTMASK register";
            if(PowerOff) return "err the supply is cut";
            string res = null;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try { lock(faultSync)
                {
                    // the whole stub: UDF #0, a branch-to-self (B .) right after the first, UDF everywhere else
                    var stub = new byte[FaultStubSize];
                    for(int o = 0; o < stub.Length; o += 2) { stub[o] = 0x00; stub[o + 1] = 0xDE; }
                    stub[2] = 0xFE; stub[3] = 0xE7;
                    machine.SystemBus.WriteBytes(stub, FaultStub);
                    ulong now = NowUs();
                    if(at < now) at = now;
                    RemoveFaultHooks();
                    FaultExtOff();
                    faultMode = mode; faultExc = exc; faultAtUs = at; faultUntilUs = at + within;
                    faultNeedFm = needFm; faultFmIndex = fmIndex; faultHeld = 0; faultHeldSet = 0; faultFirstHoldUs = 0;
                    faultInjUs = faultInjPc = faultInjXpsr = faultSamples = 0; faultEntry = null; faultInjMasks = ""; faultLockupPc = 0;
                    faultState = "armed";
                    // a new timer per arm, its limit the delay (a raised Limit of a descending LimitTimer
                    // is refused against its old value)
                    NewFaultTimer(at > now ? at - now : 1);
                    if(lockupTimer == null)
                    {
                        lockupTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpufault-lockup", LockupCheckUs,
                                                     direction: Direction.Descending, enabled: false,
                                                     workMode: WorkMode.OneShot, eventEnabled: true);
                        lockupTimer.LimitReached += OnLockupCheck;
                    }
                    lockupTimer.Enabled = false;
                    res = "ok " + at;
                } }
                catch(Exception e) { res = "err " + e.Message; }      // never out of the time source's thread
                done.Set();
            });
            done.Wait(30000);
            return res ?? "err not armed (no synced state within 30 s)";
        }

        // a new timer each time, its limit the delay (a raised Limit of a descending LimitTimer is refused
        // against its old value); under faultSync
        private void NewFaultTimer(ulong delta)
        {
            if(faultTimer != null) { faultTimer.Enabled = false; faultTimer.LimitReached -= OnFaultTime; }
            faultTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpufault", delta,
                                        direction: Direction.Descending, enabled: false,
                                        workMode: WorkMode.Periodic, eventEnabled: true);
            faultTimer.LimitReached += OnFaultTime;
            faultTimer.Enabled = true;
        }

        private LimitTimer lockupTimer;
        // LockupCheckUs after the injection with no vector entry: a core still in the stub is a lockup
        private void OnLockupCheck()
        {
            string ev = null;
            try
            {
                lock(faultSync)
                {
                    lockupTimer.Enabled = false;
                    if(faultState != "injected") return;
                    ulong pc0 = (ulong)Core().PC;
                    faultLockupPc = pc0;
                    this.Log(LogLevel.Info, "cpu.fault: no vector entry {0} us after the injection; PC 0x{1:X8}", LockupCheckUs, pc0);
                    // in the stub (the UDF ran on to the branch-to-self) or at 0xEFFFFFFE, the address the
                    // architecture gives a locked-up core (Armv7-M: LOCKUP), which Renode uses as well
                    if((pc0 >= FaultStub && pc0 < FaultStub + FaultStubSize) || pc0 == LockupPc)
                    {
                        RemoveFaultHooks();
                        faultState = "lockup";
                        ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"fault\", \"result\": \"lockup\", \"pc\": \"0x{0:X8}\"", pc0);
                    }
                }
            }
            catch(Exception e) { lock(faultSync) faultState = "error: " + e.Message.Replace("\"", "'"); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }
        private ulong faultLockupPc;

        private void OnFaultTime()
        {
            try { OnFaultTimeInner(); }
            catch(Exception e) { lock(faultSync) { faultState = "error: " + e.Message.Replace("\"", "'"); if(faultTimer != null) faultTimer.Enabled = false; } }
        }

        private void OnFaultTimeInner()
        {
            string ev = null;
            lock(faultSync)
            {
                if(faultState != "armed") { faultTimer.Enabled = false; return; }
                var cpu = Core();
                ulong now = NowUs();
                ulong x = Xpsr(cpu), ipsr = x & 0x1FF;
                faultSamples++;
                bool hit = faultMode == "any" || (faultMode == "thread" && ipsr == 0)
                           || (faultMode == "handler" && ipsr != 0 && (faultExc < 0 || (int)ipsr == faultExc));
                if(hit && faultNeedFm && CpuRegister(cpu, faultFmIndex) != 1) { hit = false; faultHeld++; }
                else if(hit && faultMode == "thread" && faultFmIndex >= 0 && CpuRegister(cpu, faultFmIndex) == 1)
                {
                    hit = false;
                    if(faultHeldSet++ == 0) faultFirstHoldUs = now;
                }
                if(!hit)
                {
                    if(now >= faultUntilUs) { faultTimer.Enabled = false; faultState = "missed"; ev = "\"kind\": \"fault\", \"result\": \"missed\"" + (faultHeldSet > 0 ? ", \"held_by_faultmask_set\": " + faultHeldSet : ""); }
                    else faultTimer.Limit = 10;
                }
                else
                {
                    faultTimer.Enabled = false;
                    faultInjUs = now; faultInjPc = (ulong)cpu.PC; faultInjXpsr = x;
                    faultInjMasks = string.Format(CultureInfo.InvariantCulture, ", \"faultmask\": {0}, \"basepri\": {1}, \"primask\": {2}, \"priority\": {3}",
                                                  RegJson(cpu, "FAULTMASK"), RegJson(cpu, "BASEPRI"), RegJson(cpu, "PRIMASK"), RunningPriority(ipsr));
                    ArmFaultHooks(cpu);
                    cpu.PC = FaultStub;
                    faultState = "injected";
                    lockupTimer.Value = LockupCheckUs;
                    lockupTimer.Enabled = true;
                    ev = string.Format(CultureInfo.InvariantCulture, "\"kind\": \"fault\", \"result\": \"injected\", \"pc\": \"0x{0:X8}\", \"ipsr\": {1}", faultInjPc, ipsr);
                }
            }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // the first entry of HardFault, MemManage, BusFault or UsageFault after the injection
        private void ArmFaultHooks(Antmicro.Renode.Peripherals.CPU.ICPU cpu)
        {
            var add = cpu.GetType().GetMethod("AddHook");
            if(add == null) return;
            uint vt = machine.SystemBus.ReadDoubleWord(0xE000ED08);
            var dt = add.GetParameters()[1].ParameterType;
            var mi = GetType().GetMethod("OnFaultEntry", BindingFlags.Instance | BindingFlags.NonPublic);
            for(uint v = 3; v <= 6; v++)
            {
                ulong h = machine.SystemBus.ReadDoubleWord(vt + 4 * v) & ~1u;
                if(h == 0 || faultHooks.Contains(h) || h == bootHookPc) continue;
                add.Invoke(cpu, new object[] { h, Delegate.CreateDelegate(dt, this, mi) });
                faultHooks.Add(h);
            }
        }

        private void RemoveFaultHooks()
        {
            var cpu = Core();
            var remove = cpu == null ? null : cpu.GetType().GetMethod("RemoveHooksAt");
            if(remove != null) foreach(var h in faultHooks) remove.Invoke(cpu, new object[] { h });
            faultHooks.Clear();
        }

        private void OnFaultEntry(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            try { OnFaultEntryInner(pc); }
            catch(Exception e) { lock(faultSync) { faultState = "error: " + e.Message.Replace("\"", "'"); } }
        }

        private void OnFaultEntryInner(ulong pc)
        {
            string ev = null;
            lock(faultSync)
            {
                if(faultState != "injected") return;
                var cpu = Core();
                ulong x = Xpsr(cpu), sp = CpuRegister(cpu, 13);
                uint spc = machine.SystemBus.ReadDoubleWord(sp + 24), sxpsr = machine.SystemBus.ReadDoubleWord(sp + 28);
                uint cfsr = machine.SystemBus.ReadDoubleWord(0xE000ED28), hfsr = machine.SystemBus.ReadDoubleWord(0xE000ED2C);
                faultEntry = string.Format(CultureInfo.InvariantCulture,
                    "{{\"t_us\": {0}, \"exception\": {1}, \"handler\": \"0x{2:X8}\", \"cfsr\": \"0x{3:X8}\", \"hfsr\": \"0x{4:X8}\", " +
                    "\"stacked_pc\": \"0x{5:X8}\", \"stacked_ipsr\": {6}}}", NowUs(), x & 0x1FF, pc, cfsr, hfsr, spc, sxpsr & 0x1FF);
                faultState = "entered";
                RemoveFaultHooks();
                ev = "\"kind\": \"fault_entry\", \"exception\": " + (x & 0x1FF);
            }
            lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        private string FaultRecord()
        {
            lock(faultSync)
            {
                var sb = new StringBuilder();
                sb.AppendFormat(CultureInfo.InvariantCulture, "{{\"state\": \"{0}\", \"mode\": \"{1}\", \"exception\": {2}, \"at_us\": {3}, \"until_us\": {4}, \"samples\": {5}",
                                faultState, faultMode, faultExc < 0 ? "null" : faultExc.ToString(CultureInfo.InvariantCulture), faultAtUs, faultUntilUs, faultSamples);
                if(faultNeedFm) sb.AppendFormat(CultureInfo.InvariantCulture, ", \"faultmask\": 1, \"held_by_faultmask\": {0}", faultHeld);
                if(faultMode == "thread")
                    sb.AppendFormat(CultureInfo.InvariantCulture, ", \"held_by_faultmask_set\": {0}, \"waited_for_faultmask_us\": {1}", faultHeldSet,
                                    faultHeldSet == 0 ? 0 : ((faultInjUs != 0 ? faultInjUs : faultUntilUs) - faultFirstHoldUs));
                if(faultInjUs != 0 || faultState == "injected" || faultState == "entered" || faultState == "lockup")
                    sb.AppendFormat(CultureInfo.InvariantCulture, ", \"injected\": {{\"t_us\": {0}, \"pc\": \"0x{1:X8}\", \"ipsr\": {2}, \"stub\": \"0x{3:X8}\"{4}}}",
                                    faultInjUs, faultInjPc, faultInjXpsr & 0x1FF, FaultStub, faultInjMasks);
                if(faultLockupPc != 0) sb.AppendFormat(CultureInfo.InvariantCulture, ", \"no_entry_pc\": \"0x{0:X8}\"", faultLockupPc);
                if(faultOnWrite)
                    sb.AppendFormat(CultureInfo.InvariantCulture, ", \"on_write\": {{\"address\": \"0x{0:X8}\", \"size\": {1}, \"count\": {2}, \"when\": \"{3}\"}}, \"writes_seen\": {4}, \"store_pc\": {5}, \"pc_precise\": {6}",
                                    fwAddr, fwSize, fwCount, fwBefore ? "before" : "after", fwSeen,
                                    fwLastPc == 0 ? "null" : "\"0x" + fwLastPc.ToString("X8", CultureInfo.InvariantCulture) + "\"", fwCtxOk ? "true" : "false");
                if(faultNextBoot)
                    sb.AppendFormat(CultureInfo.InvariantCulture, ", \"next_boot\": true, \"in_us\": {0}, \"waiting_for_boot\": {1}, \"boot_t_us\": {2}",
                                    faultOnWrite ? "null" : faultInUs.ToString(CultureInfo.InvariantCulture), faultWaitBoot ? "true" : "false",
                                    faultBootUs == 0 ? "null" : faultBootUs.ToString(CultureInfo.InvariantCulture));
                if(faultNextBoot || faultOnWrite) sb.AppendFormat(CultureInfo.InvariantCulture, ", \"resets_kept\": {0}", faultResetsKept);
                sb.Append(", \"entry\": " + (faultEntry ?? "null") + "}");
                return sb.ToString();
            }
        }

        // ---- cpu.fault next_boot and on_write (2026-12-08, tb and fw-m4 for T-A3-62) ----
        // next_boot: the arm waits for the next MCU reset's boot event; in_us counts from it (again from each later
        // boot until the fault is taken). on_write: the fault comes at the count-th image write to [address,
        // address + size): one write is opened by a bus write touching the first byte and closed when its instruction
        // has completed (the next instruction's fetch); the other bytes of the same instruction or of following
        // instructions (two 32-bit halves) join it. when before: the bytes are read when the watch sees the opening
        // store (Renode calls a write watch before the access, then makes it), the store is undone at the next
        // instruction and the fault comes there, before any other instruction; when after: the fault comes at the
        // next instruction once every byte is written.
        private bool faultNextBoot, faultWaitBoot, faultOnWrite;
        private ulong faultInUs, faultWithinUs, faultBootUs, faultResetsKept;
        private ulong fwAddr, fwPendingPc, fwHookPc, fwLastPc, fwMask;
        private int fwSize, fwCount, fwSeen;
        private bool fwBefore, fwOpen, fwCtxOk;
        private object fwCtxWas;
        private byte[] fwOld;
        private Delegate fwHookDel;
        private readonly List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>> fwHooks = new List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>>();

        // under faultSync: ends what an ext arm installed and set
        private void FaultExtOff()
        {
            RemoveWatch();
            RemoveNextPcHook();
            SetCtx(false);
            faultNextBoot = faultWaitBoot = faultOnWrite = false;
            faultInUs = faultWithinUs = faultBootUs = faultResetsKept = 0;
            fwAddr = fwPendingPc = fwLastPc = fwMask = 0; fwSize = fwCount = fwSeen = 0; fwBefore = fwOpen = false; fwOld = null;
        }

        private void SetCtx(bool on)
        {
            var cpu = Core();
            var p = cpu == null ? null : cpu.GetType().GetProperty("UpdateContextOnLoadAndStore");
            if(p == null) { fwCtxOk = false; return; }
            if(on) { if(fwCtxWas == null) fwCtxWas = p.GetValue(cpu); p.SetValue(cpu, true); fwCtxOk = true; }
            else if(fwCtxWas != null) { p.SetValue(cpu, rcCtxOn ? true : fwCtxWas); fwCtxWas = null; }
        }

        private void InstallWatch()
        {
            RemoveWatch();
            var bus = machine.SystemBus;
            foreach(var width in new[] { Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Byte, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Word,
                                         Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.DoubleWord, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.QuadWord })
                for(int o = 0; o < fwSize; o++)
                {
                    ulong a = fwAddr + (ulong)o;
                    Antmicro.Renode.Peripherals.Bus.BusHookDelegate h = (c, ad, wd, v) => OnWatchWrite(ad, wd);
                    bus.AddWatchpointHook(a, width, Antmicro.Renode.Peripherals.Bus.Access.Write, h);
                    fwHooks.Add(Tuple.Create(a, h));
                }
        }

        private void RemoveWatch()
        {
            foreach(var t in fwHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2);
            fwHooks.Clear();
        }

        private void NextPcHook(ulong pc)
        {
            var cpu = Core();
            var add = cpu.GetType().GetMethod("AddHook");
            if(add == null) return;
            RemoveNextPcHook();
            // Thumb: a first halfword with bits 15..11 of 0b11101, 0b11110 or 0b11111 starts a 32-bit instruction
            int len = (machine.SystemBus.ReadWord(pc) >> 11) >= 0x1D ? 4 : 2;
            if(fwHookDel == null)
                fwHookDel = Delegate.CreateDelegate(add.GetParameters()[1].ParameterType, this,
                                                    GetType().GetMethod("OnNextPc", BindingFlags.Instance | BindingFlags.NonPublic));
            fwPendingPc = pc; fwHookPc = pc + (ulong)len;
            add.Invoke(cpu, new object[] { fwHookPc, fwHookDel });
        }

        private void RemoveNextPcHook()
        {
            if(fwHookPc == 0 || fwHookDel == null) { fwHookPc = 0; return; }
            var cpu = Core();
            var rm = cpu == null ? null : cpu.GetType().GetMethod("RemoveHook", new[] { typeof(ulong), fwHookDel.GetType() });
            if(rm != null) rm.Invoke(cpu, new object[] { fwHookPc, fwHookDel });
            fwHookPc = 0;
        }

        private void OnWatchWrite(ulong a, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth wd)
        {
            string ev = null;
            try
            {
                lock(faultSync)
                {
                    if(faultState != "armed" || !faultOnWrite || faultWaitBoot || a < fwAddr || a >= fwAddr + (ulong)fwSize) return;
                    var cpu = Core();
                    ulong pc = (ulong)cpu.PC;
                    int n = (int)wd, lo = (int)(a - fwAddr);
                    ulong full = (1UL << fwSize) - 1;
                    ulong m = (((n >= 8 ? 0xFFUL : ((1UL << n) - 1))) << lo) & full;
                    // the same instruction again (Renode retries a store after its watchpoint) or its other bytes
                    if(fwPendingPc != 0 && pc == fwPendingPc) { if(fwOpen) fwMask |= m; return; }
                    if((m & 1) != 0)
                    {
                        fwOpen = true; fwMask = m; fwSeen++; fwLastPc = pc;
                        // when before: the bytes as they are now (the watch runs before the access); the store is
                        // undone at the next instruction, before the fault
                        if(fwSeen == fwCount && fwBefore) fwOld = machine.SystemBus.ReadBytes(fwAddr, fwSize);
                        NextPcHook(pc);
                    }
                    else if(fwOpen) { fwMask |= m; NextPcHook(pc); }
                }
            }
            catch(Exception e) { lock(faultSync) faultState = "error: " + e.Message.Replace("\"", "'"); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        private void OnNextPc(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            string ev = null;
            try
            {
                lock(faultSync)
                {
                    RemoveNextPcHook();
                    fwPendingPc = 0;
                    if(faultState != "armed" || !faultOnWrite || !fwOpen) return;
                    if(fwOld != null)
                    {
                        // when before: the opening store undone (a bus write from here passes no watch), then the fault
                        machine.SystemBus.WriteBytes(fwOld, fwAddr);
                        fwOld = null;
                        ev = InjectWatch(Core(), "before");
                        return;
                    }
                    if(fwMask != (1UL << fwSize) - 1) return;          // a part of the write still to come
                    fwOpen = false;
                    if(fwSeen == fwCount && !fwBefore) ev = InjectWatch(Core(), "after");
                }
            }
            catch(Exception e) { lock(faultSync) faultState = "error: " + e.Message.Replace("\"", "'"); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // under faultSync: the injection as OnFaultTimeInner's, at the write
        private string InjectWatch(Antmicro.Renode.Peripherals.CPU.ICPU cpu, string when)
        {
            ulong now = NowUs(), x = Xpsr(cpu), ipsr = x & 0x1FF;
            faultSamples++;
            faultInjUs = now; faultInjPc = (ulong)cpu.PC; faultInjXpsr = x;
            faultInjMasks = string.Format(CultureInfo.InvariantCulture, ", \"faultmask\": {0}, \"basepri\": {1}, \"primask\": {2}, \"priority\": {3}",
                                          RegJson(cpu, "FAULTMASK"), RegJson(cpu, "BASEPRI"), RegJson(cpu, "PRIMASK"), RunningPriority(ipsr));
            // never from inside a write watch: Renode is then still going over that address's watch list
            RemoveWatch();
            RemoveNextPcHook();
            SetCtx(false);
            ArmFaultHooks(cpu);
            cpu.PC = FaultStub;
            faultState = "injected";
            if(lockupTimer != null) { lockupTimer.Value = LockupCheckUs; lockupTimer.Enabled = true; }
            return string.Format(CultureInfo.InvariantCulture, "\"kind\": \"fault\", \"result\": \"injected\", \"pc\": \"0x{0:X8}\", \"ipsr\": {1}, \"on_write\": \"{2}\", \"address\": \"0x{3:X8}\"",
                                 faultInjPc, ipsr, when, fwAddr);
        }

        // the boot event (OnBootFetch): an ext arm goes on from this boot
        private void FaultOnBoot()
        {
            try
            {
                lock(faultSync)
                {
                    if(faultState != "armed" || !(faultNextBoot || faultOnWrite)) return;
                    if(faultOnWrite) { InstallWatch(); SetCtx(true); }   // again: the reset may have cleared the bus hooks
                    if(!faultNextBoot || !faultWaitBoot) return;
                    faultWaitBoot = false;
                    faultBootUs = NowUs();
                    if(faultOnWrite) { fwSeen = 0; fwOpen = false; fwPendingPc = 0; fwMask = 0; return; }
                    faultAtUs = faultBootUs + faultInUs; faultUntilUs = faultAtUs + faultWithinUs;
                    NewFaultTimer(faultInUs > 0 ? faultInUs : 1);
                }
            }
            catch(Exception e) { lock(faultSync) faultState = "error: " + e.Message.Replace("\"", "'"); }
        }

        // fault armw <address> <size 1..8> <count> <before|after> <next_boot 0|1>
        // fault armn <in_us> <any|thread|handler> <exception|-1> <within_us> [faultmask1]
        private string FaultArmExt(string[] w)
        {
            bool isW = w[1] == "armw";
            ulong addr = 0, inUs = 0, within = 0; int size = 0, count = 0, exc = -1; bool before = false, nb = true, needFm = false;
            string mode = "any";
            int fmIndex = -1;
            try
            {
                if(isW)
                {
                    if(w.Length != 7) return "err usage: fault armw <address> <size> <count> <before|after> <0|1>";
                    addr = Convert.ToUInt64(w[2], 16); size = int.Parse(w[3], CultureInfo.InvariantCulture); count = int.Parse(w[4], CultureInfo.InvariantCulture);
                    if(w[5] != "before" && w[5] != "after") return "err when must be before or after";
                    before = w[5] == "before"; nb = w[6] == "1";
                    if(size < 1 || size > 8) return "err size must be 1 to 8";
                    if(count < 1) return "err count must be a positive integer";
                }
                else
                {
                    if(w.Length != 6 && w.Length != 7) return "err usage: fault armn <in_us> <any|thread|handler> <exception|-1> <within_us> [faultmask1]";
                    needFm = w.Length == 7;
                    if(needFm && w[6] != "faultmask1") return "err the condition word is faultmask1";
                    inUs = ulong.Parse(w[2], CultureInfo.InvariantCulture); mode = w[3]; exc = int.Parse(w[4], CultureInfo.InvariantCulture);
                    within = ulong.Parse(w[5], CultureInfo.InvariantCulture);
                    if(mode != "any" && mode != "thread" && mode != "handler") return "err mode must be any, thread or handler";
                    if(exc != -1 && (mode != "handler" || exc < 2 || exc > 16 + 162)) return "err exception: only with mode handler, 2 to 178";
                    if(needFm && mode != "handler") return "err faultmask: only with mode handler";
                    fmIndex = needFm || mode == "thread" ? RegIndex(Core(), "FAULTMASK") : -1;
                    if((needFm || mode == "thread") && fmIndex < 0) return "err faultmask: the core names no FAULTMASK register";
                }
            }
            catch(Exception e) { return "err " + e.Message; }
            if(PowerOff) return "err the supply is cut";
            string res = null;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try { lock(faultSync)
                {
                    var stub = new byte[FaultStubSize];
                    for(int o = 0; o < stub.Length; o += 2) { stub[o] = 0x00; stub[o + 1] = 0xDE; }
                    stub[2] = 0xFE; stub[3] = 0xE7;
                    machine.SystemBus.WriteBytes(stub, FaultStub);
                    if(faultTimer != null) faultTimer.Enabled = false;
                    RemoveFaultHooks();
                    FaultExtOff();
                    faultMode = mode; faultExc = exc; faultAtUs = 0; faultUntilUs = 0;
                    faultNeedFm = needFm; faultFmIndex = fmIndex; faultHeld = 0; faultHeldSet = 0; faultFirstHoldUs = 0;
                    faultInjUs = faultInjPc = faultInjXpsr = faultSamples = 0; faultEntry = null; faultInjMasks = ""; faultLockupPc = 0;
                    faultNextBoot = nb; faultWaitBoot = nb; faultOnWrite = isW; faultInUs = inUs; faultWithinUs = within;
                    fwAddr = addr; fwSize = size; fwCount = count; fwBefore = before;
                    if(lockupTimer == null)
                    {
                        lockupTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cpufault-lockup", LockupCheckUs,
                                                     direction: Direction.Descending, enabled: false,
                                                     workMode: WorkMode.OneShot, eventEnabled: true);
                        lockupTimer.LimitReached += OnLockupCheck;
                    }
                    lockupTimer.Enabled = false;
                    faultState = "armed";
                    // on_write without next_boot watches from now; with it, from the next boot (FaultOnBoot)
                    if(isW) { InstallWatch(); SetCtx(true); }
                    res = "ok " + NowUs();
                } }
                catch(Exception e) { res = "err " + e.Message; }
                done.Set();
            });
            done.Wait(30000);
            return res ?? "err not armed (no synced state within 30 s)";
        }

        // ---- ram.cut (2026-12-08, tb for T-A3-62; shape agreed with tb) ----
        // An MCU reset that keeps RAM (the watchdog's, as reset.wdt, or with reset software the one a commanded software
        // reset gives) at the after_writes-th image store into [from, to):
        // drop false: once that store has completed (its instruction done, the bytes in RAM: the emulator has no cache
        // or write buffer in front of RAM); drop true: the range is read when the watch sees the store (before the
        // access) and put back when its instruction has completed, before the core halts: it never stays in RAM. One store instruction is one write (an STRD once); the
        // core is halted from the cut until the reset. Kept over MCU resets until it fires; a power cycle ends it.
        private readonly object rcSync = new object();
        private string rcState = "none";        // none, armed, fired, dropped
        private ulong rcFrom, rcTo, rcPendingPc, rcHookPc, rcFiredUs, rcLastAddr, rcLastValue, rcLastPc;
        private int rcAfter, rcSeen, rcLastSize, rcResetsKept;
        private bool rcDrop, rcLastMade, rcHalted, rcCtxOn, rcSoftware;
        // the stores into the range since the arm, in order, at most 64: n, pc, address, size, t_us (tb, 2026-12-08)
        private readonly List<ulong[]> rcStores = new List<ulong[]>();
        private object rcCtxWas;
        private byte[] rcOld;
        private ulong rcOldAddr;
        private Delegate rcHookDel;
        private readonly List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>> rcHooks = new List<Tuple<ulong, Antmicro.Renode.Peripherals.Bus.BusHookDelegate>>();

        private void RcCtx(bool on)
        {
            var cpu = Core();
            var p = cpu == null ? null : cpu.GetType().GetProperty("UpdateContextOnLoadAndStore");
            if(p == null) return;
            if(on) { if(rcCtxWas == null) rcCtxWas = p.GetValue(cpu); p.SetValue(cpu, true); rcCtxOn = true; }
            else if(rcCtxWas != null) { p.SetValue(cpu, faultOnWrite && fwCtxWas != null ? true : rcCtxWas); rcCtxWas = null; rcCtxOn = false; }
        }

        private void RcInstall()
        {
            RcRemove();
            var bus = machine.SystemBus;
            var widths = new[] { Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Byte, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Word,
                                 Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.DoubleWord, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.QuadWord };
            foreach(var width in widths)
            {
                ulong step = (ulong)(int)width;
                for(ulong a = rcFrom; a < rcTo; a++)
                {
                    if(a % step != 0 && width != Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth.Byte) continue;
                    Antmicro.Renode.Peripherals.Bus.BusHookDelegate h = (c, ad, wd, v) => RcWrite(ad, wd, v);
                    bus.AddWatchpointHook(a, width, Antmicro.Renode.Peripherals.Bus.Access.Write, h);
                    rcHooks.Add(Tuple.Create(a, h));
                }
            }
        }

        private void RcRemove()
        {
            foreach(var t in rcHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2);
            rcHooks.Clear();
        }

        private void RcRemoveHook()
        {
            if(rcHookPc == 0 || rcHookDel == null) { rcHookPc = 0; return; }
            var cpu = Core();
            var rm = cpu == null ? null : cpu.GetType().GetMethod("RemoveHook", new[] { typeof(ulong), rcHookDel.GetType() });
            if(rm != null) rm.Invoke(cpu, new object[] { rcHookPc, rcHookDel });
            rcHookPc = 0;
        }

        private void RcWrite(ulong a, Antmicro.Renode.Peripherals.Bus.SysbusAccessWidth wd, ulong v)
        {
            string ev = null;
            try
            {
                lock(rcSync)
                {
                    if(rcState != "armed" || a < rcFrom || a >= rcTo) return;
                    var cpu = Core();
                    ulong pc = (ulong)cpu.PC;
                    if(rcPendingPc != 0 && pc == rcPendingPc)
                    {
                        // the same store again (Renode's retry) or its other half (an STRD reaches the bus as two
                        // 32-bit accesses): last_write covers both
                        if(a >= rcLastAddr) rcLastSize = Math.Max(rcLastSize, (int)(a - rcLastAddr) + (int)wd);
                        if(rcStores.Count > 0 && rcStores[rcStores.Count - 1][0] == (ulong)rcSeen) rcStores[rcStores.Count - 1][3] = (ulong)rcLastSize;
                        return;
                    }
                    rcSeen++;
                    rcLastAddr = a; rcLastSize = (int)wd; rcLastValue = v; rcLastPc = pc;
                    if(rcStores.Count < 64) rcStores.Add(new ulong[] { (ulong)rcSeen, pc, a, (ulong)(int)wd, NowUs() });
                    // drop: the bytes this store covers as they are now (the watch runs before the access); put back
                    // at the next instruction, before the core halts, so the store never reaches the kept RAM
                    // (the whole range: the store's other half, if any, comes after this watch call)
                    if(rcSeen == rcAfter && rcDrop) { rcOld = machine.SystemBus.ReadBytes(rcFrom, (int)(rcTo - rcFrom)); rcOldAddr = rcFrom; }
                    RcNextPc(pc);
                }
            }
            catch(Exception e) { lock(rcSync) rcState = "error: " + e.Message.Replace("\"", "'"); }
            finally { if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); } }
        }

        private void RcNextPc(ulong pc)
        {
            var cpu = Core();
            var add = cpu.GetType().GetMethod("AddHook");
            if(add == null) return;
            RcRemoveHook();
            int len = (machine.SystemBus.ReadWord(pc) >> 11) >= 0x1D ? 4 : 2;
            if(rcHookDel == null)
                rcHookDel = Delegate.CreateDelegate(add.GetParameters()[1].ParameterType, this,
                                                    GetType().GetMethod("RcOnNextPc", BindingFlags.Instance | BindingFlags.NonPublic));
            rcPendingPc = pc; rcHookPc = pc + (ulong)len;
            add.Invoke(cpu, new object[] { rcHookPc, rcHookDel });
        }

        private void RcOnNextPc(Antmicro.Renode.Peripherals.CPU.ICpuSupportingGdb c, ulong pc)
        {
            string ev = null;
            try
            {
                lock(rcSync)
                {
                    RcRemoveHook();
                    rcPendingPc = 0;
                    if(rcState != "armed" || rcSeen < rcAfter) return;
                    // the store has completed: its bytes are in RAM (drop: put back as they were)
                    if(rcOld != null) { machine.SystemBus.WriteBytes(rcOld, rcOldAddr); rcOld = null; rcLastMade = false; }
                    else rcLastMade = true;
                    Core().IsHalted = true;
                    ev = RcFire();
                }
            }
            catch(Exception e) { lock(rcSync) rcState = "error: " + e.Message.Replace("\"", "'"); }
            if(ev != null) lock(sync) { if(tracing) Send("ev " + Event(ev)); }
        }

        // under rcSync, the core halted: the reset at the next synced state
        private string RcFire()
        {
            rcState = "fired"; rcFiredUs = NowUs(); rcHalted = true;
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                bool sw;
                lock(rcSync) { RcRemove(); RcRemoveHook(); RcCtx(false); sw = rcSoftware; }
                // software: the reset a commanded reset gives (the reset flags: software); else the watchdog's
                if(sw) machine.RequestReset(); else WatchdogReset();
            });
            return string.Format(CultureInfo.InvariantCulture, "\"kind\": \"ram_cut\", \"address\": \"0x{0:X8}\", \"size\": {1}, \"made\": {2}",
                                 rcLastAddr, rcLastSize, rcLastMade ? "true" : "false");
        }

        // OnMachineReset: the core the cut halted runs again; an armed cut is kept and watched again from the boot
        private void RcAtReset()
        {
            lock(rcSync)
            {
                if(rcHalted) { foreach(var cpu in machine.SystemBus.GetCPUs()) cpu.IsHalted = false; rcHalted = false; }
                RcRemoveHook();
                rcPendingPc = 0;
                if(rcState == "armed") rcResetsKept++;
            }
        }

        private void RcOnBoot()
        {
            lock(rcSync) { if(rcState == "armed") { RcInstall(); RcCtx(true); } }
        }

        private string RcRecord()
        {
            lock(rcSync)
            {
                var st = new StringBuilder("[");
                for(int i = 0; i < rcStores.Count; i++)
                    st.AppendFormat(CultureInfo.InvariantCulture, "{0}{{\"n\": {1}, \"pc\": \"0x{2:X8}\", \"address\": \"0x{3:X8}\", \"size\": {4}, \"t_us\": {5}}}",
                                    i == 0 ? "" : ", ", rcStores[i][0], rcStores[i][1], rcStores[i][2], rcStores[i][3], rcStores[i][4]);
                st.Append("]");
                return string.Format(CultureInfo.InvariantCulture,
                    "{{\"state\": \"{0}\", \"from\": \"0x{1:X8}\", \"to\": \"0x{2:X8}\", \"after_writes\": {3}, \"drop\": {4}, \"reset\": \"{9}\", \"writes_seen\": {5}, \"fired_at_us\": {6}, \"resets_kept\": {7}, \"last_write\": {8}, \"stores\": {10}}}",
                    rcState, rcFrom, rcTo, rcAfter, rcDrop ? "true" : "false", rcSeen, rcState == "fired" ? rcFiredUs.ToString(CultureInfo.InvariantCulture) : "null",
                    rcResetsKept, rcSeen == 0 ? "null" : string.Format(CultureInfo.InvariantCulture,
                        "{{\"address\": \"0x{0:X8}\", \"size\": {1}, \"value\": \"0x{2:X}\", \"pc\": \"0x{3:X8}\", \"made\": {4}}}",
                        rcLastAddr, rcLastSize, rcLastValue, rcLastPc, rcState == "fired" ? (rcLastMade ? "true" : "false") : "true"),
                    rcSoftware ? "software" : "watchdog", st.ToString());
            }
        }

        // ---- pa_dac.fail (2026-12-08, tb's shape for T-A3-79, spec 05dcf2b; fw-m3's driver answer) ----
        // An armed channel's next SPI2 word fails: at the image's first byte of a word for that channel (the channel is
        // known only from that byte), SPI2's status shows MODF (mode fault) from the next status read on, the rest of
        // the word does not reach the DAC (SPI2 shut until MODF ends: the image clears the flag, turns SPI2 off, or the
        // MCU resets) and the word is never latched, even if the latch line pulses (latch_pulsed). when "key": the
        // first such word after the next key 1 (key.log's key); "next": the next such word. One firing per arm; an
        // unfired arm is kept over an MCU reset; a power cycle ends it (the fields as built: state cleared).
        private int pdfMode;                 // 0 not armed, 1 key, 2 next
        private int pdfChannel = 1;
        private bool pdfKeySeen, pdfModf, pdfLatchPulsed, pdfHooked;
        private string pdfState = "cleared";
        private long pdfFiredUs = -1, pdfArmedUs = -1;
        private string pdfWrite = "null";

        private static int PdfReverse4(int v)
        {
            return ((v & 1) << 3) | ((v & 2) << 1) | ((v & 4) >> 1) | ((v & 8) >> 3);
        }

        private object PaPlant() { IPeripheral p; return machine.TryGetByName("sysbus.spi2.pa", out p) ? p : null; }

        private void PdfPlant(string method, bool on)
        {
            var pa = PaPlant();
            var mi = pa == null ? null : pa.GetType().GetMethod(method);
            if(mi != null) mi.Invoke(pa, new object[] { on });
        }

        // SPI2's status read shows MODF while it is set; a write of the flag's clear bit, or of the enable bit 0, ends it
        // (RM0468: SPI_CR1 0x00 SPE bit 0, SPI_SR 0x14 MODF bit 9, SPI_IFCR 0x18 MODFC bit 9)
        private bool PdfHook()
        {
            if(pdfHooked) return true;
            IPeripheral spi;
            if(!machine.TryGetByName("sysbus.spi2", out spi)) return false;
            var bp = spi as Antmicro.Renode.Peripherals.Bus.IBusPeripheral;
            if(bp == null) return false;
            machine.SystemBus.SetHookAfterPeripheralRead<uint>(bp, (value, offset) => (offset == 0x14 && pdfModf) ? value | 0x200u : value);
            machine.SystemBus.SetHookBeforePeripheralWrite<uint>(bp, (value, offset) =>
            {
                if(pdfModf && ((offset == 0x18 && (value & 0x200u) != 0) || (offset == 0x00 && (value & 1u) == 0))) PdfModfOff();
                return value;
            });
            pdfHooked = true;
            return true;
        }

        private void PdfModfOff()
        {
            pdfModf = false;
            PdfPlant("SetSpiBlocked", false);
        }

        // the PA plant (CPU thread), at the first byte of a word: true when the arm fires on it
        public bool PaDacFirstByte(int raw)
        {
            ulong t;
            int ch = PdfReverse4((raw >> 2) & 0xF);
            lock(sync)
            {
                if(pdfMode == 0 || ch != pdfChannel || (pdfMode == 1 && !pdfKeySeen)) return false;
                t = NowUs();
                pdfMode = 0; pdfKeySeen = false; pdfState = "fired"; pdfFiredUs = (long)t; pdfModf = true; pdfLatchPulsed = false;
                // only the word's first byte went in: bits 9..8 of the value, not the value (null); raw that byte
                pdfWrite = "{\"channel\": " + ch + ", \"value\": null, \"raw\": \"" + (raw & 0xFF).ToString("X2") + "\", \"t_us\": " + t + "}";
            }
            this.Log(LogLevel.Info, "pa_dac.fail: fired on channel {0} (byte 0x{1:X2}) at {2} us: MODF set", ch, raw & 0xFF, t);
            ExternalEvent("\"kind\": \"pa_dac_fail\", \"channel\": " + ch + ", \"value\": null, \"raw\": \"" + (raw & 0xFF).ToString("X2") + "\"", false);
            return true;
        }

        // the PA plant (CPU thread): the latch line pulsed for the failed word (not latched)
        public void PaDacFailLatch()
        {
            lock(sync) { if(pdfState == "fired") pdfLatchPulsed = true; }
            this.Log(LogLevel.Info, "pa_dac.fail: the latch line pulsed for the failed word (not latched)");
        }

        // CPU thread: key.log's key rising
        private void PdfKey()
        {
            if(pdfMode == 1) pdfKeySeen = true;
        }

        private void PdfAtReset()
        {
            lock(sync) { pdfModf = false; pdfKeySeen = false; }
            PdfPlant("SetSpiBlocked", false);
            if(pdfMode != 0) PdfPlant("SetFailWatch", true);     // the plant's own reset keeps it; said again
        }

        private string PdfRecord()
        {
            return "{\"state\": \"" + pdfState + "\", \"when\": " + (pdfMode == 1 ? "\"key\"" : pdfMode == 2 ? "\"next\"" : "null")
                + ", \"channel\": " + pdfChannel + ", \"armed_at_us\": " + (pdfArmedUs < 0 ? "null" : pdfArmedUs.ToString())
                + ", \"fired_at_us\": " + (pdfFiredUs < 0 ? "null" : pdfFiredUs.ToString()) + ", \"write\": " + pdfWrite
                + ", \"latch_pulsed\": " + (pdfState == "fired" ? (pdfLatchPulsed ? "true" : "false") : "null")
                + ", \"modf\": " + (pdfModf ? "true" : "false") + "}";
        }

        // padacfail arm <key|next> <channel 1..8> | read | clear
        private string PaDacFailCommand(string[] w)
        {
            if(PaPlant() == null) return "err no PA DAC model";
            if(w.Length == 2 && w[1] == "read") { lock(sync) return "ok " + PdfRecord(); }
            if(w.Length == 2 && w[1] == "clear")
            {
                string was;
                lock(sync) { was = pdfState; pdfMode = 0; pdfKeySeen = false; pdfModf = false; pdfState = "cleared"; }
                PdfPlant("SetFailWatch", false);
                PdfPlant("SetSpiBlocked", false);
                this.Log(LogLevel.Info, "pa_dac.fail: cleared (was {0})", was);
                return "ok " + was;
            }
            int ch;
            if(w.Length != 4 || w[1] != "arm" || (w[2] != "key" && w[2] != "next")
               || !int.TryParse(w[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out ch) || ch < 1 || ch > 8)
                return "err usage: padacfail arm <key|next> <channel 1..8> | read | clear";
            if(PowerOff) return "err the supply is cut";
            ulong t = 0;
            bool hooked = false;
            var done = new ManualResetEventSlim(false);
            // in a synced state (as ram.cut): the bus hooks and the plant's watch set between two instructions
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try
                {
                    hooked = PdfHook();
                    if(hooked)
                    {
                        // when key: port A's shadow from the bus and its exact hooks, as key.log's start (the key needs
                        // chain A's latch and PA10 seen while key.log is off)
                        HookPorts();
                        ulong b = 0x58020000UL;
                        var v = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                             machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                        lock(sync)
                        {
                            if(!keyLogOn && !ducKeyOn) { shadow[0] = v; lastKey = KeyNow(); }
                            t = NowUs();
                            pdfMode = w[2] == "key" ? 1 : 2; pdfChannel = ch; pdfKeySeen = false; pdfState = "armed";
                            pdfArmedUs = (long)t; pdfFiredUs = -1; pdfWrite = "null"; pdfLatchPulsed = false;
                        }
                        PdfPlant("SetFailWatch", true);
                    }
                }
                finally { done.Set(); }
            });
            if(!done.Wait(30000)) return "err emulator not ready (no synced state in 30 s)";
            if(!hooked) return "err no SPI2";
            this.Log(LogLevel.Info, "pa_dac.fail: armed when {0} channel {1} at {2} us", w[2], ch, t);
            return "ok " + t;
        }

        // ---- rx.overrun and rx.late (2026-12-10, tb's T-B11-05 and T-B11-18): the CH394's and the FPGA model's own ----
        // rxoverrun <ms>: the DDC0 socket's TX_FSR 0 for ms; rxlate arm <count> <delay_us> | read | clear
        private string RxOverrunCommand(string[] w)
        {
            int ms;
            if(w.Length != 2 || !int.TryParse(w[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out ms))
                return "err usage: rxoverrun <ms>";
            var r = Call(Ch394(), "RxOverrun", ms);
            return r ?? "err no CH394";
        }

        // ---- duc.fifo (2026-12-19, the coordinator for tb's T-B10-58): the FPGA model's DUC FIFO (model assumptions in
        // G7250Gpioe and FIXTURES), fed by the image's TX I/Q writes, drained from the key latch. The key is key.log's
        // (chain A's latch with its key bit and PA10 low); while the FIFO runs, port A and chain A are watched as for
        // key.log. "ducfifo start <rate_ksps>" | "read" | "log <from>" | "stop" ----
        private volatile bool ducKeyOn;
        private void DucFpgaKey(bool keyed)
        {
            IPeripheral f;
            if(machine.TryGetByName("sysbus.gpioPortE", out f)) Call(f, "DucKey", keyed);
        }

        private string DucFifoCommand(string[] w)
        {
            IPeripheral f;
            if(!machine.TryGetByName("sysbus.gpioPortE", out f)) return "err no FPGA model";
            string act = w.Length > 1 ? w[1] : "";
            if(act == "read" && w.Length == 2) return Call(f, "DucRead") ?? "err no FPGA model";
            int from;
            if(act == "log" && w.Length == 3 && int.TryParse(w[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out from))
                return Call(f, "DucLogRead", from) ?? "err no FPGA model";
            if(act == "stop" && w.Length == 2)
            {
                ducKeyOn = false;
                return Call(f, "DucStop") ?? "err no FPGA model";
            }
            double rate;
            if(act != "start" || w.Length != 3 || !double.TryParse(w[2], NumberStyles.Float, CultureInfo.InvariantCulture, out rate))
                return "err usage: ducfifo start <rate_ksps> | read | log <from> | stop";
            if(PowerOff) return "err the supply is cut";
            string r = null;
            var done = new ManualResetEventSlim(false);
            // in a synced state: port A's shadow and its hooks, the key as now, then the FIFO from this instant
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try
                {
                    HookPorts();
                    ulong b = 0x58020000UL;
                    var v = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                         machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                    int k;
                    lock(sync)
                    {
                        if(!keyLogOn && pdfMode != 1 && !ducKeyOn) shadow[0] = v;
                        k = KeyNow(); lastKey = k;
                    }
                    r = Call(f, "DucStart", rate, k == 1);
                    if(r != null && r.StartsWith("ok")) ducKeyOn = true;
                }
                finally { done.Set(); }
            });
            if(!done.Wait(30000)) return "err emulator not ready (no synced state in 30 s)";
            return r ?? "err no FPGA model";
        }

        private string RxLateCommand(string[] w)
        {
            IPeripheral f;
            if(!machine.TryGetByName("sysbus.gpioPortE", out f)) return "err no FPGA model";
            if(w.Length == 2 && w[1] == "read") return "ok " + Call(f, "RxLateRead");
            if(w.Length == 2 && w[1] == "clear") return "ok " + Call(f, "RxLateClear");
            int c, d;
            if(w.Length != 4 || w[1] != "arm" || !int.TryParse(w[2], NumberStyles.Integer, CultureInfo.InvariantCulture, out c)
               || !int.TryParse(w[3], NumberStyles.Integer, CultureInfo.InvariantCulture, out d))
                return "err usage: rxlate arm <count> <delay_us> | read | clear";
            return Call(f, "RxLateArm", c, d) ?? "err no FPGA model";
        }

        // ---- rf_off.fail (2026-12-10, T-A3-80; fw-m3's 0129 build, the coordinator's word) ----
        // In the emu-keys build the FPGA RF off is a no-op that reads the word at 0x58024BF8 (PWR offset 0x3F8, undefined
        // space: 0 on the chip, HIS 10): 0 = RF off took, non-zero = it did not. Armed (when next: the next read; when key:
        // the first read after key.log's key goes 1), that read and every later one return 1 until clear; then 0 again.
        // read: {state: armed | fired | cleared, attempts (reads that returned 1), first_t_us}. An unfired or fired arm is
        // kept over an MCU reset; a power cycle ends it (the fields as built).
        private int rofMode;                 // 0 not armed, 1 key, 2 next
        private bool rofKeySeen, rofFiring, rofHooked;
        private string rofState = "cleared";
        private long rofAttempts, rofFirstUs = -1, rofArmedUs = -1;
        // taken_t_us (tb, 2026-12-10, T-A3-80): after a clear of a fired arm, the first read of the word (0: the retry that took)
        private long rofTakenUs = -1;
        private bool rofAwaitTake;

        // for the self-check (rf_on_check.py), which runs no boot: the hook a boot installs
        public bool RfOffWordHook() { return RofHook(); }

        private bool RofHook()
        {
            if(rofHooked) return true;
            IPeripheral pwr;
            if(!machine.TryGetByName("sysbus.pwr", out pwr)) return false;
            var bp = pwr as Antmicro.Renode.Peripherals.Bus.IBusPeripheral;
            if(bp == null) return false;
            machine.SystemBus.SetHookAfterPeripheralRead<uint>(bp, (value, offset) => offset == 0x3F8 ? RofRead(value) : value);
            rofHooked = true;
            return true;
        }

        // CPU thread: a read of the word
        private uint RofRead(uint value)
        {
            bool first = false;
            ulong t = 0;
            lock(sync)
            {
                rofReadSinceKey = true;      // while_keyed: an RF-off word read ends RF on until the next key latch
                if(!rofFiring && (rofMode == 2 || (rofMode == 1 && rofKeySeen)))
                {
                    t = NowUs();
                    rofFiring = true; rofMode = 0; rofKeySeen = false; rofState = "fired"; rofFirstUs = (long)t; rofAttempts = 0;
                    first = true;
                }
                if(!rofFiring)
                {
                    if(rofAwaitTake) { rofAwaitTake = false; rofTakenUs = (long)NowUs(); }
                    return value;
                }
                rofAttempts++;
            }
            if(first)
            {
                this.Log(LogLevel.Info, "rf_off.fail: fired at {0} us (the RF off word reads 1 until clear)", t);
                ExternalEvent("\"kind\": \"rf_off_fail\"", false);
            }
            return 1;
        }

        // CPU thread: key.log's key rising
        private void RofKey()
        {
            if(rofMode == 1) rofKeySeen = true;
        }

        private string RofRecord()
        {
            return "{\"state\": \"" + rofState + "\", \"when\": " + (rofMode == 1 ? "\"key\"" : rofMode == 2 ? "\"next\"" : "null")
                + ", \"armed_at_us\": " + (rofArmedUs < 0 ? "null" : rofArmedUs.ToString())
                + ", \"attempts\": " + rofAttempts + ", \"first_t_us\": " + (rofFirstUs < 0 ? "null" : rofFirstUs.ToString())
                + ", \"taken_t_us\": " + (rofTakenUs < 0 ? "null" : rofTakenUs.ToString()) + "}";
        }

        // roffail arm <key|next> | read | clear
        private string RfOffFailCommand(string[] w)
        {
            if(w.Length == 2 && w[1] == "read") { lock(sync) return "ok " + RofRecord(); }
            if(w.Length == 2 && w[1] == "clear")
            {
                string was;
                lock(sync) { was = rofState; rofAwaitTake = rofFiring; rofMode = 0; rofKeySeen = false; rofFiring = false; rofState = "cleared"; }
                this.Log(LogLevel.Info, "rf_off.fail: cleared (was {0})", was);
                return "ok " + was;
            }
            if(w.Length != 3 || w[1] != "arm" || (w[2] != "key" && w[2] != "next"))
                return "err usage: roffail arm <key|next> | read | clear";
            if(PowerOff) return "err the supply is cut";
            ulong t = 0;
            bool hooked = false;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try
                {
                    hooked = RofHook();
                    if(hooked)
                    {
                        // when key: port A's shadow, as pa_dac.fail (the key needs chain A's latch and PA10 seen)
                        HookPorts();
                        ulong b = 0x58020000UL;
                        var v = new uint[] { machine.SystemBus.ReadDoubleWord(b), machine.SystemBus.ReadDoubleWord(b + 4),
                                             machine.SystemBus.ReadDoubleWord(b + 0x0C), machine.SystemBus.ReadDoubleWord(b + 0x14) };
                        lock(sync)
                        {
                            if(!keyLogOn && !ducKeyOn) { shadow[0] = v; lastKey = KeyNow(); }
                            t = NowUs();
                            rofMode = w[2] == "key" ? 1 : 2; rofKeySeen = false; rofFiring = false; rofState = "armed";
                            rofArmedUs = (long)t; rofFirstUs = -1; rofAttempts = 0; rofTakenUs = -1; rofAwaitTake = false;
                        }
                    }
                }
                finally { done.Set(); }
            });
            if(!done.Wait(30000)) return "err emulator not ready (no synced state in 30 s)";
            if(!hooked) return "err no PWR model";
            this.Log(LogLevel.Info, "rf_off.fail: armed when {0} at {1} us", w[2], t);
            return "ok " + t;
        }

        // ramcut arm <from> <to> <after_writes> <0|1> | read | clear
        private string RamCutCommand(string[] w)
        {
            if(w.Length >= 2 && w[1] == "read") return "ok " + RcRecord();
            if(w.Length >= 2 && w[1] == "clear")
            {
                string was = null;
                var done0 = new ManualResetEventSlim(false);
                machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
                {
                    lock(rcSync) { was = rcState; RcRemove(); RcRemoveHook(); RcCtx(false); rcPendingPc = 0; if(rcState == "armed") rcState = "none"; }
                    done0.Set();
                });
                done0.Wait(30000);
                return "ok " + (was ?? "none");
            }
            if((w.Length != 6 && w.Length != 7) || w[1] != "arm") return "err usage: ramcut arm <from> <to> <after_writes> <drop 0|1> [watchdog|software] | read | clear";
            if(w.Length == 7 && w[6] != "watchdog" && w[6] != "software") return "err reset must be watchdog or software";
            bool software = w.Length == 7 && w[6] == "software";
            ulong from, to; int after;
            try { from = Convert.ToUInt64(w[2], 16); to = Convert.ToUInt64(w[3], 16); after = int.Parse(w[4], CultureInfo.InvariantCulture); }
            catch(Exception e) { return "err " + e.Message; }
            if(PowerOff) return "err the supply is cut";
            string res = null;
            var done = new ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                try
                {
                    lock(rcSync)
                    {
                        RcRemove(); RcRemoveHook();
                        rcFrom = from; rcTo = to; rcAfter = after; rcDrop = w[5] == "1"; rcSoftware = software; rcStores.Clear();
                        rcSeen = 0; rcPendingPc = 0; rcFiredUs = 0; rcResetsKept = 0; rcLastAddr = rcLastValue = rcLastPc = 0; rcLastSize = 0; rcLastMade = false;
                        rcState = "armed";
                        RcInstall(); RcCtx(true);
                        res = "ok " + NowUs();
                    }
                }
                catch(Exception e) { res = "err " + e.Message; }
                done.Set();
            });
            done.Wait(30000);
            return res ?? "err not armed (no synced state within 30 s)";
        }

        // an MCU reset ends an armed fault (dropped) or one injected but not yet entered
        private void FaultAtReset()
        {
            lock(faultSync)
            {
                if(faultTimer != null) faultTimer.Enabled = false;
                if(lockupTimer != null) lockupTimer.Enabled = false;
                RemoveFaultHooks();
                // next_boot and on_write (2026-12-08, tb for T-A3-62): an arm not fired yet is kept over an MCU reset
                // (only a power cycle, a new emulator, or a clear ends it); next_boot counts again from the next boot
                if(faultState == "armed" && (faultNextBoot || faultOnWrite))
                {
                    RemoveNextPcHook();
                    fwOpen = false; fwPendingPc = 0; fwOld = null;
                    if(faultNextBoot) faultWaitBoot = true;
                    faultResetsKept++;
                    return;
                }
                if(faultState == "armed" || faultState == "injected") { faultState = "dropped"; FaultExtOff(); }
            }
        }

        // power.cut: at emulated time t_us the core stops at once (supply gone);
        // the runner then dumps the flash and powers the MCU on again
        private LimitTimer cutTimer;

        private string ScheduleCut(ulong atUs)
        {
            ulong now = NowUs();
            ulong delta = atUs > now ? atUs - now : 1;
            if(cutTimer == null)
            {
                cutTimer = new LimitTimer(machine.ClockSource, 1000000, this, "cut", delta,
                                          direction: Direction.Descending, enabled: false,
                                          workMode: WorkMode.Periodic, eventEnabled: true);
                cutTimer.LimitReached += () =>
                {
                    cutTimer.Enabled = false;
                    foreach(var cpu in machine.SystemBus.GetCPUs()) cpu.IsHalted = true;
                    FreezeFlash("cut at a time");
                    Send("cut " + NowUs());
                };
            }
            cutTimer.Enabled = false;
            cutTimer.Limit = delta;
            cutTimer.Value = delta;
            cutTimer.Enabled = true;
            return "ok " + (now + delta);
        }

        // the flash layer takes the state at this instant (it also sets PowerOff here and in the CH394)
        public bool PowerOff { get; set; }
        private void FreezeFlash(string why)
        {
            IPeripheral ft;
            if(machine.TryGetByName("sysbus.flashtiming", out ft)) ft.GetType().GetMethod("Freeze").Invoke(ft, new object[] { why });
        }

        // a power.cut placed by the flash layer (after a flash word, during an erase): as the timed cut
        public void FlashCut(string why)
        {
            Send("cut " + NowUs());
        }

        // the flash banks (0x08000000, 2 MiB) to a file: flash keeps its contents without power
        private string FlashDump(string path)
        {
            // through the flash timing layer if present: an erase in progress is only partly done
            IPeripheral ft;
            if(machine.TryGetByName("sysbus.flashtiming", out ft))
            {
                var m = ft.GetType().GetMethod("DumpFlash");
                if(m != null) { m.Invoke(ft, new object[] { path }); return "ok"; }
            }
            var data = machine.SystemBus.ReadBytes(0x08000000UL, 0x200000);
            System.IO.File.WriteAllBytes(path, data);
            return "ok";
        }

        // the flash timing layer (store checks): "ft info", "ft cut-words K", "ft cut-erase F"
        private string FlashTiming(string[] w)
        {
            IPeripheral ft;
            if(!machine.TryGetByName("sysbus.flashtiming", out ft)) return "err no flash timing layer";
            var t = ft.GetType();
            if(w.Length >= 2 && w[1] == "info")
            {
                var parts = new List<string>();
                foreach(var n in new[] { "Erases", "FetchesDuringErase", "FirstFetchPc", "RefreshesDuringLastErase", "WordsProgrammed", "EopReads", "WordsNotFound", "Overwrites", "SameData", "EopAddressDiffers", "FindNext", "FindSector", "FindBank", "FindNextUs", "FindSectorUs", "FindBankUs", "FindMaxUs", "EccSpans", "EccSpanInstr", "EccSpanInstrMax", "FreezeUs", "FrozenAtUs" })
                    parts.Add("\"" + n + "\": " + Convert.ToString(t.GetProperty(n).GetValue(ft), CultureInfo.InvariantCulture));
                foreach(var n in new[] { "PrimaskAtErase", "StopReason", "EopAddressSource" })
                    parts.Add("\"" + n + "\": \"" + t.GetProperty(n).GetValue(ft) + "\"");
                foreach(var n in new[] { "Erasing", "StoppedByCut" })
                    parts.Add("\"" + n + "\": " + ((bool)t.GetProperty(n).GetValue(ft) ? "true" : "false"));
                return "info {" + string.Join(", ", parts) + "}";
            }
            if(w.Length >= 3 && w[1] == "cut-words") { t.GetMethod("CutAfterWords").Invoke(ft, new object[] { long.Parse(w[2], CultureInfo.InvariantCulture) }); return "ok"; }
            if(w.Length >= 3 && w[1] == "cut-erase") { t.GetMethod("CutDuringErase").Invoke(ft, new object[] { double.Parse(w[2], CultureInfo.InvariantCulture) }); return "ok"; }
            if(w.Length >= 3 && w[1] == "log") return "ok " + (string)t.GetMethod("FlashLogRead").Invoke(ft, new object[] { int.Parse(w[2], CultureInfo.InvariantCulture) });
            if(w.Length >= 3 && w[1] == "erase-us") { t.GetMethod("SetEraseUs").Invoke(ft, new object[] { long.Parse(w[2], CultureInfo.InvariantCulture) }); return "ok " + (string)t.GetMethod("TimingJson").Invoke(ft, null); }
            if(w.Length >= 2 && w[1] == "timing") return "ok " + (string)t.GetMethod("TimingJson").Invoke(ft, null);
            if(w.Length >= 2 && w[1] == "fault-clear") return "ok " + ((bool)t.GetMethod("FaultClear").Invoke(ft, null) ? "1" : "0");
            if(w.Length >= 6 && w[1] == "fault")
            {
                var e = (string)t.GetMethod("Fault").Invoke(ft, new object[] { w[2], long.Parse(w[3], CultureInfo.InvariantCulture), w[4] == "-" ? "" : w[4], w[5] == "1",
                                                                        w.Length >= 7 ? long.Parse(w[6], CultureInfo.InvariantCulture) : -1L });
                return e == null ? "ok" : "err " + e;
            }
            if(w.Length >= 4 && w[1] == "dump") return (string)t.GetMethod("Dump").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16), int.Parse(w[3], CultureInfo.InvariantCulture) });
            if(w.Length >= 5 && w[1] == "fill") return (string)t.GetMethod("FillWords").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16), long.Parse(w[3], CultureInfo.InvariantCulture), w[4] });
            if(w.Length >= 2 && w[1] == "ecclist") return "ok " + t.GetMethod("EccList").Invoke(ft, null);
            if(w.Length >= 4 && w[1] == "ecc")
            {
                // "ft ecc <addr> double|single [busfault]": busfault (flash.ecc bus_fault, 2026-12-01) makes each CPU
                // read of a double word a bus error as well
                var e = w.Length >= 5 && w[4] == "busfault"
                    ? (string)t.GetMethod("AddEccBus").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16), w[3] == "double", true })
                    : (string)t.GetMethod("AddEcc").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16), w[3] == "double" });
                if(e != null) return "err " + e;
                // flash.ecc answers when the mark is in force: at the next clock step, not while PG is set
                var wait = System.Diagnostics.Stopwatch.StartNew();
                while((bool)t.GetProperty("EccPending").GetValue(ft) && wait.ElapsedMilliseconds < 3000) System.Threading.Thread.Sleep(1);
                return (bool)t.GetProperty("EccPending").GetValue(ft) ? "ok pending" : "ok";
            }
            if(w.Length >= 4 && w[1] == "corrupt")
            {
                var r = (string)t.GetMethod("Corrupt").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16), int.Parse(w[3], CultureInfo.InvariantCulture), false });
                if(r == null) return "err not changed";
                // "ft corrupt ADDR XOR KIND SLOT": a hw.trace event {kind: slot_corrupt|slot_restore, slot, address}
                if(w.Length >= 6) ExternalEvent("\"kind\": \"" + w[4] + "\", \"slot\": " + w[5] + ", \"address\": \"0x" + Convert.ToInt64(w[2], 16).ToString("X8") + "\"", false);
                return "ok " + r;
            }
            if(w.Length >= 3 && w[1] == "cut-words-notify") { t.GetProperty("NotifyCut").SetValue(ft, true); t.GetMethod("CutAfterWords").Invoke(ft, new object[] { long.Parse(w[2], CultureInfo.InvariantCulture) }); return "ok"; }
            if(w.Length >= 3 && w[1] == "cut-erase-notify") { t.GetProperty("NotifyCut").SetValue(ft, true); t.GetMethod("CutDuringErase").Invoke(ft, new object[] { double.Parse(w[2], CultureInfo.InvariantCulture) }); return "ok"; }
            if(w.Length >= 3 && w[1] == "cut-address-notify") { t.GetProperty("NotifyCut").SetValue(ft, true); t.GetMethod("CutAtAddress").Invoke(ft, new object[] { Convert.ToInt64(w[2], 16) }); return "ok"; }
            return "err usage: ft info | cut-words K | cut-erase F | log FROM | timing | erase-us US | fault OP AFTER FLAG NEVER [END_US] | ecc ADDR TYPE | corrupt ADDR XOR [restore]";
        }

        private string WatchdogReset()
        {
            IPeripheral wd;
            if(!machine.TryGetByName("sysbus.watchdog", out wd)) return "err no watchdog";
            var m = wd.GetType().GetMethod("WatchdogReset");
            if(m == null) return "err watchdog model has no reset";
            m.Invoke(wd, null);
            return "ok";
        }

        // ---- console with emulated-time stamps (a second artifact; console.txt stays as the image wrote it) ----
        private readonly string timedPath;
        private readonly StringBuilder consoleLine = new StringBuilder();
        private ulong lineStartUs;
        private bool consoleHooked;

        // console.log (format v1.8): every line from power-on, emulated time of its first and
        // last character; the runner collects it across power cycles
        private readonly List<string> consoleList = new List<string>();
        private int consoleDropped;

        private string ConsoleLogRead(int from)
        {
            lock(consoleList)
            {
                from = Math.Max(0, Math.Min(from, consoleList.Count));
                int to = Math.Min(consoleList.Count, from + 5000);
                return "{\"t_us\": " + NowUs() + ", \"count\": " + consoleList.Count + ", \"dropped\": " + consoleDropped
                    + ", \"from\": " + from + ", \"next\": " + to + ", \"entries\": [" + string.Join(", ", consoleList.GetRange(from, to - from)) + "]}";
            }
        }

        private void HookConsole()
        {
            if(consoleHooked || string.IsNullOrEmpty(timedPath)) return;
            IPeripheral u;
            if(!machine.TryGetByName("sysbus.usart1", out u)) return;
            var ev = u.GetType().GetEvent("CharReceived");
            if(ev == null) return;
            ev.AddEventHandler(u, new Action<byte>(OnConsoleChar));
            consoleHooked = true;
        }

        private void OnConsoleChar(byte b)
        {
            string line = null;
            lock(consoleLine)
            {
                if(consoleLine.Length == 0) lineStartUs = NowUs();
                if(b == (byte)'\n') { line = consoleLine.ToString().TrimEnd('\r'); consoleLine.Clear(); }
                else consoleLine.Append((char)b);
            }
            if(line != null)
            {
                var esc = new StringBuilder();
                foreach(char ch in line)
                {
                    if(ch == '"' || ch == '\\') esc.Append('\\').Append(ch);
                    else if(ch < 0x20 || ch > 0x7E) esc.AppendFormat("\\u{0:x4}", (int)ch);
                    else esc.Append(ch);
                }
                if(rfLogOn) RfStandby(line, lineStartUs);
                lock(consoleList)
                {
                    if(consoleList.Count >= 100000) consoleDropped++;
                    else consoleList.Add("{\"t_first_us\": " + lineStartUs + ", \"t_us\": " + NowUs() + ", \"line\": \"" + esc + "\"}");
                }
                try
                {
                    System.IO.File.AppendAllText(timedPath, string.Format(CultureInfo.InvariantCulture, "{0,12:F6} {1}\n", lineStartUs / 1e6, line));
                }
                catch(Exception) { }
            }
        }

        // ---- link to the runner ----
        private void Serve()
        {
            for(int tries = 0; tries < 600 && stream == null; tries++)
            {
                try { var c = new TcpClient(); c.Connect("127.0.0.1", agentPort); link = c; stream = c.GetStream(); }
                catch(Exception) { Thread.Sleep(100); }
            }
            if(stream == null) return;
            var buf = new StringBuilder();
            var one = new byte[1];
            try
            {
                while(stream.Read(one, 0, 1) == 1)
                {
                    if(one[0] != (byte)'\n') { buf.Append((char)one[0]); continue; }
                    string line = buf.ToString().Trim(); buf.Clear();
                    Send(Handle(line));
                }
            }
            catch(Exception) { }
        }

        private string Handle(string line)
        {
            var w = line.Split(' ');
            try
            {
                switch(w[0])
                {
                    case "time": return "time " + NowUs();
                    case "insn": return "ok " + NowUs() + " " + Instructions();   // insn.count (diagnostics only)
                    case "fault": return FaultCommand(w);
                    case "irqprobe": return IrqProbeCommand(w);
                    case "stall": return StallCommand(w);
                    case "cyctb": return TimebaseCommand(w);
                    case "adcstall": return AdcStallCommand(w);
                    case "pcgap": return PcGapCommand(w);
                    case "ramcut": return RamCutCommand(w);
                    case "padacfail": return PaDacFailCommand(w);
                    case "roffail": return RfOffFailCommand(w);
                    case "rxoverrun": return RxOverrunCommand(w);
                    case "rxlate": return RxLateCommand(w);
                    case "ducfifo": return DucFifoCommand(w);
                    case "ft": return FlashTiming(w);
                    case "sockwrites":     // sock.log writes: "sockwrites 0|1"
                    {
                        IPeripheral ch;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no CH394";
                        if(w.Length < 2 || (w[1] != "0" && w[1] != "1")) return "err sockwrites 0|1";
                        ch.GetType().GetProperty("SockWrites").SetValue(ch, w[1] == "1");
                        return "ok " + w[1];
                    }
                    case "ch394until":     // ch394.silent until_us: "ch394until <t_us|-1>"
                    {
                        IPeripheral ch;
                        long tu;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no CH394";
                        if(w.Length < 2 || !long.TryParse(w[1], NumberStyles.Integer, CultureInfo.InvariantCulture, out tu)) return "err ch394until <t_us|-1>";
                        return (string)ch.GetType().GetMethod("HoldUntil").Invoke(ch, new object[] { tu }) + " " + NowUs();
                    }
                    case "ch394silent":
                    {
                        IPeripheral ch;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no CH394";
                        var pr = ch.GetType().GetProperty("SilentBoots");
                        if(w.Length >= 2 && w[1] != "?") pr.SetValue(ch, int.Parse(w[1], CultureInfo.InvariantCulture));
                        return "ok " + pr.GetValue(ch) + " " + ch.GetType().GetProperty("SilentNow").GetValue(ch);
                    }
                    case "ch394mac":       // ch394.mac: "ch394mac <12 hex>|?", from the chip's next reset
                    {
                        IPeripheral ch;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no CH394";
                        if(w.Length >= 2 && w[1] != "?")
                            return (string)ch.GetType().GetMethod("SetFactoryMac").Invoke(ch, new object[] { w[1], false });
                        return "ok " + ch.GetType().GetProperty("FactoryMac").GetValue(ch);
                    }
                    case "macrawfail":     // macraw.fail: "macrawfail 0|1|?"
                    {
                        IPeripheral ch;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no CH394";
                        var pr = ch.GetType().GetProperty("MacrawFail");
                        if(w.Length >= 2 && w[1] != "?") pr.SetValue(ch, w[1] == "1");
                        return "ok " + ((bool)pr.GetValue(ch) ? "1" : "0");
                    }
                    case "wdt": return WatchdogReset();
                    case "resets": return "resets " + resetCount;
                    case "keylog": return KeyLogCommand(w);
                    case "cwlog": return CwLogCommand(w);
                    case "busload": return BusLoadCommand(w);
                    case "rflog": return RfLogCommand(w);
                    case "resetflags":
                    {
                        IPeripheral wd;
                        if(!machine.TryGetByName("sysbus.watchdog", out wd)) return "err no reset model";
                        return (string)wd.GetType().GetMethod("NextFlags").Invoke(wd, new object[] { w.Length > 1 ? w[1] : "" });
                    }
                    case "ramxor":   // log.corrupt: at the next reset, XOR a RAM byte if the guard word still holds its value (AXI SRAM only)
                    {
                        ulong rg = ulong.Parse(w[1].Replace("0x", ""), NumberStyles.HexNumber);
                        uint rw = uint.Parse(w[2], CultureInfo.InvariantCulture);
                        ulong ra = ulong.Parse(w[3].Replace("0x", ""), NumberStyles.HexNumber);
                        int rx = int.Parse(w[4], CultureInfo.InvariantCulture);
                        if(ra < 0x24000000UL || ra >= 0x24050000UL || rg < 0x24000000UL || rg >= 0x24050000UL || rx < 1 || rx > 255) return "err address outside the AXI SRAM or mask";
                        IPeripheral wd;
                        if(!machine.TryGetByName("sysbus.watchdog", out wd)) return "err no watchdog model";
                        return (string)wd.GetType().GetMethod("NextXor").Invoke(wd, new object[] { rg, rw, ra, (byte)rx });
                    }
                    case "peek":     // diagnostics: one 32-bit bus read
                        return "ok 0x" + machine.SystemBus.ReadDoubleWord(ulong.Parse(w[1].Replace("0x", ""), NumberStyles.HexNumber)).ToString("X8");
                    case "consolelog": return "ok " + ConsoleLogRead(w.Length > 1 ? int.Parse(w[1], CultureInfo.InvariantCulture) : 0);
                    case "firstcheck":
                        return firstIdrPort == null ? "ok {}" : "ok {\"boot_t_us\": " + firstIdrBootUs + ", \"first_idr_read_us\": " + firstIdrReadUs
                            + ", \"after_boot_us\": " + (firstIdrReadUs - firstIdrBootUs) + ", \"port\": \"" + firstIdrPort + "\"}";
                    case "force": return ForceCommand(w);
                    case "dacforce": return DacForceCommand(w);
                    case "adcraw": return AdcRawCommand(w);
                    case "fpga": return FpgaCommand(w);
                    case "tsfields":     // diagnostics: the master time source's fields
                    {
                        var mts = Antmicro.Renode.Core.EmulationManager.Instance.CurrentEmulation.MasterTimeSource;
                        var sb = new StringBuilder("ok");
                        for(var ty = mts.GetType(); ty != null && ty != typeof(object); ty = ty.BaseType)
                            foreach(var fi in ty.GetFields(BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public))
                            {
                                object v = null; try { v = fi.GetValue(mts); } catch(Exception) { }
                                sb.Append(" | " + ty.Name + "." + fi.Name + ":" + fi.FieldType.Name + "=" + (v == null ? "null" : v.ToString().Replace(" ", "_")));
                            }
                        return sb.ToString();
                    }
                    case "advance_on": return Advance(true);
                    case "advance_off": return Advance(false);
                    case "pace": return "ok " + NowUs() + " " + PaceStats;
                    case "modelstate": return w.Length > 1 ? ModelStateOf(w[1]) : "err modelstate <peripheral name>";
                    case "poweron": return w.Length > 1 ? PowerOn(w[1]) : "err poweron <peripheral name>";
                    case "timebase": return w.Length > 1 ? SetTimeBase(w[1]) : "err timebase now|<us>";
                    case "socklog":
                    {
                        var r = Call(Ch394(), "SockLogRead", w.Length > 1 ? int.Parse(w[1], CultureInfo.InvariantCulture) : 0);
                        return r == null ? "err no CH394" : "ok " + r;
                    }
                    case "inject":
                    {
                        // inject <srcip> <fromport> <toport> <offsets csv> <payloads hex csv>
                        if(w.Length < 6) return "err inject arguments";
                        var r = Call(Ch394(), "Inject", w[1], int.Parse(w[2], CultureInfo.InvariantCulture), int.Parse(w[3], CultureInfo.InvariantCulture), w[4], w[5]);
                        return r == null ? "err inject failed" : "ok " + r;
                    }
                    case "ducfeed":
                    {
                        if(w.Length == 2 && w[1] == "stop") { var s = Call(Ch394(), "DucFeedStop"); return s == null ? "err no CH394" : "ok " + s; }
                        if(w.Length == 3 && w[1] == "pause")
                        {
                            var s = Call(Ch394(), "DucFeedPause", long.Parse(w[2], CultureInfo.InvariantCulture));
                            return s == null ? "err no CH394" : s.StartsWith("err") ? s : "ok " + s;
                        }
                        if(w.Length == 4 && w[1] == "ahead")
                        {
                            var s = Call(Ch394(), "DucFeedAhead", int.Parse(w[2], CultureInfo.InvariantCulture), long.Parse(w[3], CultureInfo.InvariantCulture));
                            return s == null ? "err no CH394" : s.StartsWith("err") ? s : "ok " + s;
                        }
                        if(w.Length != 9 || w[1] != "start") return "err ducfeed start <ip> <from> <to> <rate> <amp> <tone> <seq> | ducfeed pause <us> | ducfeed ahead <n> <spacing_us> | ducfeed stop";
                        var r = Call(Ch394(), "DucFeedStart", w[2], int.Parse(w[3], CultureInfo.InvariantCulture), int.Parse(w[4], CultureInfo.InvariantCulture),
                                     int.Parse(w[5], CultureInfo.InvariantCulture), double.Parse(w[6], CultureInfo.InvariantCulture),
                                     double.Parse(w[7], CultureInfo.InvariantCulture), long.Parse(w[8], CultureInfo.InvariantCulture));
                        return r == null ? "err no CH394" : r.StartsWith("err") ? r : "ok " + r;
                    }
                    case "wait":
                    {
                        // wait <us>: returns when emulated time has advanced by us
                        ulong target = NowUs() + ulong.Parse(w[1], CultureInfo.InvariantCulture);
                        var sw = System.Diagnostics.Stopwatch.StartNew();
                        while(NowUs() < target && sw.Elapsed.TotalSeconds < 600) System.Threading.Thread.Sleep(1);
                        return NowUs() >= target ? "ok " + NowUs() : "err wait timed out at " + NowUs();
                    }
                    case "netlog": return NetLogCommand(w);
                    case "ethlog": return EthLogCommand(w);
                    case "unreach":      // icmp.unreach: "unreach a.b.c.d port"
                    {
                        if(w.Length != 3) return "err unreach a.b.c.d port";
                        var r = Call(Ch394(), "UnreachRaise", w[1], int.Parse(w[2], CultureInfo.InvariantCulture));
                        return r == null ? "err no CH394" : r.StartsWith("err") ? r : "ok " + r;
                    }
                    case "ipconflict":
                    {
                        var r = Call(Ch394(), "ConflictRaise");
                        return r == null ? "err no CH394" : "ok " + r;
                    }
                    case "blk":
                    {
                        // diagnostics: the core's translation block size and the boot-phase timer
                        foreach(var cpu in machine.SystemBus.GetCPUs())
                        {
                            var pr = cpu.GetType().GetProperty("MaximumBlockSize");
                            return "blk " + (pr != null ? pr.GetValue(cpu) : "?") + " saved " + savedBlockSize
                                + " timer " + (bootPhaseEnd == null ? "none" : bootPhaseEnd.Enabled + "/" + bootPhaseEnd.Value);
                        }
                        return "blk ?";
                    }
                    case "cutclear":     // power.cut: whatever is still armed is replaced
                    {
                        if(cutTimer != null) cutTimer.Enabled = false;
                        IPeripheral fl;
                        if(machine.TryGetByName("sysbus.flashtiming", out fl)) fl.GetType().GetMethod("ClearCuts").Invoke(fl, null);
                        return "ok";
                    }
                    case "cut": return ScheduleCut(ulong.Parse(w[1], CultureInfo.InvariantCulture));
                    case "flashdump": return FlashDump(line.Substring(10));
                    case "halt":     // power.cycle: the machine is stopped, its state taken, and it stays stopped
                    {
                        using(machine.ObtainPausedState())
                        {
                            foreach(var cpu in machine.SystemBus.GetCPUs()) cpu.IsHalted = true;
                            FreezeFlash("power cycle");
                        }
                        return "ok " + NowUs();
                    }
                    case "link":
                    {
                        IPeripheral ch;
                        if(!machine.TryGetByName("sysbus.spi6.ch394", out ch)) return "err no Ethernet controller";
                        var m = ch.GetType().GetMethod("SetLinkSpeed");
                        if(m == null) return "err no link control";
                        m.Invoke(ch, new object[] { int.Parse(w[1], CultureInfo.InvariantCulture) });
                        return "ok";
                    }
                    case "halted":
                        foreach(var cpu in machine.SystemBus.GetCPUs()) if(!cpu.IsHalted) return "halted 0";
                        return "halted 1";
                    case "observe": return "obs " + Observe();
                    case "input": return w.Length == 3 ? Input(w[1], int.Parse(w[2], CultureInfo.InvariantCulture)) : "err usage";
                    case "trace":
                        if(w.Length >= 2 && w[1] == "start")
                        {
                            ulong startUs;
                            lock(sync)
                            {
                                startUs = NowUs();     // replayed boot events lie before it
                                var pins = new List<string>(WatchedPins);
                                ulong first = 0;
                                for(int i = 2; i < w.Length; i++)
                                {
                                    if(w[i].StartsWith("@")) { first = ulong.Parse(w[i].Substring(1), CultureInfo.InvariantCulture); continue; }
                                    if(!pins.Contains(w[i])) pins.Add(w[i]);
                                }
                                tracePins = pins.ToArray();
                                lastState.Clear(); seq = first; tracing = true;
                                if(lastBoot != null) Send("ev {\"seq\": " + (seq++) + ", " + lastBoot + "}");
                                foreach(var b in bootPhase) Send("ev {\"seq\": " + (seq++) + ", " + b + "}");
                                if(lastLink != null) Send("ev {\"seq\": " + (seq++) + ", " + lastLink + "}");
                                Array.Clear(atuWrites, 0, 3);
                            }
                            sampler.Enabled = true;
                            Sample();
                            return "ok " + startUs;
                        }
                        lock(sync) tracing = false;
                        sampler.Enabled = false;
                        return "ok " + seq + " " + dropped;
                    default: return "err unknown " + w[0];
                }
            }
            catch(Exception e) { return "err " + e.Message; }
        }

        private void Send(string line)
        {
            if(PowerOff && line.StartsWith("ev ")) return;      // nothing after the cut
            var s = stream;
            if(s == null) { dropped++; return; }
            var b = Encoding.ASCII.GetBytes(line + "\n");
            try { lock(s) s.Write(b, 0, b.Length); } catch(Exception) { dropped++; }
        }
    }
}
