#!/usr/bin/env python3
"""The RCC kernel clock selection registers (2026-12-12, fw-m3's panic on the emu-keys build through the coordinator:
its SPI driver writes RCC_D2CCIP1R.SPI123SEL = 4 and reads it back at its first SPI1 bring-up; Renode 1.17's base RCC
read 0). In Renode (skipped without the pinned Renode), the main platform with the IWDG model as the runner loads it,
the core halted. Holds when:
- D1CCIPR (0x5802444C), D2CCIP1R (0x58024450), D2CCIP2R (0x58024454) and D3CCIPR (0x58024458) read 0 at the start;
- each reads back as written (D2CCIP1R 0x00004000: SPI123SEL = 4; D1CCIPR 0x00000000 then 0x10000000: PERSEL);
- after an MCU reset (machine Reset) each reads 0 again (RM0468: reset value 0);
- RCC_RSR (0xD0) still answers through the same hook (not 0 after the start).

  python3 tests/baseline/rcc_ccip_check.py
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
    print("rcc_ccip_check: skipped (no pinned Renode at tools/renode-1.17.0)")
    sys.exit(0)

REGS = {"d1": 0x5802444C, "d2p1": 0x58024450, "d2p2": 0x58024454, "d3": 0x58024458}
WRITE = {"d1": 0x10000000, "d2p1": 0x00004000, "d2p2": 0x00000300, "d3": 0x00000002}
lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250Iwdg.cs", "sysbus Unregister sysbus.watchdog",
         "machine LoadPlatformDescription @platforms/g7250_main_iwdg.repl", "cpu IsHalted true"]
for k, a in REGS.items():
    lines += ['echo "MARK %s0"' % k, "sysbus ReadDoubleWord 0x%08X" % a]
for k, a in REGS.items():
    lines += ["sysbus WriteDoubleWord 0x%08X 0x%08X" % (a, WRITE[k]), 'echo "MARK %s1"' % k, "sysbus ReadDoubleWord 0x%08X" % a]
lines += ['echo "MARK rsr"', "sysbus ReadDoubleWord 0x580244D0", "machine Reset", "cpu IsHalted true"]
for k, a in REGS.items():
    lines += ['echo "MARK %s2"' % k, "sysbus ReadDoubleWord 0x%08X" % a]
lines += ["quit", ""]
with tempfile.TemporaryDirectory() as d:
    p = os.path.join(d, "s.resc")
    open(p, "w").write("\n".join(lines))
    try:
        out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240).stdout
    except subprocess.TimeoutExpired:
        out = ""
ls = [x.strip() for x in out.split("\n")]
got = {}
for i, x in enumerate(ls):
    if x.startswith("MARK "):
        nxt = [y for y in ls[i + 1:i + 4] if y and not y.startswith("(") and not y.startswith("MARK")]
        try:
            got[x[5:]] = int(nxt[0], 0) if nxt else None
        except ValueError:
            got[x[5:]] = None
check("the four kernel clock selection registers read 0 at the start", all(got.get(k + "0") == 0 for k in REGS), got)
check("each reads back as written (D2CCIP1R SPI123SEL = 4, D1CCIPR PERSEL)", all(got.get(k + "1") == WRITE[k] for k in REGS), got)
check("RCC_RSR still answers through the hook (not 0)", got.get("rsr") not in (None, 0), got)
check("after an MCU reset each reads 0 again", all(got.get(k + "2") == 0 for k in REGS), got)
print("rcc_ccip_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
