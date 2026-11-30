#!/usr/bin/env python3
"""The merge of a split full run (lane/full_cmp.py --merge), no emulator (2026-11-29). From one counted full run's
result.json (default .private/product-runs/fw-de0c2e0-45d4-full, or argv[1]: a run id) it makes three fake part
runs by a manifest (T-B3-33 and T-B8-19 in lane 1, the rest round robin) and merges them. Holds when:
- the merged result has the same summary, the same status per test, the same false checks, the same number of
  fixture calls over 10 s and the same notes as the single run, and its results are in the full list's order;
- a part without one test, a test in two parts, and a fixed-port test skipped for want of its port each stop the
  merge with "SPLIT ERROR" (exit 2), named;
- with run-info.json in each part (lane/run_info.py, 2026-11-30): the same bench and emulator commits merge and keep
  run_info per lane; a part on another emulator or bench commit, or run-info.json in some parts only, is a SPLIT ERROR.
The fake runs live in .private/product-runs/mergecheck-<pid>-* and are removed at the end. Skips (exit 0, named)
when the source run is not there.

  python3 tests/baseline/merge_check.py [run id]
"""
import copy
import json
import os
import shutil
import subprocess
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
SRC = sys.argv[1] if len(sys.argv) > 1 else "fw-de0c2e0-45d4-full"
src = os.path.join(".private", "product-runs", SRC, "result.json")
if not os.path.isfile(src):
    print("merge_check: skip (no %s)" % src)
    sys.exit(0)
r = json.load(open(src))
ids = [e["id"] for e in r["results"]]
tag = "mergecheck-%d" % os.getpid()
made, ok = [], True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % str(detail)[:300]))


def parts(lanes, mutate=None, info=None):
    runs = []
    for k, part_ids in enumerate(lanes, 1):
        run = "%s-%s-l%d" % (tag, len(made), k)
        d = os.path.join(".private", "product-runs", run)
        os.makedirs(d)
        made.append(d)
        p = dict(r)
        # copies: a mutate must not change the source run's entries for the parts made after it
        p["results"] = [copy.deepcopy(e) for e in r["results"] if e["id"] in set(part_ids)]
        if mutate:
            mutate(k, p)
        p["summary"] = {s: sum(1 for e in p["results"] if e["status"] == s) for s in ("pass", "fail", "skip", "blocked", "error", "not_run")}
        json.dump(p, open(os.path.join(d, "result.json"), "w"))
        if info and info(k) is not None:
            json.dump(info(k), open(os.path.join(d, "run-info.json"), "w"))
        runs.append(run)
    return runs


def manifest(lanes, name):
    m = {"format": "g7250-lane-split", "version": 1, "ids": ids, "lanes": [{"k": k, "ids": l} for k, l in enumerate(lanes, 1)]}
    p = os.path.join(".private", "product-runs", "%s-%s.json" % (tag, name))
    json.dump(m, open(p, "w"))
    made.append(p)
    return p


def merge(runs, man, out=None):
    cmd = ["python3", "lane/full_cmp.py", "--merge"] + runs + ["--manifest", man] + (["--out", out] if out else [])
    return subprocess.run(cmd, capture_output=True, text=True)


