"""spoiled_tests.py <run id>: per test, its host window (earliest file birth to latest file mtime in its folder, 5 s
either side) and the 1-min load samples in it (<logs>/load-<run>.txt); spoiled when any sample is over 30.
Prints "clean N spoiled M", a "  SPOILED <id> <status> <max> <over>" line per spoiled test and a "  clean non-pass"
line per clean fail or error; writes <logs>/spoiled-<run>.json.

The soft part of a counted run (2026-12-01, the coordinator's rule; the run's run-info.json names part soft): its
tests judge in emulated time, so load alone does not spoil one (27 of 27 load-spoiled soft tests of fw-622f00c gave
the same verdict on their repeat). A soft test is SPOILED only when its status is error (a runner error, the wall cap
"timeout: N s wall", the emulator process died) or it has emulator crash reports; or when its verdict moved against
the reference run (G7250_SPOIL_REF: a result.json, e.g. the last counted run's merged result) and its window had a
sample over 30 (repeated once to see whether the move is the image's). Every other soft test with a sample over 30
is printed as "  LOADED <id> <status> <max> <over>", information only. The quiet part keeps the rule above."""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

os.chdir(cfg.E)
R = sys.argv[1]
D = os.path.join(".private", "product-runs", R)
s = []
for line in open(os.path.join(cfg.LOGS, "load-%s.txt" % R)):
    m = re.match(r"(\d+) .*load averages?: ([\d.]+)", line)
    if m:
        s.append((int(m.group(1)), float(m.group(2))))
res = {e["id"]: e for e in json.load(open(os.path.join(D, "result.json")))["results"]}
ri = os.path.join(D, "run-info.json")
part = ((json.load(open(ri)).get("run_part") or {}).get("part") if os.path.isfile(ri) else None)
soft = part == "soft"
ref = {}
if soft and os.environ.get("G7250_SPOIL_REF") and os.path.isfile(os.environ["G7250_SPOIL_REF"]):
    ref = {e["id"]: e for e in json.load(open(os.environ["G7250_SPOIL_REF"]))["results"]}


def soft_spoiled(t, loaded):
    """(spoiled, why) by the soft rule."""
    e = res[t]
    if e.get("status") == "error":
        return True, "error"
    if (e.get("emulator") or {}).get("crash_reports"):
        return True, "crash report"
    if loaded and t in ref and ref[t].get("status") != e.get("status"):
        return True, "moved from %s under load" % ref[t].get("status")
    return False, ""


spoiled, clean, loaded_only = [], [], []
for t in sorted(res):
    d = os.path.join(D, t)
    if not os.path.isdir(d):
        continue
    a, b = None, None
    for root, _, files in os.walk(d):
        for f in files:
            st = os.stat(os.path.join(root, f))
            birth = getattr(st, "st_birthtime", st.st_mtime)
            a = birth if a is None else min(a, birth)
            b = st.st_mtime if b is None else max(b, st.st_mtime)
    if a is None:
        continue
    w = [v for x, v in s if a - 5 <= x <= b + 5]
    mx = max(w) if w else None
    row = (t, res[t]["status"], mx, sum(v > 30 for v in w))
    over = mx is not None and mx > 30
    if soft:
        sp, why = soft_spoiled(t, over)
        if sp:
            spoiled.append(row + (why,))
        else:
            clean.append(row)
            if over:
                loaded_only.append(row)
    else:
        (spoiled if over else clean).append(row)
print("clean", len(clean), "spoiled", len(spoiled), *(["(soft rule: %d loaded, information only; reference %s)" % (
    len(loaded_only), os.environ.get("G7250_SPOIL_REF") if ref else "none")] if soft else []))
for r in spoiled:
    print("  SPOILED", *r)
for r in loaded_only:
    print("  LOADED", *r)
for r in clean:
    if r[1] in ("fail", "error"):
        print("  clean non-pass", *r)
json.dump([r[0] for r in spoiled], open(os.path.join(cfg.LOGS, "spoiled-%s.json" % R), "w"))
