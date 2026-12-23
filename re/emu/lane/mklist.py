"""mklist.py <tb commit> <image folder> <out json> [ids...] [--lanes N --times <result.json> [--fixed-lane K]] [--emu-build]
          [--part quiet|soft [--timing <file>]]
The bench's emulator list (python3 -m testbench list --target emulator --include-also --implemented, run in
.private/tb-<tb commit>/testbench) with the image folder's package params set in every test (package_slot_a,
package_slot_b, package_bad_<hw|kind|entry>_<a|b>). With ids, only those tests are kept.

With --lanes N (2026-11-29, a full run split over N lanes): N part lists <out>-lane<k>.json and a manifest
<out>-manifest.json. The tests are balanced by their wall time in --times (a result.json of the last full run),
plus each test's share of the run's overhead (boot and stop, outside wall_s: the run's time less the tests' sum, by
count), longest first, each to the lane with the least so far (LPT); a test with no time there counts the overhead. The tests that
bind a fixed host port (FIXED_PORT_TESTS, checked against the bench's code at each split) all go to the fixed-port
lane (--fixed-lane, default 1) first. Every other lane's list says "lane_no_fixed_ports": true, and lane/prun.sh then
runs it with G7250_NO_FIXED_PORTS=1: only one runner per host offers the fixed ports 1024 and 7250.

With --part (2026-11-30, the operator's rule: --quiet host only for the tests that measure time): the list keeps
only the timing tests of --timing (default lane/timing_tests.json) for "quiet", or every other test for "soft". The
list, each lane's part list and the manifest carry "run_part": the part, the rgate mode it is run under ("quiet
host" or "quiet soft"), the timing file and its ids. lane/full_cmp.py names the part and its mode, and compares a part
only over its own tests: a test counts only in its own part. A timing id not in the bench's list is printed, not an
error (the bench may not list it for the emulator).With --emu-build (2026-12-10, the coordinator; spec Annex P): an emulator test build's evidence run, never a count. The
folder's BUILD.txt must mark the build (emu_keys_build: true or emu_ddc0_build: true); its absent package files leave
their parameters out, the list carries emu_build {note, packages_absent}, and the runner puts "no packages: emulator test
build (Annex P)" in front of each row's reason that names a missing package parameter.
With --emu-build --uncounted (2026-12-23, the coordinator, B5 beside the dedd9601 count; spec 0109: nothing a
measurement build shows is M4 evidence): a measurement build (BUILD.txt measurement_build: true) is listed too, as a
trial part; the list and its result.json carry "uncounted": true (and emu_build.kind, emu_build.uncounted), and such a
part is never joined into a count line. Without --uncounted a measurement build is refused as before.
"""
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


# the tests that call cpu.fault (bench b1ed63c: T-A3-62, from a helper above its @test, so a code scan as for the
# fixed ports cannot name it). The runner maps the cpu.fault stub memory only for a test with the need cpu.fault
# (2026-12-01); until the bench declares it, mklist adds it to these. Another test that arms cpu.fault gets ok false
# ("not offered in this test"), so a missing id shows as a fail, never as a quiet pass
CPU_FAULT_TESTS = ("T-A3-62",)


def mark_cpu_fault(d):
    """d's tests in CPU_FAULT_TESTS get the need cpu.fault; stops when the bench declares it for another set."""
    declared = {t["id"] for t in d["tests"] if "cpu.fault" in (t.get("needs") or [])}
    ours = {t["id"] for t in d["tests"] if t["id"] in CPU_FAULT_TESTS}
    if declared - ours:
        sys.exit("list stopped: the bench declares the need cpu.fault for %s, not in lane/mklist.py CPU_FAULT_TESTS"
                 % sorted(declared - ours))
    for t in d["tests"]:
        if t["id"] in CPU_FAULT_TESTS and "cpu.fault" not in (t.get("needs") or []):
            t["needs"] = list(t.get("needs") or []) + ["cpu.fault"]
    return d


