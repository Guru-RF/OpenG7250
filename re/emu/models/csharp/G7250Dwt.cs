// DWT (Arm v7-M Architecture Reference Manual, Data Watchpoint and Trace; ST RM0468
// for the Cortex-M7 of the STM32H72x): the cycle counter only. Replaces Renode's DWT,
// whose counter runs at a fixed platform frequency (250 MHz in stm32h7.repl) instead
// of the core clock; firmware that times with CYCCNT (the product image's 5 ms polls,
// its flash timeouts) then ran 3.9 times fast at the 64 MHz reset clock.
//   - DWT_CTRL (0x000): CYCCNTENA (bit 0) starts and stops the counter; NUMCOMP read
//     as 4 (bits 31:28); other bits stored
//   - DWT_CYCCNT (0x004): counts core clock cycles while enabled, in emulated time;
//     a write sets it; wraps at 32 bits
//   - the core clock comes from the clock model (SetKernelClock), 64 MHz at reset
//   - DWT_LAR (0xFB0) writes accepted (the lock is not modelled); comparators, PC
//     sampling, CPI/exception/sleep/LSU/fold counters: stored, not counted
using System;
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.Timers;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    public class G7250Dwt : IDoubleWordPeripheral, IKnownSize
    {
        private readonly object sync = new object();
        private readonly IMachine machine;
        private readonly Dictionary<long, uint> regs = new Dictionary<long, uint>();
        private long coreHz = 64000000;
        private uint ctrl = 0x40000000;             // NUMCOMP = 4
        private double baseCycles;                  // CYCCNT at baseUs
        private double baseUs;

        public G7250Dwt(IMachine machine)
        {
            this.machine = machine;
            if(!syncedTime) EnsureSyncHook();   // the sync point from the first sync on, before the first read
        }

        public long Size { get { return 0x1000; } }

        public void Reset()
        {
            lock(sync)
            {
                ctrl = 0x40000000; baseCycles = 0; baseUs = NowUs(); regs.Clear();
                if(!tbKeep) { tbAtUs = -1; tbStopped = false; tbStoppedAtUs = -1; }
                else if(tbStopped) baseUs = NowUs();
            }
        }

        // the machine's virtual time (a timer of the clock source read from inside the core's
        // register access stalled the emulation at start-up)
        // The time base (2026-12-02, the in-process reset study): emulated time as this model reads it starts at 0 again
        // after a power cycle in the process, as at a new emulator. 0 unless the agent sets it; never copied, restored or
        // compared by the power-on reset (G7250BenchAgent.KeepOf).
        private double timeBaseUs;
        public double TimeBaseUs { get { return timeBaseUs; } set { timeBaseUs = value; } }
        // The core's own time (2026-12-30, gate through the coordinator): the machine's time moves only at a time sync, at the
        // end of a translation block run, so two CYCCNT reads inside one run read the same count (b7b138d6's DL1 saw a
        // stopped counter and shed every DRDY edge). As in G7250Tim: the core's time is (executed instructions - base) / MIPS,
        // never below the synced time; base is the lowest (instructions - MIPS x synced time) seen so far.
        // G7250_TIM_SYNCED_CNT=1 gives the old synced time (A/B runs).
        private static readonly bool syncedTime = Environment.GetEnvironmentVariable("G7250_TIM_SYNCED_CNT") == "1";
        private System.Reflection.PropertyInfo instrProp, mipsProp; private bool propsLooked;
        private double coreBase = double.MaxValue, coreMips;

        // the core time's base at every time sync (2026-12-30, the coordinator: tim6_test's TIM6 read 12 us ahead of TIM2 in
        // one pair, with a base each instance built from its own reads): the time source's SyncHook records the core's executed
        // instruction count and the synced time at the sync point, so every timer and the DWT model start from the same
        // sync point; the core's time at a read is that time plus (instructions since) / MIPS. Without the hook (or
        // before its first call, or across a core clock change) the lowest (instructions - MIPS x synced) seen, as before.
        // One sync point per machine (2026-12-30, hds24 at e0851993 through the coordinator: tim6_test's TIM6 span again
        // differed from TIM2's in one pair; each instance kept its own sync point and its own largest synced time seen, the
        // latter moved only by that instance's reads, so after an idle wait two timers gave two core times). Every
        // G7250Tim instance and G7250Dwt share one array per machine, found through the AppDomain (the models are compiled
        // apart, so no type of theirs is common): {sync instructions, sync us, sync MIPS, unused, valid, hooked}; one
        // SyncHook handler for the machine updates it; reads lock the array.
        private double[] sp;
        private double[] SyncPoint()
        {
            if(sp != null) return sp;
            var dom = AppDomain.CurrentDomain;
            lock(dom)
            {
                var tab = dom.GetData("G7250.SyncPoint") as System.Runtime.CompilerServices.ConditionalWeakTable<object, double[]>;
                if(tab == null) { tab = new System.Runtime.CompilerServices.ConditionalWeakTable<object, double[]>(); dom.SetData("G7250.SyncPoint", tab); }
                sp = tab.GetValue(machine, k => new double[6]);
            }
            return sp;
        }
        private bool syncHookTried;
        private void EnsureSyncHook()
        {
            if(syncHookTried) return;
            syncHookTried = true;
            var s = SyncPoint();
            lock(s) { if(s[5] != 0) return; s[5] = 1; }
            try
            {
                object ts = machine.LocalTimeSource;
                var ev = ts.GetType().GetEvent("SyncHook");
                var mi = GetType().GetMethod("OnTimeSync", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                if(ev != null && mi != null) ev.AddEventHandler(ts, Delegate.CreateDelegate(ev.EventHandlerType, this, mi));
            }
            catch(Exception) { }
        }
        private void OnTimeSync(TimeInterval interval)
        {
            try
            {
                foreach(var c in machine.SystemBus.GetCPUs())
                {
                    if(!propsLooked) { propsLooked = true; instrProp = c.GetType().GetProperty("ExecutedInstructions"); mipsProp = c.GetType().GetProperty("PerformanceInMips"); }
                    if(instrProp == null || mipsProp == null) return;
                    double ins = Convert.ToDouble(instrProp.GetValue(c)), mips = Convert.ToDouble(mipsProp.GetValue(c));
                    double t = machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds;
                    var s = SyncPoint();
                    lock(s)
                    {
                        // never backwards (gate, 2026-12-30): the time the reads gave at this sync's instruction count,
                        // from the old sync point, if later than the synced time; the core time goes on from there
                        // until the synced time passes it
                        double p = -1;
                        if(s[4] != 0 && mips == s[2] && ins >= s[0]) p = s[1] + (ins - s[0]) / mips;
                        s[0] = ins; s[1] = Math.Max(t, p); s[2] = mips; s[4] = mips > 0 ? 1 : 0;
                    }
                    return;
                }
            }
            catch(Exception) { }
        }
        // the core's time in us from the last sync point, or -1 if not known. After an idle wait (2026-12-30, 7cb933ef's fault 19 through the coordinator: the
        // core ran 7 instructions after a sync, then waited for an interrupt with no instruction, and the time source went
        // 41 us on to the interrupt without a sync; the core time from the sync point was then below the synced time, every
        // read took the synced time, which stands still until the next sync, and CYCCNT and TIM6 read equal across the
        // handler: DL1's 0-cycle span). A read whose core time is behind the synced time moves the sync point to itself
        // (its instruction count, the synced time); the instructions after it count from there.
        private double SyncCoreUs(double ins, double mips, double synced)
        {
            var s = SyncPoint();
            lock(s)
            {
                if(s[4] == 0 || mips != s[2] || ins < s[0]) return -1;
                // behind the synced time (an idle wait: the time source went on with no instruction): the sync point
                // moves to this read, so the instructions from here count from the synced time and none is counted
                // twice (46fec538 added every instruction since the sync to the largest synced time seen, counting
                // those run before the time source moved twice; the carry at the next sync kept it, and a masked
                // 4 s erase read 59 us long on every timer, hds24's T-EMU-25)
                double core = s[1] + (ins - s[0]) / mips;
                if(synced > core) { s[0] = ins; s[1] = synced; core = synced; }
                return core;
            }
        }
        private double NowUs()
        {
            double synced = machine.LocalTimeSource.ElapsedVirtualTime.TotalMicroseconds;
            if(!syncedTime)
            {
                Antmicro.Renode.Peripherals.CPU.ICPU cpu;
                if(machine.SystemBus.TryGetCurrentCPU(out cpu) && cpu != null)
                {
                    if(!propsLooked) { propsLooked = true; instrProp = cpu.GetType().GetProperty("ExecutedInstructions"); mipsProp = cpu.GetType().GetProperty("PerformanceInMips"); }
                    if(instrProp != null && mipsProp != null)
                    {
                        double ins = Convert.ToDouble(instrProp.GetValue(cpu)), mips = Convert.ToDouble(mipsProp.GetValue(cpu));
                        if(mips > 0)
                        {
                            if(mips != coreMips) { coreMips = mips; coreBase = double.MaxValue; }
                            EnsureSyncHook();
                            double off = ins - mips * synced;
                            if(off < coreBase) coreBase = off;
                            double core = SyncCoreUs(ins, mips, synced);
                            if(core < 0) core = (ins - coreBase) / mips;
                            if(core > synced) synced = core;
                        }
                    }
                }
            }
            return synced - timeBaseUs;
        }

        private double Cycles()
        {
            TimebaseCheck();
            if((ctrl & 1) == 0 || tbStopped) return baseCycles;
            return baseCycles + (NowUs() - baseUs) * coreHz / 1e6;
        }

        // ---- the bench's time-base stop (cpu.timebase, 2026-12-30, tb's T-A3-83 through the coordinator): from at_us the
        // counter holds its count and CYCCNTENA reads 0, whatever the image writes to DWT_CTRL (its bit is kept and counts
        // again at the clear); a CYCCNT write while stopped sets the held count. keep: the stop stays over an MCU reset
        // (Reset), else a reset drops it; a power-on drops it always (the agent puts every field back as built). The stop
        // takes effect at the first access at or after at_us, with the count of at_us.
        private double tbAtUs = -1, tbStoppedAtUs = -1;
        private bool tbKeep, tbStopped;
        private void TimebaseCheck()
        {
            if(tbStopped || tbAtUs < 0) return;
            double now = NowUs();
            if(now < tbAtUs) return;
            if((ctrl & 1) != 0)
            {
                double t = Math.Max(tbAtUs, baseUs);
                baseCycles = baseCycles + (t - baseUs) * coreHz / 1e6;
            }
            baseUs = tbAtUs; tbStopped = true; tbStoppedAtUs = tbAtUs;
        }
        public string TimebaseStop(double atUs, bool keep)
        {
            lock(sync)
            {
                TimebaseCheck();
                if(tbStopped) return "err the time base is stopped: {action: \"clear\"} first";
                tbAtUs = Math.Max(atUs, NowUs()); tbKeep = keep;
                return string.Format(System.Globalization.CultureInfo.InvariantCulture, "ok {0:F0}", tbAtUs);
            }
        }
        public string TimebaseClear()
        {
            lock(sync)
            {
                TimebaseCheck();
                string was = tbStopped ? "stopped" : (tbAtUs >= 0 ? "armed" : "none");
                if(tbStopped) baseUs = NowUs();
                tbStopped = false; tbAtUs = -1; tbKeep = false;
                return "ok " + was;
            }
        }
        public string TimebaseRecord()
        {
            lock(sync)
            {
                TimebaseCheck();
                return string.Format(System.Globalization.CultureInfo.InvariantCulture,
                    "{{\"state\": \"{0}\", \"at_us\": {1}, \"keep_over_reset\": {2}, \"stopped_at_us\": {3}, \"cyccnt\": {4}, \"cyccntena_written\": {5}}}",
                    tbStopped ? "stopped" : (tbAtUs >= 0 ? "armed" : "none"), tbAtUs >= 0 ? tbAtUs.ToString("F0", System.Globalization.CultureInfo.InvariantCulture) : "null",
                    tbKeep ? "true" : "false", tbStoppedAtUs >= 0 ? tbStoppedAtUs.ToString("F0", System.Globalization.CultureInfo.InvariantCulture) : "null",
                    ((ulong)Cycles() & 0xFFFFFFFF), (ctrl & 1) != 0 ? "true" : "false");
            }
        }

        // the clock model sets the core clock; the count so far is kept
        public void SetKernelClock(long hz)
        {
            lock(sync) { baseCycles = Cycles(); baseUs = NowUs(); coreHz = Math.Max(1, hz); }
        }

        public uint ReadDoubleWord(long offset)
        {
            lock(sync)
            {
                if(offset == 0x000) { TimebaseCheck(); return tbStopped ? (ctrl & ~1u) : ctrl; }
                if(offset == 0x004) return (uint)((ulong)Cycles() & 0xFFFFFFFF);
                uint v;
                return regs.TryGetValue(offset, out v) ? v : 0;
            }
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            lock(sync)
            {
                if(offset == 0x000)
                {
                    baseCycles = Cycles(); if(!tbStopped) baseUs = NowUs();
                    ctrl = (value & 0x0FFFFFFF) | 0x40000000;
                }
                else if(offset == 0x004) { TimebaseCheck(); baseCycles = value; if(!tbStopped) baseUs = NowUs(); }
                else regs[offset] = value;
            }
        }
    }
}
