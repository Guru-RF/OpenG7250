#!/usr/bin/env python3
"""rx.overrun, rx.late and rf_off.fail (2026-12-10, tb's T-B11-05, T-B11-18 and T-A3-80; the coordinator's and fw-m3's
RF off word). Holds when:
- the fixture server offers the three, rx.late and rf_off.fail with the clear option (the bench's end-of-test clear);
- with a stand-in agent each arm, read and clear sends its agent command and answers in the agreed form, and every
  wrong argument answers ok false with nothing sent;
- in Renode (skipped without the pinned Renode), the CH394 model alone: before rx.overrun a UDP socket on port 1035
  shows its free transmit space; with no such socket the arm is refused; armed, TX_FSR reads 0 and a SEND sends
  nothing but one net.log entry "dropped" with reason "tx buffer full (rx.overrun)" (since 2026-12-27 with "signalled":
  "TIMEOUT", and the SEND ends with Sn_IR TIMEOUT 0x08, not SEND_OK 0x10); a socket on another port keeps its
  space; after the window the true space shows again;
- in Renode, the FPGA model alone (the processor halted, the his/80 DRDY rate): without rx.late every DRDY tick is an
  edge at PE10; with rx.late count 2 delay_us 1000 over 10 ms, about 2 x 48 ticks give no edge, read shows armed false
  and fired 2, and a second arm while armed is refused;
- in Renode, the FPGA model's service trace (2026-12-11): the late limit 31 us; a 0x04 command 10 ms after the oldest
  unserved DRDY edge counts one late service, a second with no new edge none; a 24-byte 0x01 frame is counted with its
  bytes and the rate index from byte 18 bits 7:6, whatever byte 23 holds (the hardware trace's drdy_late and fpga_frame entries need the agent: the
  runner self-check).
The agent's rf_off.fail (the word read at PWR offset 0x3F8) runs in the runner self-check (T-EMU-85).

  python3 tests/baseline/rx_fixtures_check.py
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


class FakeAgent:
    def __init__(self):
        self.sent, self.answer = [], "ok"

    def ask(self, cmd, timeout=None, internal=False):
        self.sent.append(cmd)
        return self.answer


off = set(benchnet.FixtureServer.OFFERED)
check("rx.overrun, rx.late and rf_off.fail offered", {"rx.overrun", "rx.late", "rf_off.fail"} <= off, sorted(off)[-6:])
check("rx.late and rf_off.fail list the clear option; rx.overrun none",
      benchnet.FIXTURE_OPTIONS.get("rx.late") == ["clear"] and benchnet.FIXTURE_OPTIONS.get("rf_off.fail") == ["clear"]
      and "rx.overrun" not in benchnet.FIXTURE_OPTIONS, benchnet.FIXTURE_OPTIONS)
fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None)
try:
    cases = [
        ("rx.overrun", {"ms": 50}, "ok 123 4", "rxoverrun 50", {"ok": True, "value": {}}),
        ("rx.late", {"count": 3, "delay_us": 2000}, "ok 77", "rxlate arm 3 2000", {"ok": True, "value": {}}),
        ("rx.late", {"read": True}, 'ok {"armed": true, "fired": 1}', "rxlate read", {"ok": True, "value": {"armed": True, "fired": 1}}),
        ("rx.late", {"clear": True}, "ok armed", "rxlate clear", {"ok": True, "value": {"cleared": True, "state_before": "armed"}}),
        ("rf_off.fail", {"when": "next"}, "ok 9", "roffail arm next", {"ok": True, "value": {}}),
        ("rf_off.fail", {"when": "key"}, "ok 9", "roffail arm key", {"ok": True, "value": {}}),
        ("rf_off.fail", {"read": True}, 'ok {"state": "fired", "when": null, "armed_at_us": 5, "attempts": 3, "first_t_us": 8, "taken_t_us": null}',
         "roffail read", {"ok": True, "value": {"state": "fired", "attempts": 3, "first_t_us": 8, "taken_t_us": None}}),
        ("rf_off.fail", {"read": True}, 'ok {"state": "cleared", "when": null, "armed_at_us": 5, "attempts": 3, "first_t_us": 8, "taken_t_us": 12}',
         "roffail read", {"ok": True, "value": {"state": "cleared", "attempts": 3, "first_t_us": 8, "taken_t_us": 12}}),
        ("rf_off.fail", {"clear": True}, "ok fired", "roffail clear", {"ok": True, "value": {"cleared": True, "state_before": "fired"}}),
    ]
    for op, args, ans, cmd, want in cases:
        fa.sent.clear()
        fa.answer = ans
        r = fs.handle(op, args)
        check("%s %s: sends %r, answers %s" % (op, json.dumps(args), cmd, json.dumps(want["value"])),
              r == want and fa.sent == [cmd], (r, fa.sent))
    fa.answer = "err no DDC0 socket open"
    fa.sent.clear()
    r = fs.handle("rx.overrun", {"ms": 10})
    check("rx.overrun with no DDC0 socket: ok false, the emulator's text", r == {"ok": False, "error": "no DDC0 socket open"}, r)
    bad = [("rx.overrun", {}), ("rx.overrun", {"ms": 0}), ("rx.overrun", {"ms": 60001}), ("rx.overrun", {"ms": True}),
           ("rx.overrun", {"ms": 5, "x": 1}),
           ("rx.late", {"count": 0, "delay_us": 10}), ("rx.late", {"count": 101, "delay_us": 10}),
           ("rx.late", {"count": 1, "delay_us": 0}), ("rx.late", {"count": 1, "delay_us": 1000001}),
           ("rx.late", {"count": 1}), ("rx.late", {"count": 1, "delay_us": 5, "x": 1}), ("rx.late", {"read": True, "x": 1}),
           ("rx.late", {"clear": True, "count": 1}),
           ("rf_off.fail", {}), ("rf_off.fail", {"when": "now"}), ("rf_off.fail", {"when": "next", "channel": 1}),
           ("rf_off.fail", {"read": True, "x": 1}), ("rf_off.fail", {"clear": True, "when": "key"})]
    for op, args in bad:
        fa.sent.clear()
        r = fs.handle(op, args)
        check("%s %s: ok false, nothing sent" % (op, json.dumps(args)), r.get("ok") is False and not fa.sent, (r, fa.sent))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("rx_fixtures_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
    print("rx_fixtures_check: %s" % ("ok" if ok else "FAIL"))
    sys.exit(0 if ok else 1)


def renode(lines):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "s.resc")
        open(p, "w").write("\n".join(lines))
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=240).stdout
        except subprocess.TimeoutExpired:
            out = ""
    ls = [x.strip() for x in out.split("\n")]
    got = {}
    for i, x in enumerate(ls):
        if x.startswith("MARK "):
            nxt = [y for y in ls[i + 1:i + 4] if y and not y.startswith("(") and not y.startswith("MARK")]
            got[x[5:]] = nxt[0] if nxt else ""
    return got, out


def num(v):
    try:
        return int(v, 0)
    except (TypeError, ValueError):
        return None


C = "sysbus.spi6.ch394"
g, out = renode(['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Ch394.cs", "machine LoadPlatformDescription @platforms/g7250_main_spi6_ch394.repl",
                 "cpu IsHalted true",
                 'echo "MARK none"', "%s RxOverrun 20" % C,
                 "%s TestUdpOpen 3 1035" % C, "%s TestUdpOpen 2 1025" % C,
                 'echo "MARK free0"', "%s TestTxFree 3" % C,
                 'echo "MARK arm"', "%s RxOverrun 20" % C,
                 'echo "MARK free1"', "%s TestTxFree 3" % C,
                 'echo "MARK other"', "%s TestTxFree 2" % C,
                 "%s TestIrClear 3" % C,
                 "%s TestSend 3 64" % C,
                 'echo "MARK ir"', "%s TestIr 3" % C,
                 'echo "MARK log"', "%s RunLogRead 0" % C,
                 'emulation RunFor "00:00:00.030"',
                 'echo "MARK free2"', "%s TestTxFree 3" % C, "quit", ""])
check("CH394: no UDP socket on 1035: the arm is refused", "no DDC0 socket open" in (g.get("none") or ""), g)
f0, f1, fo, f2 = (num(g.get(k)) for k in ("free0", "free1", "other", "free2"))
check("CH394: before the arm the DDC0 socket shows its free space", f0 is not None and f0 > 0, g)
check("CH394: the arm answers ok", (g.get("arm") or "").startswith("ok "), g)
check("CH394: armed, TX_FSR reads 0 on the DDC0 socket", f1 == 0, g)
check("CH394: a socket on another port keeps its space", fo is not None and fo == f0, g)
try:
    log = json.loads(g.get("log") or "{}").get("entries", [])
except ValueError:
    log = []
dr = [e for e in log if e.get("dir") == "dropped" and e.get("reason") == "tx buffer full (rx.overrun)"]
check("CH394: a SEND in the window: one net.log dropped entry, reason tx buffer full (rx.overrun), nothing sent",
      len(dr) == 1 and not [e for e in log if e.get("dir") == "from_radio"], log)
check("CH394: after the 20 ms window the true free space shows again", f2 == f0, g)
# since 2026-12-27 (the test method's chosen refusal signal, not the chip's): the SEND in the window ends with Sn_IR TIMEOUT (0x08),
# not SEND_OK (0x10); the dropped entry says so
ir = num(g.get("ir"))
check("CH394: the SEND in the window ends with Sn_IR TIMEOUT (0x08), not SEND_OK (0x10)",
      ir is not None and ir & 0x08 and not ir & 0x10, g.get("ir"))
check("CH394: the dropped entry has signalled TIMEOUT", len(dr) == 1 and dr[0].get("signalled") == "TIMEOUT", dr)

F = "sysbus.gpioPortE"
g, out = renode(['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Gpioe.cs", "sysbus Unregister sysbus.gpioPortE",
                 "machine LoadPlatformDescription @platforms/g7250_main_fpga_his.repl", "cpu IsHalted true",
                 'emulation RunFor "00:00:00.010"',
                 'echo "MARK d0"', "%s DrdyCount" % F, 'echo "MARK e0"', "%s EdgeCount" % F,
                 'echo "MARK arm"', "%s RxLateArm 2 1000" % F,
                 'echo "MARK arm2"', "%s RxLateArm 1 10" % F,
                 'echo "MARK r1"', "%s RxLateRead" % F,
                 'emulation RunFor "00:00:00.010"',
                 'echo "MARK d1"', "%s DrdyCount" % F, 'echo "MARK e1"', "%s EdgeCount" % F,
                 'echo "MARK r2"', "%s RxLateRead" % F, "quit", ""])
d0, e0, d1, e1 = (num(g.get(k)) for k in ("d0", "e0", "d1", "e1"))
check("FPGA: without rx.late every DRDY tick is an edge (10 ms: about 480)",
      d0 is not None and e0 == d0 and 400 <= d0 <= 560, g)
check("FPGA: the arm answers ok; a second arm while armed is refused",
      (g.get("arm") or "").startswith("ok ") and "armed already" in (g.get("arm2") or ""), g)
try:
    r1, r2 = json.loads(g.get("r1") or "{}"), json.loads(g.get("r2") or "{}")
except ValueError:
    r1, r2 = {}, {}
check("FPGA: read right after the arm: armed true, fired 0", r1 == {"armed": True, "fired": 0}, g.get("r1"))
miss = (d1 - e1) - (d0 - e0) if None not in (d0, e0, d1, e1) else None
check("FPGA: count 2 delay 1000 us: about 2 x 48 ticks without an edge (90 to 100)", miss is not None and 90 <= miss <= 100,
      {"missing": miss, "got": g})
check("FPGA: then read: armed false, fired 2", r2 == {"armed": False, "fired": 2}, g.get("r2"))

# the service trace (2026-12-11, fw-m4's question through the coordinator): the bus driven from the monitor (GPIOE at
# 0x58021000: MODER PE0-PE9 outputs, ODR with CMD = PE8 and STB = PE9); no agent here, so the counters stand in for the
# hardware trace's drdy_late and fpga_frame entries
O = "sysbus WriteDoubleWord 0x58021014 0x%x"
frame = list(range(18)) + [0x80 | 18] + list(range(19, 23)) + [3]   # rate index 2 in byte 18; byte 23's 3 must not count
fl = [O % (0x301), O % 0]
for b in frame:
    fl += [O % b, O % (b | 0x200), O % b]
g, out = renode(['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Gpioe.cs", "sysbus Unregister sysbus.gpioPortE",
                 "machine LoadPlatformDescription @platforms/g7250_main_fpga_his.repl", "cpu IsHalted true",
                 "sysbus WriteDoubleWord 0x58021000 0x55555",
                 'echo "MARK lim"', "%s DrdyLateLimitUs" % F,
                 'emulation RunFor "00:00:00.010"',
                 'echo "MARK l0"', "%s DrdyLateCount" % F,
                 O % 0x304, O % 0,
                 'echo "MARK l1"', "%s DrdyLateCount" % F,
                 O % 0x304, O % 0,
                 'echo "MARK l2"', "%s DrdyLateCount" % F]
                + fl + [O % 0x308, O % 0,
                 'echo "MARK fs"', "%s FramesSeen" % F, 'echo "MARK fh"', "%s FrameHex" % F,
                 'echo "MARK ri"', "%s RateIndex" % F, "quit", ""])
lim = g.get("lim") or ""
check("FPGA service trace: the late limit is 31 us by default", lim.startswith("31"), g)
l0, l1, l2, fs, ri = (num(g.get(k)) for k in ("l0", "l1", "l2", "fs", "ri"))
check("FPGA service trace: no 0x04 command yet: no late service counted", l0 == 0, g)
check("FPGA service trace: a 0x04 command 10 ms after the oldest unserved edge: one late service", l1 == 1, g)
check("FPGA service trace: a second 0x04 command with no new edge: still one", l2 == 1, g)
want = "".join("%02X" % b for b in frame)
check("FPGA service trace: one 0x01 frame of 24 bytes seen, as written, rate index 2 (byte 18 bits 7:6, byte 23 ignored)",
      fs == 1 and (g.get("fh") or "") == want and ri == 2, {"want": want, "got": g})
# the late threshold from the environment (2026-12-12, fw-m4's question (c)): G7250_DRDY_LATE_US=20.8 sets it
os.environ["G7250_DRDY_LATE_US"] = "20.8"
g, out = renode(['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
                 "i @models/csharp/G7250Gpioe.cs", "sysbus Unregister sysbus.gpioPortE",
                 "machine LoadPlatformDescription @platforms/g7250_main_fpga_his.repl", "cpu IsHalted true",
                 'echo "MARK lim"', "%s DrdyLateLimitUs" % F, "quit", ""])
os.environ.pop("G7250_DRDY_LATE_US", None)
check("FPGA service trace: G7250_DRDY_LATE_US=20.8 sets the late limit to 20.8 us", (g.get("lim") or "").startswith("20.8"), g)
print("rx_fixtures_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
