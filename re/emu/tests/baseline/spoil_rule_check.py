#!/usr/bin/env python3
"""lane/spoiled_tests.py, the soft and the quiet rule (2026-12-01), no emulator. Two fake runs with the same tests,
their folders' file times set into a load file's samples; one run's run-info names part soft, the other part quiet.
Holds when:
- quiet part: every test with a sample over 30 in its window is SPOILED, whatever its status (the rule as before);
- soft part: a pass under load is not spoiled but printed LOADED; an error (the wall cap, a runner error) is SPOILED
  with or without load; a test with emulator crash reports is SPOILED; a test whose status moved against the
  reference (G7250_SPOIL_REF) under load is SPOILED once, and the same move without load is not; without a
  reference the move under load is LOADED only;
- the summary line names the soft rule and the reference.

  python3 tests/baseline/spoil_rule_check.py
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:500],)))


T0 = 1796000000
# id: (status, load in its window, crash reports, reference status)
TESTS = {"T-X-PASS-LOAD": ("pass", 50.0, None, "pass"),
         "T-X-PASS-CALM": ("pass", 5.0, None, "pass"),
         "T-X-ERR-CALM": ("error", 5.0, None, "pass"),
         "T-X-CRASH-CALM": ("pass", 5.0, ["Renode-1.crash"], "pass"),
         "T-X-MOVED-LOAD": ("fail", 60.0, None, "pass"),
         "T-X-MOVED-CALM": ("fail", 5.0, None, "pass")}
made = []
with tempfile.TemporaryDirectory() as logs:
    ref = os.path.join(logs, "ref.json")
    json.dump({"results": [{"id": t, "status": v[3]} for t, v in TESTS.items()]}, open(ref, "w"))
    out = {}
    for part in ("soft", "quiet"):
        run = "spoilcheck-%d-%s" % (os.getpid(), part)
        d = os.path.join(".private", "product-runs", run)
        os.makedirs(d)
        made.append(d)
        results, lines = [], []
        for i, (t, (st, load, crash, _)) in enumerate(TESTS.items()):
            a = T0 + 100 * i
            td = os.path.join(d, t)
            os.makedirs(td)
            f = os.path.join(td, "renode.log")
            open(f, "w").write("x")
            os.utime(f, (a + 20, a + 20))
            e = {"id": t, "status": st}
            if crash:
                e["emulator"] = {"crash_reports": crash}
            results.append(e)
            lines += ["%d x load averages: %.2f 1 1" % (a + 20 + k, load) for k in (0, 5)]
        json.dump({"results": results}, open(os.path.join(d, "result.json"), "w"))
        json.dump({"run_part": {"part": part, "mode": "quiet " + ("soft" if part == "soft" else "host")}},
                  open(os.path.join(d, "run-info.json"), "w"))
        open(os.path.join(logs, "load-%s.txt" % run), "w").write("\n".join(lines) + "\n")
        for with_ref in ((True, False) if part == "soft" else (False,)):
            env = dict(os.environ, G7250_LANE_LOGS=logs)
            env.pop("G7250_SPOIL_REF", None)
            if with_ref:
                env["G7250_SPOIL_REF"] = ref
            p = subprocess.run([sys.executable, "lane/spoiled_tests.py", run], env=env, capture_output=True, text=True)
            o = p.stdout
            sp = {ln.split()[1] for ln in o.split("\n") if ln.strip().startswith("SPOILED")}
            ld = {ln.split()[1] for ln in o.split("\n") if ln.strip().startswith("LOADED")}
            out[(part, with_ref)] = (sp, ld, o + p.stderr)
for d in made:
    shutil.rmtree(d, ignore_errors=True)

sp, ld, o = out[("quiet", False)]
check("quiet: every test under load spoiled, nothing else", sp == {"T-X-PASS-LOAD", "T-X-MOVED-LOAD"} and not ld, o)
sp, ld, o = out[("soft", True)]
check("soft: a pass under load is not spoiled, it is LOADED", "T-X-PASS-LOAD" not in sp and "T-X-PASS-LOAD" in ld, o)
check("soft: an error is spoiled without load", "T-X-ERR-CALM" in sp, o)
check("soft: crash reports spoil", "T-X-CRASH-CALM" in sp, o)
check("soft: a verdict moved against the reference under load is spoiled", "T-X-MOVED-LOAD" in sp, o)
check("soft: the same move without load is not", "T-X-MOVED-CALM" not in sp and "T-X-MOVED-CALM" not in ld, o)
check("soft: nothing else spoiled", sp == {"T-X-ERR-CALM", "T-X-CRASH-CALM", "T-X-MOVED-LOAD"}, o)
check("soft: the summary names the soft rule and the reference", "soft rule" in o and "ref.json" in o, o.split("\n")[0])
sp, ld, o = out[("soft", False)]
check("soft without a reference: the move under load is LOADED only", "T-X-MOVED-LOAD" not in sp and "T-X-MOVED-LOAD" in ld
      and sp == {"T-X-ERR-CALM", "T-X-CRASH-CALM"}, o)
print("spoil_rule_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
