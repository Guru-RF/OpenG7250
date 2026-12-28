#!/usr/bin/env python3
"""sensor.raw (2026-11-30, tb's ADC1 fixture): a conversion result per signal, as given. No product image. Holds when:
- the fixture server offers sensor.raw with the clear option, and maps supply, forward, reverse, pa_current and
  pa_temp to ADC1 INP1 to INP5;
- with a fake agent: a signal and a value send "adcraw <input> <value>" and answer ok with {}; a value above 4095 is
  passed as given; {clear: true} sends "adcraw all -1"; an unknown signal, a negative, boolean or non-integer value,
  an extra argument, and clear that is not true and alone each answer ok false and send nothing;
- in Renode (the ADC model alone, the processor halted; skipped without the pinned Renode): a 12-bit conversion of
  INP4 at 1.65 V gives 0x7FF; with SetChannelRaw 4 5000 the next conversion gives 0x1388 (not clamped to 12 bits);
  after ClearChannelRaws 0x7FF again; a raw value set before a machine reset (the image's software or watchdog
  reset) is kept after it (GetChannelRaw 7: a sensor's voltage does not change at an MCU reset, 2026-12-28) and gone
  after the power-on step (PowerOnDone, as power.cycle runs it: GetChannelRaw -1).

  python3 tests/baseline/sensor_raw_check.py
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
        self.sent = []

    def ask(self, cmd, timeout=None):
        self.sent.append(cmd)
        return "ok 1234"


check("sensor.raw offered, with the clear option", "sensor.raw" in benchnet.FixtureServer.OFFERED
      and benchnet.FIXTURE_OPTIONS.get("sensor.raw") == ["clear"], benchnet.FIXTURE_OPTIONS)
check("the five signals on ADC1 INP1 to INP5", benchnet.SENSOR_RAW_INPUTS ==
      {"supply": 1, "forward": 2, "reverse": 3, "pa_current": 4, "pa_temp": 5}, benchnet.SENSOR_RAW_INPUTS)
fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None)
try:
    r = fs.handle("sensor.raw", {"signal": "forward", "value": 1234})
    check("forward 1234: adcraw 2 1234, ok with {}", r == {"ok": True, "value": {}} and fa.sent == ["adcraw 2 1234"], (r, fa.sent))
    fa.sent.clear()
    r = fs.handle("sensor.raw", {"signal": "pa_temp", "value": 70000})
    check("a value above 4095 passed as given", r.get("ok") and fa.sent == ["adcraw 5 70000"], (r, fa.sent))
    fa.sent.clear()
    r = fs.handle("sensor.raw", {"clear": True})
    check("clear: adcraw all -1, ok with {}", r == {"ok": True, "value": {}} and fa.sent == ["adcraw all -1"], (r, fa.sent))
    for args, what in (({"signal": "reflected", "value": 1}, "an unknown signal"),
                       ({"signal": "supply", "value": -1}, "a negative value"),
                       ({"signal": "supply", "value": True}, "a boolean value"),
                       ({"signal": "supply", "value": 1.5}, "a non-integer value"),
                       ({"signal": "supply", "value": 1, "channel": 4}, "an extra argument"),
                       ({"clear": 1}, "clear not true"),
                       ({"clear": True, "signal": "supply"}, "clear not alone")):
        fa.sent.clear()
        r = fs.handle("sensor.raw", args)
        check("%s: ok false, nothing sent" % what, r.get("ok") is False and not fa.sent, (r, fa.sent))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("sensor_raw_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
else:
    start = 'sysbus WriteDoubleWord 0x40022008 0x10000005\nemulation RunFor "0.001"\n'
    script = "\n".join([
        'mach create "main"',
        "machine LoadPlatformDescription @platforms/g7250_main.repl",
        "i @models/csharp/G7250Dma.cs", "sysbus Unregister sysbus.dma1", "sysbus Unregister sysbus.dma2",
        "machine LoadPlatformDescription @platforms/g7250_main_dma.repl",
        "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
        "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
        "sysbus.adc12 SetChannelVoltage 4 1.65", "cpu IsHalted true",
        "sysbus WriteDoubleWord 0x40022008 0x10000000",      # CR: out of deep power-down, ADVREGEN
        "sysbus WriteDoubleWord 0x4002200C 0x00000008",      # CFGR: 12 bit
        "sysbus WriteDoubleWord 0x40022030 0x00000100",      # SQR1: one rank, INP4
        "sysbus WriteDoubleWord 0x40022008 0x10000001",      # ADEN
        'emulation RunFor "0.001"',
        start + 'echo "MARK volt"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 SetChannelRaw 4 5000", start + 'echo "MARK raw"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 ClearChannelRaws", start + 'echo "MARK cleared"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 SetChannelRaw 4 7", "machine Reset", 'echo "MARK reset"', "sysbus.adc12 GetChannelRaw 4",
        "sysbus.adc12 PowerOnDone", 'echo "MARK poweron"', "sysbus.adc12 GetChannelRaw 4",
        "quit", ""])
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "sensor_raw.resc")
        open(p, "w").write(script)
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
        except subprocess.TimeoutExpired:
            out = ""
    lines = [x.strip() for x in out.split("\n")]
    got = {}
    for i, x in enumerate(lines):
        if x.startswith("MARK "):
            got[x[5:]] = next((y for y in lines[i + 1:] if y.startswith("0x")), None)
    check("INP4 at 1.65 V, 12 bit: 0x7FF", got.get("volt") == "0x000007FF", got)
    check("SetChannelRaw 4 5000: the next conversion gives 0x1388, not clamped", got.get("raw") == "0x00001388", got)
    check("ClearChannelRaws: 0x7FF again", got.get("cleared") == "0x000007FF", got)
    check("a machine reset (software or watchdog) keeps the raw value (7)", got.get("reset") in ("0x0000000000000007", "0x00000007"), got)
    check("the power-on step (PowerOnDone) clears it (-1)", got.get("poweron") == "0xFFFFFFFFFFFFFFFF", got)
print("sensor_raw_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
