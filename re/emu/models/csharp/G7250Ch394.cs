// CH394 Ethernet controller on SPI6 (clean-room), see docs/CH394-model.md.
// Register-compatible with the W5500 per the CH394 datasheet (WCH CH394DS1);
// register map and socket behaviour from the public W5500 datasheet; pins from
// his/40-ethernet.md (CS# PG15, RST# PB5, INT# PC13 active low).
//
// Modelled:
//   - SPI frames: [addr hi][addr lo][control = BSB<<3 | RWB<<2 | OM] then data,
//     auto-increment, framed by CS# (input 0); RST# low (input 1) resets the chip
//   - common registers incl. SHAR (the chip's own MAC, set at construction),
//     SIPR, IR/IMR, SIR/SIMR, PHYCFGR (link up, 100 Mbit/s full duplex by
//     default; SetLink changes it), VERSIONR
//   - 8 sockets: Sn_MR, Sn_CR (OPEN, CLOSE, SEND, SEND_MAC, RECV), Sn_IR, Sn_SR,
//     Sn_PORT, Sn_DIPR, Sn_DPORT, buffer sizes, TX_FSR, TX_RD/WR, RX_RSR, RX_RD/WR,
//     Sn_IMR; TX/RX buffers per socket with wrap-around
//   - UDP: SEND takes TX_RD..TX_WR as one datagram to Sn_DIPR:Sn_DPORT; a
//     received datagram goes into the RX buffer with the 8-byte header (source
//     IP, source port, length), Sn_IR.RECV; Sn_MR.BCASTB blocks broadcasts
//   - the destination address: frames of type 8 carry the destination IP; a unicast
//     that is not for SIPR is dropped before the sockets ("not our address" in
//     net.log), as the hardware does in UDP mode; types 2 and 7 and net.inject
//     carry none and are delivered by port alone
//   - INT# (output IRQ, active low) from (SIR & SIMR) and (IR & IMR)
//   - the network: datagrams go to and come from the test-bench runner over a
//     local TCP link (bridgePort; 0 = no network), see docs/CH394-model.md; the
//     address the image programs (SIPR, SUBR) is reported on that link
//   - MACRAW on socket 0 (2026-11-26): OPEN with protocol 0x04 gives Sn_SR 0x42; SEND passes
//     TX_RD..TX_WR as one Ethernet frame (no FCS) to eth.log and to the bridge (frame type 10);
//     a frame from the bridge (type 11) goes into socket 0's RX buffer behind a 2-byte length,
//     with RECV; BCASTB, MFEN, MMB and MIP6B of Sn_MR filter it. Checked against CH394DS1 V1.2
//     (gate review 11, 2026-11-28): VERIFIED MACRAW on socket 0 only (table 7-8); Sn_SR (Sn_STA)
//     0x42 (table 7-9); the 2-byte RX header (§12.2.7); the filter bits (table 7-8: MFEN own MAC
//     and broadcast only, BCASTB, MMB with no MFEN condition, MIP6B). Not stated there, kept as
//     emulator assumptions: VERSIONR (CHIPV) 0x04; the TX frame from the destination MAC on,
//     without FCS or padding; the RX length's byte order and that it counts the frame alone
//     (G7250_MACRAW_LEN_HEADER=1 adds the 2 header bytes, as the W5500 counts it); every frame
//     taken with no filter bit set.
//   - icmp.unreach (B11.10, 2026-12-06): UIPR, UPORTR and IR bit 6 (UNREACH) set now (W5500 map; UnreachRaise)
//   - ip.conflict (format v1.6): raise sets IR bit 7 (CONFLICT, IP_CONFLI) now; frames of type 12
//     (arp.peer with auto on) set it on arrival when their ARP sender IP is the chip's non-zero
//     SIPR (the trigger is an emulator assumption: CH394DS1 V1.2 §7.1.7 does not say which frames)
// Not modelled: the chip's own ARP in UDP mode (CH394DS1 V1.2: SEND resolves the peer by ARP
// first, SEND_MAC 21H sends to Sn_DMAC without it, Sn_INT bit 3 TIMEOUT on an ARP failure, MODE
// bit 1 FARP; tables 7-9, §7.2.3, §7.2.6, §7.1.1, §7.1.11): SEND delivers at once, no ARP on the
// link, Sn_DMAC not filled, no TIMEOUT, SEND_MAC sent as SEND; logged once per boot, "CH394: not
// modelled: ARP in UDP mode". Also not modelled: TCP (logged "not modelled: CH394/Sn_MR ..."),
// ICMP behaviour, timeouts and retransmission, IP fragmentation, wake-on-LAN, PPPoE, IPv6
// (GINT bit 2, IP_CONFLI_V6), socket-less commands, timing.
using System;
using System.Collections.Generic;
using System.Net.Sockets;
using System.Threading;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;

namespace Antmicro.Renode.Peripherals.SPI
{
    public class G7250Ch394 : ISPIPeripheral, Antmicro.Renode.Core.IGPIOReceiver
    {
        private const int Sockets = 8;
        private readonly object sync = new object();
        private readonly byte[] common = new byte[0x40];
        private readonly byte[][] sreg = new byte[Sockets][];
        private readonly byte[][] txbuf = new byte[Sockets][];
        private readonly byte[][] rxbuf = new byte[Sockets][];
        private readonly byte[] mac;       // the chip's own MAC (ch394.mac changes its bytes)
        private readonly int bridgePort;
        private int phase, bsb, addr;
        private bool write;
        private TcpClient link;
        private NetworkStream stream;
        private Thread reader;
        private bool linkUp = true, speed100 = true, softReset;
        private byte[] addressPending;
        private ulong sent, received, dropped;

        // socket log (RE-side evidence, e.g. DHCP borrows of a management socket): one
        // JSON line per OPEN and CLOSE with the socket, its source port (Sn_PORT) and the
        // emulated time, to the file in G7250_SOCKLOG (none when unset)
        private readonly IMachine machine;
        private readonly string sockLog = Environment.GetEnvironmentVariable("G7250_SOCKLOG");

        // interrupt diagnostics (2026-12-06, T-B11-09; off by default, nothing logged and no counted path changed when
        // G7250_CH394_IRQ_DIAG is unset): one JSON line per event to the file it names, in emulated time: every image
        // write to IR (0x15, a clear), IMR (0x16) and SIMR (0x18); an image read of IR, IMR, UIPR or UPORTR (0x28..0x2D)
        // when it is the first of that register or its value differs from that register's last logged read (with the
        // reads of it so far); every change of the INT# line; every bench raise (icmp.unreach, ip.conflict).
        private readonly string irqDiag = Environment.GetEnvironmentVariable("G7250_CH394_IRQ_DIAG");
        private readonly int[] diagReads = new int[0x40];
        private readonly int[] diagLast = new int[0x40];
        private bool diagInit, diagIrq = true;

        private void IrqDiag(string ev, int a, int v)
        {
            if(string.IsNullOrEmpty(irqDiag)) return;
            try
            {
                System.IO.File.AppendAllText(irqDiag, "{\"t_us\": " + NowUs() + ", \"ev\": \"" + ev + "\", \"reg\": " + a + ", \"v\": " + v
                    + (ev == "read" ? ", \"reads\": " + diagReads[a] : "") + "}\n");
            }
            catch(Exception) { }
        }

        // socket diagnostics (2026-12-15, the coordinator for fw-m4's DDC0 stall; off by default, nothing logged and no
        // counted path changed when G7250_CH394_SOCK_DIAG is unset): G7250_CH394_SOCK_DIAG=<file>,<socket>,<from_us>,<to_us>
        // [,<pc_us>[,<hex addr>:<bytes>]] (the last two read by the bench agent: PC samples, a write watch)
        // gives one JSON line per event of that socket inside the window of emulated time: every image write to Sn_CR
        // (cmd), Sn_IR (ir_clear, the bits written), TX_WR (tx_wr, at the write of its low byte, the 16-bit value); a run
        // of image reads of Sn_CR (cr_reads: the count and the last value, closed by the socket's next logged event);
        // an image read of Sn_IR whose value differs from the last logged one (ir_read); and each SEND the chip takes
        // (send: TX_RD before it, TX_WR, the length). The bench agent adds the image's writes to the EXTI10 mask bit.
        private readonly string sockDiagEnv = Environment.GetEnvironmentVariable("G7250_CH394_SOCK_DIAG");
        private string sockDiagFile;
        private int sockDiagSock = -1, sockDiagIr = -1, sockDiagCrReads, sockDiagCrLast;
        // since 2026-12-28 (fw-m4 through the coordinator, T-B11-17's one-number skip): TX_FSR as the image reads it
        // (fsr_read at its low byte, logged when the value changes, with the reads since the last one) and the TX
        // buffer's data writes (tx_data: bytes written and the first 16-bit address, closed by the next logged event)
        private int sockDiagFsr = -1, sockDiagFsrReads, sockDiagTxBytes, sockDiagTxFirst;
        private ulong sockDiagFrom, sockDiagTo;
        private bool sockDiagParsed;

        private bool SockDiagOn(int n)
        {
            if(!sockDiagParsed)
            {
                sockDiagParsed = true;
                var w = (sockDiagEnv ?? "").Split(',');
                if(w.Length >= 4 && int.TryParse(w[1], out var sk) && ulong.TryParse(w[2], out var f) && ulong.TryParse(w[3], out var t) && w[0].Length > 0)
                {
                    sockDiagFile = w[0]; sockDiagSock = sk; sockDiagFrom = f; sockDiagTo = t;
                }
                else if(!string.IsNullOrEmpty(sockDiagEnv))
                    this.Log(LogLevel.Warning, "G7250_CH394_SOCK_DIAG must be <file>,<socket>,<from_us>,<to_us>[,<pc_us>[,<hex addr>:<bytes>]]: off");
            }
            if(sockDiagFile == null || n != sockDiagSock) return false;
            ulong now = NowUs();
            return now >= sockDiagFrom && now <= sockDiagTo;
        }

        private void SockDiag(int n, string ev, string rest)
        {
            if(!SockDiagOn(n)) return;
            string pre = "";
            if(ev != "cr_reads" && sockDiagCrReads > 0)
            {
                pre = "{\"t_us\": " + NowUs() + ", \"socket\": " + n + ", \"ev\": \"cr_reads\", \"reads\": " + sockDiagCrReads + ", \"last\": " + sockDiagCrLast + "}\n";
                sockDiagCrReads = 0;
            }
            if(sockDiagTxBytes > 0)
            {
                pre += "{\"t_us\": " + NowUs() + ", \"socket\": " + n + ", \"ev\": \"tx_data\", \"bytes\": " + sockDiagTxBytes + ", \"first\": " + sockDiagTxFirst + "}\n";
                sockDiagTxBytes = 0;
            }
            try { System.IO.File.AppendAllText(sockDiagFile, pre + "{\"t_us\": " + NowUs() + ", \"socket\": " + n + ", \"ev\": \"" + ev + "\"" + rest + "}\n"); }
            catch(Exception) { }
        }

