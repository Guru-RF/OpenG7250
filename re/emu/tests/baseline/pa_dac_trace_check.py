#!/usr/bin/env python3
"""The PA DAC's trace events (hw.trace, 2026-12-01, tb's 0088). No product image. In Renode with the PA plant on
SPI2 (as product runs load it) and, in the bench agent's place on SPI1, a stub that records what ExternalEvent gets
(the real agent adds the emulated time to the same call, as for the CH394's link events). Holds when:
- a DAC word for channel 2 value 600, latched by an LD rising edge, gives one event {kind: "pa_dac", channel: 2,
  value: 600}; channel 8 value 0 gives {kind: "pa_dac", channel: 8, value: 0};
- bytes with no LD edge give no event;
- the DAC reset line going low gives {kind: "pa_dac_reset"};
- the plant's own state follows (GetDacWord 2 = 600 before the reset);
- each pa_dac event also carries raw, the two bytes as shifted in (four hex digits, since 5bd93089).
Skips (named) without the pinned Renode.

  python3 tests/baseline/pa_dac_trace_check.py
"""
import os
import re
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
if not os.path.isfile(RN):
    print("pa_dac_trace_check: SKIP (no pinned Renode at tools/renode-1.17.0)")
    sys.exit(0)

STUB = r'''
using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Peripherals.SPI;
namespace Antmicro.Renode.Peripherals.SPI
{
    public class TraceStubAgent : ISPIPeripheral
    {
        private readonly List<string> got = new List<string>();
        public void ExternalEvent(string body, bool remember) { lock(got) got.Add(body); }
        public string Events { get { lock(got) return "EVENTS[" + string.Join("|", got) + "]"; } }
        public byte Transmit(byte data) { return 0; }
        public void FinishTransmission() { }
        public void Reset() { }
    }
}
'''


def word(ch, val):
    rev = ((ch & 1) << 3) | ((ch & 2) << 1) | ((ch & 4) >> 1) | ((ch & 8) >> 3)
    return ((rev << 2) | (val >> 8)) & 0xFF, val & 0xFF


lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
         "i @models/csharp/G7250Dma.cs", "sysbus Unregister sysbus.dma1", "sysbus Unregister sysbus.dma2",
         "machine LoadPlatformDescription @platforms/g7250_main_dma.repl",
         "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
         "i @models/csharp/G7250PaPlant.cs", "machine LoadPlatformDescription @platforms/g7250_main_pa_plant.repl",
         "i @{stub}", "machine LoadPlatformDescription @{stubrepl}", "cpu IsHalted true",
         "sysbus.spi2.pa OnGPIO 1 true"]                 # the DAC's reset line high (not in reset)
for ch, val in ((2, 600), (8, 0)):
    hi, lo = word(ch, val)
    lines += ["sysbus.spi2.pa Transmit 0x%02X" % hi, "sysbus.spi2.pa Transmit 0x%02X" % lo,
              "sysbus.spi2.pa OnGPIO 0 false", "sysbus.spi2.pa OnGPIO 0 true"]
hi, lo = word(7, 900)
lines += ["sysbus.spi2.pa Transmit 0x%02X" % hi, "sysbus.spi2.pa Transmit 0x%02X" % lo]   # no LD edge
lines += ['echo "MARK word2"', "sysbus.spi2.pa GetDacWord 2",
          "sysbus.spi2.pa OnGPIO 0 false", "sysbus.spi2.pa OnGPIO 1 false",            # reset low
          'echo "MARK events"', "sysbus.spi1.agent Events", "quit", ""]
with tempfile.TemporaryDirectory() as d:
    stub, stubrepl, resc = (os.path.join(d, n) for n in ("TraceStub.cs", "stub.repl", "t.resc"))
    open(stub, "w").write(STUB)
    open(stubrepl, "w").write("agent: Antmicro.Renode.Peripherals.SPI.TraceStubAgent @ spi1\n")
    open(resc, "w").write("\n".join(lines).replace("{stub}", stub).replace("{stubrepl}", stubrepl))
    try:
        out = subprocess.run([RN, "--disable-xwt", "--console", "-e", "path add @%s" % E, "-e", "include @%s" % resc],
                             stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=180).stdout
    except subprocess.TimeoutExpired:
        out = ""
m = re.search(r"EVENTS\[(.*?)\]", out)
ev_raw = m.group(1).split("|") if m and m.group(1) else []
# raw (since 5bd93089, tb): the two bytes as shifted in, four hex digits; checked here, then left out of the comparisons
raws = [re.search(r', "raw": "([0-9A-F]{4})"', e) for e in ev_raw if '"kind": "pa_dac",' in e]
ev = [re.sub(r', "raw": "[0-9A-F]{4}"', "", e) for e in ev_raw]
w2 = re.search(r"MARK word2\s+(\S+)", out)
check("the stub got the events", m is not None, out[-600:])
check("each pa_dac event carries raw, four hex digits", raws and all(raws), ev_raw)
check("channel 2 value 600 latched: one pa_dac event", '"kind": "pa_dac", "channel": 2, "value": 600' in ev, ev)
check("channel 8 value 0 latched: one pa_dac event", '"kind": "pa_dac", "channel": 8, "value": 0' in ev, ev)
check("bytes with no LD edge: no event", not any('"channel": 7' in e for e in ev), ev)
check("the DAC reset line low: a pa_dac_reset event", '"kind": "pa_dac_reset"' in ev, ev)
check("three events in all, in order", ev == ['"kind": "pa_dac", "channel": 2, "value": 600', '"kind": "pa_dac", "channel": 8, "value": 0',
                                              '"kind": "pa_dac_reset"'], ev)
check("the plant's state follows (GetDacWord 2 = 600)", w2 is not None and int(w2.group(1), 0) == 600, w2.group(1) if w2 else out[-300:])
print("pa_dac_trace_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
