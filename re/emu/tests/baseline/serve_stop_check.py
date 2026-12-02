#!/usr/bin/env python3
"""lane/serve.sh stop and the serve bench's stop record (2026-12-02), no emulator. Holds when:
- stop with no instance (no pid file) says "not running", exits 1 and writes no stop file;
- stop with a pid file whose process is alive but not this instance's serve.sh (a stale pid, reused) says the same;
- stop on a live instance (a process whose command reads "serve.sh start") writes the stop file with the time, the
  user, the rgate job, the caller and the reason given, says "stop asked (<why>)" and exits 0;
- the serve bench, finding that stop file, ends its hold with "stopped by the stop file (at ...; ... why <why>)", and
  with "(no record of who asked)" for an empty one.
On 2026-12-02 an instance for ctl stopped at 14:15 by a stop file nobody could trace, and a later stop read a stale
pid as running. The name used here is unique and its folder is removed at the end.

  python3 tests/baseline/serve_stop_check.py
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


NAME = "check-stop-%d" % os.getpid()
D = os.path.join(E, ".private", "serve", NAME)


def stop(why=None):
    a = ["bash", "lane/serve.sh", "stop", NAME] + ([why] if why else [])
    r = subprocess.run(a, capture_output=True, text=True)
    return r.returncode, (r.stdout + r.stderr).strip()


procs = []
try:
    os.makedirs(D, exist_ok=True)
    rc, out = stop()
    check("no instance: not running, exit 1, no stop file", rc == 1 and "not running" in out and not os.path.exists(os.path.join(D, "stop")), out)
    p = subprocess.Popen(["sleep", "60"]); procs.append(p)
    open(os.path.join(D, "pid"), "w").write("%d\n" % p.pid)
    rc, out = stop()
    check("a stale pid (a live process that is not serve.sh): not running, exit 1, no stop file",
          rc == 1 and "not running" in out and not os.path.exists(os.path.join(D, "stop")), out)
    q = subprocess.Popen(["bash", "-c", 'exec -a "serve.sh start fw-x %s 1" sleep 60' % NAME]); procs.append(q)
    time.sleep(0.5)
    open(os.path.join(D, "pid"), "w").write("%d\n" % q.pid)
    rc, out = stop("ctl reported done")
    rec = open(os.path.join(D, "stop")).read() if os.path.exists(os.path.join(D, "stop")) else ""
    check("a live instance: stop asked (why), exit 0", rc == 0 and "stop asked (ctl reported done)" in out, out)
    check("the stop file records the time, the user, the rgate job, the caller and the reason",
          all(k in rec for k in ("at ", "user ", "rgate_job ", "caller ", "why ctl reported done")), rec)
    sys.path.insert(0, os.path.join(E, "tests", "servebench"))
    import testbench.__main__ as sb  # noqa: E402
    with tempfile.TemporaryDirectory() as w:
        ep = os.path.join(w, "endpoint.json")
        json.dump({"radio": {"ip": "169.254.109.173", "netmask": "255.255.0.0", "connect": {}}, "broadcast": {}, "hosts": []}, open(ep, "w"))
        os.environ["G7250_SERVE_DIR"] = D
        os.environ["G7250_SERVE_HOURS"] = "0.01"
        st, why = sb.serve(ep)
        check("the serve bench names the record: stopped by the stop file (at ...; ... why ...)",
              st == "pass" and "stopped by the stop file (at " in why and "why ctl reported done" in why, why)
        open(os.path.join(D, "stop"), "w").close()
        st, why = sb.serve(ep)
        check("an empty stop file: (no record of who asked)", "no record of who asked" in why, why)
finally:
    for p in procs:
        p.kill()
    shutil.rmtree(D, ignore_errors=True)
print("serve_stop_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
