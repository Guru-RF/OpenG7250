#!/usr/bin/env python3
"""The cpu.fault stub memory only for a test that needs cpu.fault (2026-12-01), no emulator. Holds when:
- product_run's boot script maps the stub memory (faultstub at 0x0FFF0000) with fault_stub true and not without it;
- testlist_run gives a test's boot the stub from the test's need cpu.fault (a per-list boot: from any of its tests),
  and its endpoint lists cpu.fault only then;
- the fixture server without the stub answers an arming cpu.fault ok false, not carried out, naming the need, and
  its net.endpoint lists no cpu.fault; with the stub the arming call goes on to the agent as before;
- lane/mklist.py adds the need cpu.fault to the tests of CPU_FAULT_TESTS only, keeps a declared one, and stops when
  the bench declares it for a test outside the list.

  python3 tests/baseline/fault_stub_check.py
"""
import os
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
sys.path.insert(0, os.path.join(E, "lane"))
import benchnet  # noqa: E402
import product_run  # noqa: E402
import mklist  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


with tempfile.TemporaryDirectory() as w:
    elf = os.path.join(w, "g7250.elf")
    open(elf, "wb").close()
    scripts = {}
    for fs in (False, True):
        out = os.path.join(w, "out-%s" % fs)
        os.makedirs(out)
        scripts[fs] = product_run.build_product_resc(elf, out, os.path.join(out, "console.txt"), os.path.join(out, "r.log"),
                                                     10001, 10002, fault_stub=fs)
    has = lambda s: "faultstub: Memory.MappedMemory @ sysbus 0x0FFF0000" in s
    check("without the need: the boot script maps no stub memory", not has(scripts[False]))
    check("with it: the boot script maps the stub memory at 0x0FFF0000", has(scripts[True]))
    a = [l for l in scripts[False].split("\n")]
    b = [l.replace("out-True", "out-False") for l in scripts[True].split("\n") if "faultstub:" not in l]
    check("the two scripts differ in nothing else (the output folder aside)", a == b,
          [x for x in b if x not in a][:3] + [x for x in a if x not in b][:3])

src = open(os.path.join(E, "harness", "g7250emu", "testlist_run.py")).read()
# since 2026-12-22 (03ec8bdf): cpu.stall shares the stub; the offer of either follows the test's own need, also in a
# per-list boot (the stub then mapped when any test of the list needs either)
check("testlist_run: a test's boot gets the stub from its need cpu.fault or cpu.stall (per list: any test)",
      'stub_ops = ("cpu.fault", "cpu.stall")' in src and 'fault_stub=stub' in src and "if per_list" in src)
check("testlist_run: its endpoint lists cpu.fault and cpu.stall only for a test that needs it",
      'f not in ("cpu.fault", "cpu.stall")' in src and 'or f in getattr(bt, "stub_needs", ())' in src)


class Agent:
    def __init__(self):
        self.asked = []

    def ask(self, q, **k):
        self.asked.append(q)
        return "err stub agent"


ag = Agent()
fsv = benchnet.FixtureServer(lambda: ag, lambda *a, **k: None)
fsv.fault_stub = False
r = fsv.handle("cpu.fault", {"in_us": 1000, "mode": "thread"})
check("no stub: an arming cpu.fault answers ok false, not carried out, naming the need",
      r.get("ok") is False and r.get("carried_out") is False and "needs cpu.fault" in r.get("error", "") and not ag.asked, r)
fsv.fault_stub = True
r = fsv.handle("cpu.fault", {"in_us": 1000, "mode": "thread"})
check("with the stub: the arming call goes on to the agent as before", bool(ag.asked) and "not offered" not in str(r), (ag.asked, r))


class Br:
    def endpoint(self, port, fixtures):
        return {"fixtures": list(fixtures)}


fsv.bridge_getter = lambda: Br()
for stub in (False, True):
    fsv.fault_stub = stub
    try:
        r = fsv.handle("net.endpoint", {})
        fx = (r.get("value") or {}).get("fixtures", [])
        check("net.endpoint lists cpu.fault %s" % ("with the stub" if stub else "not without the stub"),
              ("cpu.fault" in fx) == stub, r)
    except Exception as ex:  # noqa: BLE001
        check("net.endpoint answers", False, ex)

d = {"tests": [{"id": "T-A3-62"}, {"id": "T-A1-01", "needs": ["power.cycle"]}]}
mklist.mark_cpu_fault(d)
check("mklist adds cpu.fault to T-A3-62 only",
      d["tests"][0].get("needs") == ["cpu.fault"] and d["tests"][1]["needs"] == ["power.cycle"], d)
d = {"tests": [{"id": "T-A3-62", "needs": ["cpu.fault"]}]}
mklist.mark_cpu_fault(d)
check("a need the bench declares already is kept once", d["tests"][0]["needs"] == ["cpu.fault"], d)
try:
    mklist.mark_cpu_fault({"tests": [{"id": "T-A9-99", "needs": ["cpu.fault"]}]})
    check("the bench declaring cpu.fault outside CPU_FAULT_TESTS stops the list", False)
except SystemExit as ex:
    check("the bench declaring cpu.fault outside CPU_FAULT_TESTS stops the list", "T-A9-99" in str(ex), ex)
print("fault_stub_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
