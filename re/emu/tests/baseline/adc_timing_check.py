#!/usr/bin/env python3
"""The ADC model's conversion time from the image's own ADC setting (2026-12-20, the coordinator for fw-m4: a five-channel
sensor read took 250 us at the old fixed 50 us a conversion). Holds when, in Renode (skipped without the pinned Renode),
the clock model and the ADC model alone (the processor halted, registers written from the monitor):
- at reset (ADCSEL pll2_p_ck with PLL2 off) no ADC clock is known: ConversionUs is -1 and the fixed rate applies;
- ADCSEL per_ck (CKPERSEL hsi_ker_ck, 64 MHz), CKMODE 00, PRESC /1: f_ADC 32 MHz; channel 4 at SMP 8.5 cycles and 12 bit
  (T_SAR 6.5): 15 cycles, 0.46875 us;
- PRESC /6: f_ADC 64 / 6 / 2 MHz: 2.8125 us; CKMODE 01 (adc_sclk 64 MHz / 1): 0.46875 us; CKMODE 11 (/4): 1.875 us;
- PLL2 on (HSI / DIVM2 4 x N 50 / P 10 = 80 MHz) and ADCSEL pll2_p_ck: the kernel clock 80 MHz;
- one conversion of channel 4 at SMP 810.5 and 16 bit (T_SAR 8.5) at f_ADC 32 MHz takes 819 cycles, 25.59 us of virtual
  time: EOC still clear after 20 us, set after 30 us.

  python3 tests/baseline/adc_timing_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


if not os.path.isfile(RN):
    print("adc_timing_check: skipped (no pinned Renode at tools/renode-1.17.0)")
    print("adc_timing_check: ok")
    sys.exit(0)

A, C = "sysbus.adc12", "sysbus.clocks"
W = "sysbus WriteDoubleWord 0x%08x 0x%08x"
ADC = 0x40022000
lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
         "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
         "i @models/csharp/G7250Clocks.cs",
         'machine LoadPlatformDescriptionFromString "clocks: Miscellaneous.G7250Clocks @ sysbus <0x5FFF0100, +0x10>"',
         "cpu IsHalted true",
         W % (ADC + 0x14, 2 << 12), W % (ADC + 0x0C, 0x8),            # SMP4 = 010 (8.5 cycles); RES = 010 (12 bit)
         "%s RccWrite 0x10 0" % C,
         'echo "MARK none"', "%s ConversionUs 4" % A,
         "%s RccWrite 0x58 0x00020000" % C,                            # ADCSEL = 10 per_ck (CKPERSEL 00 hsi_ker_ck)
         'echo "MARK ker"', "%s AdcKernelHz" % C,
         'echo "MARK c1"', "%s ConversionUs 4" % A,
         W % (ADC + 0x308, 3 << 18),                                     # PRESC = 0011 (/6)
         'echo "MARK c6"', "%s ConversionUs 4" % A,
         W % (ADC + 0x308, 1 << 16),                                     # CKMODE = 01 (adc_sclk / 1)
         'echo "MARK s1"', "%s ConversionUs 4" % A,
         W % (ADC + 0x308, 3 << 16),                                     # CKMODE = 11 (adc_sclk / 4)
         'echo "MARK s4"', "%s ConversionUs 4" % A,
         # PLL2: DIVM2 = 4 (PLLCKSELR bits 17:12, source HSI), N = 50 (49 in bits 8:0), P = 10 (9 in bits 15:9), PLL2ON
         "%s RccWrite 0x28 0x%08x" % (C, (4 << 12) | (32 << 4)), "%s RccWrite 0x38 0x%08x" % (C, (9 << 9) | 49),
         "%s RccWrite 0x00 0x%08x" % (C, 0x25 | (1 << 26)), "%s RccWrite 0x58 0" % C,
         'echo "MARK pll2"', "%s AdcKernelHz" % C,
         # timing: back to per_ck 64 MHz, CKMODE 00 PRESC /1 (f_ADC 32 MHz); channel 4 at SMP 810.5, RES 16 bit
         "%s RccWrite 0x58 0x00020000" % C, W % (ADC + 0x308, 0),
         W % (ADC + 0x14, 7 << 12), W % (ADC + 0x0C, 0x0),
         'echo "MARK slow"', "%s ConversionUs 4" % A,
         W % (ADC + 0x08, 0x10000000), W % (ADC + 0x30, 4 << 6),        # ADVREGEN; SQ1 = 4, length 1
         W % (ADC + 0x08, 0x10000001), W % (ADC + 0x08, 0x10000005),    # ADEN, then ADSTART
         'emulation RunFor "0.00002"',
         'echo "MARK isr20"', "sysbus ReadDoubleWord 0x%08x" % ADC,
         'emulation RunFor "0.00001"',
         'echo "MARK isr30"', "sysbus ReadDoubleWord 0x%08x" % ADC,
         "quit", ""]
with tempfile.TemporaryDirectory() as d:
    p = os.path.join(d, "s.resc")
    open(p, "w").write("\n".join(lines))
    try:
        out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240).stdout
    except subprocess.TimeoutExpired:
        out = ""
ls = [x.strip() for x in out.split("\n")]
g = {}
for i, x in enumerate(ls):
    if x.startswith("MARK "):
        nxt = [y for y in ls[i + 1:i + 4] if y and not y.startswith("(") and not y.startswith("MARK")]
        g[x[5:]] = nxt[0] if nxt else ""


def num(k):
    try:
        return float(g.get(k, "").replace(",", "."), )
    except ValueError:
        try:
            return float(int(g.get(k, ""), 0))
        except ValueError:
            return None


def near(v, w, tol=1e-6):
    return v is not None and abs(v - w) <= tol * max(1.0, abs(w))


check("no ADC clock at reset (PLL2 off): ConversionUs -1, the fixed rate", near(num("none"), -1), g)
check("ADCSEL per_ck (hsi_ker_ck): the kernel clock 64 MHz", near(num("ker"), 64000000), g)
check("CKMODE 00, PRESC /1: f_ADC 32 MHz; SMP 8.5 + T_SAR 6.5 (12 bit) = 15 cycles: 0.46875 us", near(num("c1"), 0.46875), g)
check("PRESC /6: 64 / 6 / 2 MHz: 2.8125 us", near(num("c6"), 2.8125), g)
check("CKMODE 01, adc_sclk 64 MHz / 1: 0.46875 us", near(num("s1"), 0.46875), g)
check("CKMODE 11, adc_sclk / 4: 1.875 us", near(num("s4"), 1.875), g)
check("PLL2 (HSI / 4 x 50 / 10) and ADCSEL pll2_p_ck: the kernel clock 80 MHz", near(num("pll2"), 80000000), g)
check("SMP 810.5 + T_SAR 8.5 (16 bit) at 32 MHz: 819 cycles, 25.59375 us", near(num("slow"), 25.59375), g)
i20, i30 = num("isr20"), num("isr30")
check("one such conversion: EOC clear after 20 us of virtual time, set after 30 us",
      i20 is not None and i30 is not None and (int(i20) & 4) == 0 and (int(i30) & 4) != 0, (g.get("isr20"), g.get("isr30")))
print("adc_timing_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
