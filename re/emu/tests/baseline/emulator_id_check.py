#!/usr/bin/env python3
"""The emulator identity word (2026-12-10, fw-m3's decision 0129). In Renode, the PWR model alone (the processor
halted; skipped without the pinned Renode). Holds when:
- a 32-bit read of 0x58024BFC (PWR offset 0x3FC) gives 0x4737454D ("G7EM");
- a write there changes nothing (it reads 0x4737454D again);
- the undefined offsets beside it (0x3F8, 0x100) read 0, as on the chip;
- docs/PRODUCT-RUNNER.md names the address and the value.

  python3 tests/baseline/emulator_id_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


doc = open("docs/PRODUCT-RUNNER.md").read()
check("PRODUCT-RUNNER.md names 0x58024BFC and 0x4737454D", "0x58024BFC" in doc and "0x4737454D" in doc)

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("emulator_id_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
    print("emulator_id_check: %s" % ("ok" if ok else "FAIL"))
    sys.exit(0 if ok else 1)

lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250Pwr.cs", "sysbus Unregister sysbus.pwr",
         "machine LoadPlatformDescription @%s" % os.path.join("{d}", "pwr.repl"), "cpu IsHalted true",
         'echo "MARK id"', "sysbus ReadDoubleWord 0x58024BFC",
         "sysbus WriteDoubleWord 0x58024BFC 0x12345678",
         'echo "MARK id2"', "sysbus ReadDoubleWord 0x58024BFC",
         'echo "MARK 3f8"', "sysbus ReadDoubleWord 0x58024BF8",
         'echo "MARK 100"', "sysbus ReadDoubleWord 0x58024900", "quit", ""]
with tempfile.TemporaryDirectory() as d:
    open(os.path.join(d, "pwr.repl"), "w").write("pwr: Miscellaneous.G7250Pwr @ sysbus <0x58024800, +0x400>\n")
    p = os.path.join(d, "s.resc")
    open(p, "w").write("\n".join(lines).replace("{d}", d))
    try:
        out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
    except subprocess.TimeoutExpired:
        out = ""
ls = [x.strip() for x in out.split("\n")]
g = {}
for i, x in enumerate(ls):
    if x.startswith("MARK "):
        v = next((y for y in ls[i + 1:i + 4] if y.startswith("0x")), None)
        g[x[5:]] = int(v, 16) if v else None
check("0x58024BFC reads 0x4737454D", g.get("id") == 0x4737454D, g)
check("a write there changes nothing", g.get("id2") == 0x4737454D, g)
check("the undefined offsets 0x3F8 and 0x100 read 0", g.get("3f8") == 0 and g.get("100") == 0, g)
print("emulator_id_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
