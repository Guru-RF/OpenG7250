#!/usr/bin/env python3
"""lane/quiet_watch.py (2026-12-01), no emulator. With fake host runs and fake quiet runs. Holds when:
- a value inside the host runs' range is not flagged, nor one up to 10 % above the maximum, nor one below the minimum
  (faster is not the risk);
- a value more than 10 % above the host maximum is flagged, and the script exits 1;
- numbers inside [...] in a detail are not read as times; tests other than T-A1-100, T-B4-19 and T-B8-04 are ignored;
- ms and us are converted to seconds.

  python3 tests/baseline/quiet_watch_check.py
"""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "lane"))
import quiet_watch  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:300],)))


def run(root, name, b419_ms, b804_ms, a100_s, other=False, tag=False):
    d = os.path.join(root, name)
    os.makedirs(d)
    res = [{"id": "T-B4-19", "checks": [{"name": "all parts within 50 ms of the first (50 ms on the host clock)", "ok": True,
                                         "detail": "%.1f ms" % b419_ms + (" [burst x, host wall 99.0 s]" if tag else "")}]},
           {"id": "T-B8-04", "checks": [{"name": "within 5 ms (+ host jitter)", "ok": True, "detail": "%.0f us" % (b804_ms * 1000)}]},
           {"id": "T-A1-100", "checks": [{"name": "a link-local address chosen within 17 s", "ok": True, "detail": "%.1f s" % a100_s}]}]
    if other:
        res.append({"id": "T-X-1", "checks": [{"name": "slow", "ok": True, "detail": "999 s"}]})
    json.dump({"results": res}, open(os.path.join(d, "result.json"), "w"))


with tempfile.TemporaryDirectory() as root:
    for i, (b, c, a) in enumerate(((3.3, 1.4, 7.5), (3.7, 1.8, 7.5), (4.2, 2.0, 7.6)), 1):
        run(root, "h%d" % i, b, c, a)
    run(root, "inside", 4.0, 1.9, 7.6, other=True, tag=True)
    run(root, "edge", 4.6, 2.2, 8.3)          # up to 10 % over the maximum: 4.62, 2.2, 8.36
    run(root, "fast", 1.0, 0.5, 5.0)
    run(root, "slow", 5.4, 2.5, 8.2)          # T-B4-19 +28.6 %, T-B8-04 +25 %; T-A1-100 +7.9 %
    host = [quiet_watch.times("h%d" % i, root) for i in (1, 2, 3)]
    rows = {n: quiet_watch.judge(quiet_watch.times(n, root), host) for n in ("inside", "edge", "fast", "slow")}
    flagged = {n: sorted(r[0] for r in rs if r[5]) for n, rs in rows.items()}
    check("inside the host range: nothing flagged", flagged["inside"] == [], rows["inside"])
    check("up to 10 % over the host maximum: nothing flagged", flagged["edge"] == [], rows["edge"])
    check("faster than every host run: nothing flagged", flagged["fast"] == [], rows["fast"])
    check("more than 10 % over the maximum: T-B4-19 and T-B8-04 flagged, T-A1-100 (+7.9 %) not",
          flagged["slow"] == ["T-B4-19", "T-B8-04"], rows["slow"])
    check("three watched checks read per run, other tests ignored", all(len(r) == 3 for r in rows.values()), rows["inside"])
    v = {r[0]: r[2] for r in rows["inside"]}
    check("ms and us in seconds; a [...] tag not read", abs(v["T-B4-19"] - 0.004) < 1e-9 and abs(v["T-B8-04"] - 0.0019) < 1e-9, v)
    env = dict(os.environ)
    p = subprocess.run([sys.executable, "-c", "import sys; sys.path.insert(0, 'lane'); import quiet_watch as q; "
                        "q.times_root = None; import os; "
                        "orig = q.times; q.times = lambda r, root=None: orig(r, %r); sys.exit(q.main(['slow', '--host', 'h1', 'h2', 'h3']))" % root],
                       capture_output=True, text=True, env=env)
    check("the script prints FLAG and exits 1 when flagged", p.returncode == 1 and "FLAG" in p.stdout and "2 of 3" in p.stdout, p.stdout + p.stderr)
print("quiet_watch_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
