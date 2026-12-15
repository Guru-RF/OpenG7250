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
RF held (sensor.set while_keyed with follow_drive false, 2026-12-15): key and bias on whatever the drive: false with the
key alone, true with the bias (no drive), true with the drive, false after the RF-off word read, true after the new
latch, true with the drive back to 0 (the fault case: power that does not follow the drive), false with the bias at 0.
The whole path with the ADC model (its forward input, INP2): adcraw 2 7000 keyedhold through the agent reads 7000 with
key, bias and drive on, still 7000 with the drive at 0; adcraw 2 6000 keyed (follow_drive true) reads 0 at drive 0;
keyedhold again reads 7000, and 0 after a latch with the key off (never a reading while not keyed).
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
    "sysbus.spi2.pa ForceDac 2 0", 'echo "MARK s_bias0"', "sysbus.spi1.agent RfState",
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
for mk, want, what in (("s_key", "false", "the key alone"), ("s_bias", "true", "a bias, no drive"),
                       ("s_drive", "true", "the drive too"), ("s_rof", "false", "the RF-off word read"),
                       ("s_relatch", "true", "a new key latch"), ("s_drive0", "true", "the drive back to 0"),
                       ("s_bias0", "false", "the bias back to 0")):
    check("%s: rf_held %s" % (what, want), '"rf_held": %s' % want in got.get(mk, ""), got.get(mk))
unlatch = ["sysbus WriteByte 0x40013020 0x05", "sysbus.spi1.agent OnGPIO 0 false", "sysbus.spi1.agent OnGPIO 0 true"]
conv = ['sysbus WriteDoubleWord 0x40022008 0x10000005', 'emulation RunFor "0.001"']
script2 = "\n".join([
    'mach create "main"', "machine LoadPlatformDescription @platforms/g7250_main.repl",
    "i @models/csharp/G7250Dma.cs", "sysbus Unregister sysbus.dma1", "sysbus Unregister sysbus.dma2",
    "machine LoadPlatformDescription @platforms/g7250_main_dma.repl",
    "i @models/csharp/G7250Adc.cs", "sysbus Unregister sysbus.adcM1S2",
    "machine LoadPlatformDescription @platforms/g7250_main_adc.repl",
    "i @models/csharp/G7250PaPlant.cs", "machine LoadPlatformDescription @platforms/g7250_main_pa_plant.repl",
    "i @models/csharp/G7250BenchAgent.cs",
    'machine LoadPlatformDescriptionFromString "agent: SPI.G7250BenchAgent @ spi1"',
    "cpu IsHalted true", "sysbus.spi1.agent RfOffWordHook",
    "sysbus WriteDoubleWord 0x40013008 0x50000007", "sysbus WriteDoubleWord 0x4001300C 0xB4400000",
    "sysbus WriteDoubleWord 0x40013000 0x00000001", "sysbus WriteDoubleWord 0x40013000 0x00000201"] + latch + [
    "sysbus WriteDoubleWord 0x58020000 0xABDFFFFF", "sysbus WriteDoubleWord 0x58020014 0x00000000",
    "sysbus WriteDoubleWord 0x40022008 0x10000000", "sysbus WriteDoubleWord 0x4002200C 0x00000008",
    "sysbus WriteDoubleWord 0x40022030 0x00000080", "sysbus WriteDoubleWord 0x40022008 0x10000001",
    'emulation RunFor "0.001"',
    "sysbus.spi2.pa ForceDac 2 5", "sysbus.spi2.pa ForceDac 1 300",
    'sysbus.spi1.agent AdcRawNow "2" 7000 "keyedhold"'] + conv + [
    'echo "MARK a_drive"', "sysbus ReadDoubleWord 0x40022040", "sysbus.spi1.agent RfState",
    "sysbus.spi2.pa ForceDac 1 0"] + conv + [
    'echo "MARK a_drive0"', "sysbus ReadDoubleWord 0x40022040", "sysbus.spi1.agent RfState",
    'sysbus.spi1.agent AdcRawNow "2" 6000 "keyed"'] + conv + [
    'echo "MARK a_follow"', "sysbus ReadDoubleWord 0x40022040",
    'sysbus.spi1.agent AdcRawNow "2" 7000 "keyedhold"'] + conv + [
    'echo "MARK a_held2"', "sysbus ReadDoubleWord 0x40022040"] + unlatch + conv + [
    'echo "MARK a_unkeyed"', "sysbus ReadDoubleWord 0x40022040", "sysbus.spi1.agent RfState",
    "quit", ""])
with tempfile.TemporaryDirectory() as td:
    p = os.path.join(td, "rf2.resc")
    open(p, "w").write(script2)
    r2 = subprocess.run([RN, "--disable-xwt", "--console", "--plain", "-e", "path add @%s" % E, "-e", "include @%s" % p],
                        capture_output=True, text=True, timeout=300)
ls = [x.strip() for x in r2.stdout.splitlines()]
rd = {}
for i, x in enumerate(ls):
    if x.startswith("MARK ") or ("MARK " in x and "echo" not in x):
        k = x.split("MARK ", 1)[1].strip()
        rd[k] = next((y for y in ls[i + 1:] if y.startswith("0x")), None)
check("held (keyedhold) with key, bias and drive on: reads 7000", rd.get("a_drive") == "0x00001B58", (rd, r2.stdout[-600:]))
check("held, the drive at 0: still 7000 (power that does not follow the drive)", rd.get("a_drive0") == "0x00001B58", rd)
check("keyed (follow_drive true) at drive 0: reads 0", rd.get("a_follow") == "0x00000000", rd)
check("held again at drive 0: 7000", rd.get("a_held2") == "0x00001B58", rd)
check("held, after a latch with the key off: reads 0 (never while not keyed)", rd.get("a_unkeyed") == "0x00000000", rd)
print("rf_on_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
