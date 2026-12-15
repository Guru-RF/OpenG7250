#!/usr/bin/env python3
"""bus.load with SPI6 timing (2026-12-15, the coordinator for fw-m4's full-duplex bus estimate). Runs the runner
self-check row T-EMU-87 alone on our own net_test.elf with G7250_SPI6_TIMED=1 (the usual self-check runs it untimed and
checks the refusal): it passes through its timed branch, so after 20 echoes the share of the network chip's bus is
above 0 and below 1 and the busy time at most the window. Builds net_test.elf when missing. m1_smoke step [2zzb]
(Renode).

  python3 tests/baseline/bus_load_check.py
"""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
os.chdir(E)
elf = os.path.join(E, ".private", "bench", "net_test.elf")
if not os.path.exists(elf):
    subprocess.run(["make", "-s", "-C", "firmware-tests/bench", "../../.private/bench/net_test.elf"], capture_output=True)
if not os.path.exists(elf):
    print("bus_load_check: FAIL: no .private/bench/net_test.elf")
    sys.exit(1)
d = json.load(open(os.path.join(E, "tests", "fakebench", "runner-selfcheck.json")))
d["tests"] = [t for t in d["tests"] if t["id"] == "T-EMU-87"]
ok = True
with tempfile.TemporaryDirectory() as td:
    lp = os.path.join(td, "t87.json")
    json.dump(d, open(lp, "w"))
    rid = "busload-%d" % os.getpid()
    env = dict(os.environ, G7250_SPI6_TIMED="1", G7250_LANE_PORT_BASE="20250", G7250_LOG_RING="0x2401E700",
               G7250_NO_FIXED_PORTS="1", G7250_TESTBENCH=os.path.join(E, "tests", "fakebench"))
    subprocess.run([sys.executable, "harness/g7250emu/product_run.py", elf, lp, "--run-id", rid], env=env,
                   capture_output=True, text=True, timeout=1800)
    res = os.path.join(E, ".private", "product-runs", rid, "result.json")
    e = json.load(open(res))["results"][0] if os.path.exists(res) else {}
    names = [c.get("name", "") for c in e.get("checks", [])]
    good = e.get("status") == "pass" and any("SPI6 timed" in n for n in names)
    print("%s T-EMU-87 with SPI6 timing: pass through its timed branch | %s %s" % ("ok  " if good else "FAIL", e.get("status"),
          [(c.get("name", "")[:60], c.get("ok"), str(c.get("detail"))[:120]) for c in e.get("checks", [])]))
    ok &= good
print("bus_load_check: %s" % ("ALL PASS" if ok else "FAIL"))
sys.exit(0 if ok else 1)
