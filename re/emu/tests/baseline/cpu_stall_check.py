"""cpu_stall_check.py (2026-12-22, agreed with tb for spec's T-A3-82): the fixture cpu.stall on net_test through the
runner, each row alone: T-EMU-90 (needs cpu.stall: the thread held while its EXTI edges are still counted, the echo
back at release; TIM2's handler held; one arm, one stall over reset.wdt; for_us; refusals; the hw.trace stall events)
and T-EMU-91 (no need: not offered, an arm not carried out); T-EMU-93 (2026-12-28: the duty form, net_test's EXTI15_10 held
840 us of each 1000 us); T-EMU-94 (2026-12-30: adc.stall, net_test's Fv conversion held); T-EMU-95 (hw.pcgap on net_test's EXTI15_10 handler); T-EMU-96 (the core time after a WFI wait: CYCCNT and TIM6 strictly increasing, never backwards). Prints every check. m1_smoke step [2zz2]
(Renode). Not covered on net_test (no 1027 socket; PB14 cannot be driven while its thread is held): on_hp with
delay_us and release_on pb14_low with the FPGA counts."""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
bad = []


def run(td, tid):
    env = dict(os.environ)
    env.update({"G7250_LANE_PORT_BASE": "20250", "G7250_LOG_RING": "0x2401E700", "G7250_NO_FIXED_PORTS": "1",
                "G7250_TESTBENCH": os.path.join(E, "tests", "fakebench")})
    d = json.load(open(os.path.join(E, "tests", "fakebench", "runner-selfcheck.json")))
    d["tests"] = [t for t in d["tests"] if t["id"] == tid]
    lp = os.path.join(td, tid + ".json")
    json.dump(d, open(lp, "w"))
    rid = "cpustall-" + tid + "-" + str(os.getpid())
    r = subprocess.run([sys.executable, "harness/g7250emu/product_run.py", ".private/bench/net_test.elf", lp, "--run-id", rid],
                       cwd=E, env=env, capture_output=True, text=True, timeout=1800)
    res = os.path.join(E, ".private", "product-runs", rid, "result.json")
    if not os.path.exists(res):
        return "no result (%s)" % r.stdout[-200:], []
    e = json.load(open(res))["results"][0]
    # an error has no checks: its reason (2026-12-22: T-EMU-90 error on m5 with nothing printed)
    st = e["status"] + (" (%s)" % e["reason"] if e.get("reason") else "")
    return st, e.get("checks", [])


if not os.path.exists(os.path.join(E, ".private", "bench", "net_test.elf")):
    subprocess.run(["make", "-s", "-C", "firmware-tests/bench", "../../.private/bench/net_test.elf"], cwd=E, capture_output=True)
with tempfile.TemporaryDirectory() as td:
    for tid in ("T-EMU-90", "T-EMU-91", "T-EMU-93", "T-EMU-94", "T-EMU-95", "T-EMU-96"):
        st, checks = run(td, tid)
        print("%s %s" % (tid, st))
        for c in checks:
            print("  %s %s | %s" % ("ok  " if c.get("ok") else "NOT ", c.get("name", "")[:150], str(c.get("detail", ""))[:300]))
        if not st.startswith("pass"):
            bad.append(tid)
print("cpu_stall_check: %s" % ("ALL PASS" if not bad else "FAIL: " + ", ".join(bad)))
sys.exit(1 if bad else 0)
