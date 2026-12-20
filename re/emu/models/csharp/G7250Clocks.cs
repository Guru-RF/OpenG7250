// Clock tree of the STM32H72x (clean-room, ST RM0468 RCC chapter), see
// docs/CLOCKS-model.md. Renode 1.17's STM32 timers count from a fixed input
// frequency given in the platform (250 MHz) and SysTick from a fixed NVIC
// frequency; neither follows the RCC. This model follows the RCC registers the
// firmware writes and sets, as the hardware derives them:
//   - sys_ck from CFGR.SW: HSI (64 MHz / HSIDIV), CSI (4 MHz), HSE (hseHz), PLL1_P
//     (source from PLLCKSELR, DIVM1, DIVN1, DIVP1, FRACN1 when PLL1FRACEN)
//   - the core clock (D1CPRE) for SysTick (NVIC frequency) and the CPU's
//     instruction rate (PerformanceInMips = core MHz, one instruction a cycle)
//   - hclk (HPRE), the APB clocks (D2PPRE1, D2PPRE2) and the timer kernel clocks
//     with the TIMPRE rule: TIMPRE = 0: the APB clock if its prescaler is 1, else
//     twice it; TIMPRE = 1: hclk if the prescaler is 1, 2 or 4, else four times
//     the APB clock; applied to TIM2-7, 12-14 (APB1) and TIM1, 8, 15-17 (APB2)
// The RCC model itself (Renode's) keeps the register file and the ready flags;
// this model only reads the written values through the hook of the watchdog
// model (G7250Iwdg), which owns the RCC hooks, and recomputes on every write.
// Not modelled: clock switching delays, the HSI/CSI calibration, PLL2/PLL3
// outputs, the per-peripheral kernel clock selections beyond the timers, LSE/LSI.
using System;
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals;
using Antmicro.Renode.Peripherals.Bus;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    public class G7250Clocks : IDoubleWordPeripheral, IKnownSize
    {
        private readonly IMachine machine;
        private readonly long hseHz;
        private readonly bool setCpuRate;
        private readonly Dictionary<long, uint> reg = new Dictionary<long, uint>();
        private static readonly string[] Apb1Timers = { "timer2", "timer3", "timer4", "timer5", "timer6", "timer7", "timer12", "timer13", "timer14" };
        private static readonly string[] Apb2Timers = { "timer1", "timer8", "timer15", "timer16", "timer17" };

        public G7250Clocks(IMachine machine, long hseHz = 25000000, bool setCpuRate = true)
        {
            this.machine = machine;
            this.hseHz = hseHz;
            this.setCpuRate = setCpuRate;
            ResetValues();
            Apply();
        }

        public long Size { get { return 0x10; } }
        public uint ReadDoubleWord(long offset) { return offset == 0 ? (uint)(CoreHz / 1000) : offset == 4 ? (uint)(Apb1TimerHz / 1000) : 0u; }
        public void WriteDoubleWord(long offset, uint value) { }
        public void Reset() { ResetValues(); Apply(); }

        public long SysHz { get; private set; }
        public long CoreHz { get; private set; }
        public long HclkHz { get; private set; }
        public long Apb1TimerHz { get; private set; }
        public long Apb2TimerHz { get; private set; }
        public long Spi6KernelHz { get; private set; }
        public long AdcKernelHz { get; private set; }   // adc_ker_ck_input (RCC_D3CCIPR ADCSEL); 0 = not known
        public long AdcSclkHz { get; private set; }     // adc_sclk: sys_ck if HPRE is 0, else sys_ck / 2 (RM0468)

        private void ResetValues()
        {
            reg[0x00] = 0x00000025;     // CR: HSION, HSIRDY, HSIDIV /1
            reg[0x10] = 0;              // CFGR: SW = HSI, TIMPRE = 0
            reg[0x18] = 0;              // D1CFGR
            reg[0x1C] = 0;              // D2CFGR
            reg[0x20] = 0;              // D3CFGR (D3PPRE: APB4 prescaler)
            reg[0x58] = 0;              // D3CCIPR (SPI6SEL)
            reg[0x28] = 0x02020200;     // PLLCKSELR reset value
            reg[0x2C] = 0x01FF0000;     // PLLCFGR reset value
            reg[0x30] = 0x01010280;     // PLL1DIVR reset value
            reg[0x34] = 0;              // PLL1FRACR
            reg[0x38] = 0x01010280;     // PLL2DIVR reset value (ADC clock, 2026-12-20)
            reg[0x3C] = 0;              // PLL2FRACR
            reg[0x40] = 0x01010280;     // PLL3DIVR reset value
            reg[0x44] = 0;              // PLL3FRACR
            reg[0x4C] = 0;              // D1CCIPR (CKPERSEL: per_ck)
        }

        // called by the RCC write hook (G7250Iwdg) for every RCC write
        public void RccWrite(long offset, uint value)
        {
            if(reg.ContainsKey(offset)) reg[offset] = value;
            // every RCC write: a peripheral reset (APBxRSTR) resets Renode's timer
            // to its platform frequency, so the clocks are applied again each time
            Apply();
        }

        private static int CoreDiv(uint v)   // D1CPRE / HPRE encoding
        {
            v &= 0xF;
            if(v < 8) return 1;
            int[] d = { 2, 4, 8, 16, 64, 128, 256, 512 };
            return d[v - 8];
        }

        private static int ApbDiv(uint v)    // D2PPREx encoding
        {
            v &= 7;
            return v < 4 ? 1 : 1 << (int)(v - 3);
        }

        private long Pll1P()
        {
            uint sel = reg[0x28];
            long src;
            switch(sel & 3) { case 0: src = HsiHz(); break; case 1: src = 4000000; break; case 2: src = hseHz; break; default: return 0; }
            uint m = (sel >> 4) & 0x3F;
            if(m == 0) return 0;
            uint div = reg[0x30];
            double n = (div & 0x1FF) + 1;
            if((reg[0x2C] & 1) != 0) n += ((reg[0x34] >> 3) & 0x1FFF) / 8192.0;   // PLL1FRACEN
            double vco = src / (double)m * n;
            uint p = ((div >> 9) & 0x7F) + 1;
            return (long)(vco / p);
        }

        // PLL2 P and PLL3 R (2026-12-20, the ADC kernel clock): PLLCKSELR DIVM2 bits 17:12, DIVM3 bits 25:20 from the
        // same PLLSRC as PLL1; PLLxDIVR N bits 8:0, P bits 15:9, R bits 30:24; PLLCFGR PLL2FRACEN bit 4, PLL3FRACEN bit 8;
        // RCC_CR PLL2ON bit 26, PLL3ON bit 28 (off: 0, the clock not running)
        private long PllOut(int k, int outShift)
        {
            uint sel = reg[0x28];
            if((reg[0x00] & (1u << (24 + 2 * (k - 1)))) == 0) return 0;
            long src;
            switch(sel & 3) { case 0: src = HsiHz(); break; case 1: src = 4000000; break; case 2: src = hseHz; break; default: return 0; }
            uint m = k == 2 ? (sel >> 12) & 0x3F : (sel >> 20) & 0x3F;
            if(m == 0) return 0;
            uint div = reg[k == 2 ? 0x38 : 0x40];
            double n = (div & 0x1FF) + 1;
            if((reg[0x2C] & (1u << (4 * (k - 1)))) != 0) n += ((reg[k == 2 ? 0x3C : 0x44] >> 3) & 0x1FFF) / 8192.0;
            double vco = src / (double)m * n;
            uint o = ((div >> outShift) & 0x7F) + 1;
            return (long)(vco / o);
        }

        private long HsiHz() { return 64000000L >> (int)((reg[0x00] >> 3) & 3); }

        private void Apply()
        {
            uint cfgr = reg[0x10], d1 = reg[0x18], d2 = reg[0x1C];
            switch(cfgr & 7)
            {
                case 0: SysHz = HsiHz(); break;
                case 1: SysHz = 4000000; break;
                case 2: SysHz = hseHz; break;
                case 3: SysHz = Pll1P(); break;
                default: SysHz = HsiHz(); break;
            }
            if(SysHz <= 0) SysHz = HsiHz();
            CoreHz = SysHz / CoreDiv(d1 >> 8);
            HclkHz = CoreHz / CoreDiv(d1);
            int p1 = ApbDiv(d2 >> 4), p2 = ApbDiv(d2 >> 8);
            bool timpre = (cfgr & (1u << 15)) != 0;
            Apb1TimerHz = TimerHz(HclkHz, p1, timpre);
            Apb2TimerHz = TimerHz(HclkHz, p2, timpre);
            Set("nvic", CoreHz);
            // SPI6 kernel clock (RM0468 RCC_D3CCIPR SPI6SEL): 000 rcc_pclk4 (reset), 011 hsi_ker;
            // the PLL and CSI/HSE choices are not modelled (pclk4 is used, with a warning)
            int p4 = ApbDiv(reg[0x20] >> 4);
            long pclk4 = HclkHz / p4;
            uint s6 = (reg[0x58] >> 28) & 7;
            if(s6 != 0 && s6 != 3) this.Log(LogLevel.Warning, "not modelled: RCC/D3CCIPR SPI6SEL {0} (pclk4 used)", s6);
            Spi6KernelHz = s6 == 3 ? HsiHz() : pclk4;
            Set("sysbus.spi6", Spi6KernelHz);
            // ADC kernel clock (2026-12-20, the coordinator for fw-m4: the conversion time from the image's own setting):
            // RCC_D3CCIPR ADCSEL bits 17:16: 00 pll2_p_ck, 01 pll3_r_ck, 10 per_ck (RCC_D1CCIPR CKPERSEL bits 29:28:
            // 00 hsi_ker_ck, 01 csi_ker_ck 4 MHz, 10 hse_ck); adc_sclk for the synchronous modes
            uint asel = (reg[0x58] >> 16) & 3, cper = (reg[0x4C] >> 28) & 3;
            long per = cper == 0 ? HsiHz() : cper == 1 ? 4000000 : cper == 2 ? hseHz : 0;
            AdcKernelHz = asel == 0 ? PllOut(2, 9) : asel == 1 ? PllOut(3, 24) : asel == 2 ? per : 0;
            AdcSclkHz = (d1 & 0xF) < 8 ? SysHz : SysHz / 2;
            IPeripheral adc;
            if(machine.TryGetByName("sysbus.adc12", out adc))
            {
                var mi = adc.GetType().GetMethod("SetAdcClocks");
                if(mi != null) mi.Invoke(adc, new object[] { AdcKernelHz, AdcSclkHz });
            }
            // DWT CYCCNT counts core clock cycles (Arm v7-M); Renode's DWT has a fixed platform
            // frequency (250 MHz in stm32h7.repl), so it follows the core clock here
            Set("sysbus.dwt", CoreHz);
            foreach(var t in Apb1Timers) Set("sysbus." + t, Apb1TimerHz);
            foreach(var t in Apb2Timers) Set("sysbus." + t, Apb2TimerHz);
            foreach(var cpu in setCpuRate ? machine.SystemBus.GetCPUs() : new Antmicro.Renode.Peripherals.CPU.ICPU[0])
            {
                var pm = cpu.GetType().GetProperty("PerformanceInMips");
                if(pm != null) pm.SetValue(cpu, Convert.ChangeType(Math.Max(1L, CoreHz / 1000000), pm.PropertyType));
            }
            this.Log(LogLevel.Debug, "clocks: sys {0} Hz, core {1} Hz, hclk {2} Hz, APB1 timers {3} Hz, APB2 timers {4} Hz",
                     SysHz, CoreHz, HclkHz, Apb1TimerHz, Apb2TimerHz);
        }

        private static long TimerHz(long hclk, int apbDiv, bool timpre)
        {
            long pclk = hclk / apbDiv;
            if(!timpre) return apbDiv == 1 ? pclk : 2 * pclk;
            return apbDiv <= 4 ? hclk : 4 * pclk;
        }

        private void Set(string name, long hz)
        {
            IPeripheral p;
            if(!machine.TryGetByName(name, out p)) return;
            var k = p.GetType().GetMethod("SetKernelClock");      // own timer model (G7250Tim)
            if(k != null) { k.Invoke(p, new object[] { hz }); return; }
            var f = p.GetType().GetProperty("Frequency");
            if(f == null || !f.CanWrite) return;
            try { f.SetValue(p, Convert.ChangeType(hz, f.PropertyType)); }
            catch(Exception e) { this.Log(LogLevel.Warning, "clocks: cannot set {0}: {1}", name, e.Message); }

        }
    }
}
