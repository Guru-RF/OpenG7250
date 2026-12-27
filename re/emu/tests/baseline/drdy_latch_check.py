"""drdy_latch_check.py (2026-12-27, the coordinator for fw-m4's T-B11-18 single misses): G7250_DRDY_LATCH_CHECK=1 through
the runner on net_test's Fd (T-EMU-82: DRDY on EXTI10, its handler clears PR1 at once). Checked: T-EMU-82 passes with the
check on; the emulator log has the FPGA model's "drdy latch check" summary lines, the last with more than 1000 edges
checked and 0 unlatched (every pulse with IMR1 bit 10 set left PR1 bit 10 set); without the variable no such line.
m1_smoke step [2zz5] (Renode)."""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ELF = os.path.join(E, ".private", "bench", "net_test.elf")
bad = []


def check(name, ok, detail=""):
    print("  %s %s (%s)" % ("ok  " if ok else "FAIL", name, str(detail)[:300]))
    if not ok:
        bad.append(name)


def sym(name):
    """The symbol's value from the ELF's own symbol table (32-bit little-endian; no binutils needed: m5's lane user
    has the compiler but no arm-none-eabi-nm on its path)."""
    import struct
    b = open(ELF, "rb").read()
    shoff, = struct.unpack_from("<I", b, 0x20)
    shentsize, shnum = struct.unpack_from("<HH", b, 0x2E)
    sh = [struct.unpack_from("<IIIIIIIIII", b, shoff + i * shentsize) for i in range(shnum)]
    for s in sh:
        if s[1] != 2:                     # SHT_SYMTAB
            continue
        strtab = sh[s[6]]                 # sh_link: its string table
        near = []
        for k in range(s[5] // 16):
            st_name, st_value = struct.unpack_from("<II", b, s[4] + k * 16)
            end = b.index(b"\0", strtab[4] + st_name)
            n = b[strtab[4] + st_name:end].decode("latin-1")
            # a static may carry a compiler's suffix (ext_cnt.0)
            if n == name or (n.startswith(name + ".") and n[len(name) + 1:].isdigit()):
                return st_value
            if name.split("_")[0] in n:
                near.append(n)
        print("  note %s not in %s's symbols; similar: %s" % (name, os.path.basename(ELF), near[:10]))
    return None


subprocess.run(["make", "-s", "-C", "firmware-tests/bench", "../../.private/bench/net_test.elf"], cwd=E, capture_output=True)


import re


def run(tag, on):
    with tempfile.TemporaryDirectory() as td:
        env = dict(os.environ)
        for k in ("G7250_CH394_SOCK_DIAG", "G7250_WDT_SNAPSHOT", "G7250_IRQ_PROBE", "G7250_PC_HOOKS", "G7250_DRDY_LATCH_CHECK"):
            env.pop(k, None)
        env.update({"G7250_FAKEBENCH_WAIT_AFTER": "T-EMU-82:500000",
                    "G7250_LANE_PORT_BASE": "20250", "G7250_LOG_RING": "0x2401E700", "G7250_NO_FIXED_PORTS": "1",
                    "G7250_TESTBENCH": os.path.join(E, "tests", "fakebench")})
        if on:
            env["G7250_DRDY_LATCH_CHECK"] = "1"
        d = json.load(open(os.path.join(E, "tests", "fakebench", "rx-signal.json")))
        d["tests"] = [t for t in d["tests"] if t["id"] == "T-EMU-82"]
        lp = os.path.join(td, "list.json")
        json.dump(d, open(lp, "w"))
        rid = "drdylatch-%d-%s" % (os.getpid(), tag)
        r = subprocess.run([sys.executable, "harness/g7250emu/product_run.py", ELF, lp, "--run-id", rid],
                           cwd=E, env=env, capture_output=True, text=True, timeout=1200)
        root = os.path.join(E, ".private", "product-runs", rid)
        res = os.path.join(root, "result.json")
        r0 = json.load(open(res))["results"][0] if os.path.exists(res) else {}
        st = r0.get("status", "no result (%s)" % r.stdout[-200:])
        lines = []
        for dp, dn, fn in os.walk(root):
            for f in fn:
                if f.startswith("renode.log"):
                    lines += [l for l in open(os.path.join(dp, f), errors="replace") if "drdy latch check" in l]
    return st, lines


st, L = run("on", True)
check("T-EMU-82 with the latch check on: pass", st == "pass", st)
m = re.search(r"(\d+) edges checked, (\d+) unlatched, (\d+) merged", L[-1]) if L else None
check("summary lines in the emulator log, the last with more than 1000 edges checked and 0 unlatched",
      bool(m) and int(m.group(1)) > 1000 and int(m.group(2)) == 0, (len(L), L[-1:] if L else None))
st2, L2 = run("off", False)
check("without the variable: no summary line", not L2, (st2, L2[:1]))
print("drdy_latch_check: %s" % ("ALL PASS" if not bad else "FAIL: " + ", ".join(bad)))
sys.exit(1 if bad else 0)
