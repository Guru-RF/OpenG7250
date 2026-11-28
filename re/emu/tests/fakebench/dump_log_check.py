"""flash.dump calls in the fixture log (2026-11-28, after r7ef1fdd's smoke 2): dump_log_check.py <test folder>.
T-EMU-28 dumps the sector in 32 KiB chunks after each case; every call must be in fixture-log.jsonl with address,
len, ok and the length given (or the error), and no data. Exactly one call fails: the planned one at 0x08100000
(case 6, past the bank's end). Exit 0 when that holds."""
import json
import os
import sys

d = sys.argv[1]
fx = [json.loads(x) for x in open(os.path.join(d, "fixture-log.jsonl")) if x.strip()]
dumps = [x for x in fx if x["op"] == "flash.dump"]
bad = [x for x in dumps if not x["answer"]["ok"]]
good = [x for x in dumps if x["answer"]["ok"]]
ok = (len(dumps) >= 20
      and all(x["answer"].get("len") == x["args"]["len"] == 32768 and "hex" not in json.dumps(x) for x in good)
      and len(bad) == 1 and bad[0]["args"]["address"] == 0x08100000 and "within the bank" in (bad[0]["answer"].get("error") or ""))
print("%s: %d flash.dump calls logged, %d given in full, failed: %s" % (
    "ok" if ok else "FAIL", len(dumps), len(good), [(hex(x["args"]["address"]), x["answer"].get("error")) for x in bad]))
sys.exit(0 if ok else 1)
