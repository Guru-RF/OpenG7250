#!/usr/bin/env python3
"""Crash reports by pid (2026-11-29, before calibration run B: two lanes on one host), no emulator. Four fake macOS
crash reports (renode-<local time>.ips, a JSON header line and a body with "pid") in a temporary folder:
- ours: in the window, with a pid of this run's Renode -> counted;
- another lane's: in the window, another pid -> not counted, listed as "another process's crash";
- ours, but before the window -> not counted, not listed;
- in the window, with no pid -> counted as ours, named so.
testlist_run.crash_reports() must give exactly that; [] and "absent" for a missing folder (no report ever written for
the user); None and "not readable" for a folder it may not read.

  python3 tests/baseline/crash_pid_check.py
"""
import datetime
import json
import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "harness", "g7250emu"))
import testlist_run  # noqa: E402


def ips(folder, t, pid, tag):
    name = "renode-%s-%s.ips" % (datetime.datetime.fromtimestamp(t).strftime("%Y-%m-%d-%H%M%S"), tag)
    head = {"app_name": "renode", "bug_type": "309", "name": "renode", "incident_id": tag}
    body = {"procName": "renode", "parentProc": "Python"}
    if pid is not None:
        body["pid"] = pid
    with open(os.path.join(folder, name), "w") as f:
        f.write(json.dumps(head) + "\n" + json.dumps(body, indent=2) + "\n")
    return name


ok = True
with tempfile.TemporaryDirectory() as d:
    now = time.time()
    t0, t1 = now - 30, now
    ours = ips(d, now - 10, 4242, "ours")
    other = ips(d, now - 9, 5151, "other")
    old = ips(d, now - 3600, 4242, "old")
    nopid = ips(d, now - 8, None, "nopid")
    others = []
    got = testlist_run.crash_reports(t0, t1, pids={4242}, others=others, folder=d)
    want = sorted([ours, nopid + " (pid not readable: counted as ours)"])
    c1 = got == want
    c2 = [(x["report"], x["pid"]) for x in others] == [(other, 5151)] and "another process" in others[0]["note"]
    c3 = old not in json.dumps(got) and old not in json.dumps(others)
    testlist_run.CRASH_FOLDER_STATE.clear()
    c4 = testlist_run.crash_reports(t0, t1, pids={4242}, folder=os.path.join(d, "missing")) == [] \
        and testlist_run.CRASH_FOLDER_STATE.get("state") == "absent"
    locked = os.path.join(d, "locked")
    os.mkdir(locked)
    os.chmod(locked, 0)
    testlist_run.CRASH_FOLDER_STATE.clear()
    c5 = testlist_run.crash_reports(t0, t1, pids={4242}, folder=locked) is None \
        and testlist_run.CRASH_FOLDER_STATE.get("state") == "not readable"
    os.chmod(locked, 0o700)
    for name, c, detail in (("ours counted, the no-pid one counted as ours", c1, got),
                            ("another pid in the window: not counted, listed as another process's crash", c2, others),
                            ("a report before the window: neither", c3, old),
                            ("an absent folder: none ([]), named absent", c4, testlist_run.CRASH_FOLDER_STATE),
                            ("a folder that can't be read: None, named not readable", c5, "")):
        print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (detail,)))
        ok &= c
print("crash_pid_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
