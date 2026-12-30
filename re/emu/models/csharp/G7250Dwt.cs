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
        }

        public long Size { get { return 0x1000; } }

        public void Reset()
        {
            lock(sync) { ctrl = 0x40000000; baseCycles = 0; baseUs = NowUs(); regs.Clear(); }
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
                            double off = ins - mips * synced;
                            if(off < coreBase) coreBase = off;
                            double core = (ins - coreBase) / mips;
                            if(core > synced) synced = core;
                        }
                    }
                }
            }
            return synced - timeBaseUs;
        }

        private double Cycles()
        {
            if((ctrl & 1) == 0) return baseCycles;
            return baseCycles + (NowUs() - baseUs) * coreHz / 1e6;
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
                if(offset == 0x000) return ctrl;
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
                    baseCycles = Cycles(); baseUs = NowUs();
                    ctrl = (value & 0x0FFFFFFF) | 0x40000000;
                }
                else if(offset == 0x004) { baseCycles = value; baseUs = NowUs(); }
                else regs[offset] = value;
            }
        }
    }
}
