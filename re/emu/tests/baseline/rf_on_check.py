#!/usr/bin/env python3
"""RF on for sensor.set while_keyed (2026-12-15, the coordinator for fw-m3 after ek35's T-A3-13). No product image;
Renode only (skipped without the pinned Renode). With the PA plant on SPI2, the bench agent on SPI1 and the processor
halted, the key latched (one SPI1 byte 0x85 and a latch edge, PA10 driven low), the agent's RfState holds:
- the key alone (no bias, no drive): rf_on false;
- a bias output above 0, no drive: rf_on false (before, true: a forward reading at the key latch made the image fault);
- the drive above 0 as well: rf_on true;
- the image's read of the RF-off word (0x58024BF8): rf_on false (rf_off_read true), the bias and drive unchanged;
- a new key latch: rf_on true again;
- the drive back to 0: rf_on false.
m1_smoke step [2zz].

  python3 tests/baseline/rf_on_check.py
"""
import os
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
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


if not os.path.exists(RN):
    print("rf_on_check: skipped (no pinned Renode)")
    sys.exit(0)
latch = ["sysbus WriteByte 0x40013020 0x85", "sysbus.spi1.agent OnGPIO 0 false", "sysbus.spi1.agent OnGPIO 0 true"]
script = "\n".join([
    'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
    "i @models/csharp/G7250PaPlant.cs", "machine LoadPlatformDescription @platforms/g7250_main_pa_plant.repl",
    "i @models/csharp/G7250BenchAgent.cs",
    'machine LoadPlatformDescriptionFromString "agent: SPI.G7250BenchAgent @ spi1"',
    "cpu IsHalted true", "sysbus.spi1.agent RfOffWordHook",
    "sysbus WriteDoubleWord 0x40013008 0x50000007", "sysbus WriteDoubleWord 0x4001300C 0xB4400000",
    "sysbus WriteDoubleWord 0x40013000 0x00000001", "sysbus WriteDoubleWord 0x40013000 0x00000201"] + latch + [
    "sysbus WriteDoubleWord 0x58020000 0xABDFFFFF", "sysbus WriteDoubleWord 0x58020014 0x00000000",
    'echo "MARK s_key"', "sysbus.spi1.agent RfState",
    "sysbus.spi2.pa ForceDac 2 5", 'echo "MARK s_bias"', "sysbus.spi1.agent RfState",
    "sysbus.spi2.pa ForceDac 1 300", 'echo "MARK s_drive"', "sysbus.spi1.agent RfState",
    "sysbus ReadDoubleWord 0x58024BF8", 'echo "MARK s_rof"', "sysbus.spi1.agent RfState"] + latch + [
    'echo "MARK s_relatch"', "sysbus.spi1.agent RfState",
    "sysbus.spi2.pa ForceDac 1 0", 'echo "MARK s_drive0"', "sysbus.spi1.agent RfState",
    "quit", ""])
with tempfile.TemporaryDirectory() as td:
    p = os.path.join(td, "rf.resc")
    open(p, "w").write(script)
    r = subprocess.run([RN, "--disable-xwt", "--console", "--plain", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                       capture_output=True, text=True, timeout=300)
out = r.stdout
got, cur = {}, None
for l in out.splitlines():
    if "MARK " in l and "echo" not in l:
        cur = l.split("MARK ", 1)[1].strip()
    elif cur and '"rf_on"' in l:
        got[cur] = l.strip()
        cur = None
check("the key alone: rf_on false", '"rf_on": false' in got.get("s_key", "") and '"key": 1' in got.get("s_key", ""), got.get("s_key", out[-400:]))
check("a bias above 0, no drive: rf_on false", '"rf_on": false' in got.get("s_bias", "") and '"bias_nonzero": true' in got.get("s_bias", ""), got.get("s_bias"))
check("the drive above 0 too: rf_on true", '"rf_on": true' in got.get("s_drive", "") and '"drive_nonzero": true' in got.get("s_drive", ""), got.get("s_drive"))
check("the RF-off word read: rf_on false, rf_off_read true", '"rf_on": false' in got.get("s_rof", "") and '"rf_off_read": true' in got.get("s_rof", ""), got.get("s_rof"))
check("a new key latch: rf_on true again", '"rf_on": true' in got.get("s_relatch", "") and '"rf_off_read": false' in got.get("s_relatch", ""), got.get("s_relatch"))
check("the drive back to 0: rf_on false", '"rf_on": false' in got.get("s_drive0", ""), got.get("s_drive0"))
print("rf_on_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
