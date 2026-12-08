#!/usr/bin/env python3
"""Rows of another target with the emulator in also (2026-12-08), no emulator. Holds when:
- lane/mklist.py add_also copies a catalogue row's also onto a listed test of another target, marks the ones naming
  the emulator, and leaves emulator-target rows and rows without also as they are;
- testlist_run skips a host or needs-radio row only when its also does not name the emulator, and the needs check
  still applies to the others."""
import json
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "lane"))
import mklist  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print("%s %s%s" % ("ok  " if ok else "FAIL", name, "" if ok else " | %s" % (detail,)))
    fails += 0 if ok else 1


with tempfile.TemporaryDirectory() as tb:
    os.makedirs(os.path.join(tb, "catalogue"))
    cat = {"tests": [{"id": "A", "target": "host", "also": ["emulator"]},
                     {"id": "B", "target": "needs-radio", "also": ["host", "emulator"]},
                     {"id": "C", "target": "host", "also": ["needs-radio"]},
                     {"id": "D", "target": "emulator", "also": ["host"]},
                     {"id": "E", "target": "host"}]}
    json.dump(cat, open(os.path.join(tb, "catalogue", "catalogue.json"), "w"))
    d = {"tests": [{"id": x["id"], "target": x["target"]} for x in cat["tests"]]}
    marked = mklist.add_also(d, tb)
    got = {t["id"]: t.get("also") for t in d["tests"]}
    check("add_also marks the rows naming the emulator", marked == ["A", "B"], marked)
    check("and copies also onto every row of another target that has one, not onto emulator rows",
          got == {"A": ["emulator"], "B": ["host", "emulator"], "C": ["needs-radio"], "D": None, "E": None}, got)
    check("no catalogue: nothing marked", mklist.add_also({"tests": [{"id": "A", "target": "host"}]}, os.path.join(tb, "none")) == [])

src = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
check("testlist_run: host and needs-radio skipped only without the emulator in also",
      'also_emu = "emulator" in (t.get("also") or [])' in src and 'if t.get("target") == "host" and not also_emu:' in src
      and 'if t.get("target") == "needs-radio" and not also_emu:' in src)
check("testlist_run: the needs check comes after the target check",
      src.index('if t.get("target") == "needs-radio" and not also_emu:') < src.index('missing = [n for n in t.get("needs", []) if n not in offered]'))
print("also_rows_check: %s" % ("ok" if not fails else "FAIL"))
sys.exit(1 if fails else 0)
