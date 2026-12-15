#!/usr/bin/env python3
"""cw.log (2026-12-15, fw-m3's CW element word in the emu-keys build, fw/v2-m3 685de7c1). Holds when:
- the fixture server offers cw.log (after key.log) and passes start, read (from) and stop to the agent as
  "cwlog <action> <from>"; another action is refused;
- in Renode (the PWR model and the bench agent, the processor halted; skipped without the pinned Renode): with cw.log
  started, 32-bit stores to the CW element word (PWR offset 0x3F4) come back as entries in order: 0x85123456 as
  mark 1, n 5, fw_us 0x123456; 0x05123ABC as mark 0, n 5, fw_us 0x123ABC; 0xFF000001 as mark 1, n 127; a store
  before start is not logged; read from 1 gives the second entry first; after stop a store is not logged; the word
  still reads 0.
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
        "sysbus WriteDoubleWord 0x58024BF4 0x81000001",
        'sysbus.spi1.agent CwLog "start" 0',
        "sysbus WriteDoubleWord 0x58024BF4 0x85123456", "sysbus WriteDoubleWord 0x58024BF4 0x05123ABC",
        "sysbus WriteDoubleWord 0x58024BF4 0xFF000001",
        'echo "MARK all"', 'sysbus.spi1.agent CwLog "read" 0',
        'echo "MARK from1"', 'sysbus.spi1.agent CwLog "read" 1',
        'echo "MARK stop"', 'sysbus.spi1.agent CwLog "stop" 0',
        "sysbus WriteDoubleWord 0x58024BF4 0x80000002",
        'echo "MARK after"', 'sysbus.spi1.agent CwLog "read" 0',
        'echo "MARK word"', "sysbus ReadDoubleWord 0x58024BF4",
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
        elif cur and (l.strip().startswith("ok {") or l.strip().startswith("0x")):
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
else:
    print("cw_log_check: Renode part skipped (no pinned Renode)")
print("cw_log_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
