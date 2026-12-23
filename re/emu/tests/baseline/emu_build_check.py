#!/usr/bin/env python3
"""lane/mklist.py --emu-build and the runner's note (2026-12-10, the coordinator; spec Annex P "Emulator test builds"),
no emulator. Holds when:
- a folder whose BUILD.txt has the exact line emu_keys_build: true (or emu_ddc0_build: true) gives the marker's name,
  leaves out every package parameter whose file is absent and keeps those present;
- a folder without such a line (a release folder, a measurement build, no BUILD.txt) stops with SystemExit, naming
  "never for a count", and P is unchanged;
- (2026-12-23, the coordinator: B5 beside the count; spec 0109) a measurement build (measurement_build: true) is listed
  only with uncounted (lane/mklist.py --uncounted: a trial part, never joined into a count line): the marker's name,
  the absent package parameters left out; and the runner carries the list's "uncounted" into result.json;
- the runner's emu_build_reason puts "no packages: emulator test build (Annex P)" in front of a reason naming a
  package parameter, once, and leaves other reasons, and runs without emu_build, unchanged.

  python3 tests/baseline/emu_build_check.py
"""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "lane"))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import mklist  # noqa: E402
import testlist_run as tr  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


def params():
    P = {"package_slot_a": "g7250-x-slot-a.g7pk", "package_slot_b": "g7250-x-slot-b.g7pk"}
    for k in ("hw", "kind", "entry"):
        for s in "ab":
            P["package_bad_%s_%s" % (k, s)] = "g7250-test-bad-%s-%s.pkg" % (k, s)
    return P


with tempfile.TemporaryDirectory() as d:
    for kind in ("emu_keys_build", "emu_ddc0_build"):
        open(os.path.join(d, "BUILD.txt"), "w").write("G7250 EMULATOR images\n%s: true\nrevision: x\n" % kind)
        open(os.path.join(d, "g7250-test-bad-hw-a.pkg"), "w").write("x")
        P = params()
        absent, k = mklist.emu_build_params(d, P)
        check("%s: the marker named, 7 absent left out, the present one kept" % kind,
              k == kind and len(absent) == 7 and "package_bad_hw_a" not in absent and set(P) == {"package_bad_hw_a"},
              (k, absent, P))
    for what, text in (("a release folder", "revision: x\nrepro: yes\n"), ("a measurement build", "measurement_build: true\n"),
                       ("a marker not on its own line", "x emu_keys_build: true\n"), ("no BUILD.txt", None)):
        bt = os.path.join(d, "BUILD.txt")
        if text is None:
            os.remove(bt)
        else:
            open(bt, "w").write(text)
        P = params()
        try:
            mklist.emu_build_params(d, P)
            check("%s: refused" % what, False, "no SystemExit")
        except SystemExit as x:
            check("%s: refused, never for a count, P unchanged" % what, "never for a count" in str(x) and P == params(), str(x))

    open(os.path.join(d, "BUILD.txt"), "w").write("G7250 measurement image\nmeasurement_build: true\nrevision: x\n")
    P = params()
    absent, k = mklist.emu_build_params(d, P, uncounted=True)
    check("a measurement build with uncounted (a trial part): listed, its marker named, absent packages left out",
          k == "measurement_build" and len(absent) == 7 and set(P) == {"package_bad_hw_a"}, (k, absent, P))
    P = params()
    try:
        mklist.emu_build_params(d, P)
        check("a measurement build without uncounted: refused for the count", False, "no SystemExit")
    except SystemExit as x:
        check("a measurement build without uncounted: refused for the count (never for a count), P unchanged",
              "never for a count" in str(x) and "--uncounted" in str(x) and P == params(), str(x))
src = open(os.path.join(E, "lane", "mklist.py")).read()
check("mklist marks an --uncounted list (uncounted true, also in emu_build)",
      'd["uncounted"] = True' in src and 'd["emu_build"]["uncounted"] = True' in src)
rsrc = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
check("the runner carries the list's uncounted into result.json", '**({"uncounted": True} if spec.get("uncounted") else {})' in rsrc)

spec = {"emu_build": {"note": mklist.EMU_BUILD_NOTE, "packages_absent": ["package_slot_a"]}}
e = {"status": "skip", "reason": "the cases built from real packages need params.package_slot_a and _b"}
tr.emu_build_reason(spec, e)
check("a reason naming a package parameter gets the note in front",
      e["reason"] == "no packages: emulator test build (Annex P); the cases built from real packages need params.package_slot_a and _b", e)
tr.emu_build_reason(spec, e)
check("only once", e["reason"].count("no packages") == 1, e)
e = {"status": "fail", "reason": "something else"}
tr.emu_build_reason(spec, e)
check("another reason unchanged", e["reason"] == "something else", e)
e = {"status": "skip", "reason": "needs params.package_bad_hw_a"}
tr.emu_build_reason({}, e)
check("a run without emu_build unchanged", e["reason"] == "needs params.package_bad_hw_a", e)
print("emu_build_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