        private void SockDiagRead(int n, int a, int v)
        {
            if(!SockDiagOn(n)) return;
            if(a == 0x01) { sockDiagCrReads++; sockDiagCrLast = v; }
            else if(a == 0x02 && v != sockDiagIr) { sockDiagIr = v; SockDiag(n, "ir_read", ", \"v\": " + v); }
        }

        private void SockDiagFsr(int n, int free)
        {
            if(!SockDiagOn(n)) return;
            sockDiagFsrReads++;
            if(free != sockDiagFsr) { sockDiagFsr = free; SockDiag(n, "fsr_read", ", \"v\": " + free + ", \"reads\": " + sockDiagFsrReads); sockDiagFsrReads = 0; }
        }

        private void SockDiagTx(int n, int a)
        {
            if(!SockDiagOn(n)) return;
            if(sockDiagTxBytes == 0) sockDiagTxFirst = a & 0xFFFF;
            sockDiagTxBytes++;
        }

        private void IrqDiagRead(int a, int v)
        {
            if(string.IsNullOrEmpty(irqDiag)) return;
            if(!(a == 0x15 || a == 0x16 || (a >= 0x28 && a <= 0x2D))) return;
            if(!diagInit) { for(int i = 0; i < diagLast.Length; i++) diagLast[i] = -1; diagInit = true; }
            diagReads[a]++;
            if(diagLast[a] != v) { diagLast[a] = v; IrqDiag("read", a, v); }
        }

        // net.log (format v1.6): every datagram at the radio in emulated time. to_radio:
        // the moment it is placed in the socket's receive buffer; from_radio: the moment
        // the image's SEND executes. Cap 100000 entries ("dropped" beyond it).
        private const int LogCap = 100000;
        private readonly List<string> netLog = new List<string>();
        private bool netLogOn;
        private int netLogDropped;
        // runner log: always on (the runner saves it per test as net-log.jsonl). Head and tail (2026-12-09, the
        // flood tests filled the old flat cap of 200000 and lost every later datagram): the first RunHead entries are
        // kept, then the last RunTail in a ring; an entry pushed out of the ring counts in runLogDropped, and a read
        // shows the dropped span as one "gap" entry between the two (t_us of the last dropped entry).
        // RunHead and RunTail settable for the self-check only (tests/baseline/runlog_cap_check.py), never in a run
        public int RunHead { get; set; } = 100000;
        public int RunTail { get; set; } = 100000;
        private readonly List<string> runLog = new List<string>();
        private readonly Queue<string> runTail = new Queue<string>();
        private ulong runGapUs;
        // the self-check's fill: n entries of dir "fill" at the current emulated time, through RunAdd
        public void RunLogFill(int n)
        {
            lock(sync) for(int i = 0; i < n; i++) { ulong t = NowUs(); RunAdd("{\"t_us\": " + t + ", \"dir\": \"fill\", \"n\": " + i + "}", t); }
        }
        private void RunAdd(string e, ulong tUs)
        {
            if(runLog.Count < RunHead) { runLog.Add(e); return; }
            runTail.Enqueue(e);
            if(runTail.Count > RunTail) { runTail.Dequeue(); runLogDropped++; runGapUs = tUs; }
        }
        // the log as read: head, the gap entry if any, tail (indices shift if entries are dropped between two reads)
        private List<string> RunView()
        {
            if(runTail.Count == 0) return runLog;
            var all = new List<string>(runLog.Count + runTail.Count + 1);
            all.AddRange(runLog);
            if(runLogDropped > 0)
                all.Add("{\"t_us\": " + runGapUs + ", \"dir\": \"gap\", \"dropped\": " + runLogDropped
                    + ", \"note\": \"the runner log keeps the first " + RunHead + " and the last " + RunTail + " entries\"}");
            all.AddRange(runTail);
            return all;
        }
        // rf.log standby (2026-12-08): per peer "ip:port", the emulated us of its last datagrams written into an open
        // socket's receive buffer at radio ports 1024..1027 (the C and C ports, tb's B5.6 rule), the last 16 kept
        private readonly Dictionary<string, List<ulong>> ccRx = new Dictionary<string, List<ulong>>();

        // rx.overrun (2026-12-10, tb's T-B11-05 and T-B11-18): for ms of radio time the DDC0 socket (the open UDP socket
        // with source port 1035) shows TX_FSR 0, and a SEND on it in the window sends nothing (net.log "dropped",
        // reason "tx buffer full (rx.overrun)", since 2026-12-27 "signalled": "TIMEOUT") and ends with Sn_IR TIMEOUT, not
        // SEND_OK (the test method's chosen refusal signal, not the chip's); afterwards the true free space again
        public const int Ddc0Port = 1035;
        private ulong overrunUntilUs;
        private bool Overrun(int n)
        {
            var r = sreg[n];
            return overrunUntilUs != 0 && r[0x03] == 0x22 && U16(r, 0x04) == Ddc0Port && NowUs() < overrunUntilUs;
        }
        // the self-check's hooks (tests/baseline/rx_overrun_check.py, the model alone): socket n as UDP open on a port, its
        // transmit free size as the image reads it, and a SEND of len bytes
        public void TestUdpOpen(int n, int port) { lock(sync) { sreg[n][0x03] = 0x22; P16(sreg[n], 0x04, port); } }
        public int TestTxFree(int n) { lock(sync) return (ReadSocket(n, 0x20) << 8) | ReadSocket(n, 0x21); }
        public int TestIr(int n) { lock(sync) return sreg[n][0x02]; }
        public void TestIrClear(int n) { lock(sync) sreg[n][0x02] = 0; }
        public void TestSend(int n, int len) { lock(sync) { var r = sreg[n]; P16(r, 0x24, (U16(r, 0x24) + len) & 0xFFFF); Send(n); } }
        public string RxOverrun(int ms)
        {
            if(ms < 1 || ms > 60000) return "err ms must be 1 to 60000";
            int s = -1;
            ulong t;
            lock(sync)
            {
                for(int i = 0; i < Sockets; i++) if(sreg[i][0x03] == 0x22 && U16(sreg[i], 0x04) == Ddc0Port) { s = i; break; }
                if(s < 0) return "err no DDC0 socket open";
                t = NowUs();
                overrunUntilUs = t + (ulong)ms * 1000UL;
            }
            TraceEvt("\"kind\": \"rx_overrun\", \"ms\": " + ms + ", \"socket\": " + s);    // outside the lock (the agent's own)
            return "ok " + t + " " + s;
        }

        // the latest such delivery from peer at or before t_us, -1 if none since this emulator start (the agent asks)
        public long CcLastBefore(string peer, ulong tUs)
        {
            lock(ccRx)
            {
                List<ulong> l;
                if(peer == null || !ccRx.TryGetValue(peer, out l)) return -1;
                for(int i = l.Count - 1; i >= 0; i--) if(l[i] <= tUs) return (long)l[i];
                return -1;
            }
        }
        private int runLogDropped;
        public string RunLogRead(int from) { lock(sync) return Page(RunView(), from, runLogDropped, NowUs(), "entries"); }

        // eth.log (format v1.6): the MACRAW frames of socket 0 in emulated time, both ways, and the
        // frames the chip did not take ("dropped" with a reason). ethRun is always on (the runner
        // saves it per test as eth-log.jsonl).
        private readonly List<string> ethLog = new List<string>();
        private bool ethLogOn;
        private int ethLogDropped;
        // ethRun keeps its head and tail as the net.log runner log does (2026-12-09): the first RunHead entries, then
        // the last RunTail, one "gap" entry between them once entries were dropped
        private readonly List<string> ethRun = new List<string>();
        private readonly Queue<string> ethTail = new Queue<string>();
        private int ethRunDropped;
        private ulong ethGapUs;
        private void EthRunAdd(string e, ulong tUs)
        {
            if(ethRun.Count < RunHead) { ethRun.Add(e); return; }
            ethTail.Enqueue(e);
            if(ethTail.Count > RunTail) { ethTail.Dequeue(); ethRunDropped++; ethGapUs = tUs; }
        }
        private List<string> EthRunView()
        {
            if(ethTail.Count == 0) return ethRun;
            var all = new List<string>(ethRun.Count + ethTail.Count + 1);
            all.AddRange(ethRun);
            if(ethRunDropped > 0)
                all.Add("{\"t_us\": " + ethGapUs + ", \"dir\": \"gap\", \"dropped\": " + ethRunDropped
                    + ", \"note\": \"the runner log keeps the first " + RunHead + " and the last " + RunTail + " entries\"}");
            all.AddRange(ethTail);
            return all;
        }
        // the self-check's fill for the eth runner log, as RunLogFill
        public void EthRunFill(int n)
        {
            lock(sync) for(int i = 0; i < n; i++) { ulong t = NowUs(); EthRunAdd("{\"t_us\": " + t + ", \"dir\": \"fill\", \"n\": " + i + "}", t); }
        }
        private readonly bool macrawLenHeader = Environment.GetEnvironmentVariable("G7250_MACRAW_LEN_HEADER") == "1";
        public string EthLogStart() { lock(sync) { ethLog.Clear(); ethLogDropped = 0; ethLogOn = true; return "{\"t_us\": " + NowUs() + "}"; } }
        public string EthLogRead(int from) { lock(sync) return Page(ethLog, from, ethLogDropped, NowUs(), "entries"); }
        public string EthLogStop(int from) { lock(sync) { ethLogOn = false; return Page(ethLog, from, ethLogDropped, NowUs(), "entries"); } }
        public string EthRunRead(int from) { lock(sync) return Page(EthRunView(), from, ethRunDropped, NowUs(), "entries"); }

        private static string Mac(byte[] b, int o)
        {
            return b[o].ToString("x2") + ":" + b[o + 1].ToString("x2") + ":" + b[o + 2].ToString("x2") + ":"
                + b[o + 3].ToString("x2") + ":" + b[o + 4].ToString("x2") + ":" + b[o + 5].ToString("x2");
        }

