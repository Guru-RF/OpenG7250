"""full_cmp.py <run> [earlier run]
   full_cmp.py --merge <run 1> .. <run N> --manifest <split manifest> [--earlier <run>] [--out <merged result.json>]
The report items of a full run: the summary, every status change against the earlier run, every false check, the
fixture calls over 10 s per test, the erases (longest, over 104.6 s and over 120 s host), the dump check per test
with dumps (harness/g7250emu/flash_dump_check.py), T-B5-20 (bursts, dropped, 'not our address' anywhere in its
folder), every 'start: last entry kept' line, the crash reports, and the run's load.

--merge (2026-11-29, a full run split over N lanes by lane/mklist.py --lanes): the N part results are one run. Checked
first, each a split error that stops the report: every test exactly once over the parts; the parts together equal
the manifest's full list; no fixed-port test skipped for want of its port ("is not in hosts[0].fixed_ports"). Then
the same items as for a single run, over all parts (each test's folder in its own part), plus per lane: crash
reports, crash_report_folder, load, wall window, and the overlap of the lanes. --out writes the merged result.json in
the single-run format (results in the full list's order, summary summed, notes the union).
A part of a counted run (lane/mklist.py --part, 2026-11-30): the report names the part and its rgate mode, every
lane's run-info must name the same part, and the earlier run is compared over this part's tests only (a test counts
only in its own part; the earlier run's other tests are counted and named once, not as moves)."""
import collections
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402
from run_info import line as run_info_line  # noqa: E402

os.chdir(cfg.E)
STATUSES = ("pass", "fail", "skip", "blocked", "error", "not_run")


def rdir(run):
    return os.path.join(".private", "product-runs", run)


def walk(o, tid=None):
    if isinstance(o, dict):
        tid = o.get("id", tid)
        for k, v in o.items():
            if k == "slow_fixture_calls" and isinstance(v, list):
                for x in v:
                    yield tid, x
            else:
                yield from walk(v, tid)
    elif isinstance(o, list):
        for v in o:
            yield from walk(v, tid)


def run_info(run):
    """The run's run-info.json (lane/run_info.py, written by lane/prun.sh since 2026-11-30), or None."""
    p = os.path.join(rdir(run), "run-info.json")
    return json.load(open(p)) if os.path.isfile(p) else None


def merge(runs, man_path):
    man = json.load(open(man_path))
    parts = [(run, json.load(open(os.path.join(rdir(run), "result.json")))) for run in runs]
    seen = collections.defaultdict(list)
    for run, r in parts:
        for e in r["results"]:
            seen[e["id"]].append(run)
    errs = []
    twice = {i: v for i, v in seen.items() if len(v) > 1}
    if twice:
        errs.append("tests in more than one part: %s" % twice)
    missing = [i for i in man["ids"] if i not in seen]
    if missing:
        errs.append("tests of the full list in no part: %s" % missing)
    extra = [i for i in seen if i not in set(man["ids"])]
    if extra:
        errs.append("tests in a part but not in the full list: %s" % extra)
    for run, r in parts:
        for e in r["results"]:
            if e["status"] == "skip" and "not in hosts[0].fixed_ports" in (e.get("reason") or ""):
                errs.append("%s skipped for want of a fixed host port in %s: the split put it on a lane without them" % (e["id"], run))
    infos = [run_info(run) for run, _ in parts]
    have = [i for i in infos if i]
    if have:
        if len(have) < len(infos):
            errs.append("run-info.json in some parts only: %s" % [run for (run, _), i in zip(parts, infos) if not i])
        for key in ("bench", "emulator"):
            got = sorted({(i[key].get("commit") or "?") for i in have})
            if len(got) > 1:
                errs.append("the parts ran different %s commits: %s" % (key, [c[:7] for c in got]))
    rp = man.get("run_part")
    if rp and have:
        got = sorted({str((i.get("run_part") or {}).get("part")) for i in infos if i})
        if got != [rp["part"]]:
            errs.append("the manifest is part %s but the lanes' run-info names %s" % (rp["part"], got))
    if errs:
        print("SPLIT ERROR: " + "; ".join(errs))
        sys.exit(2)
    by_id = {e["id"]: (run, e) for run, r in parts for e in r["results"]}
    results = [by_id[i][1] for i in man["ids"]]
    summary = {k: sum(1 for e in results if e["status"] == k) for k in STATUSES}
    first = parts[0][1]
    merged = {k: v for k, v in first.items() if k not in ("results", "summary", "notes", "emulator_crash_reports",
                                                          "other_process_crash_reports", "slow_fixture_calls",
                                                          "started", "finished", "crash_report_folder")}
    crs = [r.get("emulator_crash_reports") for _, r in parts]
    merged.update({
        "results": results, "summary": summary,
        "notes": sorted(set(n for _, r in parts for n in r.get("notes", []))),
        "emulator_crash_reports": None if any(c is None for c in crs) else sorted(x for c in crs for x in c),
        "slow_fixture_calls": sum(r.get("slow_fixture_calls") or 0 for _, r in parts),
        "started": min(r["started"] for _, r in parts), "finished": max(r["finished"] for _, r in parts),
        "run_info": infos, "run_part": rp,
        "merged_from": [{"run": run, "lane": k + 1, "tests": len(r["results"]), "started": r["started"],
                         "finished": r["finished"], "emulator_crash_reports": r.get("emulator_crash_reports"),
                         "crash_report_folder": r.get("crash_report_folder"),
                         "other_process_crash_reports": r.get("other_process_crash_reports")} for k, (run, r) in enumerate(parts)],
    })
    folder = {i: rdir(by_id[i][0]) for i in by_id}
    return merged, folder, [run for run, _ in parts]


