"""mklist.py <tb commit> <image folder> <out json> [ids...] [--lanes N --times <result.json> [--fixed-lane K]]
The bench's emulator list (python3 -m testbench list --target emulator --include-also --implemented, run in
.private/tb-<tb commit>/testbench) with the image folder's package params set in every test (package_slot_a,
package_slot_b, package_bad_<hw|kind|entry>_<a|b>). With ids, only those tests are kept.

With --lanes N (2026-11-29, a full run split over N lanes): N part lists <out>-lane<k>.json and a manifest
<out>-manifest.json. The tests are balanced by their wall time in --times (a result.json of the last full run),
plus each test's share of the run's overhead (boot and stop, outside wall_s: the run's time less the tests' sum, by
count), longest first, each to the lane with the least so far (LPT); a test with no time there counts the overhead. The tests that
bind a fixed host port (FIXED_PORT_TESTS, checked against the bench's code at each split) all go to the fixed-port
lane (--fixed-lane, default 1) first. Every other lane's list says "lane_no_fixed_ports": true, and lane/prun.sh then
runs it with G7250_NO_FIXED_PORTS=1: only one runner per host offers the fixed ports 1024 and 7250."""
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

# the tests that bind a fixed host port (hosts[0].fixed_ports: 1024 for T-B3-33, 7250 for T-B8-19); until tb marks
# them in its list ("needs": ["fixed_ports"]), this list, checked against the bench's code at each split
FIXED_PORT_TESTS = ("T-B3-33", "T-B8-19")
FIXED_PORTS = (1024, 7250)


def fixed_port_users(tbdir):
    """The test ids whose code binds a fixed host port: a line with port=<1024|7250> after an @test("<id>")."""
    found = set()
    pkg = os.path.join(tbdir, "testbench")
    pat = re.compile(r"\bport\s*=\s*(%s)\b" % "|".join(str(p) for p in FIXED_PORTS))
    for fn in sorted(os.listdir(pkg)):
        if not fn.endswith(".py"):
            continue
        cur = None
        for line in open(os.path.join(pkg, fn), errors="replace"):
            m = re.match(r'\s*@test\("([^"]+)"', line)
            if m:
                cur = m.group(1)
            elif cur and pat.search(line):
                found.add(cur)
    return found


def split(d, n, times_path, fixed_lane, out, tbdir):
    ids = [t["id"] for t in d["tests"]]
    users = fixed_port_users(tbdir)
    if users - set(FIXED_PORT_TESTS):
        sys.exit("split stopped: these tests bind a fixed host port but are not in lane/mklist.py FIXED_PORT_TESTS: %s"
                 % sorted(users - set(FIXED_PORT_TESTS)))
    wall, over = {}, 0.0
    if times_path:
        tr = json.load(open(times_path))
        for e in tr["results"]:
            wall[e["id"]] = e.get("wall_s") or 0
        try:                                   # each test's own boot and stop, outside its wall_s: spread by count
            import datetime
            f = lambda x: datetime.datetime.strptime(x, "%Y-%m-%dT%H:%M:%SZ").timestamp()
            over = max(0.0, (f(tr["finished"]) - f(tr["started"]) - sum(wall.values())) / max(1, len(tr["results"])))
        except (KeyError, ValueError):
            over = 0.0
    wall = {i: wall.get(i, 0) + over for i in ids}
    lanes = [{"ids": [], "wall_s": 0.0} for _ in range(n)]
    fixed = [i for i in ids if i in FIXED_PORT_TESTS]
    for i in fixed:
        lanes[fixed_lane - 1]["ids"].append(i)
        lanes[fixed_lane - 1]["wall_s"] += wall.get(i, 0)
    rest = sorted((i for i in ids if i not in FIXED_PORT_TESTS), key=lambda i: (-wall.get(i, 0), ids.index(i)))
    for i in rest:
        k = min(range(n), key=lambda j: (lanes[j]["wall_s"], len(lanes[j]["ids"]), j))
        lanes[k]["ids"].append(i)
        lanes[k]["wall_s"] += wall.get(i, 0)
    by_id = {t["id"]: t for t in d["tests"]}
    base = os.path.splitext(out)[0]
    man = {"format": "g7250-lane-split", "version": 1, "full_list": os.path.abspath(out), "ids": ids, "lanes": [],
           "fixed_port_tests": list(FIXED_PORT_TESTS), "fixed_port_tests_in_bench": sorted(users), "fixed_lane": fixed_lane,
           "times_from": os.path.abspath(times_path) if times_path else None, "overhead_per_test_s": round(over, 1)}
    for k, ln in enumerate(lanes, 1):
        part = dict(d)
        part["tests"] = [by_id[i] for i in ids if i in set(ln["ids"])]      # the full list's order
        part["lane"] = {"k": k, "of": n, "manifest": os.path.abspath(base + "-manifest.json")}
        if k != fixed_lane:
            part["lane_no_fixed_ports"] = True
        p = "%s-lane%d.json" % (base, k)
        json.dump(part, open(p, "w"), indent=1)
        man["lanes"].append({"k": k, "list": os.path.abspath(p), "ids": [t["id"] for t in part["tests"]],
                             "expected_wall_s": round(ln["wall_s"]), "fixed_ports": k == fixed_lane})
        print("lane %d: %d tests, expected %.0f s%s -> %s" % (k, len(part["tests"]), ln["wall_s"],
                                                              " (fixed-port lane: %s)" % fixed if k == fixed_lane else "", p))
    json.dump(man, open(base + "-manifest.json", "w"), indent=1)
    print("manifest -> %s-manifest.json" % base)


def main():
    a = sys.argv[1:]
    opt = {}
    for k in ("--lanes", "--times", "--fixed-lane"):
        if k in a:
            i = a.index(k)
            opt[k] = a[i + 1]
            del a[i:i + 2]
    tb, img, out, ids = a[0], a[1], a[2], a[3:]
    os.chdir(cfg.E)
    raw = os.path.abspath(".private/tests-%s.json" % tb)
    tbdir = ".private/tb-%s/testbench" % tb
    subprocess.run(["python3", "-m", "testbench", "list", "--target", "emulator", "--include-also", "--implemented", "-o", raw],
                   cwd=tbdir, check=True)
    F = os.path.join(cfg.IMAGES, img)
    P = {}
    for f in sorted(os.listdir(F)):
        if f.endswith("-slot-a.g7pk"):
            P["package_slot_a"] = f
        if f.endswith("-slot-b.g7pk"):
            P["package_slot_b"] = f
    for k in ("hw", "kind", "entry"):
        for s in "ab":
            P["package_bad_%s_%s" % (k, s)] = "g7250-test-bad-%s-%s.pkg" % (k, s)
    for v in P.values():
        assert os.path.isfile(os.path.join(F, v)), v
    d = json.load(open(raw))
    if ids:
        d["tests"] = [t for t in d["tests"] if t["id"] in ids]
    for t in d["tests"]:
        p = t.setdefault("params", {})
        for k, v in P.items():
            p[k] = os.path.join(F, v)
    have = {t["id"] for t in d["tests"]}
    json.dump(d, open(out, "w"), indent=1)
    print("list", len(have), "minor", d.get("minor"), "boot", d.get("boot"), "missing", sorted(set(ids) - have), "params", len(P))
    if "--lanes" in opt:
        n, fl = int(opt["--lanes"]), int(opt.get("--fixed-lane", 1))
        if not 1 <= fl <= n:
            sys.exit("--fixed-lane must be 1..%d" % n)
        split(d, n, opt.get("--times"), fl, out, os.path.abspath(tbdir))


if __name__ == "__main__":
    main()
