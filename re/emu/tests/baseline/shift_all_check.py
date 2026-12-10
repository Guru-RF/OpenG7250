#!/usr/bin/env python3
"""The runner's any-burst shift limit (2026-12-10, the coordinator, T-B3-36), no emulator. Holds when:
- T-B3-36 is listed with 1000 us;
- for a listed test, a pass or fail with a burst of 3 or more datagrams shifted past the limit becomes an error whose
  reason starts "not evidence" and keeps the bench's status and reason after "bench:";
- a shift at the limit, a shift only in bursts of fewer than 3, a skip or an error, and an unlisted test stay as they
  were.

  python3 tests/baseline/shift_all_check.py
"""
import os
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import testlist_run as tr  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


check("T-B3-36 listed with 1000 us", tr.SHIFT_LIMIT_ALL_US.get("T-B3-36") == 1000, tr.SHIFT_LIMIT_ALL_US)
big = [{"count": 30, "max_shift_us": 30162, "dropped": 0}, {"count": 3, "max_shift_us": 0, "dropped": 0}]
e = {"status": "fail", "reason": "the 20 Set IPs sent within 1 s: 1.81 s"}
tr.shift_all_verdict("T-B3-36", e, big)
check("a fail with a burst shifted 30162 us: error, not evidence, the bench's verdict kept",
      e["status"] == "error" and e["reason"].startswith("not evidence") and "30162" in e["reason"]
      and "bench: fail the 20 Set IPs" in e["reason"], e)
e = {"status": "pass", "reason": ""}
tr.shift_all_verdict("T-B3-36", e, big)
check("a pass likewise becomes an error", e["status"] == "error", e)
for what, tid, st, b in (("a shift at the limit", "T-B3-36", "fail", [{"count": 5, "max_shift_us": 1000}]),
                         ("a large shift only in a burst of 2", "T-B3-36", "fail", [{"count": 2, "max_shift_us": 90000}]),
                         ("a skip", "T-B3-36", "skip", big),
                         ("an error", "T-B3-36", "error", big),
                         ("an unlisted test", "T-A1-01", "fail", big)):
        e = {"status": st, "reason": "r"}
        tr.shift_all_verdict(tid, e, b)
        check("%s: unchanged" % what, e == {"status": st, "reason": "r"}, e)
print("shift_all_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
