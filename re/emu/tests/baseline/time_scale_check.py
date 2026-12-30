#!/usr/bin/env python3
"""G7250_TIME_SCALE's pacer line (2026-12-02, uncounted studies only), no emulator. Holds when:
- unset, empty or 1, a product boot script has no TimeScale line (the default run is unchanged);
- 2 or 4 puts 'sysbus.spi1.agent TimeScale <s>' before 'start';
- below 1, above 16 or not a number stops the boot script;
- the endpoint states it under emulator.time_scale (and the top-level time_scale) only above 1;
- run_info records time_scale and its line says "a speed study, not a counted run".
The pacer itself is checked on the emulator by T-EMU-49.

  python3 tests/baseline/time_scale_check.py
"""
import os
import re
import subprocess
import sys

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
ok = True


def check(name, c, detail=""):
    global ok
    ok &= bool(c)
    print("%s %s%s" % ("ok  " if c else "FAIL", name, "" if c else " | %s" % (str(detail)[:400],)))


CODE = r'''
import os, sys, tempfile
sys.path.insert(0, "harness/g7250emu"); import product_run
w = tempfile.mkdtemp(); elf = os.path.join(w, "g7250.elf"); open(elf, "wb").close()
s = product_run.build_product_resc(elf, w, os.path.join(w, "c.txt"), os.path.join(w, "r.log"), 10001, 10002)
print(repr([l for l in s.split("\n") if l.strip()]))
'''


def run(v):
    env = dict(os.environ)
    env.pop("G7250_TIME_SCALE", None)
    if v is not None:
        env["G7250_TIME_SCALE"] = v
    out = subprocess.run([sys.executable, "-c", CODE], env=env, capture_output=True, text=True).stdout.strip()
    return re.sub(r"(tmp|folders)[^ '\"]*", "T", out)           # the temp folder differs per call


base = run(None)
check("unset: no TimeScale line, the script ends with start", "TimeScale" not in base and base.endswith("'start']"), base[-200:])
check("empty and 1: the same script as unset", run("") == base and run("1") == base and run("1.0") == base)
for v in ("2", "4"):
    r = run(v)
    check("%s: 'sysbus.spi1.agent TimeScale %s.0' before start" % (v, v),
          "'sysbus.spi1.agent TimeScale %s.0'" % v in r and r.index("TimeScale") < r.index("'start'"), r[-300:])
check("0.5, 20 and x stop the boot script", all("Traceback" in subprocess.run([sys.executable, "-c", CODE], env=dict(os.environ, G7250_TIME_SCALE=v),
      capture_output=True, text=True).stderr for v in ("0.5", "20", "x")))
EP = r'''
import sys, json; sys.path.insert(0, "harness/g7250emu"); import benchnet
b = type("B", (), {})()
for k, v in (("radio_ip", "169.254.109.173"), ("netmask", "255.255.0.0"), ("hosts", []), ("directed", "x"), ("base", 10000), ("former_ip", None)):
    setattr(b, k, v)
ep = benchnet.Bridge.endpoint(b, 1, ["hw.observe"])
print(json.dumps([{k: v for k, v in (ep.get("emulator") or {}).items() if k != "core_time_reads"} or None, ep.get("time_scale"), "model" in ep]))
'''


def endpoint(v):
    env = dict(os.environ)
    env.pop("G7250_TIME_SCALE", None)
    if v is not None:
        env["G7250_TIME_SCALE"] = v
    return subprocess.run([sys.executable, "-c", EP], env=env, capture_output=True, text=True).stdout.strip()


check("endpoint unset and at 1: no emulator block, time_scale 1.0", endpoint(None) == '[null, 1.0, false]' and endpoint("1") == '[null, 1.0, false]',
      endpoint(None))
check("endpoint at 2: emulator.time_scale 2.0 and the top-level 2.0, no model key",
      endpoint("2") == '[{"time_scale": 2.0}, 2.0, false]', endpoint("2"))
sys.path.insert(0, os.path.join(E, "harness", "g7250emu"))
import benchnet  # noqa: E402
for v, want in (("", 1.0), ("1", 1.0), ("2", 2.0), ("4", 4.0)):
    os.environ["G7250_TIME_SCALE"] = v
    check("env_time_scale(%r) is %s" % (v, want), benchnet.env_time_scale() == want)
os.environ.pop("G7250_TIME_SCALE", None)
sys.path.insert(0, os.path.join(E, "lane"))
import run_info  # noqa: E402
line = run_info.line({"run": "x", "bench": {"commit": "b" * 40, "extract_matches_git": True}, "emulator": {"commit": "a" * 40},
                      "image": {"folder": "fw-x"}, "host": "h", "lane": {"gate": "16", "port_base": "10000"}, "time_scale": 2.0})
check("run_info's line marks a speed study, not a counted run", "TIME SCALE 2.0: a speed study, not a counted run" in line, line)
print("time_scale_check: %s" % ("ok" if ok else "FAIL"))
sys.exit(0 if ok else 1)
