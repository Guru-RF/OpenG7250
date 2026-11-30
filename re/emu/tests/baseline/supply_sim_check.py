#!/usr/bin/env python3
"""supply.sim (format v1.12, 2026-11-30, agreed with tb): the boot stage's supply check from the next power-on. No
product image. Holds when:
- the fixture server offers supply.sim; {result: "mismatch"|"timeout"} answers {} and makes every following
  power-on's monitor lines (boot_lines: a power.cycle, or the start after a power.cut) carry SetSupplySim, each
  recorded with its boot; {result: null} stops it; another result, a missing result or another argument: ok false;
- in Renode (the PWR model alone, the processor halted; skipped without the pinned Renode):
  - none: the reset supply configuration written reads back, ACTVOSRDY set;
  - mismatch: the write does not take, CR3 reads back another valid configuration, ACTVOSRDY set;
  - timeout: the write takes (reads back as written), ACTVOSRDY and VOSRDY never set.

  python3 tests/baseline/supply_sim_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


check("supply.sim offered", "supply.sim" in benchnet.FixtureServer.OFFERED)
fs = benchnet.FixtureServer(lambda: None, lambda *a, **k: None)
try:
    check("none set: no monitor line", not [x for x in fs.boot_lines() if "SupplySim" in x])
    r = fs.handle("supply.sim", {"result": "mismatch"})
    check("mismatch: ok with {}", r == {"ok": True, "value": {}}, r)
    l1, l2 = fs.boot_lines(), fs.boot_lines()
    check("every following power-on carries it", 'sysbus.pwr SetSupplySim "mismatch"' in l1 and 'sysbus.pwr SetSupplySim "mismatch"' in l2, (l1, l2))
    check("each power-on recorded with its result", [x[2] for x in fs.supply_boots] == ["mismatch", "mismatch"], fs.supply_boots)
    fs.handle("supply.sim", {"result": "timeout"})
    check("timeout: the next power-on carries it", 'sysbus.pwr SetSupplySim "timeout"' in fs.boot_lines())
    r = fs.handle("supply.sim", {"result": None})
    check("null: ok, and the next power-on carries nothing", r.get("ok") and not [x for x in fs.boot_lines() if "SupplySim" in x], r)
    for args, what in (({"result": "late"}, "another result"), ({}, "no result"), ({"result": "timeout", "at": 1}, "another argument")):
        r = fs.handle("supply.sim", args)
        check("%s: ok false" % what, r.get("ok") is False and fs.supply_sim is None, (r, fs.supply_sim))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("supply_sim_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
else:
    got = {}
    for case in ("none", "mismatch", "timeout"):
        lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Pwr.cs", "sysbus Unregister sysbus.pwr",
                 "machine LoadPlatformDescription @%s" % os.path.join("{d}", "pwr.repl"), "cpu IsHalted true"]
        if case != "none":
            lines.append('sysbus.pwr SetSupplySim "%s"' % case)
        lines += ["sysbus WriteDoubleWord 0x5802480C 0x00000006",       # the reset supply configuration, written
                  'echo "MARK cr3"', "sysbus ReadDoubleWord 0x5802480C",
                  'echo "MARK csr1"', "sysbus ReadDoubleWord 0x58024804",
                  'echo "MARK d3cr"', "sysbus ReadDoubleWord 0x58024818", "quit", ""]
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
        got[case] = g
    rdy = lambda g: g.get("csr1") is not None and bool(g["csr1"] & (1 << 13))
    sup = lambda g: None if g.get("cr3") is None else g["cr3"] & 0x3F
    check("none: the written configuration reads back, ACTVOSRDY set", sup(got["none"]) == 0x06 and rdy(got["none"]), got["none"])
    check("mismatch: another valid configuration reads back, ACTVOSRDY set",
          sup(got["mismatch"]) not in (None, 0x06) and (sup(got["mismatch"]) & 0x07) == 0x06 and rdy(got["mismatch"]), got["mismatch"])
    check("timeout: the write takes, ACTVOSRDY and VOSRDY never set",
          sup(got["timeout"]) == 0x06 and not rdy(got["timeout"]) and got["timeout"].get("d3cr") is not None
          and not got["timeout"]["d3cr"] & (1 << 13), got["timeout"])
print("supply_sim_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