def report(r, folder, load_runs, earlier=None):
    B = {e["id"]: e for e in r["results"]}
    for run in load_runs + ([earlier] if earlier else []):
        i = run_info(run)
        print(run_info_line(i) if i else "run-info %s: none (a run before 2026-11-30: bench and emulator from its notes only)" % run)
    rp = r.get("run_part") or next((i.get("run_part") for i in map(run_info, load_runs) if i and i.get("run_part")), None)
    if rp:
        print("part %s, run under rgate --%s: %d tests; they count only in this part" % (rp["part"], rp["mode"], len(B)))
    print("summary", r.get("summary"))
    if earlier:
        a = {e["id"]: e for e in json.load(open(os.path.join(rdir(earlier), "result.json")))["results"]}
        if rp:
            other = sorted(k for k in a if k not in B)
            a = {k: v for k, v in a.items() if k in B}
            print("earlier %s over this part's tests: %d; its %d other tests belong to the other part, not compared%s" % (
                earlier, len(a), len(other), (": " + " ".join(other)) if len(other) <= 40 else ""))
        moved = 0
        for k in sorted(set(a) | set(B)):
            x, y = a.get(k, {}).get("status"), B.get(k, {}).get("status")
            if x != y:
                moved += 1
                print("MOVED", k, x, "->", y, (B.get(k, {}).get("reason") or "")[:300])
        print("moved", moved)
    nf = 0
    for e in r["results"]:
        for c in e.get("checks", []):
            if not c["ok"]:
                nf += 1
                print("FALSE", e["id"], e["status"], "|", c["name"][:200], "|", str(c.get("detail"))[:600])
    print("false checks", nf)
    c, n = collections.defaultdict(list), 0
    for t, x in walk(r["results"]):
        n += 1
        c[t].append("%s %.1f s%s" % (x["op"], x["wait_s"], " (agent request over 1 s)" if x.get("agent_requests_over_1s") else ""))
    print("fixture calls over 10 s", n)
    for t in sorted(c):
        print("  - %s: %s" % (t, ", ".join(c[t])))
    er = []
    for t, d in sorted(folder.items()):
        for root, _, fs in os.walk(os.path.join(d, t)):
            if "flash-log.jsonl" in fs:
                for line in open(os.path.join(root, "flash-log.jsonl")):
                    x = json.loads(line)
                    if x.get("op") in ("erase", "bank_erase") and "wall_s" in x:
                        er.append((x["wall_s"], os.path.relpath(root, d)))
    er.sort()
    print("erases", len(er), "longest", er[-3:], "over 104.6 s", sum(e[0] > 104.6 for e in er), "over 120 s", sum(e[0] > 120 for e in er))
    nd, eq = 0, 0
    for t, d in sorted(folder.items()):
        if os.path.isfile(os.path.join(d, t, "flash-1.bin")):
            nd += 1
            o = subprocess.run(["python3", "harness/g7250emu/flash_dump_check.py", d, t], capture_output=True, text=True).stdout
            if ("%s: dumps equal the log" % t) in o:
                eq += 1
            else:
                print("  dumps not equal:", t)
    print("dump check %d of %d equal" % (eq, nd))
    e = B.get("T-B5-20", {})
    em = e.get("emulator", {})
    nota = 0
    if "T-B5-20" in folder:
        for root, _, fs in os.walk(os.path.join(folder["T-B5-20"], "T-B5-20")):
            for f in fs:
                try:
                    nota += open(os.path.join(root, f), errors="ignore").read().count("not our address")
                except OSError:
                    pass
    print("T-B5-20", e.get("status"), sum(x["ok"] for x in e.get("checks", [])), "of", len(e.get("checks", [])), "bursts", len(em.get("bursts", [])),
          "dropped", sum(b.get("dropped", 0) for b in em.get("bursts", [])), "shift_us", em.get("max_delivery_shift_us"), "'not our address'", nota)
    for t, d in sorted(folder.items()):
        td = os.path.join(d, t)
        if not os.path.isdir(td):
            continue
        for f in sorted(os.listdir(td)):
            if f.startswith("console") and "timed" not in f:
                for line in open(os.path.join(td, f), errors="ignore"):
                    if "start: last entry kept" in line:
                        print("  last entry kept:", t, f, line.strip())
    cr = r.get("emulator_crash_reports")
    print("emulator crash reports:", "not readable (the crash report folder could not be read; not 0)" if cr is None else
          "%d%s%s" % (len(cr), " " + ", ".join(cr) if cr else "",
                      " (the folder absent: no report ever written for this user)" if r.get("crash_report_folder") == "absent" else ""))
    if r.get("other_process_crash_reports"):
        print("another process's crash reports (not counted):", r["other_process_crash_reports"])
    wins = []
    for k, run in enumerate(load_runs, 1):
        lf = os.path.join(cfg.LOGS, "load-%s.txt" % run)
        if os.path.isfile(lf):
            s = [(int(m.group(1)), float(m.group(2))) for m in (re.match(r"(\d+) .*load averages?: ([\d.]+)", x) for x in open(lf)) if m]
            if s:
                w = [v for _, v in s]
                wins.append((s[0][0], s[-1][0]))
                print("load%s samples %d min %s max %s mean %.1f over 30 %d, window %d..%d" % (
                    " lane %d (%s)" % (k, run) if len(load_runs) > 1 else "", len(w), min(w), max(w), sum(w) / len(w),
                    sum(v > 30 for v in w), s[0][0], s[-1][0]))
    if len(wins) > 1:
        lo, hi = max(a for a, _ in wins), min(b for _, b in wins)
        span = max(b for _, b in wins) - min(a for a, _ in wins)
        print("lanes overlap: %d s of %d s = %.1f %%" % (max(0, hi - lo), span, 100.0 * max(0, hi - lo) / span if span else 0))
    for m in r.get("merged_from", []):
        print("  lane %d %s: %d tests, %s .. %s, crash reports %s, folder %s, other-process %s" % (
            m["lane"], m["run"], m["tests"], m["started"], m["finished"],
            "not readable" if m["emulator_crash_reports"] is None else len(m["emulator_crash_reports"]),
            m.get("crash_report_folder"), len(m.get("other_process_crash_reports") or [])))
    print("started", r.get("started"), "finished", r.get("finished"))


a = sys.argv[1:]
if a and a[0] == "--merge":
    opt, runs = {}, []
    i = 1
    while i < len(a):
        if a[i] in ("--manifest", "--earlier", "--out"):
            opt[a[i]] = a[i + 1]
            i += 2
        else:
            runs.append(a[i])
            i += 1
    if "--manifest" not in opt or len(runs) < 2:
        sys.exit("--merge needs two or more runs and --manifest")
    r, folder, load_runs = merge(runs, opt["--manifest"])
    print("merged from %d lanes: %s" % (len(runs), ", ".join(runs)))
    if "--out" in opt:
        json.dump(r, open(opt["--out"], "w"), indent=2)
        print("merged result ->", opt["--out"])
    report(r, folder, load_runs, opt.get("--earlier"))
else:
    run = a[0]
    r = json.load(open(os.path.join(rdir(run), "result.json")))
    report(r, {e["id"]: rdir(run) for e in r["results"]}, [run], a[1] if len(a) > 1 else None)
