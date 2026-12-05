#!/usr/bin/env python3
"""The fixture server keeps taking connections after a transient accept() error (2026-12-02), no emulator. Holds when:
- accept_fatal ends a loop only when it is stopping or its socket is gone (EBADF, EINVAL, ENOTSOCK), not on
  ECONNABORTED, EMFILE or EINTR;
- a FixtureServer whose accept() raises ECONNABORTED once still answers the next fixture call on a new connection
  (each bench call opens one), and the error is in its fixture log as an accept_error record;
- 32 connections at the same moment are all answered (the listen backlog, 2026-12-05).
Until then any OSError from accept() ended the loop; the listener stayed open with nobody taking connections, and every
later call of the test was reset at once (the fourth trial's T-B10-L11, "ConnectionResetError ... after 0.0 s wall").

  python3 tests/baseline/accept_check.py
"""
import errno
import json
import os
import socket
import sys
import time

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


mk = lambda n: OSError(n, os.strerror(n))
check("accept_fatal: ECONNABORTED, EMFILE and EINTR go on",
      not any(benchnet.accept_fatal(mk(n), False) for n in (errno.ECONNABORTED, errno.EMFILE, errno.EINTR)))
check("accept_fatal: EBADF, EINVAL and ENOTSOCK end the loop",
      all(benchnet.accept_fatal(mk(n), False) for n in (errno.EBADF, errno.EINVAL, errno.ENOTSOCK)))
check("accept_fatal: a stopping server ends the loop on any error", benchnet.accept_fatal(mk(errno.ECONNABORTED), True))


class Flaky:
    """The server's socket, whose accept() raises ECONNABORTED once."""
    def __init__(self, real):
        self.real, self.done = real, False

    def accept(self):
        if not self.done:
            self.done = True
            raise ConnectionAbortedError(errno.ECONNABORTED, "Software caused connection abort")
        return self.real.accept()

    def __getattr__(self, n):
        return getattr(self.real, n)


fsv = benchnet.FixtureServer(lambda: None, lambda *a, **k: None)
fsv.srv = Flaky(fsv.srv)
time.sleep(1.2)                    # the loop's next accept() raises once, then takes connections again


def call(op, args):
    with socket.create_connection(("127.0.0.1", fsv.port), timeout=5) as s:
        s.sendall((json.dumps({"op": op, "args": args}) + "\n").encode())
        return json.loads(s.makefile().readline())


try:
    r = call("link.set", {"speed": 7})
    check("after the transient error the next call on a new connection is answered", r.get("ok") is False and "speed" in r.get("error", ""), r)
    r2 = call("link.set", {"speed": 9})
    check("and the one after it", r2.get("ok") is False, r2)
except OSError as ex:
    check("after the transient error the next call on a new connection is answered", False, ex)
# many connections at once (2026-12-05): with a listen backlog of 1, macOS reset every connection that arrived before
# accept() took the one before it; 32 at the same moment must all be answered
import threading  # noqa: E402
answers, errors = [], []


def one():
    try:
        answers.append(call("link.set", {"speed": 7}))
    except OSError as ex:
        errors.append(repr(ex))


ts = [threading.Thread(target=one) for _ in range(32)]
for t in ts:
    t.start()
for t in ts:
    t.join(10)
check("32 connections at the same moment are all answered (none reset)", len(answers) == 32 and not errors,
      "%d answered, errors %s" % (len(answers), errors[:3]))
check("the listen backlog is LISTEN_BACKLOG (128)", benchnet.LISTEN_BACKLOG == 128)
rec = [x for x in fsv.fx_records if x.get("op") == "accept_error"]
check("the accept error is in the fixture log", len(rec) == 1 and rec[0].get("errno") == errno.ECONNABORTED, rec)
fsv.stop = True
print("accept_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
