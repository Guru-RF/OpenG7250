#!/usr/bin/env python3
"""Fixture calls over SLOW_CALL_S are recorded (with a power cycle's parts and slow agent requests), others
not; a call that is not answered yet shows too. No emulator: a fixture server with a stand-in agent."""
import json
import os
import socket
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "harness", "g7250emu"))
import benchnet  # noqa: E402

benchnet.SLOW_CALL_S, benchnet.SLOW_ASK_S = 0.4, 0.2
hold = threading.Event()


def emulator(conn):
    for line in conn.makefile("r"):
        time.sleep(0.3 if line.startswith("slow") else 0.0)
        conn.sendall(b"ok\n")


def cycle():
    ag.ask("slow request")
    time.sleep(0.3)
    return {"before_quit_s": 0.0, "quit_s": 0.1, "start_s": 0.5}


class Srv(benchnet.FixtureServer):
    def handle(self, op, args):
        if op == "held":
            hold.wait(10)
            return {"ok": True}
        if op == "time.advance":               # a stand-in advance: blocks over SLOW_CALL_S, as a real one does
            time.sleep(0.8)
            return {"ok": True, "value": {"t_us": 0}}
        if op == "time.wait":                  # a stand-in wait: takes sleep_s of wall time; fail true answers an error
            time.sleep(float(args.get("sleep_s", 0)))
            return {"ok": False, "error": "stand-in"} if args.get("fail") else {"ok": True, "value": {"t_us": 0}}
        return super().handle(op, args)


ag = benchnet.Agent(os.environ.get("TMPDIR", "."))
mine = socket.create_connection(("127.0.0.1", ag.port))
threading.Thread(target=emulator, args=(mine,), daemon=True).start()
t0 = time.time()
while ag.conn is None and time.time() - t0 < 5:
    time.sleep(0.01)
srv = Srv(lambda: ag, cycle)


def call(op, wait=5, args=None):
    s = socket.create_connection(("127.0.0.1", srv.port), timeout=wait)
    f = s.makefile("rw")
    f.write(json.dumps({"op": op, "args": args or {}}) + "\n")
    f.flush()
    return json.loads(f.readline())


fails = []


def check(name, ok, detail=""):
    print("  %s %s %s" % ("ok  " if ok else "FAIL", name, "" if ok else detail))
    if not ok:
        fails.append(name)


t1 = time.time()
call("no.such.op")
check("a fast call is not recorded", srv.slow_since(t1) == [], str(srv.slow_calls))
call("power.cycle")
v = srv.slow_since(t1)
check("a slow power cycle is recorded with its parts and the load", len(v) == 1 and v[0]["op"] == "power.cycle" and v[0]["wait_s"] >= 0.5
      and v[0].get("parts", {}).get("start_s") == 0.5 and "load_1min" in v[0], str(v))
check("the slow agent request inside it is named", len(v) == 1 and [a["request"] for a in v[0]["agent_requests_over_1s"]] == ["slow request"], str(v))
t2 = time.time()
threading.Thread(target=call, args=("held", 10), daemon=True).start()
time.sleep(0.8)
w = srv.slow_since(t2)
check("a call not answered yet shows", len(w) == 1 and w[0].get("not_answered") and w[0]["op"] == "held", str(w))
hold.set()
time.sleep(0.3)
w = srv.slow_since(t2)
check("the same call once answered shows once, as answered", len(w) == 1 and not w[0].get("not_answered"), str(w))
check("a call before the test is not in its list", all(x["t_wall"] >= t2 for x in srv.slow_since(t2)))
# time.advance blocks by design (2026-12-02): its limit is the bench's wall timeout for it, the advance plus 60 s and
# at least 120 s, so a normal advance is not noted (it made every T-A1-04 carry "fixture call over 10 s")
check("slow_limit: time.advance 2 s gets 120 s, 100 s gets 160 s, other calls SLOW_CALL_S",
      benchnet.slow_limit("time.advance", {"us": 2_000_000}) == 120.0 and benchnet.slow_limit("time.advance", {"us": 100_000_000}) == 160.0
      and benchnet.slow_limit("power.cycle", {}) == benchnet.SLOW_CALL_S and benchnet.slow_limit("time.advance", {"us": "x"}) == 120.0)
