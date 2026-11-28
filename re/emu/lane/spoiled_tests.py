"""spoiled_tests.py <run id>: per test, its host window (earliest file birth to latest file mtime in its folder, 5 s
either side) and the 1-min load samples in it (<logs>/load-<run>.txt); spoiled when any sample is over 30.
Prints "clean N spoiled M", a "  SPOILED <id> <status> <max> <over>" line per spoiled test and a "  clean non-pass"
line per clean fail or error; writes <logs>/spoiled-<run>.json."""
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
spoiled, clean = [], []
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
    (spoiled if mx is not None and mx > 30 else clean).append(row)
print("clean", len(clean), "spoiled", len(spoiled))
for r in spoiled:
    print("  SPOILED", *r)
for r in clean:
    if r[1] in ("fail", "error"):
        print("  clean non-pass", *r)
json.dump([r[0] for r in spoiled], open(os.path.join(cfg.LOGS, "spoiled-%s.json" % R), "w"))
