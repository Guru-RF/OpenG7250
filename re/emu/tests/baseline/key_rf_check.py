#!/usr/bin/env python3
"""key.log's rf list (2026-12-20, the coordinator for tb's T-A3-81 and spec f4b990b6). No product image; Renode only
(skipped without the pinned Renode). With the PA plant on SPI2, the bench agent on SPI1 and the processor halted,
key.log started, the PA DAC driven by real latches (two bytes and an LD edge, as the image writes them):
- the key alone (one SPI1 byte 0x85, a latch edge, PA10 low): no rf entry;
- the drive output (DAC channel 1) latched to 300: rf {on: 1};
- a bias channel (2) latched non-zero: no rf entry (RF state unchanged);
- the drive latched back to 0 with the key still on: rf {on: 0} (the image's RF off), and key.log's key still 1;
- the key off (byte 0x05 latched): a key entry, no rf entry;
- the drive at 300 with the key off: no rf entry; then the key on again: rf {on: 1} at the key latch;
- the DAC reset line low: rf {on: 0};
- key.log read with from_rf 1: count_rf 4, next_rf 4, the list from the second entry; times rising;
- a second start clears the list (count_rf 0) and takes the present state as its base.
Also through the harness: the fixture server passes from_rf to the agent (benchnet.py's keylog command).
m1_smoke step [2zze].

  python3 tests/baseline/key_rf_check.py
"""
import json
import os
import re
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
RN = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:500],)))


src = open(os.path.join(E, "harness", "g7250emu", "benchnet.py")).read()
check("the harness passes from_rf to the agent's keylog command",
      re.search(r'"keylog %s %d %d %d" % \(action, int\(args.get\("from_key", 0\)\), int\(args.get\("from_hp", 0\)\),\s*int\(args.get\("from_rf", 0\)\)\)', src) is not None)

if not os.path.exists(RN):
    print("key_rf_check: skipped the Renode part (no pinned Renode)")
    print("key_rf_check: %s" % ("ALL PASS" if ok else "FAIL"))
    sys.exit(0 if ok else 1)


def word(ch, val):
    rev = ((ch & 1) << 3) | ((ch & 2) << 1) | ((ch & 4) >> 1) | ((ch & 8) >> 3)
    return ((rev << 2) | (val >> 8)) & 0xFF, val & 0xFF


def dac(ch, val):
    hi, lo = word(ch, val)
    return ["sysbus.spi2.pa Transmit 0x%02X" % hi, "sysbus.spi2.pa Transmit 0x%02X" % lo,
            "sysbus.spi2.pa OnGPIO 0 false", "sysbus.spi2.pa OnGPIO 0 true"]


def latch(b):
    return ["sysbus WriteByte 0x40013020 0x%02X" % b, "sysbus.spi1.agent OnGPIO 0 false", "sysbus.spi1.agent OnGPIO 0 true"]


def read(tag, fr=0):
    return ['echo "MARK %s"' % tag, 'sysbus.spi1.agent KeyLog "read" 0 0 %d' % fr]


lines = ['mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
         "i @models/csharp/G7250PaPlant.cs", "machine LoadPlatformDescription @platforms/g7250_main_pa_plant.repl",
         "i @models/csharp/G7250BenchAgent.cs",
         'machine LoadPlatformDescriptionFromString "agent: SPI.G7250BenchAgent @ spi1"',
         "cpu IsHalted true", "sysbus.spi2.pa OnGPIO 1 true",
         "sysbus WriteDoubleWord 0x40013008 0x50000007", "sysbus WriteDoubleWord 0x4001300C 0xB4400000",
         "sysbus WriteDoubleWord 0x40013000 0x00000001", "sysbus WriteDoubleWord 0x40013000 0x00000201",
         "sysbus WriteDoubleWord 0x58020000 0xABDFFFFF", "sysbus WriteDoubleWord 0x58020014 0x00000000",
         'echo "MARK start"', 'sysbus.spi1.agent KeyLog "start" 0 0 0']
lines += latch(0x85) + read("key")
lines += dac(1, 300) + read("drive")
lines += dac(2, 5) + read("bias")
lines += dac(1, 0) + read("drive0")
lines += latch(0x05) + read("keyoff")
lines += dac(1, 300) + read("drive_unkeyed")
lines += latch(0x85) + read("rekey")
lines += ["sysbus.spi2.pa OnGPIO 1 false"] + read("reset") + read("page", 1)
lines += ['echo "MARK start2"', 'sysbus.spi1.agent KeyLog "start" 0 0 0'] + read("after_start2")
lines += ["quit", ""]

with tempfile.TemporaryDirectory() as td:
    p = os.path.join(td, "krf.resc")
    open(p, "w").write("\n".join(lines))
    r = subprocess.run([RN, "--disable-xwt", "--console", "--plain", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                       capture_output=True, text=True, timeout=300)
got, cur = {}, None
for l in r.stdout.splitlines():
    if "MARK " in l and "echo" not in l:
        cur = l.split("MARK ", 1)[1].strip()
    elif cur and l.strip().startswith("ok {"):
        try:
            got[cur] = json.loads(l.strip()[3:])
        except ValueError:
            got[cur] = {"raw": l.strip()}
        cur = None


def rf(tag):
    return [e["on"] for e in (got.get(tag) or {}).get("rf", [])]


def keys(tag):
    return [e["on"] for e in (got.get(tag) or {}).get("key", [])]


if not got.get("key"):
    print(r.stdout[-1500:])
check("the key alone: key 1, no rf entry", keys("key") == [1] and rf("key") == [], got.get("key"))
check("the drive latched above 0: rf on 1", rf("drive") == [1], got.get("drive"))
check("a bias channel non-zero: no new rf entry", rf("bias") == [1], got.get("bias"))
check("the drive back to 0, key still on: rf on 0 (the image's RF off), key unchanged",
      rf("drive0") == [1, 0] and keys("drive0") == [1], got.get("drive0"))
check("the key off: a key entry, no rf entry", keys("keyoff") == [1, 0] and rf("keyoff") == [1, 0], got.get("keyoff"))
check("the drive above 0 with the key off: no rf entry", rf("drive_unkeyed") == [1, 0], got.get("drive_unkeyed"))
check("the key on again with the drive above 0: rf on 1", rf("rekey") == [1, 0, 1], got.get("rekey"))
check("the DAC reset: rf on 0", rf("reset") == [1, 0, 1, 0], got.get("reset"))
pg = got.get("page") or {}
check("from_rf 1: count_rf 4, next_rf 4, three entries from the second",
      pg.get("count_rf") == 4 and pg.get("next_rf") == 4 and [e["on"] for e in pg.get("rf", [])] == [0, 1, 0], pg)
ts = [e["t_us"] for e in (got.get("reset") or {}).get("rf", [])]
check("rf times are emulated us, not falling", len(ts) == 4 and all(b >= a for a, b in zip(ts, ts[1:])), ts)
a2 = got.get("after_start2") or {}
check("a new start clears the list: count_rf 0, rf []", a2.get("count_rf") == 0 and a2.get("rf") == [], a2)
print("key_rf_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
