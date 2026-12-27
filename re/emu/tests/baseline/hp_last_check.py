#!/usr/bin/env python3
"""The last datagram taken per trial end (2026-12-27, the coordinator: T-A3-81 (a)'s keyed timeout), no emulator.
Holds on a written net-log.jsonl when:
- T-A3-81 is listed with port 1027;
- two trial ends: a final stretch of bursts (taken and refused) then 90 ms or more without a taken datagram on 1027
  give one entry each, with last_taken_us, read_us (the next read on 1027), first_us (the first taken datagram of
  the 40 ms before), lag_ms, refused (in that stretch) and host_delay_max_ms;
- datagrams on other ports, and a taken datagram 89 ms after the one before, do not end a trial;
- a new boot ends the trial before it; the gap entry's time and count are kept in gaps;
- no net-log.jsonl gives None.

  python3 tests/baseline/hp_last_check.py
"""
import json
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import testlist_run as tr  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:500],)))


def ent(t, d, port=1027, boot=1, **k):
    e = {"t_us": t, "dir": d, "radio_port": port, "boot": boot}
    e.update(k)
    return e


check("T-A3-81 listed on port 1027", tr.HP_LAST_TAKEN.get("T-A3-81") == 1027, tr.HP_LAST_TAKEN)
L = [
    # trial 1: steady packets, then the final keepalive bursts (2 taken + 1 refused, 2 taken, 1 taken)
    ent(1000000, "to_radio"), ent(1000100, "recv", left=0),
    ent(1001000, "to_radio", port=7251),
    ent(1089000, "to_radio", host_delay_us=1000), ent(1089100, "recv", left=0),       # 88 ms after: not an end
    ent(1100000, "to_radio", host_delay_us=89000), ent(1100000, "to_radio", host_delay_us=67000),
    ent(1100000, "dropped", reason="buffer full", host_delay_us=41000), ent(1100120, "recv", left=1452),
    ent(1115000, "to_radio", host_delay_us=90000), ent(1115000, "to_radio", host_delay_us=62000),
    ent(1126000, "to_radio", host_delay_us=90000), ent(1126150, "recv", left=0),
    ent(1150000, "to_radio", port=7251),                                               # other port: no effect
    {"t_us": 1500000, "dir": "gap", "dropped": 1234},
    # trial 2, 1 s later: one datagram alone; then a new boot with its own first datagram 50 ms later
    ent(2126000, "to_radio", host_delay_us=500), ent(2126300, "recv", left=0),
    ent(2176000, "to_radio", boot=2), ent(2176200, "recv", left=0, boot=2),
]
with tempfile.TemporaryDirectory() as td:
    with open(os.path.join(td, "net-log.jsonl"), "w") as f:
        for e in L:
            f.write(json.dumps(e) + "\n")
    r = tr.hp_last_taken(td, 1027)
    ends = r["ends"] if r else []
    check("three trial ends (two in boot 1, one in boot 2)", [(x["boot"], x["last_taken_us"]) for x in ends]
          == [(1, 1126000), (1, 2126000), (2, 2176000)], ends)
    a = ends[0] if ends else {}
    check("trial 1: read 1126150, first of the final 40 ms 1089000, lag 37 ms, refused 1, host delay max 90 ms",
          a.get("read_us") == 1126150 and a.get("first_us") == 1089000 and a.get("lag_ms") == 37.0
          and a.get("refused") == 1 and a.get("host_delay_max_ms") == 90.0, a)
    b = ends[1] if len(ends) > 1 else {}
    check("trial 2 alone: first = last, lag 0, refused 0, read 2126300",
          b.get("first_us") == 2126000 and b.get("lag_ms") == 0.0 and b.get("refused") == 0 and b.get("read_us") == 2126300, b)
    check("the gap entry kept", r and r["gaps"] == [{"t_us": 1500000, "dropped": 1234}], r and r["gaps"])
    check("port named", r and r["port"] == 1027)
with tempfile.TemporaryDirectory() as td:
    check("no net-log.jsonl: None", tr.hp_last_taken(td, 1027) is None)

print("hp_last_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
