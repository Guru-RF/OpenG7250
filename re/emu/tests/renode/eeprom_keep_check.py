#!/usr/bin/env python3
"""The 24C EEPROM keeps its memory over an MCU reset and is filled only as built (2026-12-02). Needs Renode (the
lane hosts: tools/renode-1.17.0); no firmware. Holds when, on G7250Eeprom24C at sysbus.i2c1.ee_func:
- a byte written at 0x0010 reads back;
- after a machine reset (an MCU reset: every peripheral's Reset) it still reads back, and the settings marker at
  0x0000 is still 0x64; the next transaction starts with a fresh address phase;
- a power-on reset (the agent's copy as built, model.poweron) is not this check's: T-EMU-59 has it.
Until 2026-12-02 Reset refilled the memory, so the byte read 0xFF after the reset.

  python3 tests/renode/eeprom_keep_check.py
"""
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
R = os.path.join(E, "tools", "renode-1.17.0", "Renode.app", "Contents", "MacOS", "renode")
if not os.path.exists(R):
    print("eeprom_keep_check: no Renode here (%s); run it on a lane host" % R)
    sys.exit(2)

PY = r'''
import System
from Antmicro.Renode.Peripherals import IPeripheral
def b(*xs):
    return System.Array[System.Byte]([System.Byte(x) for x in xs])
import clr
m = self.Machine
ee = None
try:
    ee = m["sysbus.i2c1.ee_func"]
except Exception as ex:
    ref = clr.Reference[IPeripheral]()
    if m.TryGetByName("sysbus.i2c1.ee_func", ref):
        ee = ref.Value
found = ee is not None
print("EE found %s" % found)
ee.Write(b(0x00, 0x10, 0xAB)); ee.FinishTransmission()
ee.Write(b(0x00, 0x10)); r1 = ee.Read(1)[0]; ee.FinishTransmission()
m.Reset()
ee.Write(b(0x00, 0x10)); r2 = ee.Read(1)[0]; ee.FinishTransmission()
ee.Write(b(0x00, 0x00)); mk = ee.Read(1)[0]; ee.FinishTransmission()
print("EE written 0x%02X after-reset 0x%02X marker 0x%02X" % (r1, r2, mk))
'''
fd, script = tempfile.mkstemp(suffix=".py")
os.write(fd, PY.encode())
os.close(fd)
cmd = ('mach create "eecheck"; machine LoadPlatformDescription @platforms/g7250_main.repl; '
       'i @models/csharp/G7250Slaves.cs; machine LoadPlatformDescription @platforms/g7250_main_i2c1_func.repl; '
       'python "exec(open(\'%s\').read())"; quit' % script)
out = subprocess.run([R, "--disable-xwt", "--console", "--plain", "-e", cmd], capture_output=True, text=True, timeout=180).stdout
os.remove(script)
lines = [l.strip() for l in out.splitlines() if l.strip().startswith("EE ")]
print("\n".join(lines) or out[-2000:])
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % detail))


got = [l for l in lines if l.startswith("EE written")]
w = got[0].split() if got else []
check("the model is in the platform", "EE found True" in lines, lines)
check("the byte written at 0x0010 reads back (0xAB)", len(w) >= 7 and w[2] == "0xAB", got)
check("after a machine reset it still reads 0xAB", len(w) >= 7 and w[4] == "0xAB", got)
check("and the settings marker at 0x0000 is still 0x64", len(w) >= 7 and w[6] == "0x64", got)
print("eeprom_keep_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
