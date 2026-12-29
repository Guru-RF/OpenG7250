#!/usr/bin/env python3
"""cw.log (2026-12-15, fw-m3's CW element word in the emu-keys build, fw/v2-m3 685de7c1). Holds when:
- the fixture server offers cw.log (after key.log) and passes start, read (from) and stop to the agent as
  "cwlog <action> <from>"; another action is refused;
- in Renode (the PWR model and the bench agent, the processor halted; skipped without the pinned Renode): with cw.log
  started, 32-bit stores to the CW element word (PWR offset 0x3F4) come back as entries in order: 0x85123456 as
  mark 1, n 5, fw_us 0x123456; 0x05123ABC as mark 0, n 5, fw_us 0x123ABC; 0xFF000001 as mark 1, n 127; a store
  before start is not logged; read from 1 gives the second entry first; after stop a store is not logged; the word
  still reads 0;
- 2026-12-29 (sensor.set while_keyed for a keyer-fed key): the RF-on gate follows the last stored element word, from
  any store (cw.log running or not); a re-latch with the key bit still set keeps it; a new key (bit 7 rising) is not
  keyer-fed until its first store.
m1_smoke step [2zza].

  python3 tests/baseline/cw_log_check.py
"""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402

ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


off = benchnet.FixtureServer.OFFERED
check("cw.log offered, right after key.log", "cw.log" in off and off.index("cw.log") == off.index("key.log") + 1, off)


class FakeAgent:
    def __init__(self):
        self.sent = []

    def ask(self, cmd, timeout=None, internal=False):
        self.sent.append(cmd)
        return 'ok {"t_us": 5}'


fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None, lambda: None)
r1 = fs.handle("cw.log", {"action": "start"})
r2 = fs.handle("cw.log", {"action": "read", "from": 3})
r3 = fs.handle("cw.log", {"action": "stop"})
r4 = fs.handle("cw.log", {"action": "flush"})
check("start, read from 3 and stop pass 'cwlog start 0', 'cwlog read 3', 'cwlog stop 0' to the agent",
      fa.sent == ["cwlog start 0", "cwlog read 3", "cwlog stop 0"] and r1.get("ok"), (fa.sent, r1))
check("another action is refused and sends nothing", not r4.get("ok") and len(fa.sent) == 3, r4)
fs.close() if hasattr(fs, "close") else None

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if os.path.exists(RN):
    script = "\n".join([
        'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
        "i @models/csharp/G7250BenchAgent.cs",
        'machine LoadPlatformDescriptionFromString "agent: SPI.G7250BenchAgent @ spi1"',
        "cpu IsHalted true", "sysbus.spi1.agent CwWordHook",
        'echo "MARK g0"', "sysbus.spi1.agent CwGateState",
        "sysbus WriteDoubleWord 0x58024BF4 0x81000001",
        'echo "MARK g1"', "sysbus.spi1.agent CwGateState",
        'sysbus.spi1.agent CwLog "start" 0',
        "sysbus WriteDoubleWord 0x58024BF4 0x85123456", "sysbus WriteDoubleWord 0x58024BF4 0x05123ABC",
        "sysbus WriteDoubleWord 0x58024BF4 0xFF000001",
        'echo "MARK all"', 'sysbus.spi1.agent CwLog "read" 0',
        'echo "MARK from1"', 'sysbus.spi1.agent CwLog "read" 1',
        'echo "MARK stop"', 'sysbus.spi1.agent CwLog "stop" 0',
        "sysbus WriteDoubleWord 0x58024BF4 0x80000002",
        'echo "MARK after"', 'sysbus.spi1.agent CwLog "read" 0',
        'echo "MARK word"', "sysbus ReadDoubleWord 0x58024BF4",
        # 2026-12-29: the RF-on gate for a keyer-fed key (sensor.set while_keyed): the last stored mark, reset at a new key
        "sysbus WriteDoubleWord 0x58024BF4 0x06000003",
        'echo "MARK g2"', "sysbus.spi1.agent CwGateState",
        "sysbus.spi1.agent CwKeyLatchForTest 0x80 0x90",
        'echo "MARK g3"', "sysbus.spi1.agent CwGateState",
        "sysbus.spi1.agent CwKeyLatchForTest 0x10 0x90",
        'echo "MARK g4"', "sysbus.spi1.agent CwGateState",
        "sysbus WriteDoubleWord 0x58024BF4 0x07000004",
        'echo "MARK g5"', "sysbus.spi1.agent CwGateState",
        "sysbus WriteDoubleWord 0x58024BF4 0x88000005",
        'echo "MARK g6"', "sysbus.spi1.agent CwGateState",
        "quit", ""])
    with tempfile.TemporaryDirectory() as td:
        p = os.path.join(td, "cw.resc")
        open(p, "w").write(script)
        r = subprocess.run([RN, "--disable-xwt", "--console", "--plain", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                           capture_output=True, text=True, timeout=300)
    got, cur = {}, None
    for l in r.stdout.splitlines():
        if "MARK " in l and "echo" not in l:
            cur = l.split("MARK ", 1)[1].strip()
        elif cur and (l.strip().startswith("ok {") or l.strip().startswith("0x") or l.strip().startswith("keyer_fed")):
            got[cur] = l.strip()
            cur = None

    def ents(k):
        s = got.get(k, "")
        try:
            return json.loads(s[3:])["entries"] if s.startswith("ok ") else None
        except ValueError:
            return None
    A = ents("all") or []
    check("three stores after start, in order, decoded (mark, n, fw_us); the store before start not logged",
          [(e["mark"], e["n"], e["fw_us"]) for e in A] == [(1, 5, 0x123456), (0, 5, 0x123ABC), (1, 127, 1)], got.get("all", r.stdout[-300:]))
    check("each entry has the radio time", all(isinstance(e.get("t_us"), int) for e in A), A)
    F = ents("from1") or []
    check("read from 1 starts at the second entry", [(e["mark"], e["fw_us"]) for e in F][:1] == [(0, 0x123ABC)], got.get("from1"))
    check("after stop a store is not logged", len(ents("after") or []) == 3, got.get("after"))
    check("the word still reads 0", got.get("word", "").lower() in ("0x00000000", "0x0"), got.get("word"))
    G = {k: got.get(k, "") for k in ("g0", "g1", "g2", "g3", "g4", "g5", "g6")}
    check("the RF-on gate: no element word yet, not keyer-fed, the gate open", G["g0"] == "keyer_fed 0 mark 0 gate 1", G)
    check("a start store (even with cw.log not running): keyer-fed, mark 1, gate open", G["g1"] == "keyer_fed 1 mark 1 gate 1", G)
    check("an end store (cw.log stopped): mark 0, the gate shut (key, bias and drive alone no longer read RF on)",
          G["g2"] == "keyer_fed 1 mark 0 gate 0", G)
    check("chain A re-latched with the key bit still set (no new key): the gate stays shut", G["g3"] == "keyer_fed 1 mark 0 gate 0", G)
    check("a new key (bit 7 rising): not keyer-fed until its first element word, the gate open (PTT and I&Q keys)",
          G["g4"] == "keyer_fed 0 mark 0 gate 1", G)
    check("then an end store shuts it, a start store opens it", G["g5"] == "keyer_fed 1 mark 0 gate 0" and G["g6"] == "keyer_fed 1 mark 1 gate 1", G)
else:
    print("cw_log_check: Renode part skipped (no pinned Renode)")
print("cw_log_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
