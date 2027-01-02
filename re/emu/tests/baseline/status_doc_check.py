#!/usr/bin/env python3
"""docs/EMU-JOB-STATUS.md stays current (2026-12-01), no emulator. Holds when the status names:
- every C# model in models/csharp (G7250*.cs) in its "What is modelled now" table;
- every fixture the runner's fixture server offers (benchnet.FixtureServer.OFFERED), the dhcp.* calls as a group;
- the endpoint format minor the runner gives (testlist_run.FORMAT_MINOR);
- the count of T-EMU self-tests in tests/fakebench, the smoke steps, and the timing list's version;
- and docs/M1-status.md opens with its "Historical" note pointing to the status.

  python3 tests/baseline/status_doc_check.py
"""
import glob
import json
import os
import re
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


doc = open("docs/EMU-JOB-STATUS.md").read()
now = doc.split("## Not modelled")[0]
models = sorted(os.path.basename(p) for p in glob.glob("models/csharp/G7250*.cs"))
check("every C# model is in the modelled table", all(m in now for m in models), [m for m in models if m not in now])
fx = [f for f in benchnet.FixtureServer.OFFERED if not f.startswith("dhcp.")]
check("every offered fixture is named (dhcp.* as a group)",
      all(re.search(r"(?<![\w.])%s(?![\w])" % re.escape(f), now) for f in fx) and "dhcp.*" in now,
      [f for f in fx if not re.search(r"(?<![\w.])%s(?![\w])" % re.escape(f), now)])
check("the fixture count is the server's", "%d fixtures" % len(benchnet.FixtureServer.OFFERED) in now,
      len(benchnet.FixtureServer.OFFERED))
src = open("harness/g7250emu/testlist_run.py").read()
minor = re.search(r"^FORMAT_MINOR = (\d+)", src, re.M).group(1)
check("the endpoint minor is the runner's", "minor %s" % minor in now, minor)
n = len({i for p in glob.glob("tests/fakebench/*.json") for i in re.findall(r"T-EMU-\d+", open(p).read())})
check("the T-EMU count is the fakebench's", "%d T-EMU tests" % n in now, n)
v = json.load(open("lane/timing_tests.json"))
check("the timing list's version and size", "timing_tests.json v%d, %d tests" % (v["version"], len(v["quiet"])) in doc,
      (v["version"], len(v["quiet"])))
# a step header is step "[..." since c72e7554 (echo "[..." before it)
steps = len(re.findall(r'^(?:echo|step) "\[', open("tests/baseline/m1_smoke.sh").read(), re.M))
check("the smoke step count is m1_smoke.sh's", "m1_smoke.sh` runs %d steps" % steps in now, steps)
m1 = open("docs/M1-status.md").read()
check("M1-status.md's step count too", "now has %d steps" % steps in m1, steps)
check("M1-status.md opens with its historical note pointing to the status",
      m1.split("\n")[2].startswith("> **Historical") and "docs/EMU-JOB-STATUS.md" in m1[:900])
print("status_doc_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