        private void EthRecord(string dir, byte[] f, int off, int len, string reason = null)
        {
            var sb = new System.Text.StringBuilder();
            ulong tNow = NowUs();
            sb.Append("{\"t_us\": " + tNow + ", \"dir\": \"" + dir + "\", \"len\": " + len);
            if(len >= 14)
            {
                int et = (f[off + 12] << 8) | f[off + 13];
                sb.Append(", \"dst\": \"" + Mac(f, off) + "\", \"src\": \"" + Mac(f, off + 6) + "\", \"ethertype\": " + et);
                if(et == 0x0806 && len >= 42)
                    sb.Append(", \"arp\": {\"op\": " + ((f[off + 20] << 8) | f[off + 21]) + ", \"sha\": \"" + Mac(f, off + 22)
                        + "\", \"spa\": \"" + Ip(f, off + 28) + "\", \"tha\": \"" + Mac(f, off + 32) + "\", \"tpa\": \"" + Ip(f, off + 38) + "\"}");
                else
                {
                    var hx = new System.Text.StringBuilder();
                    for(int i = 0; i < Math.Min(len, 256); i++) hx.Append(f[off + i].ToString("x2"));
                    sb.Append(", \"hex\": \"" + hx + "\"");
                }
            }
            if(reason != null) sb.Append(", \"reason\": \"" + reason + "\"");
            if(dir != "from_radio" && curConflict != null) sb.Append(", \"conflict\": \"" + curConflict + "\"");
            if(dir != "from_radio" && curShift != 0) sb.Append(", \"shift_us\": " + curShift);
            if(dir != "from_radio" && curWall > 0) sb.Append(", \"t_wall\": " + curWall.ToString("F6", System.Globalization.CultureInfo.InvariantCulture));
            sb.Append("}");
            string e = sb.ToString();
            EthRunAdd(e, tNow);
            if(!ethLogOn) return;
            if(ethLog.Count >= LogCap) { ethLogDropped++; return; }
            ethLog.Add(e);
        }

        // key.log "hp": High Priority packets received on radio port 1027
        private readonly List<string> hpLog = new List<string>();
        private bool hpLogOn;
        private int hpLogDropped;

        // The time base (2026-12-02, the in-process reset study): emulated time as this model reads it starts at 0 again
        // after a power cycle in the process, as at a new emulator. 0 unless the agent sets it; never copied, restored or
        // compared by the power-on reset (G7250BenchAgent.KeepOf).
        private double timeBaseUs;
        public double TimeBaseUs { get { return timeBaseUs; } set { timeBaseUs = value; } }
        private ulong NowUs() { return machine == null ? 0 : (ulong)Math.Max(0.0, machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds - timeBaseUs); }

        private static string Ip(byte[] b, int o) { return b[o] + "." + b[o + 1] + "." + b[o + 2] + "." + b[o + 3]; }