t3 = time.time()
near = lambda a, b: abs(a - b) < 1e-9  # noqa: E731
check("slow_limit: time.wait 10 s gets SLOW_CALL_S + 15 s with no ratio, + 60 s at ratio 0.25, + 150 s at ratio 0.05 "
      "(the 0.1 floor); a bad us SLOW_CALL_S (2026-12-20)",
      near(benchnet.slow_limit("time.wait", {"us": 10_000_000}), benchnet.SLOW_CALL_S + 15.0)
      and near(benchnet.slow_limit("time.wait", {"us": 10_000_000}, 0.25), benchnet.SLOW_CALL_S + 60.0)
      and near(benchnet.slow_limit("time.wait", {"us": 10_000_000}, 0.05), benchnet.SLOW_CALL_S + 150.0)
      and benchnet.slow_limit("time.wait", {"us": "x"}, 0.25) == benchnet.SLOW_CALL_S
      and benchnet.slow_limit("time.wait", {"us": -5}) == benchnet.SLOW_CALL_S
      and benchnet.slow_limit("power.cycle", {}, 0.25) == benchnet.SLOW_CALL_S)
check("wait_ratio_median: None with none, the median of the last 20, at least 0.1",
      benchnet.wait_ratio_median([]) is None
      and near(benchnet.wait_ratio_median([9.0] * 5 + [0.2] * 20), 0.2)
      and near(benchnet.wait_ratio_median([0.2, 0.3, 0.4]), 0.3)
      and near(benchnet.wait_ratio_median([0.01, 0.02]), 0.1))
# the row's own ratio, live (SLOW_CALL_S 0.4 here): a 0.2 s wait taking 0.5 s (no ratio yet: limit 0.7 s) is not
# noted and gives 0.4; one taking 0.9 s (limit 0.4 + 0.3 / 0.4 = 1.15 s) is not noted and gives 0.222; one taking
# 2.0 s (limit 0.4 + 0.3 / 0.311 = 1.36 s) is noted with its limit and ratio; short and failed waits give no ratio
tw = time.time()
srv.row_t0 = tw
call("time.wait", args={"us": 50_000, "sleep_s": 0.05})
call("time.wait", args={"us": 200_000, "sleep_s": 0.05, "fail": True})
check("a wait under 100 ms and a failed wait give no ratio", srv.wait_ratio() is None, str(srv.wait_ratios))
call("time.wait", args={"us": 200_000, "sleep_s": 0.5})
r1 = srv.wait_ratio()
check("an answered 0.2 s wait of about 0.5 s gives about 0.4 and is not noted",
      r1 is not None and 0.3 < r1 <= 0.4 and srv.slow_since(tw) == [], "%s %s" % (r1, srv.slow_since(tw)))
call("time.wait", args={"us": 200_000, "sleep_s": 0.9})
check("a 0.9 s wait inside its row-scaled limit is not noted", srv.slow_since(tw) == [], str(srv.slow_since(tw)))
call("time.wait", args={"us": 200_000, "sleep_s": 2.0})
v = srv.slow_since(tw)
check("a 2.0 s wait over its row-scaled limit is noted with limit_s and ratio",
      len(v) == 1 and v[0]["op"] == "time.wait" and 1.1 < v[0].get("limit_s", 0) < 1.6 and 0.2 < (v[0].get("ratio") or 0) < 0.4, str(v))
srv.row_t0 = time.time()
check("a new row starts without a ratio (an earlier row's do not count)", srv.wait_ratio() is None, str(srv.wait_ratios))
t3 = time.time()
call("time.advance", args={"us": 2_000_000})
check("a time.advance over SLOW_CALL_S but inside its own limit is not noted", srv.slow_since(t3) == [], str(srv.slow_since(t3)))
t4 = time.time()
threading.Thread(target=call, args=("time.advance", 5, {"us": 2_000_000}), daemon=True).start()
time.sleep(0.5)
check("nor while it is still running", srv.slow_since(t4) == [], str(srv.slow_since(t4)))
time.sleep(0.6)
sys.exit(1 if fails else 0)
