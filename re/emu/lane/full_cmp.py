"""full_cmp.py <run> [earlier run]: the report items of a full run: the summary, every status change against the
earlier run, every false check, the fixture calls over 10 s per test, the erases (longest, over 104.6 s and over
120 s host), the dump check per test with dumps (harness/g7250emu/flash_dump_check.py), T-B5-20 (bursts, dropped,
'not our address' anywhere in its folder), every 'start: last entry kept' line, and the run's load."""
import collections
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

os.chdir(cfg.E)
RUN = sys.argv[1]
D = os.path.join(".private", "product-runs", RUN)
r = json.load(open(os.path.join(D, "result.json")))
B = {e["id"]: e for e in r["results"]}
print("summary", r.get("summary"))
if len(sys.argv) > 2:
    a = {e["id"]: e for e in json.load(open(os.path.join(".private", "product-runs", sys.argv[2], "result.json")))["results"]}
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


c, n = collections.defaultdict(list), 0
for t, x in walk(r):
    n += 1
    c[t].append("%s %.1f s%s" % (x["op"], x["wait_s"], " (agent request over 1 s)" if x.get("agent_requests_over_1s") else ""))
print("fixture calls over 10 s", n)
for t in sorted(c):
    print("  - %s: %s" % (t, ", ".join(c[t])))
er = []
for root, _, fs in os.walk(D):
    if "flash-log.jsonl" in fs:
        for line in open(os.path.join(root, "flash-log.jsonl")):
            x = json.loads(line)
            if x.get("op") in ("erase", "bank_erase") and "wall_s" in x:
                er.append((x["wall_s"], os.path.relpath(root, D)))
er.sort()
print("erases", len(er), "longest", er[-3:], "over 104.6 s", sum(e[0] > 104.6 for e in er), "over 120 s", sum(e[0] > 120 for e in er))
nd, eq = 0, 0
for t in sorted(os.listdir(D)):
    if os.path.isfile(os.path.join(D, t, "flash-1.bin")):
        nd += 1
        o = subprocess.run(["python3", "harness/g7250emu/flash_dump_check.py", D, t], capture_output=True, text=True).stdout
        if ("%s: dumps equal the log" % t) in o:
            eq += 1
        else:
            print("  dumps not equal:", t)
print("dump check %d of %d equal" % (eq, nd))
e = B.get("T-B5-20", {})
em = e.get("emulator", {})
nota = 0
for root, _, fs in os.walk(os.path.join(D, "T-B5-20")):
    for f in fs:
        try:
            nota += open(os.path.join(root, f), errors="ignore").read().count("not our address")
        except OSError:
            pass
print("T-B5-20", e.get("status"), sum(x["ok"] for x in e.get("checks", [])), "of", len(e.get("checks", [])), "bursts", len(em.get("bursts", [])),
      "dropped", sum(b.get("dropped", 0) for b in em.get("bursts", [])), "shift_us", em.get("max_delivery_shift_us"), "'not our address'", nota)
for t in sorted(os.listdir(D)):
    td = os.path.join(D, t)
    if not os.path.isdir(td):
        continue
    for f in sorted(os.listdir(td)):
        if f.startswith("console") and "timed" not in f:
            for line in open(os.path.join(td, f), errors="ignore"):
                if "start: last entry kept" in line:
                    print("  last entry kept:", t, f, line.strip())
lf = os.path.join(cfg.LOGS, "load-%s.txt" % RUN)
if os.path.isfile(lf):
    w = [float(m.group(1)) for m in (re.search(r"load averages?: ([\d.]+)", x) for x in open(lf)) if m]
    if w:
        print("load samples", len(w), "min", min(w), "max", max(w), "mean %.1f" % (sum(w) / len(w)), "over 30", sum(v > 30 for v in w))
cr = r.get("emulator_crash_reports")
print("emulator crash reports:", "not readable (the crash report folder could not be read; not 0)" if cr is None else
      "%d%s%s" % (len(cr), " " + ", ".join(cr) if cr else "",
                  " (the folder absent: no report ever written for this user)" if r.get("crash_report_folder") == "absent" else ""))
if r.get("other_process_crash_reports"):
    print("another process's crash reports (not counted):", r["other_process_crash_reports"])
print("started", r.get("started"), "finished", r.get("finished"))
