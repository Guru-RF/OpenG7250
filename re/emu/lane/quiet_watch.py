#!/usr/bin/env python3
"""quiet_watch.py <quiet run> --host <run> [<run> ...] (2026-12-01, the coordinator's rule): beside every quiet part,
the measured times of T-A1-100, T-B4-19 and T-B8-04 next to the host runs' median and maximum (the trial's --quiet
host runs, trial-host-1 to -3), and a FLAG when a value lies more than 10 % above the host runs' maximum. Slower is the
risk (other jobs beside a --quiet host run); faster is not flagged. A measured time is a number with a time unit (ms,
us, s) in a check's detail; text inside [...] (burst tags with host-clock stamps) is left out; the first such number
per check is taken. Checks are matched by name with their numbers replaced. Exit 1 when anything is flagged.

  python3 lane/quiet_watch.py fw-65ea289-7fec-quiet --host trial-host-1 trial-host-2 trial-host-3
"""
import json
import os
import re
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cfg  # noqa: E402

WATCH = ("T-A1-100", "T-B4-19", "T-B8-04")
NUM = re.compile(r"(-?\d+(?:\.\d+)?)\s?(ms|us|µs|s)\b")
OVER = 1.10


def times(run, root=None):
    p = os.path.join(root or os.path.join(cfg.E, ".private", "product-runs"), run, "result.json")
    out = {}
    for e in json.load(open(p))["results"]:
        if e["id"] not in WATCH:
            continue
        for c in e.get("checks") or []:
            t = re.sub(r"\[[^\]]*\]", "", str(c.get("detail") or ""))
            v = [float(x) / (1000 if u == "ms" else 1e6 if u in ("us", "µs") else 1) for x, u in NUM.findall(t)]
            if v:
                out[(e["id"], re.sub(r"\d+(?:\.\d+)?", "#", c["name"]))] = v[0]
    return out


def judge(this, host):
    """[(test, check, value, host median, host max, flagged)] over the checks every host run and this run have."""
    rows = []
    for k in sorted(set(this).intersection(*[set(h) for h in host])):
        hv = [h[k] for h in host]
        mx = max(hv)
        rows.append((k[0], k[1], this[k], statistics.median(hv), mx, this[k] > mx * OVER and this[k] > 0))
    return rows


def main(a):
    if "--host" not in a or a.index("--host") != 1 or len(a) < 3:
        sys.exit("usage: quiet_watch.py <quiet run> --host <run> [<run> ...]")
    run, hosts = a[0], a[2:]
    rows = judge(times(run), [times(h) for h in hosts])
    for t, c, v, md, mx, f in rows:
        print("%-9s %-66s %.4g s; host median %.4g s, max %.4g s%s" % (t, c[:66], v, md, mx,
              "  FLAG: %.0f %% over the host maximum" % ((v / mx - 1) * 100) if f else ""))
    n = sum(r[5] for r in rows)
    print("quiet_watch %s: %d of %d measured times flagged (more than 10 %% over the host maximum)" % (run, n, len(rows)))
    return 1 if n else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
