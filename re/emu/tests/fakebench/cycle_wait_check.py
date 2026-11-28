"""cycle_wait_check.py <test folder>: the bench requests around the runner's power cycles (2026-11-28, after
calibration run A). Holds when:
- every 'cycle_wait' entry of fixture-log.jsonl has ended (the cycle was over within its limit);
- no flash.dump answered 'not ready';
- every bench request is in the log as a 'call' entry, and every error answer has carried_out false or "unknown";
- the endpoint names carried_out under fixture_error_fields.
Prints the counts; exit 0 when that holds."""
import json
import os
import sys

d = sys.argv[1]
fx = [json.loads(x) for x in open(os.path.join(d, "fixture-log.jsonl")) if x.strip()]
w = [x for x in fx if x["op"] == "cycle_wait"]
late = [x for x in w if not x.get("ended")]
nr = [x for x in fx if x["op"] == "flash.dump" and "not ready" in str((x.get("answer") or {}).get("error"))]
calls = [x for x in fx if x["op"] == "call"]
errs = [x for x in calls if not x["ok"]]
nofield = [x for x in errs if x.get("carried_out") not in (False, "unknown")]
dumps_logged = sum(1 for x in fx if x["op"] == "flash.dump")
dump_calls = sum(1 for x in calls if x["of"] == "flash.dump")
ep = json.load(open(os.path.join(d, "endpoint.json"))) if os.path.isfile(os.path.join(d, "endpoint.json")) else {}
named = set((ep.get("fixture_error_fields") or {}).get("carried_out", {})) == {"false", "unknown"}
ok = not late and not nr and calls and not nofield and dump_calls == dumps_logged and named
print("%s: %d requests waited for a power cycle (longest %.2f s, %s), %d not ended, %d dumps 'not ready'; "
      "%d calls logged, %d errors (%d carried_out false, %d unknown, %d without the field); endpoint names it: %s" % (
          "ok" if ok else "FAIL", len(w), max([x["wait_s"] for x in w] or [0]), sorted({x["of"] for x in w}), len(late), len(nr),
          len(calls), len(errs), sum(1 for x in errs if x.get("carried_out") is False),
          sum(1 for x in errs if x.get("carried_out") == "unknown"), len(nofield), named))
sys.exit(0 if ok else 1)
