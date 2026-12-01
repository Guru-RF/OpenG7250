#!/usr/bin/env python3
"""G7250_RENODE_EXTRA (2026-12-01, the speed study), no emulator. Holds when:
- unset, a product boot script is as before (no extra command);
- set to allowed commands (';'-separated), they stand in the script before 'start', in their order;
- a command outside the allowed heads (quantum, serial execution, log level, MIPS, sync unit) refuses the script;
- run_info records renode_extra and its line says "a speed study, not a counted run".

  python3 tests/baseline/renode_extra_check.py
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


CODE = r'''
import os, sys, tempfile
sys.path.insert(0, "harness/g7250emu"); import product_run
w = tempfile.mkdtemp(); elf = os.path.join(w, "g7250.elf"); open(elf, "wb").close()
try:
    s = product_run.build_product_resc(elf, w, os.path.join(w, "c.txt"), os.path.join(w, "r.log"), 10001, 10002)
    print(repr([l for l in s.split("\n") if l.strip()][-4:]))
except ValueError as ex:
    print("refused " + str(ex)[:80])
'''


def run(v):
    env = dict(os.environ)
    env.pop("G7250_RENODE_EXTRA", None)
    if v is not None:
        env["G7250_RENODE_EXTRA"] = v
    return subprocess.run([sys.executable, "-c", CODE], env=env, capture_output=True, text=True).stdout.strip()


base = run(None)
check("unset: the script ends as before, with start and no extra command",
      base.endswith("'start']") and "SetGlobalQuantum" not in base and "logLevel 3" not in base, base)
two = run('emulation SetGlobalQuantum "0.0002"; logLevel 3')
check("two allowed commands stand before start, in their order",
      two.endswith("'emulation SetGlobalQuantum \"0.0002\"', 'logLevel 3', 'sysbus.watchdog PowerOnBoot', 'sysbus.spi1.agent ArmBootHook', 'start']")
      or ("SetGlobalQuantum" in two and two.index("SetGlobalQuantum") < two.index("logLevel 3") < two.index("'start'")), two)
bad = run("include @evil.resc")
check("a command outside the allowed heads refuses the script", bad.startswith("refused"), bad)
sys.path.insert(0, os.path.join(E, "lane"))
import run_info  # noqa: E402
line = run_info.line({"run": "x", "bench": {"commit": "b" * 40, "extract_matches_git": True}, "emulator": {"commit": "a" * 40},
                      "image": {"folder": "fw-x"}, "host": "h", "lane": {"gate": "16", "port_base": "10000"},
                      "renode_extra": ['emulation SetGlobalQuantum "0.0002"']})
check("run_info's line marks a speed study, not a counted run", "a speed study, not a counted run" in line, line)
check("run_info records renode_extra", '"renode_extra"' in open(os.path.join(E, "lane", "run_info.py")).read())
print("renode_extra_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