# bench modules whose tests are not catalogue rows yet (tb aef2105: T-A3-E01 to -E09, T-B10-E01 to -E05), so the
# bench's own list leaves them out though it runs them by id. mklist adds each test these modules register that the
# list lacks, as a soft emulator test, with "listed_by" naming the module; one the catalogue has is not added twice
EXTRA_MODULES = ("t_emu_a3", "t_emu_b10")
EXTRA_CODE = r'''
import json, sys
import testbench.__main__  # noqa: F401  (every module registers its tests)
from testbench import core
out = []
for tid, fn in sorted(core.REGISTRY.items()):
    m = getattr(fn, "__module__", "").rsplit(".", 1)[-1]
    if m in sys.argv[1].split(","):
        out.append({"id": tid, "module": m, "title": ((fn.__doc__ or "").strip().split("\n")[0] or tid)[:200]})
print(json.dumps(out))
'''


def add_extra(d, tbdir, modules=EXTRA_MODULES):
    """The tests of `modules` the bench registers but its list lacks, added to d; a module the bench lacks adds nothing,
    one it has that registers no test stops the list."""
    r = subprocess.run(["python3", "-c", EXTRA_CODE, ",".join(modules)], cwd=tbdir, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("list stopped: the bench's registry could not be read for %s: %s" % (modules, r.stderr.strip()[-300:]))
    found = json.loads(r.stdout)
    for m in modules:
        # a bench older than aef2105 has no such module: nothing to add. One that has it and registers no test stops
        present = os.path.isfile(os.path.join(tbdir, "testbench", m + ".py"))
        if present and not any(x["module"] == m for x in found):
            sys.exit("list stopped: bench module %s registers no test (lane/mklist.py EXTRA_MODULES)" % m)
    have = {t["id"] for t in d["tests"]}
    added = []
    for x in found:
        if x["id"] in have:
            continue
        d["tests"].append({"id": x["id"], "reqs": [], "target": "emulator", "scope": "v1.0", "title": x["title"],
                           "listed_by": "lane/mklist.py from bench module %s (not a catalogue row)" % x["module"]})
        added.append(x["id"])
    return added


def add_also(d, tbdir):
    """(2026-12-08, tb through the coordinator) Each listed test whose target is not the emulator gets its catalogue
    row's `also` (the bench's list output leaves it out), so the runner takes a host or needs-radio row whose `also`
    names the emulator when the endpoint offers all its needs. Returns the ids so marked."""
    p = os.path.join(tbdir, "catalogue", "catalogue.json")
    if not os.path.isfile(p):
        return []
    c = json.load(open(p))
    rows = {r.get("id"): r for r in (c.get("tests", []) if isinstance(c, dict) else c)}
    marked = []
    for t in d["tests"]:
        also = (rows.get(t["id"]) or {}).get("also") or []
        if t.get("target") != "emulator" and also:
            t["also"] = list(also)
            if "emulator" in also:
                marked.append(t["id"])
    return marked


PART_MODE = {"quiet": "quiet host", "soft": "quiet soft"}
EMU_BUILD_NOTE = "no packages: emulator test build (Annex P)"
TIMING = os.path.join(os.path.dirname(os.path.abspath(__file__)), "timing_tests.json")


def apply_part(d, part, timing_path=TIMING):
    """d with only the tests of its part (quiet: the timing file's ids; soft: the others) and "run_part" set; the
    timing ids not in d are returned as the second value."""
    if part not in PART_MODE:
        sys.exit("--part must be quiet or soft, not %r" % part)
    t = json.load(open(timing_path))
    if t.get("format") != "g7250-timing-tests":
        sys.exit("%s is not a timing-test file (format g7250-timing-tests)" % timing_path)
    timing = [x["id"] for x in t["quiet"]]
    have = {x["id"] for x in d["tests"]}
    keep = (lambda i: i in set(timing)) if part == "quiet" else (lambda i: i not in set(timing))
    d = dict(d)
    d["tests"] = [x for x in d["tests"] if keep(x["id"])]
    d["run_part"] = {"part": part, "mode": PART_MODE[part], "timing_file": os.path.abspath(timing_path),
                     "timing_bench": t.get("bench"), "timing_ids": timing}
    return d, [i for i in timing if i not in have]


def split(d, n, times_path, fixed_lane, out, tbdir):
    ids = [t["id"] for t in d["tests"]]
    users = fixed_port_users(tbdir)
    if users - set(FIXED_PORT_TESTS):
        sys.exit("split stopped: these tests bind a fixed host port but are not in lane/mklist.py FIXED_PORT_TESTS: %s"
                 % sorted(users - set(FIXED_PORT_TESTS)))
    # format v1.12: the bench marks them with the need fixed_ports; it must agree with the list and the code scan
    need = {t["id"] for t in d["tests"] if "fixed_ports" in (t.get("needs") or [])}
    if need and need != {i for i in ids if i in FIXED_PORT_TESTS or i in users}:
        sys.exit("split stopped: the bench's need fixed_ports %s differs from FIXED_PORT_TESTS and the code scan %s"
                 % (sorted(need), sorted(i for i in ids if i in FIXED_PORT_TESTS or i in users)))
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
           "fixed_port_tests": list(FIXED_PORT_TESTS), "fixed_port_tests_in_bench": sorted(users),
           "fixed_port_tests_by_need": sorted(need), "fixed_lane": fixed_lane,
           "times_from": os.path.abspath(times_path) if times_path else None, "overhead_per_test_s": round(over, 1)}
    if d.get("run_part"):
        man["run_part"] = d["run_part"]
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


