#!/usr/bin/env python3
"""emulator.measurement_build (2026-12-08, tb and fw), no emulator. Holds when benchnet.measurement_build is true only
for an image folder whose BUILD.txt has the exact line "measurement_build: true", and the endpoint names it then."""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

fails = 0


def check(name, ok, detail=""):
    global fails
    print("%s %s%s" % ("ok  " if ok else "FAIL", name, "" if ok else " | %s" % (detail,)))
    fails += 0 if ok else 1


with tempfile.TemporaryDirectory() as d:
    cases = {"none": None, "release": "rev: abc\nprofile: release\n", "marker": "rev: abc\nmeasurement_build: true\n",
             "crlf": "measurement_build: true\r\n", "false": "measurement_build: false\n", "spaced": " measurement_build: true\n"}
    got = {}
    for k, text in cases.items():
        f = os.path.join(d, k)
        os.makedirs(f)
        if text is not None:
            open(os.path.join(f, "BUILD.txt"), "w", newline="").write(text)
        got[k] = benchnet.measurement_build(f)
    check("true only with the exact line (CRLF taken), false without BUILD.txt, for a release, for false or a leading space",
          got == {"none": False, "release": False, "marker": True, "crlf": True, "false": False, "spaced": False}, got)
src = open(os.path.join(E, "harness", "g7250emu", "benchnet.py")).read()
check("the endpoint names emulator.measurement_build only when set",
      'if getattr(self, "measurement_build", False):' in src and '["measurement_build"] = True' in src)
src = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
check("testlist_run sets it from the image folder", "self.bridge.measurement_build = benchnet.measurement_build(self.fixtures.image_dir)" in src)
print("measurement_build_check: %s" % ("ok" if not fails else "FAIL"))
sys.exit(1 if fails else 0)
