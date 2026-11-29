"""regr_stats.py <prefix> [parts]: per part of a lane/regr_gated.sh regression (default "1 2 3 acc", the last try of
each): T-EMU-37, -38, -39, -41 and -28 check counts, every non-pass test, the crash reports, the fixture calls over
10 s, the erases (longest host, over 120 s), and the load line of each try (<logs>/<prefix>-load.txt)."""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

os.chdir(cfg.E)
P = sys.argv[1]
parts = (sys.argv[2] if len(sys.argv) > 2 else "1 2 3 acc").split()
L = cfg.LOGS


def walk(o):
    if isinstance(o, dict):
        for k, v in o.items():
            if k == "slow_fixture_calls" and isinstance(v, list):
                yield from v
            else:
                yield from walk(v)
    elif isinstance(o, list):
        for v in o:
            yield from walk(v)


lf = os.path.join(L, "%s-load.txt" % P)
if os.path.isfile(lf):
    for line in open(lf):
        if " window " in line:
            print(line.rstrip())
for part in parts:
    tries = sorted(int(m.group(1)) for m in (re.fullmatch(r"%s-%s-t(\d+)\.out" % (re.escape(P), re.escape(part)), f)
                                             for f in os.listdir(L)) if m)
    if not tries:
        print(part, "no tries")
        continue
    tag = "%s-t%d" % (part, tries[-1])
    crash, slow, erase, unread, absent = 0, [], [], 0, 0
    for fn in sorted(os.listdir(L)):
        if fn.startswith("%s-%s-" % (P, tag)) and fn.endswith(".json"):
            r = json.load(open(os.path.join(L, fn)))
            cr = r.get("emulator_crash_reports")
            if cr is None:
                unread += 1                    # the crash report folder could not be read: not 0
            else:
                crash += len(cr)
            absent += r.get("crash_report_folder") == "absent"
            slow += ["%s %s %.1f s" % (fn[len(P) + len(tag) + 2:-5], x["op"], x["wait_s"]) for x in walk(r)]
            for e in r["results"]:
                if e["id"] in ("T-EMU-28", "T-EMU-37", "T-EMU-38", "T-EMU-39", "T-EMU-41", "T-EMU-42"):
                    ch = e.get("checks", [])
                    print(tag, e["id"], e["status"], sum(c["ok"] for c in ch), "of", len(ch))
                if e["status"] not in ("pass", "skip"):
                    print(tag, fn, e["id"], e["status"])
    k = os.path.join(L, "keep-%s-%s" % (P, tag))
    for root, _, fs in os.walk(k):
        if "flash-log.jsonl" in fs:
            for line in open(os.path.join(root, "flash-log.jsonl")):
                x = json.loads(line)
                if x.get("op") == "erase" and "wall_s" in x:
                    erase.append((x["wall_s"], os.path.relpath(root, k)))
    erase.sort()
    print(tag, "last line:", open(os.path.join(L, "%s-%s.out" % (P, tag))).read().strip().split("\n")[-1])
    cr_txt = ("not readable (in %d of the part's runs)%s" % (unread, ", %d more read" % crash if crash else "") if unread
              else "%d%s" % (crash, " (the folder absent: no report ever written for the user)" if absent else ""))
    print(tag, "crash reports", cr_txt, "fixture calls over 10 s", slow, "erases", len(erase),
          "longest host", erase[-1] if erase else None, "over 120 s", sum(e[0] > 120 for e in erase))
