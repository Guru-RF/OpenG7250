#!/usr/bin/env python3
"""sock.log reads in the fixture log (2026-12-07, tb for the B2 rows): after the runner self-check, the run's
fixture-log.jsonl holds every sock.log read and stop (T-EMU-74's) with its whole answer: one record per such call,
the WRITE entries (reg, value) and each OPEN's rxbuf and txbuf as the bench read them.

  python3 tests/baseline/sock_read_check.py [run dir, default .private/product-runs/smoke-runner]
"""
import json
import os
import sys

d = sys.argv[1] if len(sys.argv) > 1 else os.path.join(".private", "product-runs", "smoke-runner")
fx = []
for root, _, files in os.walk(d):          # one folder per test, or one per list (boot per-list: "list")
    if "fixture-log.jsonl" in files:
        fx += [json.loads(x) for x in open(os.path.join(root, "fixture-log.jsonl")) if x.strip()]
calls = [x for x in fx if x.get("op") == "call" and x.get("of") == "sock.log"]
recs = [x for x in fx if x.get("op") == "sock.log"]
reads = [x for x in recs if (x.get("args") or {}).get("action") in ("read", "stop")]
ents = [e for x in reads if (x.get("answer") or {}).get("ok") for e in ((x["answer"].get("value") or {}).get("entries") or [])]
writes = [e for e in ents if e.get("action") == "WRITE"]
opens = [e for e in ents if e.get("action") == "OPEN"]
checks = [
    ("sock.log was called and logged (T-EMU-74)", bool(calls)),
    ("records only for read and stop, none for a start, fewer than the sock.log calls (the starts)",
     bool(reads) and len(recs) == len(reads) and len(reads) < len(calls)),
    ("each record has the call's args and its whole answer", all("answer" in x and isinstance(x.get("boot"), int) for x in reads)),
    ("WRITE entries with reg and value", bool(writes) and all("reg" in e and "value" in e for e in writes)),
    ("OPEN entries with rxbuf and txbuf", bool(opens) and all("rxbuf" in e and "txbuf" in e for e in opens)),
]
ok = all(c for _, c in checks)
for name, c in checks:
    print("  %s %s" % ("ok  " if c else "FAIL", name))
print("  %d sock.log calls, %d records, %d entries (%d WRITE, %d OPEN)" % (len(calls), len(reads), len(ents), len(writes), len(opens)))
print("sock read check: %s" % ("ALL PASS" if ok else "FAILURES"))
sys.exit(0 if ok else 1)