        private long curShift;      // the delivery shift of the datagram being delivered (0 = on its spacing)
        private string curConflict; // ip.conflict auto: "set" or "already set" for the frame being delivered
        private static double WallNow() { return (DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds; }
        private double curWall;     // its host wall-clock arrival, epoch seconds (matches the bench's burst windows)

        private void NetRecord(string dir, int n, int radioPort, string peer, byte[] data, int off, int len, string reason = null, string signalled = null)
        {
            var hx = new System.Text.StringBuilder();
            for(int i = 0; i < Math.Min(16, len); i++) hx.Append(data[off + i].ToString("x2"));
            ulong tNow = NowUs();
            string e = "{\"t_us\": " + tNow + ", \"dir\": \"" + dir + "\", \"socket\": " + n + ", \"radio_port\": " + radioPort
                + ", \"peer\": \"" + peer + "\", \"len\": " + len + ", \"head\": \"" + hx + "\""
                + (reason != null ? ", \"reason\": \"" + reason + "\"" : "")
                + (signalled != null ? ", \"signalled\": \"" + signalled + "\"" : "")
                + (dir != "from_radio" && curShift != 0 ? ", \"shift_us\": " + curShift : "")
                + (dir != "from_radio" && curWall > 0 ? ", \"t_wall\": " + curWall.ToString("F6", System.Globalization.CultureInfo.InvariantCulture) : "")
                + (dir != "from_radio" && curInjected ? ", \"injected\": true" : "")
                + (dir != "from_radio" && curWall > 0 ? ", \"host_delay_us\": " + (long)((WallNow() - curWall) * 1e6) : "") + "}";
            RunAdd(e, tNow);
            if(!netLogOn) return;
            if(netLog.Count >= LogCap) { netLogDropped++; return; }
            netLog.Add(e);
        }

        private static string Page(List<string> log, int from, int dropped, ulong now, string key)
        {
            const int PageMax = 5000;
            from = Math.Max(0, Math.Min(from, log.Count));
            int to = Math.Min(log.Count, from + PageMax);
            return "{\"t_us\": " + now + ", \"count\": " + log.Count + ", \"dropped\": " + dropped + ", \"from\": " + from
                + ", \"next\": " + to + ", \"" + key + "\": [" + string.Join(", ", log.GetRange(from, to - from)) + "]}";
        }

        public string NetLogStart() { lock(sync) { netLog.Clear(); netLogDropped = 0; netLogOn = true; return "{\"t_us\": " + NowUs() + "}"; } }
        public string NetLogRead(int from) { lock(sync) return Page(netLog, from, netLogDropped, NowUs(), "entries"); }
        public string NetLogStop(int from) { lock(sync) { netLogOn = false; return Page(netLog, from, netLogDropped, NowUs(), "entries"); } }

        public void HpLogStart() { lock(sync) { hpLog.Clear(); hpLogDropped = 0; hpLogOn = true; } }
        public void HpLogStop() { lock(sync) hpLogOn = false; }
        public string HpLogRead(int from) { lock(sync) return Page(hpLog, from, hpLogDropped, NowUs(), "hp"); }

        // cpu.stall's on_hp (2026-12-22): each RECV on a port 1027 socket (the image's read of a High Priority datagram)
        // goes to the bench agent with its emulated time; the method is looked up once
        private object hpAgent;
        private System.Reflection.MethodInfo hpAgentRead;
        private bool hpAgentLooked;
        private void HpReadToAgent(ulong t)
        {
            if(!hpAgentLooked)
            {
                hpAgentLooked = true;
                IPeripheral ag;
                if(machine != null && machine.TryGetByName("sysbus.spi1.agent", out ag)) { hpAgent = ag; hpAgentRead = ag.GetType().GetMethod("HpRead"); }
            }
            if(hpAgentRead == null) return;
            try { hpAgentRead.Invoke(hpAgent, new object[] { t }); }
            catch(Exception) { }
        }

        // a trace event through the bench agent (hw.trace), as the link events
        private void TraceEvt(string body)
        {
            IPeripheral ag;
            if(machine == null || !machine.TryGetByName("sysbus.spi1.agent", out ag)) return;
            var m = ag.GetType().GetMethod("ExternalEvent");
            if(m == null) return;
            try { m.Invoke(ag, new object[] { body, false }); }
            catch(Exception) { }
        }

        // link changes as trace events (hw.trace kind "link"), through the bench agent
        private void LinkEvent()
        {
            IPeripheral ag;
            if(machine == null || !machine.TryGetByName("sysbus.spi1.agent", out ag)) return;
            var m = ag.GetType().GetMethod("ExternalEvent");
            if(m == null) return;
            try { m.Invoke(ag, new object[] { "\"kind\": \"link\", \"up\": " + (linkUp ? 1 : 0) + ", \"speed\": " + (linkUp ? (speed100 ? 100 : 10) : 0), true }); }
            catch(Exception) { }
        }

        // sock.log (format v1.7): every OPEN and CLOSE in emulated time, always on
        private readonly List<string> sockList = new List<string>();
        private int sockLogDropped;
        public string SockLogRead(int from) { lock(sync) return Page(sockList, from, sockLogDropped, NowUs(), "entries"); }

        // sock.log writes (2026-12-06, B2.3-l and B2.3-m, shape agreed with tb): with SockWrites set, one WRITE entry
        // for every image write to Sn_MR ("mr", the byte), Sn_PORT ("port", the 16-bit value, at the write of its low
        // byte 0x05), Sn_RXBUF_SIZE ("rxbuf") and Sn_TXBUF_SIZE ("txbuf", the register value: KB), a write of the
        // value already in force included. The runner adds "boot" and keeps the setting over power cycles.
        public bool SockWrites { get; set; }

        private void LogSocketWrite(int n, string reg, int value)
        {
            if(sockList.Count >= 100000) { sockLogDropped++; return; }
            sockList.Add("{\"t_us\": " + NowUs() + ", \"socket\": " + n + ", \"action\": \"WRITE\", \"reg\": \"" + reg
                + "\", \"value\": " + value + "}");
        }

        private void LogAddressWrite(string reg, int first)
        {
            if(sockList.Count >= 100000) { sockLogDropped++; return; }
            sockList.Add("{\"t_us\": " + NowUs() + ", \"socket\": null, \"action\": \"WRITE\", \"reg\": \"" + reg
                + "\", \"value\": \"" + common[first] + "." + common[first + 1] + "." + common[first + 2] + "."
                + common[first + 3] + "\"}");
        }

        // sock.log: "mode" the protocol (Sn_MR bits 3..0), "mr" the whole Sn_MR (the filter bits too; 2026-11-29);
        // an OPEN also "rxbuf" and "txbuf", the buffer sizes in KB in force at it (2026-12-06)
        private void LogSocket(string op, int n, byte[] r)
        {
            if(sockList.Count >= 100000) sockLogDropped++;
            else sockList.Add("{\"t_us\": " + NowUs() + ", \"socket\": " + n + ", \"action\": \"" + op.ToUpperInvariant()
                + "\", \"port\": " + U16(r, 0x04) + ", \"mode\": " + (r[0x00] & 0x0F) + ", \"mr\": " + r[0x00]
                + (op.ToUpperInvariant() == "OPEN" ? ", \"rxbuf\": " + r[0x1E] + ", \"txbuf\": " + r[0x1F] : "") + "}");
            if(string.IsNullOrEmpty(sockLog)) return;
            ulong t = NowUs();
            try
            {
                System.IO.File.AppendAllText(sockLog, "{\"t_us\": " + t + ", \"op\": \"" + op + "\", \"socket\": " + n
                    + ", \"port\": " + U16(r, 0x04) + ", \"mode\": " + (r[0x00] & 0x0F) + ", \"mr\": " + r[0x00] + "}\n");
            }
            catch(Exception) { }
        }

        public G7250Ch394(IMachine machine, string macAddress = "02:00:00:00:72:50", int bridgePort = 0)
        {
            this.machine = machine;
            mac = new byte[6];
            var parts = macAddress.Split(':');
            for(int i = 0; i < 6 && i < parts.Length; i++) mac[i] = Convert.ToByte(parts[i], 16);
            this.bridgePort = bridgePort;
            IRQ = new GPIO();
            for(int n = 0; n < Sockets; n++) { sreg[n] = new byte[0x40]; txbuf[n] = new byte[16384]; rxbuf[n] = new byte[16384]; }
            Reset();
            if(bridgePort > 0)
            {
                reader = new Thread(Connect) { IsBackground = true, Name = "ch394-bridge" };
                reader.Start();
            }
        }

        public GPIO IRQ { get; private set; }
        public ulong DatagramsSent { get { return sent; } }
        public ulong DatagramsReceived { get { return received; } }
        public ulong DatagramsDropped { get { return dropped; } }

        // ch394.silent (format v1.8): the chip gives no answer (MISO reads 0xFF, writes and
        // arriving datagrams ignored, INT# high) for the next SilentBoots MCU boots
        public int SilentBoots { get; set; }
        public bool SilentNow { get; set; }

        // ch394.silent until_us (2026-12-06, B2.3-ae, shape agreed with tb): no answer as above until emulated time
        // SilentUntilUs (us since this emulator's power-on), MCU resets in between included; at the first access at or
        // after it the chip comes up as after its own reset. -1: no hold.
        public long SilentUntilUs { get; set; } = -1;

        private bool HoldNow() { return SilentNow || (SilentUntilUs >= 0 && NowUs() < (ulong)SilentUntilUs); }

        // the hold's end, once: the chip's reset (the link as it is)
        private bool Quiet()
        {
            if(HoldNow()) return true;
            if(SilentUntilUs >= 0)
            {
                SilentUntilUs = -1;
                bool up = linkUp; Reset(); SetLink(up);
                this.Log(LogLevel.Info, "ch394: hold ended at {0} us, the chip as after its reset", NowUs());
            }
            return false;
        }

        public string HoldUntil(long t)
        {
            if(t < 0) { if(SilentUntilUs >= 0) { SilentUntilUs = 0; Quiet(); } return "ok -1"; }   // ends now: the chip's reset
            SilentUntilUs = t;
            if(HoldNow()) IRQ.Set(true);       // INT# inactive while held
            else Quiet();
            return "ok " + t;
        }

        // ch394.mac (0117, 2026-12-06): the chip's own MAC, the value SHAR takes at the chip's next reset (RST#, the
        // soft reset of MR bit 7, or a power-on); now true applies it at once as well (a power-on's start-up script,
        // before the machine runs). 12 hex digits, any value (zeros, ones and group addresses included).
        public string SetFactoryMac(string hex, bool now)
        {
            if(hex == null || hex.Length != 12) return "err mac: 12 hex digits";
            var b = new byte[6];
            for(int i = 0; i < 6; i++)
            {
                if(!byte.TryParse(hex.Substring(2 * i, 2), System.Globalization.NumberStyles.HexNumber, null, out b[i])) return "err mac: 12 hex digits";
            }
            lock(sync)
            {
                Array.Copy(b, mac, 6);
                if(now) Array.Copy(mac, 0, common, 0x09, 6);
            }
            return "ok " + FactoryMac;
        }

        public string FactoryMac { get { return BitConverter.ToString(mac).Replace("-", "").ToLowerInvariant(); } }

        // macraw.fail (format v1.6 item 4, 2026-11-28): every OPEN of socket 0 in MACRAW fails (Sn_SR stays
        // SOCK_CLOSED 0x00), on every try, until cleared; the runner carries it over power cycles
        public bool MacrawFail { get; set; }

        // an MCU reset of any kind (from the bench agent): the next boot is silent or not
        public void McuBoot()
        {
            if(SilentBoots > 0) { SilentBoots--; SilentNow = true; } else SilentNow = false;
            this.Log(LogLevel.Info, "ch394: MCU boot, silent {0}, silent boots left {1}", SilentNow, SilentBoots);
        }

        // The power-on reset (2026-12-02, the in-process reset study; G7250BenchAgent.PowerOn puts every other field back
        // to its value as built). The bridge connection stays: a real restart makes it again, and the runner's bridge
        // keeps its end. The timers this chip started go first; after the fields are back, Reset sets the registers and
        // the IRQ line from them as at power-on.
        public string[] PowerOnKeep { get { return new[] { "link", "stream", "reader" }; } }

        public void PowerOnCleanup()
        {
            lock(sync)
            {
                if(renegTimer != null) renegTimer.Enabled = false;
                if(paceTimer != null) paceTimer.Enabled = false;
                if(injTimer != null) injTimer.Enabled = false;
            }
        }

        public void PowerOnDone() { Reset(); }

        public void Reset()
        {
            lock(sync)
            {
                Array.Clear(common, 0, common.Length);
                Array.Copy(mac, 0, common, 0x09, 6);
                common[0x19] = 0x07; common[0x1A] = 0xD0;   // RTR 2000
                common[0x1B] = 0x08;                        // RCR
                common[0x39] = 0x04;                        // VERSIONR (W5500 value; HYPOTHESIS for the CH394)
                SetPhy();
                for(int n = 0; n < Sockets; n++)
                {
                    Array.Clear(sreg[n], 0, 0x40);
                    sreg[n][0x1E] = 2; sreg[n][0x1F] = 2;    // 2 KiB buffers
                    sreg[n][0x2C] = 0xFF;                    // Sn_IMR
                    sreg[n][0x12] = 0x05; sreg[n][0x13] = 0xB4;
                    sreg[n][0x16] = 0x80;                    // TTL
                }
                phase = 0;
            }
            UpdateIrq();
        }

        // test-bench fixture link.set: 0 = link down, 10 or 100 Mbit/s full duplex
        public void SetLink(bool up) { lock(sync) { linkUp = up; SetPhy(); } LinkEvent(); }
        // A change between two link speeds goes through auto-negotiation, as a real PHY's does: the link goes down
        // at once and comes up at the new speed RenegotiationUs of emulated time later (2026-12-01; before, the speed
        // changed in one step with the link up, so a packet sent in the image's detection window still went out:
        // T-B5-12). Stand-in 1.5 s: IEEE 802.3 clause 28 auto-negotiation, break_link_timer 1200 to 1500 ms (public
        // standard, not measured on this unit); the CH394 material gives no figure. Settable (G7250_LINK_RENEG_US);
        // 0 gives the one-step change. Down (0) and up from down change at once, as before.
        public ulong RenegotiationUs { get; set; } = 1500000;
        private Antmicro.Renode.Peripherals.Timers.LimitTimer renegTimer;
        private int renegTarget;
        public void SetLinkSpeed(int mbps)
        {
            bool reneg;
            lock(sync) reneg = linkUp && mbps > 0 && (mbps == 100) != speed100 && RenegotiationUs > 0;
            if(!reneg)
            {
                lock(sync) { if(renegTimer != null) renegTimer.Enabled = false; linkUp = mbps > 0; speed100 = mbps != 10; SetPhy(); }
                LinkEvent();
                this.Log(LogLevel.Info, "CH394: link {0}", mbps > 0 ? mbps + " Mbit/s" : "down");
                return;
            }
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                lock(sync)
                {
                    linkUp = false; SetPhy(); renegTarget = mbps;
                    if(renegTimer == null)
                    {
                        renegTimer = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "ch394reneg", 1UL << 40,
                            direction: Antmicro.Renode.Time.Direction.Ascending, enabled: false,
                            workMode: Antmicro.Renode.Time.WorkMode.OneShot, eventEnabled: true);
                        renegTimer.LimitReached += OnRenegotiated;
                    }
                    renegTimer.Enabled = false;
                    renegTimer.Value = (1UL << 40) - RenegotiationUs;
                    renegTimer.Enabled = true;
                }
                LinkEvent();
                done.Set();
            });
            done.Wait(30000);
            this.Log(LogLevel.Info, "CH394: link down for renegotiation, up at {0} Mbit/s in {1} us", mbps, RenegotiationUs);
        }
        private void OnRenegotiated()
        {
            lock(sync) { linkUp = true; speed100 = renegTarget != 10; SetPhy(); }
            LinkEvent();
            this.Log(LogLevel.Info, "CH394: link {0} Mbit/s after renegotiation", renegTarget);
        }
        public int LinkSpeed { get { return linkUp ? (speed100 ? 100 : 10) : 0; } }

        // PHYCFGR: RST/OPMD/OPMDC as written, DPX (bit 2), SPD (bit 1, 1 = 100 Mbit/s), LNK (bit 0)
        private void SetPhy() { common[0x2E] = (byte)(0xB8 | 0x04 | (speed100 ? 2 : 0) | (linkUp ? 1 : 0)); }

        private static int U16(byte[] r, int a) { return (r[a] << 8) | r[a + 1]; }
        private static void P16(byte[] r, int a, int v) { r[a] = (byte)(v >> 8); r[a + 1] = (byte)v; }
        private int BufSize(int n, bool tx) { int k = sreg[n][tx ? 0x1F : 0x1E]; return (k == 0 ? 0 : k) * 1024; }

        public byte Transmit(byte data)
        {
            if(Quiet()) return 0xFF;
            byte outb = 0;
            bool cmd = false; int cmdSock = 0; bool regWrite = false;
            lock(sync)
            {
                if(phase == 0) { addr = data << 8; phase = 1; }
                else if(phase == 1) { addr |= data; phase = 2; }
                else if(phase == 2) { bsb = (data >> 3) & 0x1F; write = ((data >> 2) & 1) != 0; phase = 3; }
                else
                {
                    int a = addr & 0xFFFF;
                    if(bsb == 0) { if(write) { WriteCommon(a, data); regWrite = true; } else outb = ReadCommon(a); }
                    else
                    {
                        int n = (bsb - 1) / 4, kind = (bsb - 1) % 4;
                        if(n < Sockets)
                        {
                            if(kind == 0)
                            {
                                if(write) { cmd = WriteSocket(n, a & 0x3F, data); cmdSock = n; regWrite = true; }
                                else outb = ReadSocket(n, a & 0x3F);
                            }
                            // buffer index = (16-bit address) mod size; size 0 = no buffer (writes ignored,
                            // reads 0). For a size that is not a power of two the mapping of the 16-bit
                            // pointer onto the buffer is not documented (CH394DS1): emulator assumption.
                            else if(kind == 1) { int sz = BufSize(n, true); if(sz > 0) { if(write) { txbuf[n][(a & 0xFFFF) % sz] = data; if(sockDiagEnv != null) SockDiagTx(n, a); } else outb = txbuf[n][(a & 0xFFFF) % sz]; } else if(!write) outb = 0; }
                            else if(kind == 2) { int sz = BufSize(n, false); if(sz > 0) { if(write) rxbuf[n][(a & 0xFFFF) % sz] = data; else outb = rxbuf[n][(a & 0xFFFF) % sz]; } else if(!write) outb = 0; }
                        }
                    }
                    addr++;
                }
            }
            if(softReset) { softReset = false; bool up = linkUp; Reset(); SetLink(up); }
            var addrMsg = addressPending;
            if(addrMsg != null) { addressPending = null; ToBridge(3, addrMsg); }
            // INT# follows every register write: commands and Sn_INT clears, and also the enables
            // (SINTE 0x18, GINTE 0x16, Sn_INTE 0x2C), so enabling with a flag already set asserts it
            if(cmd || regWrite) UpdateIrq();
            return outb;
        }

        private void WriteCommon(int a, byte v)
        {
            if(a >= common.Length) return;
            if(a == 0x15 || a == 0x16 || a == 0x18) IrqDiag("write", a, v);
            if(a == 0x15) { common[a] &= (byte)~v; return; }    // IR: write 1 to clear
            if(a == 0x17 || a == 0x39) return;                       // SIR, VERSIONR: read-only
            if(a == 0x2E) { common[a] = (byte)((common[a] & 0x07) | (v & 0xF8)); return; }
            common[a] = v;
            // sock.log address writes (2026-12-13, tb through the coordinator): with SockWrites set, a WRITE entry
            // with socket null at the image's write of the last byte of the gateway, subnet mask and source address
            if(SockWrites && (a == 0x04 || a == 0x08 || a == 0x12))
                LogAddressWrite(a == 0x04 ? "gateway" : a == 0x08 ? "subnet" : "source_ip", a - 3);
            if(a == 0x12)
                this.Log(LogLevel.Info, "[CH394 model] source IP set to {0}.{1}.{2}.{3}", common[0x0F], common[0x10], common[0x11], common[0x12]);
            // the source address is reported at the write of its last byte, 0.0.0.0 included (2026-12-14, the
            // coordinator's go after ek29: the image gives its address up after a DHCPNAK or at the lease's end);
            // a subnet write only while the source address is not 0.0.0.0
            if(a == 0x12 || (a == 0x08 && (common[0x0F] | common[0x10] | common[0x11] | common[0x12]) != 0))
            {
                var ip = new byte[8];
                Array.Copy(common, 0x0F, ip, 0, 4);
                Array.Copy(common, 0x05, ip, 4, 4);
                addressPending = ip;          // sent to the runner after this SPI byte (outside the lock)
            }
            if(a == 0x00 && (v & 0x80) != 0) softReset = true;      // MR.RST: done after this byte
        }

        private byte ReadCommon(int a)
        {
            if(a >= common.Length) return 0;
            if(a == 0x17)
            {
                byte sir = 0;
                for(int n = 0; n < Sockets; n++) if((sreg[n][0x02] & sreg[n][0x2C]) != 0) sir |= (byte)(1 << n);
                return sir;
            }
            IrqDiagRead(a, common[a]);
            return common[a];
        }

        private bool WriteSocket(int n, int a, byte v)
        {
            var r = sreg[n];
            switch(a)
            {
                case 0x01: SockDiag(n, "cmd", ", \"v\": " + v); Command(n, v); r[0x01] = 0; return true;
                case 0x02: SockDiag(n, "ir_clear", ", \"v\": " + v); r[0x02] &= (byte)~v; return true;   // Sn_IR: write 1 to clear
                case 0x03: case 0x20: case 0x21: case 0x22: case 0x23: case 0x26: case 0x27: case 0x2A: case 0x2B: return false;   // read-only
                default:
                    r[a] = v;
                    if(a == 0x25) SockDiag(n, "tx_wr", ", \"v\": " + U16(r, 0x24));
                    if(SockWrites)
                    {
                        if(a == 0x00) LogSocketWrite(n, "mr", v);
                        else if(a == 0x05) LogSocketWrite(n, "port", U16(r, 0x04));
                        else if(a == 0x1E) LogSocketWrite(n, "rxbuf", v);
                        else if(a == 0x1F) LogSocketWrite(n, "txbuf", v);
                    }
                    return false;
            }
        }

        private byte ReadSocket(int n, int a)
        {
            var r = sreg[n];
            switch(a)
            {
                case 0x20: case 0x21:
                {
                    int free = Overrun(n) ? 0 : Math.Max(0, BufSize(n, true) - ((U16(r, 0x24) - U16(r, 0x22)) & 0xFFFF));
                    if(a == 0x21 && sockDiagEnv != null) SockDiagFsr(n, free);
                    return (byte)(a == 0x20 ? free >> 8 : free);
                }
                case 0x26: case 0x27:
                {
                    int used = (U16(r, 0x2A) - U16(r, 0x28)) & 0xFFFF;
                    return (byte)(a == 0x26 ? used >> 8 : used);
                }
                default:
                    if(a == 0x01 || a == 0x02) SockDiagRead(n, a, r[a]);
                    return r[a];
            }
        }

        // the chip's ARP in UDP mode is not modelled (gate review 11 F3, way A): named once per boot at the
        // first UDP SEND, once when the image has FARP (MODE bit 1) set, once per socket at its first SEND_MAC
        private bool arpNoted, farpNoted;
        private readonly bool[] sendMacNoted = new bool[8];
        private void NoteArp(int n, bool sendMac)
        {
            if(!arpNoted)
            {
                arpNoted = true;
                this.Log(LogLevel.Warning, "CH394: not modelled: ARP in UDP mode (SEND delivers at once, no ARP on the link, Sn_DMAC not filled, no TIMEOUT; CH394DS1 V1.2 table 7-9)");
            }
            if(!farpNoted && (common[0x00] & 0x02) != 0)
            {
                farpNoted = true;
                this.Log(LogLevel.Warning, "CH394: not modelled: FARP (MODE bit 1 set): no forced ARP request before the UDP send");
            }
            if(sendMac && !sendMacNoted[n])
            {
                sendMacNoted[n] = true;
                this.Log(LogLevel.Warning, "CH394: not modelled: SEND_MAC on socket {0}: sent as SEND, Sn_DMAC not used", n);
            }
        }

        private void Command(int n, byte c)
        {
            var r = sreg[n];
            switch(c)
            {
                case 0x01: // OPEN
                {
                    int proto = r[0x00] & 0x0F;
                    P16(r, 0x22, 0); P16(r, 0x24, 0); P16(r, 0x28, 0); P16(r, 0x2A, 0);
                    LogSocket("open", n, r);
                    if(proto == 0x02) r[0x03] = 0x22;                      // SOCK_UDP
                    else if(proto == 0x04 && n == 0 && MacrawFail) r[0x03] = 0x00;   // macraw.fail: the OPEN fails
                    else if(proto == 0x04 && n == 0) r[0x03] = 0x42;       // SOCK_MACRAW, socket 0 only (HYPOTHESIS: W5500)
                    else
                    {
                        r[0x03] = proto == 0x01 ? (byte)0x13 : (byte)0x00;
                        this.Log(LogLevel.Warning, "not modelled: CH394/Sn_MR protocol 0x{0:X2} (socket {1})", proto, n);
                    }
                    break;
                }
                case 0x10: LogSocket("close", n, r); r[0x03] = 0x00; break;   // CLOSE
                case 0x20: case 0x21:                                      // SEND, SEND_MAC
                    if(r[0x03] == 0x22) NoteArp(n, c == 0x21);
                    Send(n);
                    break;
                case 0x40:                                                 // RECV: RX_RD already updated
                {
                    ulong tr = NowUs();
                    RunAdd("{\"t_us\": " + tr + ", \"dir\": \"recv\", \"socket\": " + n + ", \"radio_port\": " + U16(r, 0x04)
                        + ", \"left\": " + ((U16(r, 0x2A) - U16(r, 0x28)) & 0xFFFF) + "}", tr);
                    if(U16(r, 0x04) == 1027) HpReadToAgent(tr);
                }
                    break;
                default:
                    this.Log(LogLevel.Warning, "not modelled: CH394/Sn_CR command 0x{0:X2} (socket {1})", c, n);
                    break;
            }
        }

        private void Send(int n)
        {
            var r = sreg[n];
            int rd = U16(r, 0x22), wr = U16(r, 0x24), size = BufSize(n, true);
            int len = size == 0 ? 0 : (wr - rd) & 0xFFFF;
            var data = new byte[len];
            for(int i = 0; i < len; i++) data[i] = txbuf[n][((rd + i) & 0xFFFF) % size];
            SockDiag(n, "send", ", \"tx_rd\": " + rd + ", \"tx_wr\": " + wr + ", \"len\": " + len);
            P16(r, 0x22, wr);
            // rx.overrun (since 2026-12-27, the coordinator's go after fw-m4's T-B11-18 finding): a SEND on the DDC0 socket
            // inside the overrun window ends with Sn_IR TIMEOUT (bit 3), not SEND_OK, and sends nothing; TX_RD has moved to
            // TX_WR. TIMEOUT is this test method's chosen refusal signal, not the chip's behaviour: HIS 40 gives INT_TIMEOUT
            // for an ARP time-out and says nothing on what a full window signals; the method only needs the loss to be
            // visible to the image instead of silent. Before, it raised SEND_OK and dropped the frame silently.
            if(r[0x03] == 0x22 && Overrun(n))
            {
                r[0x02] |= 0x08;                                           // TIMEOUT
                dropped++;
                NetRecord("dropped", n, U16(r, 0x04), Ip(r, 0x0C) + ":" + U16(r, 0x10), data, 0, len, "tx buffer full (rx.overrun)", "TIMEOUT");
                return;
            }
            r[0x02] |= 0x10;                                               // SEND_OK
            if(r[0x03] == 0x42)
            {
                // MACRAW: the TX bytes are one Ethernet frame (HYPOTHESIS: W5500, no FCS, no padding)
                if(!linkUp) { dropped++; EthRecord("dropped", data, 0, len, "link down"); return; }
                EthRecord("from_radio", data, 0, len);
                sent++;
                ulong tf = NowUs();
                var rf = new byte[8 + len];
                for(int i = 0; i < 8; i++) rf[i] = (byte)(tf >> (56 - 8 * i));
                Array.Copy(data, 0, rf, 8, len);
                ToBridge(10, rf);
                return;
            }
            if(r[0x03] != 0x22) return;
            if(!linkUp) { dropped++; return; }                        // no link: the datagram is lost
            var frame = new byte[8 + len];
            frame[0] = r[0x04]; frame[1] = r[0x05];                        // source port
            Array.Copy(r, 0x0C, frame, 2, 4);                              // destination IP
            frame[6] = r[0x10]; frame[7] = r[0x11];                        // destination port
            Array.Copy(data, 0, frame, 8, len);
            NetRecord("from_radio", n, U16(r, 0x04), Ip(r, 0x0C) + ":" + U16(r, 0x10), data, 0, len);
            sent++;
            ulong ts = NowUs();
            var tframe = new byte[8 + frame.Length];
            for(int i = 0; i < 8; i++) tframe[i] = (byte)(ts >> (56 - 8 * i));
            Array.Copy(frame, 0, tframe, 8, frame.Length);
            ToBridge(6, tframe);
        }

        // a datagram from the network: srcIP(4) srcPort(2) dstPort(2) flags(1) data
        private void Deliver(byte[] p) { Deliver(p, 0, 0); }

        private void Deliver(byte[] p, long shiftUs, double wall)
        {
            if(p.Length < 9) return;
            if((p[8] & 0x04) != 0) { DeliverFrame(p, shiftUs, wall); return; }
            int dport = (p[6] << 8) | p[7];
            bool bcast = (p[8] & 1) != 0;
            bool hasDst = (p[8] & 2) != 0;                  // a frame of type 8: the destination IP after the data
            int len = p.Length - 9 - (hasDst ? 4 : 0);
            if(len < 0) return;
            bool ok = false;
            lock(sync)
            {
                curShift = shiftUs; curWall = wall;
                curInjected = curInjectedNext; curInjectedNext = false;
                string peer = Ip(p, 0) + ":" + ((p[4] << 8) | p[5]);
                if(!linkUp) { dropped++; NetRecord("dropped", -1, dport, peer, p, 9, len, "link down"); return; }
                if(hasDst && !bcast)
                {
                    // the chip takes a unicast only for its own address (SIPR), as in UDP mode on the hardware
                    int d = p.Length - 4;
                    if(p[d] != common[0x0F] || p[d + 1] != common[0x10] || p[d + 2] != common[0x11] || p[d + 3] != common[0x12])
                    {
                        int sn = -1;
                        for(int n = 0; n < Sockets && sn < 0; n++) if(sreg[n][0x03] == 0x22 && U16(sreg[n], 0x04) == dport) sn = n;
                        dropped++;
                        NetRecord("dropped", sn, dport, peer, p, 9, len, "not our address");
                        return;
                    }
                }
                for(int n = 0; n < Sockets && !ok; n++)
                {
                    var r = sreg[n];
                    if(r[0x03] != 0x22 || U16(r, 0x04) != dport) continue;
                    if(bcast && (r[0x00] & 0x40) != 0) continue;              // BCASTB
                    int size = BufSize(n, false);
                    if(size == 0) { dropped++; NetRecord("dropped", n, dport, peer, p, 9, len, "no buffer"); ok = true; break; }   // no receive buffer
                    int used = (U16(r, 0x2A) - U16(r, 0x28)) & 0xFFFF;
                    if(size - used < 8 + len) { dropped++; NetRecord("dropped", n, dport, peer, p, 9, len, "buffer full"); ok = true; break; }
                    int wr = U16(r, 0x2A);
                    var hdr = new byte[] { p[0], p[1], p[2], p[3], p[4], p[5], (byte)(len >> 8), (byte)len };
                    for(int i = 0; i < 8; i++) rxbuf[n][((wr + i) & 0xFFFF) % size] = hdr[i];
                    for(int i = 0; i < len; i++) rxbuf[n][((wr + 8 + i) & 0xFFFF) % size] = p[9 + i];
                    P16(r, 0x2A, (wr + 8 + len) & 0xFFFF);
                    NetRecord("to_radio", n, dport, Ip(p, 0) + ":" + ((p[4] << 8) | p[5]), p, 9, len);
                    if(dport >= 1024 && dport <= 1027)
                        lock(ccRx)
                        {
                            string key = Ip(p, 0) + ":" + ((p[4] << 8) | p[5]);
                            List<ulong> l;
                            if(!ccRx.TryGetValue(key, out l)) ccRx[key] = l = new List<ulong>();
                            l.Add(NowUs());
                            if(l.Count > 16) l.RemoveAt(0);
                        }
                    if(hpLogOn && dport == 1027)
                    {
                        if(hpLog.Count >= LogCap) hpLogDropped++;
                        else hpLog.Add("{\"t_us\": " + NowUs() + ", \"seq\": " + (len >= 4 ? (((uint)p[9] << 24) | ((uint)p[10] << 16) | ((uint)p[11] << 8) | p[12]).ToString() : "null")
                            + ", \"b4\": " + (len > 4 ? p[13].ToString() : "null") + ", \"b5\": " + (len > 5 ? p[14].ToString() : "null") + "}");
                    }
                    r[0x02] |= 0x04;                                         // RECV
                    received++;
                    ok = true;
                }
                if(!ok) { dropped++; NetRecord("dropped", -1, dport, peer, p, 9, len, "no socket"); }
            }
            UpdateIrq();
        }

        // an Ethernet frame from the bridge (type 11, kept inside behind 9 bytes with flags bit 2):
        // into socket 0's RX buffer when it is open in MACRAW and Sn_MR lets it through
        private void DeliverFrame(byte[] p, long shiftUs, double wall)
        {
            int len = p.Length - 9;
            if(len < 14) return;
            // ip.conflict auto (format v1.6, an emulator assumption): an ARP frame from arp.peer whose
            // sender IP is the chip's own non-zero SIPR sets IR bit 7 (CONFLICT) when it arrives
            bool raised = false;
            string conflict = null;     // eth.log: "set", or "already set" when IR bit 7 was set before
            if((p[8] & 0x08) != 0 && len >= 42 && p[9 + 12] == 0x08 && p[9 + 13] == 0x06)
                lock(sync)
                {
                    bool zero = (common[0x0F] | common[0x10] | common[0x11] | common[0x12]) == 0;
                    if(linkUp && !zero && p[9 + 28] == common[0x0F] && p[9 + 29] == common[0x10] && p[9 + 30] == common[0x11] && p[9 + 31] == common[0x12])
                    {
                        conflict = (common[0x15] & 0x80) != 0 ? "already set" : "set";
                        common[0x15] |= 0x80;
                        raised = true;
                    }
                }
            if(raised) { this.Log(LogLevel.Info, "CH394: IP conflict (auto): an ARP frame with the chip's own address"); UpdateIrq(); }
            lock(sync)
            {
                curShift = shiftUs; curWall = wall;
                curConflict = conflict;
                curInjected = false;
                var r = sreg[0];
                if(!linkUp) { dropped++; EthRecord("dropped", p, 9, len, "link down"); return; }
                if(r[0x03] != 0x42) { dropped++; EthRecord("dropped", p, 9, len, "no socket"); return; }
                bool bcast = true, own = true;
                for(int i = 0; i < 6; i++) { bcast &= p[9 + i] == 0xFF; own &= p[9 + i] == common[0x09 + i]; }
                bool mcast = !bcast && (p[9] & 1) != 0;
                int et = (p[9 + 12] << 8) | p[9 + 13];
                byte mr = r[0x00];
                string why = null;
                // Sn_MODE (Sn_MR) in MACRAW, CH394DS1 V1.2 table 7-8 (§7.2.1, p. 15): bit 7 MFEN passes only the
                // chip's own MAC and broadcast (no multicast: gate review 11 F1); bit 6 BCASTB blocks broadcast;
                // bit 5 MMB blocks multicast, with no MFEN condition (F2); bit 4 MIP6B blocks IPv6. The first
                // that matches names the drop. With none set, every frame is taken (an emulator assumption:
                // the datasheet says what each bit drops, not what an unfiltered socket takes).
                if(bcast && (mr & 0x40) != 0) why = "broadcast blocked (BCASTB)";
                else if(mcast && (mr & 0x20) != 0) why = "multicast blocked (MMB)";
                else if((mr & 0x80) != 0 && !bcast && !own) why = "MAC filter (MFEN)";
                else if((mr & 0x10) != 0 && et == 0x86DD) why = "IPv6 blocked (MIP6B)";
                if(why != null) { dropped++; EthRecord("dropped", p, 9, len, why); return; }
                int size = BufSize(0, false);
                if(size == 0) { dropped++; EthRecord("dropped", p, 9, len, "no buffer"); return; }
                int used = (U16(r, 0x2A) - U16(r, 0x28)) & 0xFFFF;
                if(size - used < 2 + len) { dropped++; EthRecord("dropped", p, 9, len, "buffer full"); return; }
                int wr = U16(r, 0x2A);
                int hv = macrawLenHeader ? len + 2 : len;
                rxbuf[0][(wr & 0xFFFF) % size] = (byte)(hv >> 8);
                rxbuf[0][((wr + 1) & 0xFFFF) % size] = (byte)hv;
                for(int i = 0; i < len; i++) rxbuf[0][((wr + 2 + i) & 0xFFFF) % size] = p[9 + i];
                P16(r, 0x2A, (wr + 2 + len) & 0xFFFF);
                r[0x02] |= 0x04;                                         // RECV
                received++;
                EthRecord("to_radio", p, 9, len);
            }
            UpdateIrq();
        }

        // icmp.unreach (B11.10, 2026-12-06): the chip reports an ICMP port unreachable now, as if the host at ip:port had
        // answered a datagram with one: UIPR (0x0028..0x002B) the host's address, UPORTR (0x002C..0x002D) the port, IR
        // bit 6 (UNREACH) set. The addresses and the bit are the W5500 register map, which the CH394 follows (his/40);
        // CH394DS1 V1.2 §7.1.7 (GINT UNREACH, UNIP, UNPORT) not yet checked against them.
        public string UnreachRaise(string ip, int port)
        {
            var p = ip.Split('.');
            if(p.Length != 4 || port < 0 || port > 65535) return "err ip a.b.c.d, port 0..65535";
            var b = new byte[4];
            for(int i = 0; i < 4; i++) if(!byte.TryParse(p[i], out b[i])) return "err ip a.b.c.d, port 0..65535";
            bool was;
            lock(sync)
            {
                was = (common[0x15] & 0x40) != 0;
                Array.Copy(b, 0, common, 0x28, 4);
                common[0x2C] = (byte)(port >> 8); common[0x2D] = (byte)port;
                common[0x15] |= 0x40;
            }
            IrqDiag("raise_unreach", 0x15, common[0x15]);
            UpdateIrq();
            this.Log(LogLevel.Info, "CH394: ICMP port unreachable for {0}:{1} raised by the bench", ip, port);
            return "{\"t_us\": " + NowUs() + ", \"already_set\": " + (was ? "true" : "false") + "}";
        }

        // ip.conflict raise (format v1.6): IR bit 7 (CONFLICT) set now
        public string ConflictRaise()
        {
            bool was;
            lock(sync) { was = (common[0x15] & 0x80) != 0; common[0x15] |= 0x80; }
            IrqDiag("raise_conflict", 0x15, common[0x15]);
            UpdateIrq();
            this.Log(LogLevel.Info, "CH394: IP conflict raised by the bench");
            // already_set: the image had not cleared the bit of an earlier conflict, so this one adds nothing
            return "{\"t_us\": " + NowUs() + ", \"already_set\": " + (was ? "true" : "false") + "}";
        }

        private void UpdateIrq()
        {
            if(SilentUntilUs >= 0 && NowUs() < (ulong)SilentUntilUs) { IRQ.Set(true); return; }   // until_us hold: INT# inactive
            bool pending;
            lock(sync)
            {
                byte sir = 0;
                for(int n = 0; n < Sockets; n++) if((sreg[n][0x02] & sreg[n][0x2C]) != 0) sir |= (byte)(1 << n);
                pending = (sir & common[0x18]) != 0 || (common[0x15] & common[0x16]) != 0;
            }
            IRQ.Set(!pending);   // INT# is active low
            if(!string.IsNullOrEmpty(irqDiag) && diagIrq != !pending) { diagIrq = !pending; IrqDiag("int_n", 0, pending ? 0 : 1); }
        }

        // input 0 = CS# (low starts a frame), input 1 = RST# (low resets the chip)
        public void OnGPIO(int number, bool value)
        {
            if(number == 0 && !value) { lock(sync) phase = 0; }
            else if(number == 1 && !value) { bool up = linkUp; Reset(); SetLink(up); }
        }

        public void FinishTransmission() { }

        // ---- arrival pacing in emulated time ----
        // A datagram enters the socket buffer at the emulated time that keeps its host
        // spacing: emulated anchor + (host arrival - host anchor), the anchor taken at the
        // start of a burst (100 ms of host silence). Never earlier than the emulated now.
        // When that is impossible (emulated time already past the target, or the target
        // more than 20 ms ahead: the burst is re-anchored), the datagram's shift is
        // recorded ("shift_us" in net.log and the runner log).
        private readonly System.Diagnostics.Stopwatch hostClock = System.Diagnostics.Stopwatch.StartNew();
        private double hostAnchorUs = -1, lastHostUs = -1e12;
        private ulong emuAnchorUs;
        private readonly Queue<Tuple<ulong, byte[], long, double>> pending = new Queue<Tuple<ulong, byte[], long, double>>();
        private Antmicro.Renode.Peripherals.Timers.LimitTimer paceTimer;
        private const double BurstGapUs = 100000, MaxLeadUs = 20000;
        // the endpoint's time_scale (emulated / wall) for runs where the bench stretches its
        // host spacing by 1 / time_scale: host offsets are scaled back into emulated time
        private readonly double timeScale = ParseScale(Environment.GetEnvironmentVariable("G7250_TIME_SCALE"));
        private static double ParseScale(string v)
        {
            double d;
            return double.TryParse(v, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out d) && d > 0 ? d : 1.0;
        }

        private void Arrive(byte[] p, double captureWall = 0)
        {
            if(Quiet()) return;
            double wall = captureWall > 0 ? captureWall : (DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
            if(machine == null) { Deliver(p, 0, wall); return; }
            double host = hostClock.Elapsed.TotalMilliseconds * 1000.0;
            ulong now = NowUs();
            long shift = 0;
            ulong target;
            lock(paceSync)
            {
                if(host - lastHostUs > BurstGapUs / timeScale || hostAnchorUs < 0) { hostAnchorUs = host; emuAnchorUs = now; }
                lastHostUs = host;
                double t = emuAnchorUs + (host - hostAnchorUs) * timeScale;
                if(t > now + MaxLeadUs)
                {
                    shift = (long)(now - t);                 // negative: delivered earlier than its spacing
                    hostAnchorUs = host; emuAnchorUs = now; t = now;
                }
                ulong ideal = (ulong)Math.Max(0, t);
                target = Math.Max(ideal, now);
                if(target > ideal) shift = (long)(target - ideal);   // positive: later than its spacing
                // keep the order of arrival
                if(pending.Count > 0) target = Math.Max(target, LastTarget());
                if(target <= now && pending.Count == 0) { }
                else
                {
                    pending.Enqueue(Tuple.Create(target, p, shift, wall));
                    // the timer only from the emulation thread (this is the bridge's thread;
                    // arming it here while the emulation's pace callback waits for paceSync
                    // deadlocks)
                    machine.LocalTimeSource.ExecuteInNearestSyncedState(ts => { lock(paceSync) ArmPace(); });
                    return;
                }
            }
            Deliver(p, shift, wall);
        }

        private readonly object paceSync = new object();
        private ulong lastTarget;
        private ulong LastTarget() { return lastTarget; }

        private void ArmPace()
        {
            if(pending.Count == 0) return;
            lastTarget = Math.Max(lastTarget, pending.Peek().Item1);
            foreach(var x in pending) lastTarget = Math.Max(lastTarget, x.Item1);
            if(paceTimer == null)
            {
                paceTimer = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "ch394pace", 1UL << 40,
                    direction: Antmicro.Renode.Time.Direction.Ascending, enabled: false,
                    workMode: Antmicro.Renode.Time.WorkMode.Periodic, eventEnabled: true);
                paceTimer.LimitReached += OnPace;
            }
            ulong now = NowUs(), head = pending.Peek().Item1;
            ulong d = head > now ? head - now : 1;
            paceTimer.Enabled = false;
            paceTimer.Value = (1UL << 40) - d;
            paceTimer.Enabled = true;
        }

        private void OnPace()
        {
            var due = new List<Tuple<ulong, byte[], long, double>>();
            lock(paceSync)
            {
                paceTimer.Enabled = false;
                ulong now = NowUs();
                while(pending.Count > 0 && pending.Peek().Item1 <= now) due.Add(pending.Dequeue());
                if(pending.Count > 0) ArmPace();
            }
            foreach(var x in due) Deliver(x.Item2, x.Item3, x.Item4);
        }

        // ---- net.inject (format v1.7): datagrams placed at exact emulated offsets ----
        // The base time is taken on the emulation thread; every datagram then goes through
        // Deliver, the same receive path as a bridged one (socket by port, buffer size, the
        // drop rule, the header into Sn_RX, RECV), marked "injected" in the logs.
        private readonly List<Tuple<ulong, byte[]>> injQueue = new List<Tuple<ulong, byte[]>>();
        private Antmicro.Renode.Peripherals.Timers.LimitTimer injTimer;
        private bool curInjected;

        // srcIp "a.b.c.d", ports, offsets in us from now, payloads; returns the placing times
        public string Inject(string srcIp, int fromPort, int toPort, string offsetsCsv, string payloadsCsv)
        {
            var ip = srcIp.Split('.');
            var offs = offsetsCsv.Split(',');
            var pls = payloadsCsv.Split(',');
            if(offs.Length != pls.Length || ip.Length != 4) return null;
            var done = new System.Threading.ManualResetEventSlim(false);
            var times = new ulong[offs.Length];
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                ulong now = NowUs();
                lock(paceSync)
                {
                    for(int k = 0; k < offs.Length; k++)
                    {
                        string hx = pls[k];
                        var data = new byte[hx.Length / 2];
                        for(int i = 0; i < data.Length; i++) data[i] = Convert.ToByte(hx.Substring(2 * i, 2), 16);
                        var p = new byte[9 + data.Length];
                        for(int i = 0; i < 4; i++) p[i] = byte.Parse(ip[i], System.Globalization.CultureInfo.InvariantCulture);
                        p[4] = (byte)(fromPort >> 8); p[5] = (byte)fromPort; p[6] = (byte)(toPort >> 8); p[7] = (byte)toPort; p[8] = 0;
                        Array.Copy(data, 0, p, 9, data.Length);
                        ulong at = now + ulong.Parse(offs[k], System.Globalization.CultureInfo.InvariantCulture);
                        times[k] = at;
                        injQueue.Add(Tuple.Create(at, p));
                    }
                    injQueue.Sort((a, b) => a.Item1.CompareTo(b.Item1));
                    ArmInject();
                }
                done.Set();
            });
            if(!done.Wait(30000)) return null;
            return string.Join(",", times);
        }

        private void ArmInject()
        {
            if(injQueue.Count == 0) return;
            if(injTimer == null)
            {
                injTimer = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "ch394inject", 1UL << 40,
                    direction: Antmicro.Renode.Time.Direction.Ascending, enabled: false,
                    workMode: Antmicro.Renode.Time.WorkMode.Periodic, eventEnabled: true);
                injTimer.LimitReached += OnInject;
            }
            ulong now = NowUs(), head = injQueue[0].Item1;
            injTimer.Enabled = false;
            if(head <= now) { OnInject(); return; }
            injTimer.Value = (1UL << 40) - (head - now);
            injTimer.Enabled = true;
        }

        private void OnInject()
        {
            var due = new List<Tuple<ulong, byte[]>>();
            lock(paceSync)
            {
                if(injTimer != null) injTimer.Enabled = false;
                ulong now = NowUs();
                while(injQueue.Count > 0 && injQueue[0].Item1 <= now) { due.Add(injQueue[0]); injQueue.RemoveAt(0); }
            }
            foreach(var x in due)
            {
                long late = (long)(NowUs() - x.Item1);
                curInjectedNext = true;
                Deliver(x.Item2, late, 0);
            }
            lock(paceSync) ArmInject();
        }
        private bool curInjectedNext;

        // ---- duc.feed (2026-12-15, tb 2b43eeea through the coordinator): a DUC0 feed the emulator makes on its own radio
        // clock, one packet each period into the receive path as from the host and port given, marked injected like
        // net.inject's. Packet (tb's t_m3_power.packet, 1444 B): u32 big-endian sequence (first seq_start, +1 a packet);
        // 240 samples of I then Q, each signed 24-bit two's complement big-endian; I = trunc(amp x 8388607 x cos(2 pi f n
        // / rate)), Q = trunc(amp x 8388607 x sin(...)), n the sample index from the first packet (f = 0: I constant, Q 0).
        // Period = 240 samples at the rate. Stops on DucFeedStop, and at a power cycle or cut (a new emulator).
        private Antmicro.Renode.Peripherals.Timers.LimitTimer feedTimer;
        private byte[] feedHead;            // the 9-byte receive-path header: source IP, ports, flags
        private int feedRate;
        private double feedAmp, feedTone;
        private long feedSeq, feedN, feedCount;
        private ulong feedFirstUs, feedLastUs;
        public bool FeedRunning { get { return (feedTimer != null && feedTimer.Enabled) || feedXMode == "pause"; } }   // a paused feed still runs

        public string DucFeedStart(string srcIp, int fromPort, int toPort, int rateKsps, double amp, double toneHz, long seqStart)
        {
            var ip = srcIp.Split('.');
            if(ip.Length != 4) return "err bad host";
            if(FeedRunning) return "err running: stop first";
            ulong period = (ulong)Math.Round(240.0 * 1000.0 / rateKsps);     // us
            string res = null;
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                lock(paceSync)
                {
                    feedHead = new byte[9];
                    for(int i = 0; i < 4; i++) feedHead[i] = byte.Parse(ip[i], System.Globalization.CultureInfo.InvariantCulture);
                    feedHead[4] = (byte)(fromPort >> 8); feedHead[5] = (byte)fromPort; feedHead[6] = (byte)(toPort >> 8); feedHead[7] = (byte)toPort; feedHead[8] = 0;
                    feedRate = rateKsps; feedAmp = amp; feedTone = toneHz; feedSeq = seqStart; feedN = 0; feedCount = 0;
                    feedTimer = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "ducfeed", period,
                        direction: Antmicro.Renode.Time.Direction.Ascending, enabled: false,
                        workMode: Antmicro.Renode.Time.WorkMode.Periodic, eventEnabled: true);
                    feedTimer.LimitReached += FeedTick;
                    feedFirstUs = NowUs();
                }
                FeedTick();                 // the first packet now, the next each period
                lock(paceSync) { feedTimer.Enabled = true; res = "{\"t_us\": " + feedFirstUs + ", \"period_us\": " + period + "}"; }
                done.Set();
            });
            if(!done.Wait(30000)) return "err emulator not ready";
            return res;
        }

        // duc.feed pause and ahead (2026-12-26, tb through the coordinator, for T-B10-58's drain): both act on the running
        // feed, on the emulator's clock. Pause: from the call's time t0 no packet for N us; at t0 + N the next packet (next
        // sequence number, the sample index going on), then every period from there. Ahead: n packets more at t0, t0 + S,
        // ... on the next numbers; the regular ticks keep their own grid. One at a time; stop cancels either.
        private Antmicro.Renode.Peripherals.Timers.LimitTimer feedXTimer;    // one-shot: the pause's end or the next extra
        private string feedXMode;          // null, "pause" or "ahead"
        private int feedXLeft;             // extras still to send
        private ulong feedXSpacing, feedXPeriod;

        private void FeedXArm(ulong inUs)
        {
            if(feedXTimer == null)
            {
                feedXTimer = new Antmicro.Renode.Peripherals.Timers.LimitTimer(machine.ClockSource, 1000000, this, "ducfeedx", 1UL << 40,
                    direction: Antmicro.Renode.Time.Direction.Ascending, enabled: false,
                    workMode: Antmicro.Renode.Time.WorkMode.OneShot, eventEnabled: true);
                feedXTimer.LimitReached += FeedXFire;
            }
            feedXTimer.Enabled = false;
            feedXTimer.Value = (1UL << 40) - Math.Max(1UL, inUs);
            feedXTimer.Enabled = true;
        }

        private void FeedXFire()
        {
            string mode;
            lock(paceSync)
            {
                if(feedXTimer != null) feedXTimer.Enabled = false;
                mode = feedXMode;
                if(mode == null || feedHead == null) return;
            }
            FeedTick();
            lock(paceSync)
            {
                if(mode == "pause")
                {
                    feedXMode = null;
                    if(feedTimer != null) { feedTimer.Value = 0; feedTimer.Enabled = true; }   // every period from here
                }
                else if(--feedXLeft > 0) FeedXArm(feedXSpacing);
                else feedXMode = null;
            }
        }

        public string DucFeedPause(long n)
        {
            if(n < 1 || n > 10000000) return "err pause_us must be 1 to 10000000";
            string res = null;
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                lock(paceSync)
                {
                    if(!FeedRunning) res = "err not running";
                    else if(feedXMode != null) res = "err busy: a pause or ahead in progress";
                    else
                    {
                        ulong t0 = NowUs();
                        feedTimer.Enabled = false;
                        feedXMode = "pause";
                        FeedXArm((ulong)n);
                        ulong period = (ulong)Math.Round(240.0 * 1000.0 / feedRate);
                        res = "{\"t_us\": " + t0 + ", \"resume_us\": " + (t0 + (ulong)n) + ", \"next_seq\": " + feedSeq + ", \"period_us\": " + period + "}";
                    }
                }
                done.Set();
            });
            if(!done.Wait(30000)) return "err emulator not ready";
            return res;
        }

        public string DucFeedAhead(int n, long spacingUs)
        {
            if(n < 1 || n > 64) return "err ahead must be 1 to 64";
            if(spacingUs < 0 || spacingUs > 100000) return "err spacing_us must be 0 to 100000";
            string res = null;
            var done = new System.Threading.ManualResetEventSlim(false);
            machine.LocalTimeSource.ExecuteInNearestSyncedState(ts =>
            {
                long first = -1, last = -1;
                ulong t0 = 0;
                bool go = false;
                lock(paceSync)
                {
                    if(!FeedRunning) res = "err not running";
                    else if(feedXMode != null) res = "err busy: a pause or ahead in progress";
                    else { go = true; t0 = NowUs(); feedXMode = "ahead"; feedXSpacing = (ulong)spacingUs; }
                }
                if(go)
                {
                    // with S = 0 every extra goes now; otherwise the first now and the rest on the one-shot timer
                    int nowCount = spacingUs == 0 ? n : 1;
                    for(int k = 0; k < nowCount; k++)
                    {
                        lock(paceSync) { if(first < 0) first = feedSeq; }
                        FeedTick();
                    }
                    lock(paceSync)
                    {
                        feedXLeft = n - nowCount;
                        // the numbers the extras take if no regular tick falls between them (reported as planned)
                        last = first + n - 1;
                        if(feedXLeft > 0) FeedXArm(feedXSpacing); else feedXMode = null;
                        ulong period = (ulong)Math.Round(240.0 * 1000.0 / feedRate);
                        res = "{\"t_us\": " + t0 + ", \"last_us\": " + (t0 + (ulong)(n - 1) * (ulong)spacingUs) + ", \"first_seq\": " + first
                            + ", \"last_seq\": " + last + ", \"period_us\": " + period + "}";
                    }
                }
                done.Set();
            });
            if(!done.Wait(30000)) return "err emulator not ready";
            return res;
        }

        public string DucFeedStop()
        {
            lock(paceSync)
            {
                feedXMode = null; feedXLeft = 0;
                if(feedXTimer != null) feedXTimer.Enabled = false;
                if(feedTimer != null) feedTimer.Enabled = false;
                return "{\"count\": " + feedCount + ", \"last_seq\": " + (feedCount > 0 ? (feedSeq - 1).ToString(System.Globalization.CultureInfo.InvariantCulture) : "null")
                    + ", \"t_us\": " + NowUs() + "}";
            }
        }

        // the packet body for the next sequence number, tb's layout byte for byte
        public static byte[] DucPacket(long seq, long n0, double amp, double toneHz, int rateKsps)
        {
            var d = new byte[4 + 240 * 6];
            d[0] = (byte)(seq >> 24); d[1] = (byte)(seq >> 16); d[2] = (byte)(seq >> 8); d[3] = (byte)seq;
            const double FS = 8388607.0;
            for(int k = 0; k < 240; k++)
            {
                double ph = 2 * Math.PI * toneHz * (n0 + k) / (rateKsps * 1000.0);
                long i = (long)Math.Truncate(amp * FS * (toneHz == 0 ? 1.0 : Math.Cos(ph)));
                long q = toneHz == 0 ? 0 : (long)Math.Truncate(amp * FS * Math.Sin(ph));
                int o = 4 + 6 * k;
                d[o] = (byte)(i >> 16); d[o + 1] = (byte)(i >> 8); d[o + 2] = (byte)i;
                d[o + 3] = (byte)(q >> 16); d[o + 4] = (byte)(q >> 8); d[o + 5] = (byte)q;
            }
            return d;
        }

        private void FeedTick()
        {
            byte[] p;
            lock(paceSync)
            {
                if(feedHead == null) return;
                var d = DucPacket(feedSeq, feedN, feedAmp, feedTone, feedRate);
                p = new byte[9 + d.Length];
                Array.Copy(feedHead, p, 9);
                Array.Copy(d, 0, p, 9, d.Length);
                feedSeq = (feedSeq + 1) & 0xFFFFFFFFL; feedN += 240; feedCount++; feedLastUs = NowUs();
            }
            curInjectedNext = true;
            Deliver(p, 0, 0);
        }

        // ---- local link to the test-bench runner ----
        private void Connect()
        {
            for(int tries = 0; tries < 600 && link == null; tries++)
            {
                try { var c = new TcpClient(); c.Connect("127.0.0.1", bridgePort); link = c; stream = c.GetStream(); }
                catch(Exception) { Thread.Sleep(100); }
            }
            if(stream == null) { this.Log(LogLevel.Warning, "CH394 bridge: no runner on port {0}", bridgePort); return; }
            this.Log(LogLevel.Info, "CH394 bridge connected on port {0}", bridgePort);
            var head = new byte[3];
            try
            {
                while(true)
                {
                    if(!ReadFull(head, 3)) break;
                    int len = (head[1] << 8) | head[2];
                    var p = new byte[len];
                    if(!ReadFull(p, len)) break;
                    if(head[0] == 2) Arrive(p);
                    else if(head[0] == 7 && p.Length >= 8)
                    {
                        // the bridge's capture time (epoch us) in front of the datagram
                        ulong cap = 0;
                        for(int i = 0; i < 8; i++) cap = (cap << 8) | p[i];
                        var q = new byte[p.Length - 8];
                        Array.Copy(p, 8, q, 0, q.Length);
                        Arrive(q, cap / 1e6);
                    }
                    else if((head[0] == 11 || head[0] == 12) && p.Length >= 8 + 14)
                    {
                        // type 11: capture time(8) and an Ethernet frame for MACRAW socket 0; kept
                        // inside behind 9 bytes with flags bit 2, so it keeps its place among the datagrams
                        ulong cap = 0;
                        for(int i = 0; i < 8; i++) cap = (cap << 8) | p[i];
                        var q = new byte[9 + p.Length - 8];
                        q[8] = (byte)(head[0] == 12 ? 0x0C : 0x04);    // 12: ip.conflict auto (flags bit 3)
                        Array.Copy(p, 8, q, 9, p.Length - 8);
                        Arrive(q, cap / 1e6);
                    }
                    else if(head[0] == 8 && p.Length >= 8 + 13)
                    {
                        // type 8: capture time(8) srcIP(4) dstIP(4) srcPort(2) dstPort(2) flags(1) data;
                        // kept inside as srcIP srcPort dstPort flags|2 data dstIP (Deliver checks the destination)
                        ulong cap = 0;
                        for(int i = 0; i < 8; i++) cap = (cap << 8) | p[i];
                        int dl = p.Length - 21;
                        var q = new byte[9 + dl + 4];
                        Array.Copy(p, 8, q, 0, 4);
                        Array.Copy(p, 16, q, 4, 5);
                        q[8] |= 2;
                        Array.Copy(p, 21, q, 9, dl);
                        Array.Copy(p, 12, q, 9 + dl, 4);
                        Arrive(q, cap / 1e6);
                    }
                }
            }
            catch(Exception) { }
        }

        private bool ReadFull(byte[] b, int n)
        {
            int k = 0;
            while(k < n) { int r = stream.Read(b, k, n - k); if(r <= 0) return false; k += r; }
            return true;
        }

        public bool PowerOff { get; set; }     // the supply is off (a cut): nothing leaves the chip
        private void ToBridge(byte type, byte[] p)
        {
            if(PowerOff) return;
            var s = stream;
            if(s == null) return;
            var f = new byte[3 + p.Length];
            f[0] = type; f[1] = (byte)(p.Length >> 8); f[2] = (byte)p.Length;
            Array.Copy(p, 0, f, 3, p.Length);
            try { lock(s) s.Write(f, 0, f.Length); } catch(Exception) { }
        }
    }
}
