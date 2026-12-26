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

# bursts per radio port (2026-12-26, the coordinator): the 660a2a4e count's T-B3-36 net.log, reduced. Two management
# requests through the host bridge (port 7251, shifted 20571 and 23087 us) 76 ms before the 20 Set IPs that net.inject
# placed (port 1024, 30 ms apart, no shift), and a third request (27714 us) 1.7 s later
import json, tempfile  # noqa: E402
with tempfile.TemporaryDirectory() as td:
    rows = [{"t_us": 14064075, "dir": "to_radio", "radio_port": 7251, "boot": 1, "shift_us": -20571},
            {"t_us": 14108909, "dir": "to_radio", "radio_port": 7251, "boot": 1, "shift_us": -23087}]
    rows += [{"t_us": 14184900 + 30000 * k, "dir": "to_radio", "radio_port": 1024, "boot": 1, "injected": True}
             for k in range(20)]
    rows += [{"t_us": 16462901, "dir": "to_radio", "radio_port": 7251, "boot": 1, "shift_us": -27714}]
    # and a management burst of its own: 11 requests 20 ms apart, the largest shifted 23087 us (as in the count)
    rows += [{"t_us": 30000000 + 20000 * k, "dir": "to_radio", "radio_port": 7251, "boot": 1,
              "shift_us": -23087 if k == 5 else -900} for k in range(11)]
    with open(os.path.join(td, "net-log.jsonl"), "w") as f:
        for r in rows:
            f.write(json.dumps(r) + "\n")
    bs = tr.shift_bursts(td)
    b1024 = [b for b in bs if b.get("radio_port") == 1024]
    check("the Set IP burst is its own burst: 20 datagrams on port 1024, no shift",
          len(b1024) == 1 and b1024[0]["count"] == 20 and b1024[0]["max_shift_us"] == 0, bs)
    check("the management requests stay out of it (port 7251 bursts of 2, 1 and 11)",
          sorted(b["count"] for b in bs if b.get("radio_port") == 7251) == [1, 2, 11], bs)
    check("T-B3-36 looks at port 1024 only", tr.SHIFT_LIMIT_ALL_PORTS.get("T-B3-36") == {1024}, tr.SHIFT_LIMIT_ALL_PORTS)
    e = {"status": "pass", "reason": "bench reason"}
    tr.shift_all_verdict("T-B3-36", e, bs)
    check("T-B3-36 keeps the bench's pass beside a shifted management burst of 11",
          e == {"status": "pass", "reason": "bench reason"}, e)
    with open(os.path.join(td, "net-log.jsonl"), "w") as f:
        for k in range(3):
            f.write(json.dumps({"t_us": 14184900 + 30000 * k, "dir": "to_radio", "radio_port": 1024, "boot": 1,
                                "shift_us": 30162}) + "\n")
    e = {"status": "pass", "reason": "r"}
    tr.shift_all_verdict("T-B3-36", e, tr.shift_bursts(td))
    check("a burst of 3 shifted 30162 us on one port is still not evidence", e["status"] == "error", e)
print("shift_all_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