def emu_build_params(F, P, uncounted=False):
    """--emu-build (2026-12-10, the coordinator; spec Annex P "Emulator test builds"): evidence runs of an emulator test
    build only, never a count. The folder's BUILD.txt must mark one (an exact line emu_keys_build: true or
    emu_ddc0_build: true; a release folder never has it), else SystemExit. The product's packaging refuses a marked
    image, so its package files are absent: each missing one leaves its parameter out of P (changed in place), and the
    bench skips the rows that need it. Returns (the parameters left out, the marker's name)."""
    bt = os.path.join(F, "BUILD.txt")
    marks = [l.strip() for l in open(bt)] if os.path.isfile(bt) else []
    kind = [m.split(":")[0] for m in marks if m in ("emu_keys_build: true", "emu_ddc0_build: true")]
    # a measurement build (2026-12-23, the coordinator, B5 beside the dedd9601 count): listed only for a part marked
    # uncounted (--uncounted: a trial, never joined into a count line; spec 0109: nothing a measurement build shows
    # is M4 evidence); without it refused as before
    if not kind and "measurement_build: true" in marks:
        if not uncounted:
            raise SystemExit("--emu-build: %s is a measurement build: only with --uncounted (a trial part, never for a count)" % F)
        kind = ["measurement_build"]
    if not kind:
        raise SystemExit("--emu-build: %s has no BUILD.txt line emu_keys_build: true or emu_ddc0_build: true; not an "
                         "emulator test build (never for a count)" % F)
    absent = sorted(k for k, v in P.items() if not os.path.isfile(os.path.join(F, v)))
    for k in absent:
        del P[k]
    return absent, kind[0]


def main():
    a = sys.argv[1:]
    opt = {}
    emu_build = "--emu-build" in a
    if emu_build:
        a.remove("--emu-build")
    uncounted = "--uncounted" in a
    if uncounted:
        a.remove("--uncounted")
    for k in ("--lanes", "--times", "--fixed-lane", "--part", "--timing"):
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
    absent = []
    if emu_build:
        absent, kind = emu_build_params(F, P, uncounted)
        print("--emu-build: %s; %s: left out %s" % (kind, EMU_BUILD_NOTE, ", ".join(absent) or "none"))
    for v in P.values():
        assert os.path.isfile(os.path.join(F, v)), v
    d = json.load(open(raw))
    added = add_extra(d, tbdir)
    if added:
        print("added %d tests the catalogue lacks (%s): %s" % (len(added), ", ".join(EXTRA_MODULES), " ".join(added)))
    also = add_also(d, tbdir)
    if also:
        print("%d tests of another target with the emulator in also (run when their needs are offered)" % len(also))
    if ids:
        d["tests"] = [t for t in d["tests"] if t["id"] in ids]
    mark_cpu_fault(d)
    if emu_build:
        d["emu_build"] = {"note": EMU_BUILD_NOTE, "packages_absent": absent, "kind": kind}
    if uncounted:
        # carried into result.json (testlist_run): a part with it is never joined into a count line
        d["uncounted"] = True
        if emu_build:
            d["emu_build"]["uncounted"] = True
    for t in d["tests"]:
        p = t.setdefault("params", {})
        for k, v in P.items():
            p[k] = os.path.join(F, v)
    if "--part" in opt:
        d, absent = apply_part(d, opt["--part"], opt.get("--timing", TIMING))
        print("part %s (rgate --%s): %d tests%s" % (opt["--part"], d["run_part"]["mode"], len(d["tests"]),
              "; timing ids not in the bench's list: %s" % absent if absent else ""))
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
