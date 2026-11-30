#!/usr/bin/env python3
"""The quiet and soft parts of a counted run (lane/mklist.py --part, lane/timing_tests.json, 2026-11-30), no
emulator. Holds when:
- the timing file: format g7250-timing-tests, each id once, each in group H, B or N with its check and its clock;
  the ids listed under moved_to_soft (group N of bench 56a7e9c, soft since d8c45cc) are none of them quiet;
- apply_part: "quiet" keeps exactly the timing ids the list has, "soft" every other test; the two are disjoint and
  together the whole list; each names its part and its rgate mode (quiet host, quiet soft); a timing id the list
  lacks is returned, not an error; any other part name is refused;
- split of a part over 2 lanes: every lane list and the manifest carry run_part;
- lane/run_info.py records the list's run_part and its line names it;
- lane/full_cmp.py --merge of two soft lanes made from a full run (default fw-de0c2e0-45d4-full, or argv[1]): names
  the part and its mode, compares the earlier full run over the part's tests only (moved 0), and stops with SPLIT
  ERROR when a lane's run-info names the other part; a single quiet run against the full run: moved 0, part named.
The full_cmp cases skip (named) when the source run is not there. Fake runs in .private/product-runs/partcheck-<pid>-*,
removed at the end.

  python3 tests/baseline/part_split_check.py [run id]
"""
import copy
import json
import os
import shutil
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "lane"))
import mklist  # noqa: E402

ok = True
made = []
tag = "partcheck-%d" % os.getpid()


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:400]))


T = json.load(open(mklist.TIMING))
tids = [x["id"] for x in T["quiet"]]
check("the timing file: format, each id once, group H, B or N with its check and clock",
      T.get("format") == "g7250-timing-tests" and len(tids) == len(set(tids)) and tids
      and all(x.get("group") in ("H", "B", "N") and x.get("check") and x.get("clock") for x in T["quiet"]), tids)
moved = [x["id"] for x in T.get("moved_to_soft", [])]
check("the tests moved to soft are none of them quiet", moved and not set(moved) & set(tids), (moved, tids))

# a fake list: all timing ids but the last, and 20 other tests
other = ["T-X-%02d" % i for i in range(20)]
present = tids[:-1]
d = {"format": "g7250-testlist", "minor": 11, "tests": [{"id": i} for i in other[:10] + present + other[10:]]}
q, absent_q = mklist.apply_part(d, "quiet")
s, absent_s = mklist.apply_part(d, "soft")
qi, si = [t["id"] for t in q["tests"]], [t["id"] for t in s["tests"]]
check("quiet keeps exactly the timing ids the list has", sorted(qi) == sorted(present), qi)
check("soft keeps every other test, in the list's order", si == other, si)
check("disjoint, and together the whole list", not set(qi) & set(si) and sorted(qi + si) == sorted(t["id"] for t in d["tests"]))
check("each names its part and its rgate mode",
      q["run_part"]["part"] == "quiet" and q["run_part"]["mode"] == "quiet host"
      and s["run_part"]["part"] == "soft" and s["run_part"]["mode"] == "quiet soft", (q["run_part"], s["run_part"]))
check("a timing id the list lacks is returned, not an error", absent_q == [tids[-1]] and absent_s == [tids[-1]], absent_q)
check("the input list is not changed", len(d["tests"]) == 20 + len(present) and "run_part" not in d)
p = subprocess.run([sys.executable, "-c", "import sys; sys.path.insert(0, 'lane'); import mklist; mklist.apply_part({'tests': []}, 'loud')"],
                   capture_output=True, text=True)
check("another part name is refused", p.returncode != 0 and "quiet or soft" in p.stderr, p.stderr[-200:])

with tempfile.TemporaryDirectory() as tmp:
    tb = os.path.join(tmp, "tb")
    os.makedirs(os.path.join(tb, "testbench"))
    out = os.path.join(tmp, "soft.json")
    json.dump(s, open(out, "w"))
    import contextlib
    import io
    with contextlib.redirect_stdout(io.StringIO()):
        mklist.split(s, 2, None, 1, out, tb)
    lanes = [json.load(open(os.path.join(tmp, "soft-lane%d.json" % k))) for k in (1, 2)]
    man = json.load(open(os.path.join(tmp, "soft-manifest.json")))
    check("split of a part: every lane list and the manifest carry run_part",
          all(l.get("run_part", {}).get("part") == "soft" for l in lanes) and man.get("run_part", {}).get("mode") == "quiet soft", man.get("run_part"))
    # run_info records the list's part
    import run_info
    check("run_info reads the list's part", run_info.run_part(os.path.join(tmp, "soft-lane1.json")) == {"part": "soft", "mode": "quiet soft"})
    check("run_info: no part for a list without one", run_info.run_part(out + ".none") is None)
    line = run_info.line({"run": "x", "bench": {"commit": "b" * 40, "extract_matches_git": True}, "emulator": {"commit": "a" * 40},
                          "image": {"folder": "fw-x"}, "host": "h", "lane": {"gate": "16", "port_base": "10000"},
                          "run_part": {"part": "quiet", "mode": "quiet host"}})
    check("the run-info line names the part and its mode", line.endswith(", part quiet (rgate --quiet host)"), line)

