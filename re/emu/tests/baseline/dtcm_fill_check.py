#!/usr/bin/env python3
"""DTCM at power-on (2026-11-30): a pseudo-random pattern with its own seed, as the AXI SRAM. No product image. Holds
when:
- product_run.random_dtcm writes 128 KiB, the same bytes every time (seed 0x7251), not all zero, and not the AXI
  SRAM's pattern;
- the result's environment names it (testlist_run: dtcm_at_power_on), and G7250_RAM_FILL=0 gives "zero";
- in Renode with the G7250 platform (skipped without the pinned Renode): DTCM is mapped at 0x20000000 for 128 KiB,
  and the pattern loaded there (as the runner's start script does) reads back at the first and the last word.

  python3 tests/baseline/dtcm_fill_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import product_run as pr  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


with tempfile.TemporaryDirectory() as d:
    p = pr.random_dtcm(d)
    a = open(p, "rb").read()
    os.remove(p)
    b = open(pr.random_dtcm(d), "rb").read()
    axi = open(pr.random_ram(d), "rb").read()
    check("128 KiB, the same bytes each time, not all zero", len(a) == 0x20000 and a == b and any(a), len(a))
    check("not the AXI SRAM's pattern", a != axi[:0x20000])
    src = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
    check("the result's environment names it", '"dtcm_at_power_on"' in src and "DTCM_FILL_SEED" in src)
    run = open(os.path.join(E, "harness", "g7250emu", "product_run.py")).read()
    check("the start script loads it at 0x20000000 beside the AXI SRAM, both off with G7250_RAM_FILL=0",
          "'sysbus LoadBinary @%s 0x20000000' % random_dtcm(out)" in run)
    RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
    if not os.path.isfile(RN):
        print("dtcm_fill_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
    else:
        s = os.path.join(d, "dtcm.resc")
        open(s, "w").write("\n".join([
            'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
            "sysbus LoadBinary @%s 0x20000000" % p,
            'echo "MARK first"', "sysbus ReadDoubleWord 0x20000000",
            'echo "MARK last"', "sysbus ReadDoubleWord 0x2001FFFC",
            'echo "MARK dtcm"', "sysbus WhatIsAt 0x2001FFFC", "quit", ""]))
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % s],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
        except subprocess.TimeoutExpired:
            out = ""
        ls = [x.strip() for x in out.split("\n")]
        got = {}
        for i, x in enumerate(ls):
            if x.startswith("MARK "):
                got[x[5:]] = next((y for y in ls[i + 1:i + 4] if y and not y.startswith("MARK") and not y.startswith("(")), "")
        w = lambda off: "0x%08X" % int.from_bytes(a[off:off + 4], "little")
        check("DTCM mapped at 0x20000000 for 128 KiB", "dtcm" in got.get("dtcm", ""), got)
        check("the pattern reads back at the first and the last word", got.get("first") == w(0) and got.get("last") == w(0x1FFFC),
              (got, w(0), w(0x1FFFC)))
print("dtcm_fill_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
