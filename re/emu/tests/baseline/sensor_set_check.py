#!/usr/bin/env python3
"""sensor.set in raw form (format v1.11, agreed with tb 2026-12-01). No product image. Holds when:
- the fixture server offers sensor.set with the options clear and raw (tb ee60839), the endpoint names them and gives
  no sensor_conv (no run's calibration set has one yet), and maps supply_mv, fwd_power_mw, rev_power_mw,
  current_ma and pa_temp_mc to ADC1 INP1, 2, 3, 4 and 5 (sensor.raw's inputs);
- with a fake agent: {name, raw} sends "adcraw <input> <raw>"; with while_keyed true "adcraw <input> <raw> keyed";
  with while_keyed true and follow_drive false (2026-12-15) "adcraw <input> <raw> keyedhold"; follow_drive false
  without while_keyed and a follow_drive that is not a boolean answer ok false and send nothing;
  {name, clear: true} sends "adcraw <input> -1"; a value in engineering units (no raw) answers ok false
  "not in HIS: <name>"; an unknown name, a negative or boolean raw, a while_keyed that is not a boolean, another
  argument, and a clear with more than the name answer ok false and send nothing;
- in Renode (the ADC model alone, the processor halted; skipped without the pinned Renode): a keyed raw value reads 0
  while no RF-on probe is registered (the bench agent registers it in product runs); SetChannelRaw clears the keyed
  value and reads as given; SetChannelRawKeyed clears the plain one again (0 without the probe); a held keyed value
  reads 0 without the RF-held probe; ClearChannelRaws
  brings back the voltage.

  python3 tests/baseline/sensor_set_check.py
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
        return "ok 1"


check("sensor.set offered, with the options clear, raw and follow_drive", "sensor.set" in benchnet.FixtureServer.OFFERED
      and benchnet.FIXTURE_OPTIONS.get("sensor.set") == ["clear", "raw", "follow_drive"])
_br = type("B", (), {})()
for _k, _v in (("radio_ip", "169.254.109.173"), ("netmask", "255.255.0.0"), ("mac", ""), ("hosts", []), ("directed", "x"),
               ("base", 10000), ("former_ip", None)):
    setattr(_br, _k, _v)
_ep = benchnet.Bridge.endpoint(_br, 1, list(benchnet.FixtureServer.OFFERED))
check("the endpoint: fixture_options lists raw and follow_drive for sensor.set, and no sensor_conv (no calibration set gives one)",
      _ep["fixture_options"].get("sensor.set") == ["clear", "raw", "follow_drive"] and "sensor_conv" not in _ep, _ep.get("fixture_options"))
check("the five names on INP1 to INP5", benchnet.SENSOR_SET_NAMES ==
      {"supply_mv": 1, "fwd_power_mw": 2, "rev_power_mw": 3, "current_ma": 4, "pa_temp_mc": 5})
fa = FakeAgent()
fs = benchnet.FixtureServer(lambda: fa, lambda *a, **k: None)
try:
    for args, want, what in (({"name": "fwd_power_mw", "raw": 1500}, "adcraw 2 1500", "raw"),
                             ({"name": "rev_power_mw", "raw": 300, "while_keyed": True}, "adcraw 3 300 keyed", "while_keyed"),
                             ({"name": "current_ma", "raw": 9000, "while_keyed": False}, "adcraw 4 9000", "while_keyed false"),
                             ({"name": "fwd_power_mw", "raw": 3546, "while_keyed": True, "follow_drive": False},
                              "adcraw 2 3546 keyedhold", "while_keyed, follow_drive false"),
                             ({"name": "fwd_power_mw", "raw": 3546, "while_keyed": True, "follow_drive": True},
                              "adcraw 2 3546 keyed", "while_keyed, follow_drive true"),
                             ({"name": "pa_temp_mc", "clear": True}, "adcraw 5 -1", "clear")):
        fa.sent.clear()
        r = fs.handle("sensor.set", args)
        check("%s: %s, ok with {}" % (what, want), r == {"ok": True, "value": {}} and fa.sent == [want], (r, fa.sent))
    fa.sent.clear()
    r = fs.handle("sensor.set", {"name": "supply_mv", "value": 13800})
    check("a value in engineering units: ok false, not in HIS", r.get("ok") is False and "not in HIS: supply_mv" in r.get("error", "")
          and not fa.sent, r)
    for args, what in (({"name": "swr", "raw": 1}, "an unknown name"), ({"name": "supply_mv", "raw": -1}, "a negative raw"),
                       ({"name": "supply_mv", "raw": True}, "a boolean raw"),
                       ({"name": "supply_mv", "raw": 1, "while_keyed": 1}, "while_keyed not a boolean"),
                       ({"name": "supply_mv", "raw": 1, "at": 0}, "another argument"),
                       ({"name": "fwd_power_mw", "raw": 1, "follow_drive": False}, "follow_drive false without while_keyed"),
                       ({"name": "fwd_power_mw", "raw": 1, "while_keyed": True, "follow_drive": 0}, "follow_drive not a boolean"),
                       ({"name": "supply_mv", "clear": True, "raw": 1}, "clear with more than the name")):
        fa.sent.clear()
        r = fs.handle("sensor.set", args)
        check("%s: ok false, nothing sent" % what, r.get("ok") is False and not fa.sent, (r, fa.sent))
finally:
    try:
        fs.srv.close()
    except OSError:
        pass

RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.isfile(RN):
    print("sensor_set_check: the Renode part skipped (no pinned Renode at tools/renode-1.17.0)")
else:
    start = 'sysbus WriteDoubleWord 0x40022008 0x10000005\nemulation RunFor "0.001"\n'
    script = "\n".join([
        'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
        "i @models/csharp/G7250Dma.cs", "sysbus Unregister sysbus.dma1", "sysbus Unregister sysbus.dma2",
        "machine LoadPlatformDescription @platforms/g7250_main_dma.repl",
        "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
        "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
        "sysbus.adc12 SetChannelVoltage 4 1.65", "cpu IsHalted true",
        "sysbus WriteDoubleWord 0x40022008 0x10000000", "sysbus WriteDoubleWord 0x4002200C 0x00000008",
        "sysbus WriteDoubleWord 0x40022030 0x00000100", "sysbus WriteDoubleWord 0x40022008 0x10000001",
        'emulation RunFor "0.001"',
        "sysbus.adc12 SetChannelRawKeyed 4 5000", start + 'echo "MARK keyed"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 SetChannelRaw 4 3000", start + 'echo "MARK plain"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 SetChannelRawKeyed 4 6000", start + 'echo "MARK keyed2"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 SetChannelRawKeyedHold 4 7000", start + 'echo "MARK held"', "sysbus ReadDoubleWord 0x40022040",
        "sysbus.adc12 ClearChannelRaws", start + 'echo "MARK cleared"', "sysbus ReadDoubleWord 0x40022040",
        "quit", ""])
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "s.resc")
        open(p, "w").write(script)
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
        except subprocess.TimeoutExpired:
            out = ""
    ls = [x.strip() for x in out.split("\n")]
    got = {}
    for i, x in enumerate(ls):
        if x.startswith("MARK "):
            got[x[5:]] = next((y for y in ls[i + 1:] if y.startswith("0x")), None)
    check("a keyed raw value without an RF-on probe reads 0", got.get("keyed") == "0x00000000", got)
    check("SetChannelRaw clears the keyed value and reads as given", got.get("plain") == "0x00000BB8", got)
    check("SetChannelRawKeyed clears the plain one again (0 without the probe)", got.get("keyed2") == "0x00000000", got)
    check("a held keyed value (follow_drive false) without an RF-held probe reads 0", got.get("held") == "0x00000000", got)
    check("ClearChannelRaws: the voltage again (0x7FF)", got.get("cleared") == "0x000007FF", got)
print("sensor_set_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