SRC = sys.argv[1] if len(sys.argv) > 1 else "fw-de0c2e0-45d4-full"
src = os.path.join(".private", "product-runs", SRC, "result.json")
if not os.path.isfile(src):
    print("part_split_check: full_cmp cases skipped (no %s)" % src)
else:
    r = json.load(open(src))
    ids = [e["id"] for e in r["results"]]
    soft_ids = [i for i in ids if i not in set(tids)]
    quiet_ids = [i for i in ids if i in set(tids)]

    def ri(k, part):
        return {"format": "g7250-lane-run-info", "version": 1, "run": "x-l%d" % k, "host": "h", "image": {"folder": "fw-x"},
                "bench": {"commit": "b" * 40, "given": "bbbbbbb", "extract_matches_git": True}, "emulator": {"commit": "a" * 40, "dirty": 0},
                "lane": {"gate": "16", "port_base": "10000"},
                "run_part": {"part": part, "mode": mklist.PART_MODE[part]}}

    def fake(name, part_ids, info):
        run = "%s-%s" % (tag, name)
        dd = os.path.join(".private", "product-runs", run)
        os.makedirs(dd)
        made.append(dd)
        p = dict(r)
        p["results"] = [copy.deepcopy(e) for e in r["results"] if e["id"] in set(part_ids)]
        p["summary"] = {x: sum(1 for e in p["results"] if e["status"] == x) for x in ("pass", "fail", "skip", "blocked", "error", "not_run")}
        json.dump(p, open(os.path.join(dd, "result.json"), "w"))
        json.dump(info, open(os.path.join(dd, "run-info.json"), "w"))
        return run

    try:
        fixed = [i for i in soft_ids if i in mklist.FIXED_PORT_TESTS]
        rest = [i for i in soft_ids if i not in fixed]
        lanes = [fixed + rest[0::2], rest[1::2]]
        manp = os.path.join(".private", "product-runs", "%s-manifest.json" % tag)
        made.append(manp)
        json.dump({"format": "g7250-lane-split", "version": 1, "ids": soft_ids, "lanes": [{"k": k, "ids": l} for k, l in enumerate(lanes, 1)],
                   "run_part": {"part": "soft", "mode": "quiet soft", "timing_ids": tids}}, open(manp, "w"))
        runs = [fake("s%d" % k, l, ri(k, "soft")) for k, l in enumerate(lanes, 1)]
        p = subprocess.run(["python3", "lane/full_cmp.py", "--merge"] + runs + ["--manifest", manp, "--earlier", SRC], capture_output=True, text=True)
        o = p.stdout
        check("merge of a soft part: names the part and its mode", p.returncode == 0 and "part soft, run under rgate --quiet soft: %d tests" % len(soft_ids) in o, o[-400:] + p.stderr[-300:])
        check("merge of a soft part: the earlier full run compared over the part's tests only, moved 0",
              "moved 0" in o and "over this part's tests: %d; its %d other tests" % (len(soft_ids), len(quiet_ids)) in o, o[-600:])
        runs2 = [fake("w%d" % k, l, ri(k, "quiet" if k == 2 else "soft")) for k, l in enumerate(lanes, 1)]
        p = subprocess.run(["python3", "lane/full_cmp.py", "--merge"] + runs2 + ["--manifest", manp], capture_output=True, text=True)
        check("a lane whose run-info names the other part: SPLIT ERROR, named",
              p.returncode == 2 and "SPLIT ERROR" in p.stdout and "names ['quiet', 'soft']" in p.stdout, p.stdout[-300:])
        qrun = fake("q", quiet_ids, ri(1, "quiet"))
        p = subprocess.run(["python3", "lane/full_cmp.py", qrun, SRC], capture_output=True, text=True)
        check("a single quiet run against the full run: part named, compared over its tests only, moved 0",
              p.returncode == 0 and "part quiet, run under rgate --quiet host: %d tests" % len(quiet_ids) in p.stdout and "moved 0" in p.stdout,
              p.stdout[-500:] + p.stderr[-300:])
    finally:
        for x in made:
            if os.path.isdir(x):
                shutil.rmtree(x)
            elif os.path.isfile(x):
                os.remove(x)
print("part_split_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
