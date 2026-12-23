// Flash timing, lock and power-loss layer on Renode 1.17's STM32H7_FlashController
// (clean-room, ST RM0468 flash chapter), see docs/FLASH-model.md.
// Renode's controller programs and erases correctly but instantly and accepts
// FLASH_CR1 writes while locked. Through bus hooks on the controller this layer:
//   - ignores FLASH_CR1 writes while CR1.LOCK is set (RM0468)
//   - keeps a sector erase (SER + START) or bank erase (BER + START) busy for
//     eraseSectorUs / eraseBankUs of emulated time: SR1 reads BSY and QW until
//     then (0 = instant, the controller's own behaviour). The durations are
//     parameters: the STM32H725/735 datasheet values are not set yet
//   - an instruction fetch from the flash bank (0x08000000..0x080FFFFF) while
//     the erase is busy stalls the core until it ends, as the bus does; each
//     such fetch is counted (FetchesDuringErase, FirstFetchPc)
//   - records at each erase start PRIMASK and the watchdog's refresh count, and
//     at the end the refreshes during the erase (ST-05 evidence)
//   - power loss during an erase: the sector content is the snapshot taken at
//     START with the first fraction (elapsed / duration) erased (HYPOTHESIS:
//     linear progress; the real content of an interrupted erase is undefined);
//     DumpFlash applies this before the runner keeps the flash over a power cycle
//   - counts programmed flash words by the controller's end-of-programming flag
//     (a new EOP seen in SR1 with PG set; re-armed when CCR1 clears EOP) and can
//     stop the core after the k-th one (CutAfterWords), for power-loss checks.
//     This relies on the image clearing EOP after each word; the harness checks
//     the count against the flash content.
//   - CutDuringErase(fraction): stops the core at that fraction of the next erase
// Format v1.8 (docs/FLASH-model.md): erase durations per PSIZE (DS13311 Rev 5 Table 48),
// the erase done here to 0xFF (Renode's controller does not see START), flash.log,
// flash.fault, flash.ecc (flags and FLASH_ECC_FA1R), option-byte writes refused.
// A program over a word that is not virgin keeps old AND new and marks the word with a double ECC
// error (RM0468 4.3.9, 2026-12-13). Not modelled: the flash-word programming duration, the 256-bit
// write buffer rules (all-ones writes, FW, INCERR), the bus error of a double ECC error, read-while-write on bank 2.
using System;
using System.Collections.Generic;
using System.Text;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.CPU;
using Antmicro.Renode.Peripherals.IRQControllers;
using Antmicro.Renode.Peripherals.Timers;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    public class G7250FlashTiming : IDoubleWordPeripheral, IKnownSize
    {
        private const long CR1 = 0x00C, SR1 = 0x010;
        private const uint LOCK = 1u << 0, SER = 1u << 2, BER = 1u << 3, START = 1u << 7;
        private const uint BSY = 1u << 0, QW = 1u << 2, EOP = 1u << 16, PG = 1u << 1;
        private const ulong FlashBase = 0x08000000UL, FlashEnd = 0x08100000UL, SectorSize = 0x20000UL;

        private readonly IMachine machine;
        private readonly LimitTimer busy, cut;
        private readonly object sync = new object();
        private readonly ulong eraseSectorUs, eraseBankUs;
        private bool erasing, stalled, hooked, blockHook;
        private uint lastCr1 = LOCK;          // CR1 reset value: locked
        private int keyStep;
        private bool eopSeen;
        private ulong eraseStartUs, eraseLenUs, eraseAddr, eraseSize;
        private byte[] snapshot;
        private double cutFraction = -1;
        private long cutAfter = -1;
        private ulong words;

        public G7250FlashTiming(IMachine machine, long eraseSectorUs = 0, long eraseBankUs = 0)
        {
            this.machine = machine;
            this.eraseSectorUs = (ulong)Math.Max(0, eraseSectorUs);
            this.eraseBankUs = (ulong)Math.Max(0, eraseBankUs);
            busy = new LimitTimer(machine.ClockSource, 1000000, this, "flash-busy", 1UL << 40,
                                  direction: Direction.Descending, enabled: false,
                                  workMode: WorkMode.Periodic, eventEnabled: true);
            busy.LimitReached += Done;
            eccTimer = new LimitTimer(machine.ClockSource, 1000000, this, "flash-ecc", 1UL << 40, direction: Direction.Descending,
                                      enabled: false, workMode: WorkMode.OneShot, eventEnabled: true);
            eccTimer.LimitReached += delegate { lock(sync) { eccTimer.Enabled = false; if((lastCr1 & PG) == 0) { if(eccRefresh) DropEccHooks(); eccRefresh = false; RestoreEcc(); } } };
            cut = new LimitTimer(machine.ClockSource, 1000000, this, "flash-cut", 1UL << 40,
                                 direction: Direction.Descending, enabled: false,
                                 workMode: WorkMode.Periodic, eventEnabled: true);
            cut.LimitReached += () =>
            {
                cut.Enabled = false;
                Stop("cut during erase");
            };
            Hook();
        }

        // ---- evidence for the harness ----
        public ulong Erases { get; private set; }
        public ulong FetchesDuringErase { get; private set; }
        public ulong FirstFetchPc { get; private set; }
        public string PrimaskAtErase { get; private set; } = "";
        public ulong RefreshesDuringLastErase { get; private set; }
        public ulong WordsProgrammed { get { return words; } }
        public bool Erasing { get { return erasing; } }
        public bool StoppedByCut { get; private set; }    // also: the state of the supply, read by the watchdog's Boot
        public long FreezeUs { get; private set; } = -1;  // host time of the copy at the cut (-1: none)
        public ulong EopReads { get; private set; }       // SR1 reads with EOP while PG (diagnostics)
        public ulong WordsNotFound { get; private set; }  // an EOP with no changed word found
        // The host cost of finding each programmed word (T-EMU-67), by the way it was found: "next" (the word after
        // the last one), "sector" (a scan of the last word's sector), "bank" (a scan of the whole bank: the first
        // word after an erase or a reset, or a word in another sector), "none" (nothing changed). Host
        // microseconds in total and at most, per way; the emulated clock does not run while they are spent.
        public ulong FindNext { get; private set; }
        public ulong FindSector { get; private set; }
        public ulong FindBank { get; private set; }
        public long FindNextUs { get; private set; }
        public long FindSectorUs { get; private set; }
        public long FindBankUs { get; private set; }
        public long FindMaxUs { get; private set; }
        private int findWay;                  // 0 next, 1 sector, 2 bank, 3 none
        public string StopReason { get; private set; } = "";
        private ulong refreshesAtStart;

        public void CutAfterWords(long k) { lock(sync) { cutAfter = k; words = 0; } }
        // a new power.cut replaces one still armed (also one placed in an erase that runs now)
        public void ClearCuts()
        {
            lock(sync) { cutAfter = -1; cutAtAddress = 0; cutFraction = -1; cut.Enabled = false; }
        }
        public bool NotifyCut { get; set; }   // power.cut from the bench: the runner power-cycles

        // ---- format v1.8: erase durations per PSIZE from ST DS13311 Rev 5 Table 48, ----
        // ---- flash.log, the program address of every flash word, slot.corrupt      ----
        // sector (128 KiB) erase, typical and maximum, s, for PSIZE x8, x16, x32, x64 (x64 is
        // not listed: typical as x32, maximum as x8, "the longest listed figure")
        private static readonly double[] SectorTyp = { 2.0, 1.8, 1.1, 1.1 }, SectorMax = { 4.0, 3.6, 2.2, 4.0 };
        private static readonly double[] BankTyp = { 13, 8, 6, 5 }, BankMax = { 26, 16, 12, 10 };
        private bool stretch;                 // flash.timing {stretch: true}: every erase at its maximum
        private long eraseOverrideUs = -1;    // flash.timing {erase_us}: a fixed duration instead
        public void SetStretch(bool on) { lock(sync) stretch = on; }
        public void SetEraseUs(long us) { lock(sync) eraseOverrideUs = us; }
        public string TimingJson()
        {
            lock(sync)
                return "{\"erase_us\": " + (eraseOverrideUs >= 0 ? eraseOverrideUs.ToString() : "null") + ", \"stretch\": " + (stretch ? "true" : "false")
                    + ", \"program_us\": 0, \"t_erase_max_us\": " + (long)(SectorMax[3] * 1e6)
                    + ", \"source\": \"DS13311 Rev 5 Table 48 (x64 not listed: typical as x32, maximum as x8); program time not modelled\"}";
        }

        private ulong EraseUs(bool bank, int psize)
        {
            if(eraseOverrideUs >= 0) return (ulong)eraseOverrideUs;
            if(eraseSectorUs > 0 && !bank) return eraseSectorUs;     // the runner's --flash-erase-us
            double s = bank ? (stretch ? BankMax[psize] : BankTyp[psize]) : (stretch ? SectorMax[psize] : SectorTyp[psize]);
            return (ulong)(s * 1e6);
        }

        private readonly List<string> flashLog = new List<string>();
        private int flashLogDropped;
        private byte[] shadow;                 // the bank as last seen, to find each programmed word
        private ulong lastProg = 0;            // address of the last programmed flash word
        private int progEntry = -1;            // index of the open "program" entry (coalesced runs)
        // a program entry is one run of back-to-back words: it is closed at a reset, at a pause of
        // more than ProgramPauseUs of emulated time between two words, at any other operation
        // and at a read of the log
        public int ProgramPauseUs { get; set; } = 1000;
        private ulong progStart, progEnd; private int progWords; private ulong progT, progLastT; private string progFpga;
        private bool progOver;                 // the open entry is an overwrite of a word that was not virgin
        private bool progSame;                 // the open entry is a word whose programming changed no byte
        public ulong Overwrites { get; private set; }   // programs over a word that was not virgin (RM0468 4.3.9)
        public string FlashLogRead(int from)
        {
            lock(sync)
            {
                CloseProgram();
                from = Math.Max(0, Math.Min(from, flashLog.Count));
                int to = Math.Min(flashLog.Count, from + 5000);
                return "{\"t_us\": " + NowUs() + ", \"count\": " + flashLog.Count + ", \"dropped\": " + flashLogDropped
                    + ", \"from\": " + from + ", \"next\": " + to + ", \"entries\": [" + string.Join(", ", flashLog.GetRange(from, to - from)) + "]}";
            }
        }
        private void Add(string e) { if(frozen != null) return; if(flashLog.Count >= 100000) flashLogDropped++; else flashLog.Add(e); }
        private static int Sector(ulong a) { return (int)((a - FlashBase) / SectorSize); }
        // fpga_bus at an operation's start: "open" while a bus cycle is open, i.e. STB (PE9,
        // his/80) is an output driven low; "idle" otherwise (GPIOE MODER and ODR, RM0468)
        private string FpgaBus()
        {
            uint moder = machine.SystemBus.ReadDoubleWord(0x58021000UL);
            uint odr = machine.SystemBus.ReadDoubleWord(0x58021014UL);
            bool stbOut = ((moder >> 18) & 3u) == 1u;
            return stbOut && ((odr >> 9) & 1u) == 0 ? "open" : "idle";
        }

        // The FPGA bus over an operation (2026-12-22, the coordinator for T-B5-22 with the flash-work hold): the port E
        // model's bus state and counters (G7250GpioeFpga BusState, by reflection) at the start and at the end.
        // fpga_bus_during: low_held_start/_end (CMD and STB both outputs driven low), low_breaks (falls of that state
        // between), bus_cycles (STB rises), driven_start/_end (any of the bus pins an output), drive_starts (rises).
        private object gpe;
        private ulong[] BusSnap()
        {
            try
            {
                if(gpe == null) { IPeripheral g; if(!machine.TryGetByName("sysbus.gpioPortE", out g)) return null; gpe = g; }
                var t = gpe.GetType();
                Func<string, object> v = n => { var pr = t.GetProperty(n); return pr == null ? null : pr.GetValue(gpe); };
                object a = v("BusLowHeld"), b = v("BusDriven"), c = v("BusLowBreaks"), d = v("BusDriveStarts"), e = v("BusCycles");
                if(a == null || b == null || c == null || d == null || e == null) return null;
                return new ulong[] { (bool)a ? 1UL : 0UL, (bool)b ? 1UL : 0UL, (ulong)c, (ulong)d, (ulong)e };
            }
            catch(Exception) { return null; }
        }
        private static string BusDuring(ulong[] a, ulong[] b)
        {
            if(a == null || b == null) return ", \"fpga_bus_during\": null";
            return ", \"fpga_bus_during\": {\"low_held_start\": " + (a[0] == 1 ? "true" : "false") + ", \"low_held_end\": " + (b[0] == 1 ? "true" : "false")
                + ", \"low_breaks\": " + (b[2] - a[2]) + ", \"bus_cycles\": " + (b[4] - a[4])
                + ", \"driven_start\": " + (a[1] == 1 ? "true" : "false") + ", \"driven_end\": " + (b[1] == 1 ? "true" : "false")
                + ", \"drive_starts\": " + (b[3] - a[3]) + "}";
        }
        private ulong[] eraseBus0, progBus0, progBus1;

        private void EnsureShadow()
        {
            if(shadow == null) shadow = machine.SystemBus.ReadBytes(FlashBase, (int)(FlashEnd - FlashBase));
        }

        // the flash word the last EOP belongs to: the one after the last programmed word
        // normally; else the first changed word in that sector; else anywhere in the bank
        private void FindProgrammed()
        {
            var sw = System.Diagnostics.Stopwatch.StartNew();
            findWay = 0;
            FindProgrammedWord();
            long us = sw.ElapsedTicks * 1000000L / System.Diagnostics.Stopwatch.Frequency;
            if(findWay == 0) { FindNext++; FindNextUs += us; }
            else if(findWay == 1) { FindSector++; FindSectorUs += us; }
            else if(findWay == 2) { FindBank++; FindBankUs += us; }
            if(us > FindMaxUs) FindMaxUs = us;
        }

        private void FindProgrammedWord()
        {
            EnsureShadow();
            ulong found = 0;
            ulong cand = lastProg != 0 ? lastProg + 32 : 0;
            if(cand != 0 && cand + 32 <= FlashEnd && Changed(cand)) found = cand;
            if(found == 0 && lastProg != 0)
            {
                ulong s0 = FlashBase + (ulong)Sector(lastProg) * SectorSize;
                findWay = 1;
                found = Scan(s0, s0 + SectorSize);
            }
            if(found == 0) { findWay = 2; found = Scan(FlashBase, FlashEnd); }
            ulong eopA = EopAddress();
            if(found != 0 && eopA != 0 && found != eopA) EopAddressDiffers++;
            if(found == 0)
            {
                // no byte changed: all ones over erased cells, or the same data over a word that holds it. The cells
                // and their ECC stay as they are; the controller names the word (an entry of its own, same_data true)
                findWay = 3; WordsNotFound++;
                if(eopA == 0) return;
                SameData++;
                CloseProgram();
                progEntry = 1; progStart = eopA; progEnd = eopA + 32; progWords = 1; progT = NowUs(); progLastT = progT; progFpga = FpgaBus(); progBus0 = progBus1 = BusSnap();
                progSame = true;
                lastProg = eopA;
                return;
            }
            if(TakeFault("program"))
            {
                // the word is not programmed: the array keeps its old content; the flag is set
                var old = new byte[32];
                Array.Copy(shadow, (int)(found - FlashBase), old, 0, 32);
                machine.SystemBus.WriteBytes(old, found);
                CloseProgram();
                if(!string.IsNullOrEmpty(faultFlag)) errFlags |= Flags[faultFlag];
                Add("{\"t_us\": " + NowUs() + ", \"op\": \"program\", \"bank\": 1, \"sector\": " + Sector(found)
                    + ", \"address\": \"0x" + found.ToString("X8") + "\", \"len\": 32, \"words\": 1, \"result\": \"error:" + faultFlag
                    + "\", \"fpga_bus\": \"" + FpgaBus() + "\"}");
                return;
            }
            var w = machine.SystemBus.ReadBytes(found, 32);
            int so = (int)(found - FlashBase);
            bool virgin = true;
            for(int i = 0; i < 32; i++) if(shadow[so + i] != 0xFF) { virgin = false; break; }
            if(!virgin)
            {
                // RM0468 Rev 3, 4.3.9: a program only resets bitcells to 0 (a 1 comes back only with an erase), and
                // "It is not recommended to overwrite a Flash word that is not virgin. The result may lead to an
                // inconsistent ECC code that will be systematically reported" (4.7.7, SNECCERR/DBECCERR). Renode's
                // controller stores the new bytes as written; here the word keeps old AND new, and it is marked with
                // a double ECC error (which of the two a real word reports depends on its ECC bits: HYPOTHESIS, the
                // stricter one). The same data written again changes no cell and is not found here (findWay 3): no
                // mark, as the cells and their ECC bits stay as they are. Since 2026-12-13 (before: stored as written).
                for(int i = 0; i < 32; i++) w[i] &= shadow[so + i];
                machine.SystemBus.WriteBytes(w, found);
                eccWords[found] = true;
                eccLifted = true;            // PG is set: the marks go in with the others 1 us after PG is cleared
                Overwrites++;
            }
            Array.Copy(w, 0, shadow, so, 32);
            // coalesce back-to-back words at increasing addresses in one sector (an overwrite is a run of its own)
            if(progEntry >= 0 && virgin && !progOver && !progSame && found == progEnd && Sector(found) == Sector(progStart) && NowUs() - progLastT <= (ulong)ProgramPauseUs) { progEnd += 32; progWords++; }
            else
            {
                CloseProgram();
                progEntry = 1; progStart = found; progEnd = found + 32; progWords = 1; progT = NowUs(); progFpga = FpgaBus(); progBus0 = BusSnap();
                progOver = !virgin;
            }
            progLastT = NowUs(); progBus1 = BusSnap();
            lastProg = found;
        }

        private bool Changed(ulong a)
        {
            var w = machine.SystemBus.ReadBytes(a, 32);
            int o = (int)(a - FlashBase);
            for(int i = 0; i < 32; i++) if(w[i] != shadow[o + i]) return true;
            return false;
        }

        private ulong Scan(ulong lo, ulong hi)
        {
            var d = machine.SystemBus.ReadBytes(lo, (int)(hi - lo));
            int o = (int)(lo - FlashBase);
            for(int i = 0; i < d.Length; i += 32)
                for(int k = 0; k < 32; k++)
                    if(d[i + k] != shadow[o + i + k]) return lo + (ulong)i;
            return 0;
        }

        private void CloseProgram(string result = "ok")
        {
            if(progEntry < 0) return;
            Add("{\"t_us\": " + progT + ", \"op\": \"program\", \"bank\": 1, \"sector\": " + Sector(progStart)
                + ", \"address\": \"0x" + progStart.ToString("X8") + "\", \"len\": " + (progEnd - progStart) + ", \"words\": " + progWords
                + ", \"t_last_us\": " + progLastT + ", \"result\": \"" + result + "\"" + (result == "cut" ? ", \"words_written\": " + (progWords - 1) + ", \"torn\": \"0x" + lastProg.ToString("X8") + "\"" : "")
                + (progOver ? ", \"overwrite\": true, \"ecc\": \"double\"" : "")
                + (progSame ? ", \"same_data\": true" : "")
                + ", \"fpga_bus\": \"" + progFpga + "\"" + BusDuring(progBus0, progBus1) + "}");
            progEntry = -1;
            progOver = false; progSame = false;
        }

        // slot.corrupt: one byte of the array changed directly (a disturbed cell, ECC consistent)
        private readonly Dictionary<ulong, byte> corrupted = new Dictionary<ulong, byte>();
        public string Corrupt(long address, int xor, bool restore)
        {
            ulong a = (ulong)address;
            lock(sync)
            {
                EnsureShadow();
                byte old = machine.SystemBus.ReadByte(a);
                byte nw;
                if(restore)
                {
                    if(!corrupted.ContainsKey(a)) return null;
                    nw = corrupted[a]; corrupted.Remove(a);
                }
                else { if(!corrupted.ContainsKey(a)) corrupted[a] = old; nw = (byte)(old ^ (xor & 0xFF)); }
                machine.SystemBus.WriteByte(a, nw);
                shadow[(int)(a - FlashBase)] = nw;
                CloseProgram();
                Add("{\"t_us\": " + NowUs() + ", \"op\": \"" + (restore ? "restore" : "corrupt") + "\", \"address\": \"0x" + a.ToString("X8") + "\", \"old\": " + old + ", \"new\": " + nw + "}");
                return "{\"address\": \"0x" + a.ToString("X8") + "\", \"old\": " + old + ", \"new\": " + nw + ", \"t_us\": " + NowUs() + "}";
            }
        }

        // ---- flash.fault, flash.ecc (format v1.8) ----
        // SR1 error flags, RM0468 bit positions (CCR1 clears them at the same positions)
        private static readonly Dictionary<string, uint> Flags = new Dictionary<string, uint>
        {
            { "WRPERR", 1u << 17 }, { "PGSERR", 1u << 18 }, { "STRBERR", 1u << 19 }, { "INCERR", 1u << 21 },
            { "RDPERR", 1u << 23 }, { "RDSERR", 1u << 24 }, { "SNECCERR", 1u << 25 }, { "DBECCERR", 1u << 26 },
            { "CRCRDERR", 1u << 28 }
        };
        private uint errFlags;
        private bool pendingEop;
        private string faultOp; private long faultAfter; private string faultFlag; private bool faultNeverEnd; private long faultEndAfterUs = -1;
        private uint eccFa;
        // endAfterUs: -1 none; else end_after_us (decision 0081): the erase runs that long in emulated
        // time and then ends with no error flag, its entry "late" with duration_us
        public string Fault(string op, long after, string flag, bool neverEnd, long endAfterUs)
        {
            if(op != "erase" && op != "program") return "op must be erase or program";
            if(neverEnd && op != "erase") return "never_end is for op erase only (a word's programming has no duration here)";
            if(endAfterUs != -1)
            {
                if(op != "erase") return "end_after_us is for op erase only (a word's programming has no duration here)";
                if(!string.IsNullOrEmpty(flag) || neverEnd) return "end_after_us goes with neither flag nor never_end";
                if(endAfterUs < 1) return "end_after_us must be 1 or more";
            }
            if(flag != null && flag != "" && !Flags.ContainsKey(flag)) return "unknown flag " + flag + " (RM0468 SR1 names)";
            if(string.IsNullOrEmpty(flag) && !neverEnd && endAfterUs == -1) return "a flag, never_end or end_after_us is needed";
            lock(sync) { faultOp = op; faultAfter = Math.Max(0, after); faultFlag = flag ?? ""; faultNeverEnd = neverEnd; faultEndAfterUs = endAfterUs; }
            return null;
        }
        // flash.fault {clear: true}: drops a fault not yet taken; true when one was armed. An erase a
        // never_end fault has already taken is not ended by it (a reset ends it)
        public bool FaultClear()
        {
            lock(sync) { bool was = faultOp != null; faultOp = null; return was; }
        }
        private bool TakeFault(string op)
        {
            if(faultOp != op) return false;
            if(faultAfter > 0) { faultAfter--; return false; }
            faultOp = null;
            return true;
        }

        // the ECC error words: a read of one sets SNECCERR or DBECCERR and FLASH_ECC_FA1R and is
        // a flash.log entry (once while the flag is set). The bus error a double error gives on the
        // AXI read: only for a word marked with bus_fault (flash.ecc {bus_fault: true}, 2026-12-01),
        // on every CPU read of it: CFSR PRECISERR and a BusFault pended through the NVIC from the
        // read's watchpoint (escalated to HardFault by its rules while BUSFAULTENA is clear). The
        // stacked PC is the reading instruction's own (T-EMU-44: the PC flash.log gives at the read).
        // With FAULTMASK set and CCR BFHFNMIGN set, the fault is ignored as the core does: the status is set,
        // nothing is pended (T-EMU-45). A load in a HardFault or NMI handler under BFHFNMIGN is still pended.
        // Not delivered: BFAR (Renode 1.17 takes no write to it; BFARVALID is set only where it would,
        // so it stays clear) and the load's suppression (whether its register is written before the
        // exception is not checked); the data still reads as stored.
        // Source: ST RM0468, the embedded flash's ECC section (a double error on a read: a bus error to the
        // reading master, DBECCERR and FLASH_ECC_FA1R set). Public reference, not checked on this unit; the
        // cleared HIS has no entry on it (its only ECC line is the RAM's 64-bit word, his/10-reset-clock.md)
        private readonly Dictionary<ulong, bool> eccWords = new Dictionary<ulong, bool>();
        private readonly HashSet<ulong> eccBus = new HashSet<ulong>();
        public string AddEcc(long address, bool dbl) { return AddEcc(address, dbl, false); }
        public string AddEccBus(long address, bool dbl, bool bus)
        {
            if(bus && !dbl) return "bus_fault only with type double";
            var e = AddEcc(address, dbl, false);
            if(e == null && bus) lock(sync) eccBus.Add((ulong)address & ~31UL);
            return e;
        }
        public int EccBusFaults { get; private set; }
        private string AddEcc(long address, bool dbl, bool atStart)
        {
            ulong w = (ulong)address & ~31UL;
            if(w < FlashBase || w >= FlashEnd) return "address outside the flash bank";
            lock(sync)
            {
                if(eccWords.ContainsKey(w)) { eccWords[w] = dbl || eccWords[w]; return null; }
                eccWords[w] = dbl;
            }
            // from the agent's thread: the hooks are installed at the next timer event
            // (in the start-up script the core does not run yet: at once, so the first read is covered)
            if(atStart) lock(sync) { if(!eccLifted) InstallEcc(w); }
            else
            {
                // from the agent's thread: the timer is armed outside the lock; the caller waits for EccPending
                lock(sync) { eccRefresh = true; OpenSpan(); }
                Arm(eccTimer, 1);
            }
            return null;
        }

        // Renode's controller watches the bank's writes itself while PG is set; a watchpoint of
        // ours at the same addresses left it blind (no EOP). The ECC watchpoints are lifted
        // while PG is set and put back 1 us after PG is cleared. They are installed only from a
        // timer event, before the core runs, or in an MCU reset (between the core's blocks):
        // installed inside a store of the core, a read of the word in the same translated block
        // crashed the emulator (tb_phys_invalidate).
        private readonly List<Tuple<ulong, BusHookDelegate>> eccHooks = new List<Tuple<ulong, BusHookDelegate>>();
        private bool eccLifted, eccRefresh;
        // spans in which a mark's watchpoints were not in (PG set until 1 us after it is cleared,
        // and a flash.ecc until its first microsecond): reads of a marked word in them are not
        // counted and show no error
        public int EccSpans { get; private set; }
        public ulong EccSpanInstr { get; private set; }
        public ulong EccSpanInstrMax { get; private set; }
        private ulong spanInstr0;
        private bool spanOpen;
        private void OpenSpan() { if(spanOpen) return; spanOpen = true; spanInstr0 = Instr(); }
        private void CloseSpan()
        {
            if(!spanOpen) return;
            spanOpen = false; EccSpans++;
            ulong n = Instr() - spanInstr0;
            EccSpanInstr += n;
            if(n > EccSpanInstrMax) EccSpanInstrMax = n;
        }
        private void InstallEcc(ulong w)
        {
            var bus = machine.SystemBus;
            foreach(var width in new[] { SysbusAccessWidth.Byte, SysbusAccessWidth.Word, SysbusAccessWidth.DoubleWord, SysbusAccessWidth.QuadWord })
            {
                int step = width == SysbusAccessWidth.Byte ? 1 : width == SysbusAccessWidth.Word ? 2 : width == SysbusAccessWidth.DoubleWord ? 4 : 8;
                for(int o = 0; o < 32; o += step)
                {
                    BusHookDelegate h = (cpu, a, wd, v) => EccRead(w, cpu, a);
                    bus.AddWatchpointHook(w + (ulong)o, width, Access.Read, h);
                    eccHooks.Add(Tuple.Create(w + (ulong)o, h));
                }
            }
        }
        private void LiftEcc()
        {
            if(eccLifted || eccWords.Count == 0) { eccLifted = eccLifted || eccWords.Count > 0; return; }
            foreach(var t in eccHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2);
            eccHooks.Clear();
            eccLifted = true;
            OpenSpan();
        }
        // The power-on reset's cleanup (2026-12-02, the in-process reset study): what this model installed on the bus
        // or the clock after it was built goes, so the agent can then put every field back to its value as built
        // (G7250BenchAgent.PowerOn). The MCU reset (Reset) keeps the ECC marks, the flash log and the counters on
        // purpose; a power cycle does not, and the fixtures' boot lines carry what a power cycle keeps.
        public void PowerOnCleanup()
        {
            lock(sync)
            {
                DropEccHooks();
                foreach(var t in rlHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item3);
                if(rlTimer != null) rlTimer.Enabled = false;
                if(rlOut != null) { try { rlOut.Dispose(); } catch(Exception) { } }
                if(fetchSampler != null) fetchSampler.Enabled = false;
                SlowCore(false);
                busy.Enabled = false; cut.Enabled = false; eccTimer.Enabled = false;
            }
        }

        private void DropEccHooks()
        {
            foreach(var t in eccHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item2);
            eccHooks.Clear();
            eccLifted = true;
        }
        private readonly LimitTimer eccTimer;
        // a mark set from outside is not in force yet (the next clock step installs it, not while PG is set)
        public bool EccPending { get { lock(sync) return eccRefresh; } }
        private void ScheduleEcc()
        {
            if(!eccLifted && !eccRefresh) return;
            OpenSpan();
            Arm(eccTimer, 1);
        }
        private void RestoreEcc()
        {
            if(!eccLifted) return;
            eccLifted = false;
            foreach(var w in eccWords.Keys) InstallEcc(w);
            CloseSpan();
        }
        // an erase gives every word of the range a valid ECC again (a program after it keeps it)
        private void ClearEcc(ulong addr, ulong size)
        {
            var gone = new List<ulong>();
            foreach(var w in eccWords.Keys) if(w >= addr && w < addr + size) gone.Add(w);
            if(gone.Count == 0) return;
            bool lifted = eccLifted;
            LiftEcc();
            foreach(var w in gone) { eccWords.Remove(w); eccBus.Remove(w); }
            if(eccWords.Count == 0) { eccLifted = false; spanOpen = false; }
            else if(!lifted) ScheduleEcc();
        }
        // flash.dump: the bank as it is (no ECC event: a debugger's view); hex, or an error
        public string Dump(long address, int len)
        {
            ulong a = (ulong)address;
            if(len < 1 || len > 32768 || a < FlashBase + 0x20000 || a + (ulong)len > FlashEnd) return "err range";
            byte[] d;
            lock(sync) d = machine.SystemBus.ReadBytes(a, len);
            var sb = new StringBuilder(2 * len + 3);
            sb.Append("ok ");
            foreach(var b in d) sb.Append(b.ToString("x2"));
            return sb.ToString();
        }

        // flash.fill: bytes of the array set directly (a 32-byte word of only FF is an erased one),
        // ECC consistent: marks in the range go. No flash.log entry; the shadow follows. Refused
        // while the image erases or programs.
        public string FillWords(long address, long len, string hex)
        {
            ulong a = (ulong)address;
            if(len < 32 || (len & 31) != 0 || (a & 31) != 0 || a < FlashBase || a + (ulong)len > FlashEnd) return "err alignment or range";
            byte[] unit;
            if(hex == "-") unit = new byte[] { 0xFF };
            else
            {
                if(hex.Length < 2 || (hex.Length & 1) != 0 || len % (hex.Length / 2) != 0) return "err data must divide len";
                unit = new byte[hex.Length / 2];
                for(int i = 0; i < unit.Length; i++) unit[i] = Convert.ToByte(hex.Substring(2 * i, 2), 16);
            }
            lock(sync)
            {
                if(erasing || (lastCr1 & PG) != 0) return "err a flash operation of the image runs";
                EnsureShadow();
                CloseProgram();
                var d = new byte[len];
                for(int i = 0; i < d.Length; i++) d[i] = unit[i % unit.Length];
                machine.SystemBus.WriteBytes(d, a);
                Array.Copy(d, 0, shadow, (int)(a - FlashBase), d.Length);
                bool gone = false;
                for(ulong w = a; w < a + (ulong)len; w += 32) { gone |= eccWords.Remove(w); eccBus.Remove(w); }
                if(gone) { eccRefresh = true; ScheduleEcc(); }
            }
            return "ok";
        }
        public string EccList()
        {
            lock(sync)
            {
                if(frozen != null) return frozenEcc;
                return string.Join(",", EccEntries());
            }
        }
        public void AddEccText(string address, bool dbl) { AddEcc(Convert.ToInt64(address, 16), dbl, true); }
        // a mark carried over a power cycle with its bus_fault (the runner's boot lines, 2026-12-01)
        public void AddEccText(string address, bool dbl, bool bus)
        {
            AddEcc(Convert.ToInt64(address, 16), dbl, true);
            if(bus && dbl) lock(sync) eccBus.Add((ulong)Convert.ToInt64(address, 16) & ~31UL);
        }

        // ---- diagnostic flash read log (off by default; the runner's G7250_FLASH_READLOG=lo-hi) ----
        // Every read by the core of a word in [lo, hi] (byte to doubleword, aligned), every
        // FLASH_SR1 read (32-bit, the value the core gets), every FLASH_CCR1 and FLASH_CR1 write,
        // and FLASH_CR1 1 us after each power-on and MCU reset, in emulated time, one JSON line
        // each in its own file. Its watchpoints follow the ECC ones: lifted while CR1.PG is set
        // and put back 1 us after PG is cleared (an "unwatched" and a "watched" line), installed
        // only from a timer event or before the core runs. A run of equal SR1 values is one line
        // and a "sr1_repeat" line. Nothing of it reaches flash.log, the fixtures or the bench.
        private ulong rlLo, rlHi;
        private System.IO.StreamWriter rlOut;
        private readonly List<Tuple<ulong, SysbusAccessWidth, BusHookDelegate>> rlHooks = new List<Tuple<ulong, SysbusAccessWidth, BusHookDelegate>>();
        private bool rlLifted, rlCr1Due;
        private LimitTimer rlTimer;
        private long rlSr1Last = -1, rlSr1Repeat; private ulong rlSr1LastUs;
        public string ReadLog(string range, string file)
        {
            var p = range.Split('-');
            if(p.Length != 2) return "err range lo-hi";
            ulong lo = Convert.ToUInt64(p[0].Trim(), 16) & ~7UL, hi = Convert.ToUInt64(p[1].Trim(), 16);
            if(lo < FlashBase || hi >= FlashEnd || hi < lo) return "err range outside the flash bank";
            lock(sync)
            {
                rlLo = lo; rlHi = hi | 7UL;
                rlOut = new System.IO.StreamWriter(file, true) { AutoFlush = true };
                rlTimer = new LimitTimer(machine.ClockSource, 1000000, this, "flash-readlog", 1UL << 40, direction: Direction.Descending,
                                         enabled: false, workMode: WorkMode.OneShot, eventEnabled: true);
                rlTimer.LimitReached += RlTime;
                RlLog("\"op\": \"start\", \"range\": \"0x" + rlLo.ToString("X8") + "-0x" + rlHi.ToString("X8") + "\"");
                InstallRead();
                rlCr1Due = true;
            }
            Arm(rlTimer, 1);
            return "ok";
        }
        private void RlTime()
        {
            lock(sync)
            {
                rlTimer.Enabled = false;
                if(rlCr1Due)
                {
                    rlCr1Due = false;
                    uint v = machine.SystemBus.ReadDoubleWord(0x5200200CUL);
                    RlLog("\"op\": \"cr1\", \"value\": \"0x" + v.ToString("X8") + "\", \"pg\": " + ((v & PG) != 0 ? "true" : "false"));
                }
                if(rlLifted && (lastCr1 & PG) == 0) RestoreRead();
            }
        }
        private void RlFlushRepeat()
        {
            if(rlSr1Repeat > 0)
                rlOut.WriteLine("{\"t_us\": " + rlSr1LastUs + ", \"op\": \"sr1_repeat\", \"count\": " + rlSr1Repeat + "}");
            rlSr1Repeat = 0; rlSr1Last = -1;
        }
        private void RlLog(string body)
        {
            if(rlOut == null) return;
            RlFlushRepeat();
            rlOut.WriteLine("{\"t_us\": " + NowUs() + ", " + body + "}");
        }
        private void RlSr1(uint value)
        {
            if(rlOut == null) return;
            if(rlSr1Last == value) { rlSr1Repeat++; rlSr1LastUs = NowUs(); return; }
            RlLog("\"op\": \"sr1\", \"value\": \"0x" + value.ToString("X8") + "\", \"dbeccerr\": " + ((value & Flags["DBECCERR"]) != 0 ? "true" : "false")
                  + ", \"pc\": \"0x" + Pc().ToString("X8") + "\"");
            rlSr1Last = value;
        }
        private ulong Pc()
        {
            foreach(var cpu in machine.SystemBus.GetCPUs()) return (ulong)cpu.PC;
            return 0;
        }
        private void InstallRead()
        {
            var bus = machine.SystemBus;
            foreach(var width in new[] { SysbusAccessWidth.Byte, SysbusAccessWidth.Word, SysbusAccessWidth.DoubleWord, SysbusAccessWidth.QuadWord })
            {
                ulong step = width == SysbusAccessWidth.Byte ? 1UL : width == SysbusAccessWidth.Word ? 2UL : width == SysbusAccessWidth.DoubleWord ? 4UL : 8UL;
                int n = (int)step;
                for(ulong a = rlLo; a + step - 1 <= rlHi; a += step)
                {
                    BusHookDelegate h = (cpu, addr, wd, v) => RlRead(addr, n);
                    bus.AddWatchpointHook(a, width, Access.Read, h);
                    rlHooks.Add(Tuple.Create(a, width, h));
                }
            }
        }
        private void RlRead(ulong addr, int width)
        {
            lock(sync)
            {
                if(rlOut == null || rlLifted) return;
                // the hook's own value argument is 0 for a read: the value is what the bus holds there
                // (little-endian, as the core reads it; the data of a marked word reads as stored)
                var b = machine.SystemBus.ReadBytes(addr, width);
                ulong value = 0;
                for(int i = width - 1; i >= 0; i--) value = (value << 8) | b[i];
                bool marked = eccWords.ContainsKey(addr & ~31UL);
                RlLog("\"op\": \"read\", \"address\": \"0x" + addr.ToString("X8") + "\", \"width\": " + width + ", \"value\": \"0x" + value.ToString("X")
                      + "\", \"pc\": \"0x" + Pc().ToString("X8") + "\"" + (marked ? ", \"ecc_mark\": true" : ""));
            }
        }
        private void LiftRead()
        {
            if(rlOut == null || rlLifted) return;
            foreach(var t in rlHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item3);
            rlHooks.Clear();
            rlLifted = true;
            RlLog("\"op\": \"unwatched\", \"why\": \"CR1.PG set\"");
        }
        private void RestoreRead()
        {
            if(rlOut == null || !rlLifted) return;
            InstallRead();
            rlLifted = false;
            RlLog("\"op\": \"watched\"");
        }
        private void ScheduleRead()
        {
            if(rlOut == null || (!rlLifted && !rlCr1Due)) return;
            Arm(rlTimer, 1);
        }
        private void EccRead(ulong w, object cpu, ulong a)
        {
            bool bus;
            lock(sync) bus = eccBus.Contains(w) && eccWords.ContainsKey(w);
            EccFlags(w);
            if(bus) BusError(cpu, a);
        }
        // the bus error of a double ECC read (a word marked with bus_fault), on every read of it
        private void BusError(object c, ulong a)
        {
            var cpu = c as CortexM;
            NVIC nvic;
            if(cpu == null || !machine.TryGetByName("sysbus.nvic", out nvic))
            {
                lock(sync) Add("{\"t_us\": " + NowUs() + ", \"op\": \"bus_fault\", \"address\": \"0x" + a.ToString("X8") + "\", \"result\": \"no Cortex-M core or NVIC\"}");
                return;
            }
            machine.SystemBus.WriteDoubleWord(0xE000ED38UL, (uint)a, cpu);   // BFAR, where Renode takes the write
            bool bfar = cpu.BusFaultAddress == (uint)a;
            cpu.FaultStatus |= (1u << 9) | (bfar ? 1u << 15 : 0u);           // CFSR PRECISERR, BFARVALID
            // ARMv7-M (CCR BFHFNMIGN): at a priority of -1 or -2 (FAULTMASK set, or in HardFault or NMI), with BFHFNMIGN
            // set, a precise bus fault from a load is ignored: the status is set and no exception is taken. Renode 1.17
            // does not model BFHFNMIGN; pending the fault there put the core in its lockup path ("Lockup", T-EMU-45)
            // and then stalled the clock (T-EMU-46, 2026-12-01). The store of fw/v2 57aaf42 reads that way.
            // Only FAULTMASK is judged here; a load inside a HardFault or NMI handler with BFHFNMIGN set is not
            // covered (it is pended as before)
            uint ccr = machine.SystemBus.ReadDoubleWord(0xE000ED14UL, cpu);   // CCR
            string r;
            if(cpu.GetFaultmask(false) != 0 && (ccr & (1u << 8)) != 0) r = "ignored (BFHFNMIGN under FAULTMASK)";
            else r = nvic.SetPendingSynchronousFault(5).ToString();          // BusFault
            lock(sync)
            {
                EccBusFaults++;
                Add("{\"t_us\": " + NowUs() + ", \"op\": \"bus_fault\", \"address\": \"0x" + a.ToString("X8") + "\", \"bfar\": " + (bfar ? "true" : "false")
                    + ", \"result\": \"" + r + "\", \"pc\": \"0x" + ((ulong)cpu.PC).ToString("X8") + "\"}");
            }
        }
        private void EccFlags(ulong w)
        {
            lock(sync)
            {
                bool dbl;
                if(!eccWords.TryGetValue(w, out dbl)) return;       // taken away, its watchpoint not yet
                uint f = dbl ? Flags["DBECCERR"] : Flags["SNECCERR"];
                if((errFlags & f) != 0) return;
                errFlags |= f;
                eccFa = (uint)((w - FlashBase) / 32);
                CloseProgram();
                Add("{\"t_us\": " + NowUs() + ", \"op\": \"ecc\", \"type\": \"" + (dbl ? "double" : "single") + "\", \"address\": \"0x" + w.ToString("X8") + "\"}");
            }
        }

        private void Fill(ulong addr, ulong size)
        {
            var ff = new byte[size];
            for(ulong i = 0; i < size; i++) ff[i] = 0xFF;
            machine.SystemBus.WriteBytes(ff, addr);
        }

        private ulong eraseUs; private string eraseResultExtra = "";
        private void SetEraseResult(string result, ulong tEnd)
        {
            if(frozen != null) return;
            if(eraseEntry < 0 || eraseEntry >= flashLog.Count) return;
            bool bank = eraseSize > SectorSize;
            flashLog[eraseEntry] = "{\"t_us\": " + eraseT0 + ", \"op\": \"" + (bank ? "bank_erase" : "erase") + "\", \"bank\": 1"
                + (bank ? "" : ", \"sector\": " + Sector(eraseAddr) + ", \"address\": \"0x" + eraseAddr.ToString("X8") + "\", \"len\": " + eraseSize)
                + ", \"t_end_us\": " + tEnd + ", \"result\": \"" + result + "\"" + eraseResultExtra + ", \"fpga_bus\": \"" + eraseFpga + "\"" + BusDuring(eraseBus0, BusSnap())
                + ", \"wall_s\": " + (DateTime.UtcNow - eraseWall0).TotalSeconds.ToString("0.000", System.Globalization.CultureInfo.InvariantCulture)
                + ", \"fetch_stalls\": " + FetchesDuringErase + ", \"sr1_reads\": " + sr1InErase + ", \"instructions\": " + (result == "reset" ? "null" : (Instr() - instr0).ToString())
                + (EraseMipsDivisor > 1 ? ", \"core_mips_divisor\": " + EraseMipsDivisor : "") + "}";
        }
        private string eraseFpga = "unknown";

        // Diagnostics only (default 1, off): the core's MIPS divided by EraseMipsDivisor during
        // an erase. The slow erases came from the per-block fetch hook, now a PC sample.
        public int EraseMipsDivisor { get; set; } = 1;   // 1: off (diagnostics only)
        private readonly Dictionary<object, uint> savedMips = new Dictionary<object, uint>();
        private void SlowCore(bool on)
        {
            if(EraseMipsDivisor <= 1) return;
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var pr = cpu.GetType().GetProperty("PerformanceInMips");
                if(pr == null || !pr.CanWrite) continue;
                if(on && !savedMips.ContainsKey(cpu))
                {
                    uint m = Convert.ToUInt32(pr.GetValue(cpu));
                    savedMips[cpu] = m;
                    pr.SetValue(cpu, Convert.ChangeType(Math.Max(1u, m / (uint)EraseMipsDivisor), pr.PropertyType));
                }
                else if(!on && savedMips.ContainsKey(cpu))
                {
                    pr.SetValue(cpu, Convert.ChangeType(savedMips[cpu], pr.PropertyType));
                    savedMips.Remove(cpu);
                }
            }
        }
        private DateTime eraseWall0;
        private ulong sr1InErase, instr0;
        private ulong Instr()
        {
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var p = cpu.GetType().GetProperty("ExecutedInstructions");
                if(p != null) return Convert.ToUInt64(p.GetValue(cpu));
            }
            return 0;
        }
        public ulong TornWord { get; private set; }

        // power.cut {at_address}: the cut lands on the programming of that flash word
        private ulong cutAtAddress;
        public void CutAtAddress(long a) { lock(sync) cutAtAddress = (ulong)a & ~31UL; }
        public void CutDuringErase(double fraction) { lock(sync) cutFraction = fraction; }

        public long Size { get { return 0x10; } }
        public uint ReadDoubleWord(long offset) { return offset == 0 ? (uint)Erases : offset == 4 ? (uint)words : 0u; }
        public void WriteDoubleWord(long offset, uint value) { }
        public void Reset()
        {
            if(StoppedByCut) return;               // the supply is off: nothing after the cut counts
            lock(sync)
            {
                CloseProgram();
                lastProg = 0;
                lock(wl) { wAny = false; wBreaks = wCycles = wDrives = 0; wordAddrDone = EopAddress(); }
                if(erasing) { SetEraseResult("reset", NowUs()); }
                SlowCore(false);
                erasing = false; neverEnding = false; eraseLateUs = 0; lastCr1 = LOCK; keyStep = 0; errFlags = 0; pendingEop = false; eopSeen = false;
                // An MCU reset (SYSRESETREQ, the watchdog) takes the core's bus watchpoints away; the
                // marks stay. They are installed again here, before the core runs (the reset is
                // carried out between the core's blocks, not inside a store), also after a reset
                // while PG was set. Until 2026-11-24 they came back only at the next PG cycle.
                if(eccWords.Count > 0)
                {
                    DropEccHooks();
                    eccLifted = false; eccRefresh = false;
                    foreach(var w in eccWords.Keys) InstallEcc(w);
                    CloseSpan();
                }
                if(rlOut != null)
                {
                    RlLog("\"op\": \"reset\"");
                    RlLog("\"op\": \"unwatched\", \"why\": \"MCU reset\"");
                    foreach(var t in rlHooks) machine.SystemBus.RemoveWatchpointHook(t.Item1, t.Item3);
                    rlHooks.Clear();
                    InstallRead();
                    rlLifted = false;
                    RlLog("\"op\": \"watched\", \"why\": \"MCU reset\"");
                    rlCr1Due = true; ScheduleRead();
                }
            }
            busy.Enabled = false; Unstall();
        }

        // The time base (2026-12-02, the in-process reset study): emulated time as this model reads it starts at 0 again
        // after a power cycle in the process, as at a new emulator. 0 unless the agent sets it; never copied, restored or
        // compared by the power-on reset (G7250BenchAgent.KeepOf).
        private double timeBaseUs;
        public double TimeBaseUs { get { return timeBaseUs; } set { timeBaseUs = value; } }
        private ulong NowUs() { return (ulong)Math.Max(0.0, machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds - timeBaseUs); }

        private void Hook()
        {
            if(hooked) return;
            IPeripheral fc;
            if(!machine.TryGetByName("sysbus.flashController", out fc) || !(fc is IBusPeripheral)) return;
            var bus = machine.SystemBus;
            var p = (IBusPeripheral)fc;
            bus.SetHookBeforePeripheralWrite<uint>(p, (value, offset) => BeforeWrite(value, offset));
            bus.SetHookAfterPeripheralRead<uint>(p, (value, offset) => AfterRead(value, offset));
            hooked = true;
            FindBufferAddress(fc);
            InstallBusProbe();
        }

        // One flash.log entry per word program (2026-12-22, the coordinator; spec's B2.3: each erase and each word
        // program, not the gap between words): "program_word" with fpga_bus_during from the word's first write to its end
        // of programming. The first write is seen through Renode's controller: its write-buffer address (bufAddr) changes
        // at a buffer's first write and is kept after programming, so a word is in progress while PG is set and that
        // address differs from the last ended word's. The FPGA model reports each bus event (G7250GpioeFpga.BusProbe);
        // those in a word's progress count against it. The run entries ("program") stay as they were.
        private readonly object wl = new object();
        private ulong wordAddrDone, wT0; private bool wAny, wLow0, wDrv0; private ulong wBreaks, wCycles, wDrives;
        public ulong WordEntries { get; private set; }
        private void InstallBusProbe()
        {
            try
            {
                IPeripheral g;
                if(!machine.TryGetByName("sysbus.gpioPortE", out g)) return;
                var pr = g.GetType().GetProperty("BusProbe");
                if(pr == null) return;
                pr.SetValue(g, new Action<int, int>(OnBusEvent));
                lock(wl) { wordAddrDone = EopAddress(); }
            }
            catch(Exception) { }
        }
        private void OnBusEvent(int ev, int before)
        {
            if((lastCr1 & PG) == 0) return;
            ulong a = EopAddress();
            lock(wl)
            {
                if(a == 0 || a == wordAddrDone) return;
                if(!wAny) { wAny = true; wLow0 = (before & 1) != 0; wDrv0 = (before & 2) != 0; wT0 = NowUs(); }
                if((ev & 1) != 0) wBreaks++;
                if((ev & 2) != 0) wCycles++;
                if((ev & 4) != 0) wDrives++;
            }
        }
        // result as every flash.log entry has one (2026-12-23: the fakebench and tb's readers index x["result"] on all
        // entries; d12affe7's smoke: T-EMU-23 KeyError 'result'): "ok", or "cut" for the word a power cut stops at
        private void WordEntry(string result)
        {
            ulong ac = EopAddress(), a = ac; if(a == 0) a = lastProg;
            var b = BusSnap();
            string d;
            lock(wl)
            {
                // start_seen (2026-12-23, gate 281 N1): false when this word's progress could not be seen, i.e. the
                // controller gives no address or the word is at the last ended word's address (written again there):
                // its counts and first_bus_event_us then cover nothing and its *_start fields are the state at its end
                bool seen = ac != 0 && ac != wordAddrDone;
                d = ", \"start_seen\": " + (seen ? "true" : "false");
                if(b == null) d += ", \"fpga_bus_during\": null";
                else
                {
                    bool low = b[0] == 1, drv = b[1] == 1;
                    d += ", \"first_bus_event_us\": " + (wAny ? wT0.ToString() : "null")
                        + ", \"fpga_bus_during\": {\"low_held_start\": " + ((wAny ? wLow0 : low) ? "true" : "false")
                        + ", \"low_held_end\": " + (low ? "true" : "false") + ", \"low_breaks\": " + wBreaks + ", \"bus_cycles\": " + wCycles
                        + ", \"driven_start\": " + ((wAny ? wDrv0 : drv) ? "true" : "false") + ", \"driven_end\": " + (drv ? "true" : "false")
                        + ", \"drive_starts\": " + wDrives + "}";
                }
                wAny = false; wBreaks = wCycles = wDrives = 0;
                wordAddrDone = EopAddress();
            }
            WordEntries++;
            Add("{\"t_us\": " + NowUs() + ", \"op\": \"program_word\", \"bank\": 1, \"sector\": " + (a != 0 ? Sector(a).ToString() : "null")
                + ", \"address\": " + (a != 0 ? "\"0x" + a.ToString("X8") + "\"" : "null") + ", \"len\": 32, \"result\": \"" + result + "\"" + d + "}");
        }

        // The address of the flash word each end of programming belongs to, from Renode's controller (2026-12-13, the
        // coordinator's go after fa2): its bank 1 keeps the address of the first write of the 32-byte write buffer
        // (bankWriteBufferAddress, private; not cleared when the buffer is programmed). Read by reflection; when the
        // controller has no such field, EopAddressSource is "none" and a word is found by its changed bytes only.
        private object bank1; private System.Reflection.FieldInfo bufAddr;
        public string EopAddressSource { get; private set; } = "none";
        public ulong SameData { get; private set; }        // ends of programming that changed no byte, named by the controller
        public ulong EopAddressDiffers { get; private set; } // the controller's address and the changed word disagree (diagnostics)
        private void FindBufferAddress(object fc)
        {
            const System.Reflection.BindingFlags F = System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Public;
            foreach(var f in fc.GetType().GetFields(F))
            {
                var arr = f.GetValue(fc) as Array;
                if(arr == null || arr.Length == 0 || arr.GetValue(0) == null) continue;
                var b = arr.GetValue(0);
                var fa = b.GetType().GetField("bankWriteBufferAddress", F);
                if(fa == null || fa.FieldType != typeof(ulong)) continue;
                bank1 = b; bufAddr = fa; EopAddressSource = "controller";
                return;
            }
        }
        // 0: not known (no field, or an address outside bank 1)
        private ulong EopAddress()
        {
            if(bufAddr == null) return 0;
            ulong a;
            try { a = (ulong)bufAddr.GetValue(bank1) & ~31UL; } catch(Exception) { return 0; }
            return a >= FlashBase && a < FlashEnd ? a : 0;
        }

        private void Word()
        {
            bool stop;
            if(StoppedByCut) return;
            lock(sync)
            {
                words++;
                FindProgrammed();
                stop = cutAfter > 0 && (long)words >= cutAfter;
                if(stop) cutAfter = -1;
                if(!stop && cutAtAddress != 0 && lastProg == cutAtAddress) { stop = true; cutAtAddress = 0; }
                WordEntry(stop ? "cut" : "ok");
                if(stop && findWay == 3 && progSame)
                {
                    // (2026-12-13) the same, with the word named by the controller: its entry has the address, same_data
                    // true and torn null (the cells already held the data: nothing to tear)
                    TornWord = 0;
                    Add("{\"t_us\": " + progT + ", \"op\": \"program\", \"bank\": 1, \"sector\": " + Sector(progStart)
                        + ", \"address\": \"0x" + progStart.ToString("X8") + "\", \"len\": 32, \"words\": 1, \"t_last_us\": " + progLastT
                        + ", \"result\": \"cut\", \"words_written\": 0, \"torn\": null, \"same_data\": true, \"fpga_bus\": \"" + progFpga + "\"}");
                    progEntry = -1; progSame = false;
                }
                else if(stop && findWay == 3)
                {
                    // no byte of the bank changed at this end of programming (the same data written over a word that
                    // already holds it, e.g. a store word rewritten after an earlier cut): the word is not known, so
                    // nothing is torn. Before 2026-12-13 the open entry's last word was named torn instead (fa1b,
                    // T-A1-86 on fw-8fd028c: k=8 cut at the 8th word, whose data was already at 0x080E0100 from boot 2,
                    // but the 7th, complete word 0x080C00C0 was torn and read back with a double ECC error)
                    TornWord = 0;
                    CloseProgram();
                    Add("{\"t_us\": " + NowUs() + ", \"op\": \"program\", \"bank\": 1, \"sector\": null, \"address\": null, \"len\": 32"
                        + ", \"words\": 1, \"t_last_us\": " + NowUs() + ", \"result\": \"cut\", \"words_written\": 0, \"torn\": null"
                        + ", \"unidentified\": true, \"fpga_bus\": \"" + FpgaBus() + "\"}");
                }
                else if(stop) { TornWord = lastProg; CloseProgram("cut"); }
            }
            if(stop) Stop("cut after flash word " + words);
        }

        // The supply goes off: everything the next start gets is taken here, at this instant, whatever
        // runs on in the emulator until the runner has read it (the erase, the watchdog, other models).
        private byte[] frozen; private string frozenEcc = "";
        public ulong FrozenAtUs { get; private set; }
        public void Freeze(string why)
        {
            lock(sync)
            {
                if(frozen != null) return;
                var sw = System.Diagnostics.Stopwatch.StartNew();
                var data = machine.SystemBus.ReadBytes(FlashBase, (int)(FlashEnd - FlashBase) * 2);
                CloseProgram();
                if(erasing && snapshot != null)
                {
                    // the part of the sector that is done reads 0xFF, the rest keeps its content; an erase that
                    // never ends (flash.fault) has no part done
                    double f = !neverEnding && eraseLenUs > 0 ? Math.Min(1.0, (NowUs() - eraseStartUs) / (double)eraseLenUs) : 0;
                    ulong done = (ulong)(eraseSize * f) & ~0x1FUL;
                    for(ulong i = 0; i < done; i++) data[eraseAddr - FlashBase + i] = 0xFF;
                    eraseResultExtra = ", \"fraction_done\": " + f.ToString("0.######", System.Globalization.CultureInfo.InvariantCulture);
                    SetEraseResult("cut", NowUs());
                }
                busy.Enabled = false; cut.Enabled = false;
                frozenEcc = string.Join(",", EccEntries());
                FrozenAtUs = NowUs();
                StoppedByCut = true;
                StopReason = why;
                frozen = data;                     // from here the log and the marks are closed
                FreezeUs = sw.ElapsedTicks * 1000000L / System.Diagnostics.Stopwatch.Frequency;
            }
            foreach(var n in new[] { "sysbus.spi6.ch394", "sysbus.spi1.agent" })
            {
                IPeripheral x;
                if(!machine.TryGetByName(n, out x)) continue;
                var p = x.GetType().GetProperty("PowerOff");
                if(p != null) p.SetValue(x, true);
            }
        }

        private List<string> EccEntries()
        {
            var s = new List<string>();
            foreach(var kv in eccWords) s.Add("0x" + kv.Key.ToString("X8") + "=" + (kv.Value ? "double" : "single") + (eccBus.Contains(kv.Key) ? "+bus_fault" : ""));
            return s;
        }

        private void Stop(string why)
        {
            foreach(var cpu in machine.SystemBus.GetCPUs()) cpu.IsHalted = true;
            Freeze(why);
            this.Log(LogLevel.Info, "flash: core stopped ({0})", why);
            if(NotifyCut)
            {
                IPeripheral ag;
                if(machine.TryGetByName("sysbus.spi1.agent", out ag))
                {
                    var m = ag.GetType().GetMethod("FlashCut");
                    if(m != null) m.Invoke(ag, new object[] { why });
                }
            }
        }

        private uint BeforeWrite(uint value, long offset)
        {
            if(StoppedByCut) return offset == CR1 ? lastCr1 : value;      // the supply is off: nothing starts
            if(offset == 0x004)
            {
                // KEYR1: the unlock sequence 0x45670123, 0xCDEF89AB clears LOCK
                lock(sync)
                {
                    if(value == 0x45670123u) keyStep = 1;
                    // the bank as it is before any programming of this boot (to find each programmed word)
                    else if(value == 0xCDEF89ABu && keyStep == 1) { keyStep = 0; lastCr1 &= ~LOCK; EnsureShadow(); }
                    else keyStep = 0;
                }
                return value;
            }
            if(offset == 0x014)
            {
                // CCR1: CLR_EOP and the CLR_ error bits (same bit positions as SR1)
                lock(sync) { if((value & EOP) != 0) { eopSeen = false; pendingEop = false; } errFlags &= ~value; RlLog("\"op\": \"ccr1\", \"value\": \"0x" + value.ToString("X8") + "\", \"pc\": \"0x" + Pc().ToString("X8") + "\""); }
                return value;
            }
            if(offset == 0x018 && (value & 0x2u) != 0)
            {
                // FLASH_OPTCR OPTSTART: an option-byte write is never carried out here
                lock(sync) { CloseProgram(); Add("{\"t_us\": " + NowUs() + ", \"op\": \"option_write\", \"result\": \"refused\"}"); }
                this.Log(LogLevel.Warning, "flash: option-byte write started by the image: refused (not modelled)");
                return value & ~0x2u;
            }
            if(offset != CR1) return value;
            lock(sync)
            {
                RlLog("\"op\": \"cr1_write\", \"value\": \"0x" + value.ToString("X8") + "\", \"locked\": " + ((lastCr1 & LOCK) != 0 ? "true" : "false"));
                if((lastCr1 & LOCK) != 0) return lastCr1;           // locked: the write is ignored
                bool start = (value & START) != 0 && (value & (SER | BER)) != 0;
                lastCr1 = value;
                if((value & PG) != 0) { LiftEcc(); LiftRead(); } else { ScheduleEcc(); ScheduleRead(); }
                if(start)
                {
                    bool bank = (value & BER) != 0;
                    int snb = (int)((value >> 8) & 7);
                    int psize = (int)((value >> 4) & 3);
                    ulong us = EraseUs(bank, psize);
                    BeginErase(bank ? FlashBase : FlashBase + (ulong)snb * SectorSize, bank ? FlashEnd - FlashBase : SectorSize, us);
                    // the erase is the layer's (to the erased state 0xFF, RM0468): Renode's
                    // controller does not see START
                    return value & ~START;
                }
                if((value & (1u << 1)) != 0 && (value & ~LOCK) != 0) { }   // PG: programming through Renode's controller
                return value;
            }
        }

        private uint AfterRead(uint value, long offset)
        {
            if(offset == CR1) { lock(sync) { lastCr1 = value; if((value & PG) == 0) { ScheduleEcc(); ScheduleRead(); } } return value; }
            if(offset == 0x054) { lock(sync) return eccFa; }        // FLASH_ECC_FA1R
            if(offset == SR1)
            {
                bool word = false;
                lock(sync)
                {
                    value |= errFlags | (pendingEop ? EOP : 0u);
                    if(erasing) { sr1InErase++; value |= BSY | QW; RlSr1(value); return value; }
                    // a flash word programmed: the controller reports EOP; counted once
                    // until the image clears EOP through CCR1
                    if((value & EOP) != 0 && (lastCr1 & PG) != 0) EopReads++;
                    if((value & EOP) != 0 && !eopSeen && (lastCr1 & PG) != 0) { eopSeen = true; word = true; }
                    RlSr1(value);
                }
                if(word) Word();
            }
            return value;
        }

        private void BeginErase(ulong addr, ulong size, ulong us)
        {
            Erases++;
            CloseProgram();
            EnsureShadow();
            eraseEntry = flashLog.Count;
            eraseT0 = NowUs();
            eraseFpga = FpgaBus();
            eraseBus0 = BusSnap();
            eraseWall0 = DateTime.UtcNow;
            sr1InErase = 0; instr0 = Instr();
            eraseResultExtra = "";
            bool fault = TakeFault("erase");
            eraseFaultFlag = fault ? faultFlag : null;
            bool never = fault && faultNeverEnd;
            eraseLateUs = fault && faultEndAfterUs > 0 ? (ulong)faultEndAfterUs : 0;
            if(eraseLateUs > 0) { us = eraseLateUs; eraseFaultFlag = null; }   // end_after_us: N us, then the end with no flag
            Add(EraseEntry(addr, size, us, "running", never));
            lastProg = 0;
            eraseAddr = addr; eraseSize = size; eraseUs = us;
            snapshot = machine.SystemBus.ReadBytes(addr, (int)size);
            PrimaskAtErase = Primask();
            refreshesAtStart = WatchdogRefreshes();
            if(never)
            {
                // flash.fault never_end: BSY stays set until a reset
                erasing = true; eraseStartUs = NowUs(); eraseLenUs = 0; neverEnding = true;
                SetBlockHook(true);
                this.Log(LogLevel.Info, "flash: erase of 0x{0:X8} never ends (flash.fault)", addr);
                return;
            }
            if(us == 0) { RefreshesDuringLastErase = 0; FinishErase(); return; }
            erasing = true;
            eraseStartUs = NowUs();
            eraseLenUs = us;
            SlowCore(true);
            Arm(busy, us);
            if(cutFraction >= 0)
            {
                ulong at = Math.Max(1UL, (ulong)(us * cutFraction));
                Arm(cut, at);
                cutFraction = -1;
            }
            SetBlockHook(true);
            this.Log(LogLevel.Info, "flash: erase of 0x{0:X8} (+0x{1:X}) busy for {2} us, PRIMASK {3}", addr, size, us, PrimaskAtErase);
        }

        private static void Arm(LimitTimer t, ulong us)
        {
            // the limit stays at its large construction value; the timer counts us down to 0
            t.Enabled = false;
            t.Value = us;
            t.Enabled = true;
        }

        private int eraseEntry = -1; private ulong eraseT0;
        private string EraseEntry(ulong addr, ulong size, ulong us, string result, bool noEnd = false)
        {
            bool bank = size > SectorSize;
            return "{\"t_us\": " + eraseT0 + ", \"op\": \"" + (bank ? "bank_erase" : "erase") + "\", \"bank\": 1"
                + (bank ? "" : ", \"sector\": " + Sector(addr) + ", \"address\": \"0x" + addr.ToString("X8") + "\", \"len\": " + size)
                + ", \"t_end_us\": " + (noEnd ? "null" : (eraseT0 + us).ToString()) + ", \"result\": \"" + result + "\", \"fpga_bus\": \"" + FpgaBus() + "\"}";
        }

        private string eraseFaultFlag;
        private bool neverEnding;
        private ulong eraseLateUs;

        // the erase's end: the sector erased (0xFF), or with a fault flag left as it was
        private void FinishErase()
        {
            SlowCore(false);
            if(!string.IsNullOrEmpty(eraseFaultFlag))
            {
                errFlags |= Flags[eraseFaultFlag];
                SetEraseResult("error:" + eraseFaultFlag, NowUs());
            }
            else
            {
                Fill(eraseAddr, eraseSize);
                ClearEcc(eraseAddr, eraseSize);
                for(ulong i = 0; i < eraseSize; i++) shadow[(int)(eraseAddr - FlashBase + i)] = 0xFF;
                if(eraseLateUs > 0) eraseResultExtra = ", \"duration_us\": " + eraseLateUs;
                SetEraseResult(eraseLateUs > 0 ? "late" : "ok", NowUs());
            }
            eraseFaultFlag = null; eraseLateUs = 0;
            pendingEop = true;
        }

        private void Done()
        {
            busy.Enabled = false;
            if(StoppedByCut) return;
            lock(sync) { erasing = false; FinishErase(); }
            RefreshesDuringLastErase = WatchdogRefreshes() - refreshesAtStart;
            SetBlockHook(false);
            Unstall();
            this.Log(LogLevel.Info, "flash: erase done; fetches from flash during it: {0}; watchdog refreshes during it: {1}", FetchesDuringErase, RefreshesDuringLastErase);
        }

        // an instruction fetch from the bank while the erase runs: stall until it ends. The PC
        // is sampled every FetchSampleUs of emulated time (a hook at every translated block
        // cost a C# call per block, about 35 us of host time per poll loop of the image): code
        // fetched from the bank during an erase runs up to FetchSampleUs before it stalls.
        public int FetchSampleUs { get; set; } = 10;
        private LimitTimer fetchSampler;
        private void SetBlockHook(bool on)
        {
            if(on == blockHook) return;
            blockHook = on;
            if(fetchSampler == null)
            {
                fetchSampler = new LimitTimer(machine.ClockSource, 1000000, this, "flash-fetch", (ulong)Math.Max(1, FetchSampleUs),
                                              direction: Direction.Descending, enabled: false,
                                              workMode: WorkMode.Periodic, eventEnabled: true);
                fetchSampler.LimitReached += SampleFetch;
            }
            fetchSampler.Enabled = on;
        }

        private void SampleFetch()
        {
            if(!erasing || stalled) return;
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var pp = cpu.GetType().GetProperty("PC");
                if(pp == null) continue;
                object v = pp.GetValue(cpu);
                var raw = v.GetType().GetProperty("RawValue");
                ulong pc = raw != null ? Convert.ToUInt64(raw.GetValue(v)) : Convert.ToUInt64(v);
                if(pc >= FlashBase && pc < FlashEnd)
                {
                    if(FetchesDuringErase == 0) FirstFetchPc = pc;
                    FetchesDuringErase++;
                    stalled = true;
                    cpu.IsHalted = true;
                }
            }
        }

        private void Unstall()
        {
            if(!stalled) return;
            stalled = false;
            if(!StoppedByCut) foreach(var cpu in machine.SystemBus.GetCPUs()) cpu.IsHalted = false;
        }

        private string Primask()
        {
            foreach(var cpu in machine.SystemBus.GetCPUs())
            {
                var p = cpu.GetType().GetProperty("PRIMASK");
                if(p != null) return Convert.ToString(p.GetValue(cpu));
            }
            return "unknown";
        }

        private ulong WatchdogRefreshes()
        {
            IPeripheral wd;
            if(!machine.TryGetByName("sysbus.watchdog", out wd)) return 0;
            var p = wd.GetType().GetProperty("Refreshes");
            return p != null ? (ulong)p.GetValue(wd) : 0;
        }

        // the flash as it is after power loss now: an erase in progress is only partly done
        public void DumpFlash(string path)
        {
            lock(sync) if(frozen != null) { System.IO.File.WriteAllBytes(path, frozen); return; }
            var data = machine.SystemBus.ReadBytes(FlashBase, (int)(FlashEnd - FlashBase) * 2);
            lock(sync)
            {
                if(erasing && snapshot != null && eraseLenUs > 0)
                {
                    double f = Math.Min(1.0, (NowUs() - eraseStartUs) / (double)eraseLenUs);
                    ulong done = (ulong)(eraseSize * f) & ~0x1FUL;
                    for(ulong i = 0; i < done; i++) data[eraseAddr - FlashBase + i] = 0xFF;
                    this.Log(LogLevel.Info, "flash: power lost during the erase at {0:P0}: the rest of the sector keeps its old content", f);
                }
            }
            System.IO.File.WriteAllBytes(path, data);
        }
    }
}
