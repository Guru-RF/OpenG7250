#!/usr/bin/env python3
"""ctrl.set present (2026-12-09, tb's T-A1-57 put-back): no emulator. Holds when:
- the fixture server offers ctrl.set and starts in state "present" (the boot's state);
- {state: "present"|"absent"|"silent"} each answer {ok: true} with no value and set the state, present also after
  absent and silent (the put-back);
- another state, no state, a state of another type or another argument answer ok false with
  "state must be present|absent|silent" and leave the state as it was;
- docs/FIXTURES.md's ctrl.set section names the three states and the refusal text.

  python3 tests/baseline/ctrl_set_check.py
"""
import os
import re
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True
REFUSAL = "state must be present|absent|silent"


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


check("ctrl.set offered", "ctrl.set" in benchnet.FixtureServer.OFFERED)
fs = benchnet.FixtureServer(lambda: None, lambda *a, **k: None)
try:
    check("the boot's state is present", fs.ctrl_state == "present", fs.ctrl_state)
    for st in ("absent", "silent", "present", "silent", "present"):
        r = fs.handle("ctrl.set", {"state": st})
        check("%s: ok true, no value" % st, r == {"ok": True}, r)
        check("%s: the state set" % st, fs.ctrl_state == st, fs.ctrl_state)
    fs.handle("ctrl.set", {"state": "absent"})
    for args, what in (({"state": "connected"}, "another state"), ({}, "no state"), ({"state": 1}, "a number"),
                       ({"state": None}, "null"), ({"state": "present", "at": 1}, "another argument")):
        r = fs.handle("ctrl.set", args)
        check("%s: refused with the text" % what, r == {"ok": False, "error": REFUSAL}, r)
        check("%s: the state kept" % what, fs.ctrl_state == "absent", fs.ctrl_state)
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

doc = open("docs/FIXTURES.md").read()
m = re.search(r"^## `ctrl\.set`\s*$(.*?)^## ", doc, re.M | re.S)
sec = m.group(1) if m else ""
check("FIXTURES.md: the ctrl.set section names present, absent and silent",
      all('"%s"' % s in sec for s in ("present", "absent", "silent")), sec[:300])
check("FIXTURES.md: the refusal text", REFUSAL in sec, sec[:300])

print("ctrl_set_check:", "PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
