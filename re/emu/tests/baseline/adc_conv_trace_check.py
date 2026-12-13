#!/usr/bin/env python3
"""The ADC1 conversion trace and the SPI1 per-byte record (2026-12-13, fw-m3's T-A3-73 question through the coordinator).
No product image; Renode only (skipped without the pinned Renode). Holds when, with the ADC model, the bench agent on
SPI1 (no runner link) and the processor halted:
- G7250_ADC_TRACE=1 in the environment: a single conversion of SQ1 = 4 counts in ConvTraced and its event names
  channel 4, sq1_at_start 4, the result, written true, keyed_only false, and the agent's RF-on state at that moment;
- a byte sent on SPI1 with Renode's SPI1 model and TSIZE 0 (no end-of-transfer call), then a rising edge on chain A's
  latch input: the agent's RfState names that byte as chain_a_last, key 0 while PA10 is at its reset state; with PA10
  then an output driven low from the monitor, key 1: the key reads the port when no port hook keeps the agent's port A
  shadow current (ek19, 2026-12-13: the key read a shadow left at the boot phase's levels, so RF on never came);
  no PA DAC model here, so bias_nonzero false and rf_on false;
- without the variable: no conversion traced (ConvTraced 0), the counted runs' default.

  python3 tests/baseline/adc_conv_trace_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:500],)))


RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")


def run(trace_env):
    script = "\n".join([
        'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
        "i @models/csharp/G7250Dma.cs", "sysbus Unregister sysbus.dma1", "sysbus Unregister sysbus.dma2",
        "machine LoadPlatformDescription @platforms/g7250_main_dma.repl",
        "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
        "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
        "i @models/csharp/G7250BenchAgent.cs",
        'machine LoadPlatformDescriptionFromString "agent: SPI.G7250BenchAgent @ spi1"',
        "sysbus.adc12 SetChannelVoltage 4 1.65", "cpu IsHalted true",
        # chain A: one SPI1 byte 0x85 with TSIZE 0, then a rising edge on the agent's latch input 0
        "sysbus WriteDoubleWord 0x40013008 0x50000007", "sysbus WriteDoubleWord 0x4001300C 0xB4400000",
        "sysbus WriteDoubleWord 0x40013000 0x00000001", "sysbus WriteDoubleWord 0x40013000 0x00000201",
        "sysbus WriteByte 0x40013020 0x85",
        "sysbus.spi1.agent OnGPIO 0 false", "sysbus.spi1.agent OnGPIO 0 true",
        'echo "MARK rfstate0"', "sysbus.spi1.agent RfState",
        # PA10 an output driven low from the monitor (no port hook applies it: the key must read the port itself)
        "sysbus WriteDoubleWord 0x58020000 0xABDFFFFF", "sysbus WriteDoubleWord 0x58020014 0x00000000",
        'echo "MARK rfstate"', "sysbus.spi1.agent RfState",
        # one conversion of SQ1 = 4 (12 bit), as sensor_set_check does
        "sysbus WriteDoubleWord 0x40022008 0x10000000", "sysbus WriteDoubleWord 0x4002200C 0x00000008",
        "sysbus WriteDoubleWord 0x40022030 0x00000100", "sysbus WriteDoubleWord 0x40022008 0x10000001",
        'emulation RunFor "0.001"',
        "sysbus WriteDoubleWord 0x40022008 0x10000005", 'emulation RunFor "0.001"',
        'echo "MARK traced"', "sysbus.adc12 ConvTraced",
        'echo "MARK event"', "sysbus.adc12 LastConvEvent",
        "quit", ""])
    env = dict(os.environ)
    env.pop("G7250_ADC_TRACE", None)
    if trace_env:
        env["G7250_ADC_TRACE"] = "1"
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "s.resc")
        open(p, "w").write(script)
        try:
            out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180, env=env).stdout
        except subprocess.TimeoutExpired:
            out = ""
    ls = [x.strip() for x in out.split("\n")]
    got = {}
    for i, x in enumerate(ls):
        if x.startswith("MARK "):
            got[x[5:]] = next((y for y in ls[i + 1:] if y and not y.startswith("[") and not y.startswith("MARK")), None)
    return got


def num(v):
    try:
        return int(v, 0)
    except (TypeError, ValueError):
        return None


if not os.path.isfile(RN):
    print("adc_conv_trace_check: skipped (no pinned Renode at tools/renode-1.17.0)")
    sys.exit(0)

g = run(True)
rs0 = g.get("rfstate0") or ""
rs = g.get("rfstate") or ""
check("RfState after one SPI1 byte 0x85 (TSIZE 0) and a latch edge, PA10 at reset: chain_a_last 133, key 0",
      '"chain_a_last": 133' in rs0 and '"key": 0' in rs0, g)
check("then PA10 an output driven low from the monitor: key 1 (the port read, not a stale shadow)",
      '"chain_a_last": 133' in rs and '"key": 1' in rs, rs)
check("RfState without a PA DAC model: bias_nonzero false, rf_on false",
      '"bias_nonzero": false' in rs and '"rf_on": false' in rs, rs)
check("G7250_ADC_TRACE=1: the conversion counted (ConvTraced 1 or more)",
      (num(g.get("traced")) or 0) >= 1, g)
ev = g.get("event") or ""
check("its event: channel 4, sq1_at_start 4, written true, keyed_only false",
      all(k in ev for k in ('"kind": "adc_conv"', '"channel": 4', '"sq1_at_start": 4', '"written": true',
                            '"keyed_only": false')), ev)
check("its event carries the agent's state at that moment (chain_a_last 133, key 1, rf_on false without a bias)",
      '"chain_a_last": 133' in ev and '"rf_on": false' in ev and '"key": 1' in ev, ev)
check("its value: the voltage's result (1.65 V of 3.3 V at 12 bit: 2047, as sensor_set_check reads it)", '"value": 2047' in ev, ev)
g0 = run(False)
check("without G7250_ADC_TRACE: no conversion traced (ConvTraced 0)", num(g0.get("traced")) == 0, g0)
print("adc_conv_trace_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