fixed = [i for i in ids if i in ("T-B3-33", "T-B8-19")]
rest = [i for i in ids if i not in fixed]
lanes = [fixed + rest[0::3], rest[1::3], rest[2::3]]
try:
    man = manifest(lanes, "ok")
    out = os.path.join(".private", "product-runs", "%s-merged.json" % tag)
    made.append(out)
    p = merge(parts(lanes), man, out)
    check("the merge of three parts runs", p.returncode == 0 and os.path.isfile(out), p.stdout[-300:] + p.stderr[-300:])
    if os.path.isfile(out):
        m = json.load(open(out))
        check("the same summary", m["summary"] == r["summary"], (m["summary"], r["summary"]))
        check("the same status per test, in the full list's order", [(e["id"], e["status"]) for e in m["results"]]
              == [(e["id"], e["status"]) for e in r["results"]])
        f1 = sorted((e["id"], c["name"]) for e in r["results"] for c in e.get("checks", []) if not c["ok"])
        f2 = sorted((e["id"], c["name"]) for e in m["results"] for c in e.get("checks", []) if not c["ok"])
        check("the same false checks", f1 == f2, (len(f1), len(f2)))
        line = [x for x in p.stdout.split("\n") if x.startswith("fixture calls over 10 s")]
        single = subprocess.run(["python3", "lane/full_cmp.py", SRC], capture_output=True, text=True).stdout
        sline = [x for x in single.split("\n") if x.startswith("fixture calls over 10 s")]
        check("the same fixture calls over 10 s", line and line == sline, (line, sline))
        check("the same notes", m.get("notes") == sorted(r.get("notes", [])), (m.get("notes"), r.get("notes")))
        check("merged_from names the three lanes", [x["lane"] for x in m.get("merged_from", [])] == [1, 2, 3])
    # split errors
    lost = [l[:] for l in lanes]
    lost[2] = lost[2][1:]
    p = merge(parts(lost), man)
    check("a test in no part: SPLIT ERROR, named", p.returncode == 2 and "in no part" in p.stdout and lanes[2][0] in p.stdout, p.stdout[-300:])
    dup = [l[:] for l in lanes]
    dup[1] = dup[1] + [lanes[2][0]]
    p = merge(parts(dup), man)
    check("a test in two parts: SPLIT ERROR, named", p.returncode == 2 and "more than one part" in p.stdout and lanes[2][0] in p.stdout, p.stdout[-300:])

    def fixed_skip(k, part):
        if k == 1:
            for e in part["results"]:
                if e["id"] == "T-B3-33":
                    e["status"], e["reason"] = "skip", "source port 1024 is not in hosts[0].fixed_ports []: not mapped by the runner"
    p = merge(parts(lanes, fixed_skip), man)
    check("a fixed-port test skipped for want of its port: SPLIT ERROR, named",
          p.returncode == 2 and "T-B3-33 skipped for want of a fixed host port" in p.stdout, p.stdout[-300:])

    # run-info.json (lane/run_info.py, 2026-11-30): the parts must have run the same bench and emulator commits
    def ri(k, emu="a" * 40, tb="b" * 40):
        return {"format": "g7250-lane-run-info", "version": 1, "run": "x-l%d" % k, "host": "h", "image": {"folder": "fw-x"},
                "bench": {"commit": tb, "given": tb[:7], "extract_matches_git": True}, "emulator": {"commit": emu, "dirty": 0},
                "lane": {"gate": "16", "port_base": "10000"}}
    out2 = os.path.join(".private", "product-runs", "%s-merged2.json" % tag)
    made.append(out2)
    p = merge(parts(lanes, info=ri), man, out2)
    m2 = json.load(open(out2)) if os.path.isfile(out2) else {}
    check("parts with the same bench and emulator commits merge, run_info kept per lane and printed",
          p.returncode == 0 and len(m2.get("run_info") or []) == 3 and p.stdout.count("run-info ") >= 3, p.stdout[-300:])
    p = merge(parts(lanes, info=lambda k: ri(k, emu=("c" if k == 2 else "a") * 40)), man)
    check("a part on another emulator commit: SPLIT ERROR, named",
          p.returncode == 2 and "different emulator commits" in p.stdout and "ccccccc" in p.stdout, p.stdout[-300:])
    p = merge(parts(lanes, info=lambda k: ri(k, tb=("d" if k == 3 else "b") * 40)), man)
    check("a part on another bench commit: SPLIT ERROR, named",
          p.returncode == 2 and "different bench commits" in p.stdout and "ddddddd" in p.stdout, p.stdout[-300:])
    p = merge(parts(lanes, info=lambda k: None if k == 1 else ri(k)), man)
    check("run-info.json in some parts only: SPLIT ERROR, named",
          p.returncode == 2 and "run-info.json in some parts only" in p.stdout, p.stdout[-300:])
finally:
    for d in made:
        if os.path.isdir(d):
            shutil.rmtree(d)
        elif os.path.isfile(d):
            os.remove(d)
print("merge_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
