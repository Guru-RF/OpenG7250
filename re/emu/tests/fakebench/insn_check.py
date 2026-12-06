"""insn_check.py <run folder> <insn log> <run folder without the variable> (m1_smoke step [18], T-EMU-68): the
diagnostics-only executed-instruction count. With G7250_INSN_LOG set, T-EMU-68 passes and the agent's samples in the
log are at least 4, one per about 250 ms of host time, with emulated time and the count never going back; without it,
T-EMU-68 skips with fixture:insn.count (a counted run never offers it). Prints one line; exit 0 when all hold."""
import json, os, sys

run, log, off = sys.argv[1:4]
res = {r["id"]: r for r in json.load(open(os.path.join(run, "result.json")))["results"]}
res_off = {r["id"]: r for r in json.load(open(os.path.join(off, "result.json")))["results"]}
rows = []
for line in open(log):
    if line.startswith("#") or not line.strip():
        continue
    w, t, n = (int(x) for x in line.split())
    rows.append((w, t, n))
mono = all(b[1] >= a[1] and b[2] >= a[2] for a, b in zip(rows, rows[1:]))
gaps = [b[0] - a[0] for a, b in zip(rows, rows[1:])]
ok_gaps = bool(gaps) and 150 <= sorted(gaps)[len(gaps) // 2] <= 600
p = res.get("T-EMU-68", {}).get("status")
s = res_off.get("T-EMU-68", {})
ok = p == "pass" and len(rows) >= 4 and mono and ok_gaps and s.get("status") == "skip" and s.get("reason") == "fixture:insn.count"
print("T-EMU-68 %s with the variable, %s (%s) without; %d samples, monotonic %s, median gap %s ms" % (
    p, s.get("status"), s.get("reason"), len(rows), mono, sorted(gaps)[len(gaps) // 2] if gaps else None))
sys.exit(0 if ok else 1)
