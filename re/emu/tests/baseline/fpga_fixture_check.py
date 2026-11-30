#!/usr/bin/env python3
"""fpga.frame and fpga.rx (2026-11-30): the FPGA model at the bench. No product image. Holds when:
- the fixture server offers fpga.frame and fpga.rx (fpga.rx with the clear option);
- with a fake agent: fpga.frame sends "fpga frame" and answers {frame: <hex, lower case> or null, writes: n};
  fpga.rx {tone_hz, level} sends "fpga rx <hz> <level>" and answers {}; {clear: true} sends "fpga rxdefault";
  arguments to fpga.frame, a level outside 0 to 1, a negative or boolean tone, an extra argument, and a clear that is
  not true and alone each answer ok false and send nothing;
- in Renode (the GPIOE FPGA model alone, the processor halted; skipped without the pinned Renode): no frame before
  any 0x01; a 0x01 command and 24 data bytes driven on the port (output register writes, STB edges), closed by the
  next command, give FrameHex = those bytes and CommandCount(1) = 1; SetRxTone sets RxToneHz and RxLevel,
  ResetRxTone brings back 1000 Hz and 0.01; after a machine reset the frame is gone and the tone set before it stays.

  python3 tests/baseline/fpga_fixture_check.py
"""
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

    def ask(self, cmd, timeout=None):
        self.sent.append(cmd)
        return self.answer


check("fpga.frame and fpga.rx offered, fpga.rx with the clear option",
      {"fpga.frame", "fpga.rx"} <= set(benchnet.FixtureServer.OFFERED) and benchnet.FIXTURE_OPTIONS.get("fpga.rx") == ["clear"],
      benchnet.FIXTURE_OPTIONS)
fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None)
try:
    fa.answer = "ok 3 0102A0FF"
    r = fs.handle("fpga.frame", {})
    check("fpga.frame: the frame in lower-case hex and the 0x01 writes", r == {"ok": True, "value": {"frame": "0102a0ff", "writes": 3}}
          and fa.sent == ["fpga frame"], (r, fa.sent))
    fa.sent.clear()
    fa.answer = "ok 0 -"
    r = fs.handle("fpga.frame", {})
    check("fpga.frame before any 0x01: frame null, writes 0", r == {"ok": True, "value": {"frame": None, "writes": 0}}, r)
    fa.sent.clear()
    fa.answer = "ok"
    r = fs.handle("fpga.rx", {"tone_hz": 7100.5, "level": 0.25})
    check("fpga.rx: fpga rx 7100.5 0.25, ok with {}", r == {"ok": True, "value": {}} and fa.sent == ["fpga rx 7100.5 0.25"], (r, fa.sent))
    fa.sent.clear()
    r = fs.handle("fpga.rx", {"clear": True})
    check("fpga.rx clear: fpga rxdefault, ok with {}", r == {"ok": True, "value": {}} and fa.sent == ["fpga rxdefault"], (r, fa.sent))
    for op, args, what in (("fpga.frame", {"x": 1}, "fpga.frame with an argument"),
                           ("fpga.rx", {"tone_hz": 1000, "level": 1.5}, "a level above 1"),
                           ("fpga.rx", {"tone_hz": -1, "level": 0.1}, "a negative tone"),
                           ("fpga.rx", {"tone_hz": True, "level": 0.1}, "a boolean tone"),
                           ("fpga.rx", {"tone_hz": 1000}, "no level"),
                           ("fpga.rx", {"tone_hz": 1000, "level": 0.1, "phase": 0}, "an extra argument"),
                           ("fpga.rx", {"clear": True, "level": 0.1}, "clear not alone")):
        fa.sent.clear()
        r = fs.handle(op, args)
        check("%s: ok false, nothing sent" % what, r.get("ok") is False and not fa.sent, (r, fa.sent))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("fpga_fixture_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
else:
    ODR = "0x58021014"
    frame = bytes(range(0x10, 0x10 + 24))

    def edge(v):          # v on the port with STB low, then STB high (the latch), then low
        return ["sysbus WriteDoubleWord %s 0x%X" % (ODR, v), "sysbus WriteDoubleWord %s 0x%X" % (ODR, v | 0x200),
                "sysbus WriteDoubleWord %s 0x%X" % (ODR, v)]
    lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
             "i @models/csharp/G7250Gpioe.cs", "sysbus Unregister sysbus.gpioPortE",
             "machine LoadPlatformDescription @platforms/g7250_main_fpga_his.repl", "cpu IsHalted true",
             'echo "MARK before"', "sysbus.gpioPortE FrameHex",
             "sysbus WriteDoubleWord 0x58021000 0x55555"]            # MODER: PE0-PE9 outputs
    lines += edge(0x100 | 0x01)                                      # CMD high: command 0x01
    for b in frame:
        lines += edge(b)                                             # CMD low: data bytes
    lines += edge(0x100 | 0x08)                                      # the next command closes the frame
    lines += ['echo "MARK frame"', "sysbus.gpioPortE FrameHex", 'echo "MARK count"', "sysbus.gpioPortE CommandCount 1",
              "sysbus.gpioPortE SetRxTone 7100.0 0.25", 'echo "MARK hz"', "sysbus.gpioPortE RxToneHz",
              'echo "MARK level"', "sysbus.gpioPortE RxLevel",
              "sysbus.gpioPortE ResetRxTone", 'echo "MARK hz0"', "sysbus.gpioPortE RxToneHz",
              'echo "MARK level0"', "sysbus.gpioPortE RxLevel",
              "sysbus.gpioPortE SetRxTone 500.0 0.5", "machine Reset",
              'echo "MARK frame_reset"', "sysbus.gpioPortE FrameHex", 'echo "MARK hz_reset"', "sysbus.gpioPortE RxToneHz",
              "quit", ""]
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "fpga.resc")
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
    check("no frame before any 0x01", got.get("before") in ("", None), got)
    check("a 0x01 command with 24 bytes, closed by the next command: FrameHex those bytes",
          got.get("frame") == frame.hex().upper(), got)
    check("CommandCount(1) = 1", got.get("count") == "0x0000000000000001" or got.get("count") == "1", got)
    check("SetRxTone 7100 Hz 0.25: RxToneHz and RxLevel", got.get("hz") == "7100" and got.get("level") == "0.25", got)
    check("ResetRxTone: 1000 Hz and 0.01 again", got.get("hz0") == "1000" and got.get("level0") == "0.01", got)
    check("after a machine reset: the frame gone, the tone set before it kept",
          got.get("frame_reset") in ("", None) and got.get("hz_reset") == "500", got)
print("fpga_fixture_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
