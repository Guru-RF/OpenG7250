#!/usr/bin/env python3
"""lane/mklist.py adds the tests of EXTRA_MODULES that the bench registers but its catalogue lacks (2026-12-01, tb aef2105's
T-A3-E01 to -E09 and T-B10-E01 to -E05), no emulator. On a made-up bench package, holds when:
- each test a listed module registers and the list lacks is added as a soft emulator test (target emulator, scope
  v1.0, its docstring's first line as title, listed_by naming the module), in registry order;
- one the list has already (a catalogue row since) is not added twice; another module's test is not added;
- a module that registers no test stops the list, naming it; a module the bench lacks (older benches) adds nothing;
- EXTRA_MODULES names t_emu_a3 and t_emu_b10, and mklist calls add_extra on every list it builds.

  python3 tests/baseline/extra_tests_check.py
"""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(E, "lane"))
import mklist  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


CORE = '''REGISTRY = {}
def test(*ids, **k):
    def reg(fn):
        for i in ids:
            REGISTRY[i] = fn
        return fn
    return reg
'''
MOD_A = '''from .core import test
@test("T-X-E01")
def a(ctx):
    """First E test: a one-line claim.

    More text."""
@test("T-X-E02")
def b(ctx):
    """Second E test."""
'''
MOD_B = '''from .core import test
@test("T-Y-E01")
def c(ctx):
    """Third E test."""
'''
MOD_OTHER = '''from .core import test
@test("T-Z-01")
def d(ctx):
    """A catalogue test."""
'''
with tempfile.TemporaryDirectory() as w:
    pkg = os.path.join(w, "testbench")
    os.makedirs(pkg)
    open(os.path.join(pkg, "__init__.py"), "w").close()
    open(os.path.join(pkg, "core.py"), "w").write(CORE)
    open(os.path.join(pkg, "m_a.py"), "w").write(MOD_A)
    open(os.path.join(pkg, "m_b.py"), "w").write(MOD_B)
    open(os.path.join(pkg, "m_other.py"), "w").write(MOD_OTHER)
    open(os.path.join(pkg, "m_empty.py"), "w").write("from .core import test\n")
    open(os.path.join(pkg, "__main__.py"), "w").write("from . import m_a, m_b, m_other, m_empty  # noqa: F401\n")
    d = {"tests": [{"id": "T-Z-01", "target": "emulator"}, {"id": "T-X-E02", "target": "emulator", "title": "catalogue row"}]}
    added = mklist.add_extra(d, w, ("m_a", "m_b"))
    ids = [t["id"] for t in d["tests"]]
    check("the listed modules' missing tests are added, in registry order", added == ["T-X-E01", "T-Y-E01"], added)
    e1 = [t for t in d["tests"] if t["id"] == "T-X-E01"][0]
    check("as a soft emulator test: target emulator, scope v1.0, the docstring's first line, listed_by the module",
          e1.get("target") == "emulator" and e1.get("scope") == "v1.0" and e1.get("title") == "First E test: a one-line claim."
          and "m_a" in e1.get("listed_by", "") and not e1.get("needs"), e1)
    check("a test the list has already is not added twice (its catalogue entry kept)",
          ids.count("T-X-E02") == 1 and [t for t in d["tests"] if t["id"] == "T-X-E02"][0].get("title") == "catalogue row", ids)
    check("another module's test is not added", ids.count("T-Z-01") == 1, ids)
    try:
        mklist.add_extra({"tests": []}, w, ("m_a", "m_empty"))
        check("a module that registers no test stops the list", False)
    except SystemExit as ex:
        check("a module that registers no test stops the list, naming it", "m_empty" in str(ex), ex)
    d2 = {"tests": []}
    check("a module the bench lacks (a bench older than aef2105) adds nothing and does not stop",
          mklist.add_extra(d2, w, ("m_absent",)) == [] and d2["tests"] == [], d2)
check("EXTRA_MODULES names t_emu_a3 and t_emu_b10", mklist.EXTRA_MODULES == ("t_emu_a3", "t_emu_b10"), mklist.EXTRA_MODULES)
src = open(os.path.join(E, "lane", "mklist.py")).read()
check("mklist calls add_extra on every list it builds", "added = add_extra(d, tbdir)" in src)
print("extra_tests_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
