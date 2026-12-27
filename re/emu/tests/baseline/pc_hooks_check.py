"""pc_hooks_check.py (2026-12-27, the coordinator for fw-m4's time-driver question): G7250_PC_HOOKS through the runner on
net_test's Fd (T-EMU-82, DRDY on EXTI10 = exception 56), a hook at net_test's own EXTI15_10_IRQHandler (from its
symbols) labelled "exti", one malformed address left out, the window from 0.1 s. Checked: T-EMU-82 passes with the hooks
on; the file has more than 10 lines, each with pc = the handler's address, label "exti", ipsr 56 (the handler runs),
primask 0, exti10_pending and irq40_pending 0 or 1, lr an EXC_RETURN (0xFFFFFFE1 to 0xFFFFFFFD), svc_us and
svc_edge_us null or ordered numbers, and t_us inside the window. Without the variable: no file. m1_smoke step [2zz4]
(Renode)."""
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
h = sym("EXTI15_10_IRQHandler")
check("net_test's EXTI15_10_IRQHandler found in its symbols", h is not None, h)
if bad:
    print("pc_hooks_check: FAIL: " + ", ".join(bad)); sys.exit(1)
h &= ~1


def run(tag, hooks):
    with tempfile.TemporaryDirectory() as td:
        pf = os.path.join(td, "pc.jsonl")
        env = dict(os.environ)
        for k in ("G7250_CH394_SOCK_DIAG", "G7250_WDT_SNAPSHOT", "G7250_IRQ_PROBE", "G7250_PC_HOOKS"):
            env.pop(k, None)
        env.update({"G7250_FAKEBENCH_WAIT_AFTER": "T-EMU-82:500000",
                    "G7250_LANE_PORT_BASE": "20250", "G7250_LOG_RING": "0x2401E700", "G7250_NO_FIXED_PORTS": "1",
                    "G7250_TESTBENCH": os.path.join(E, "tests", "fakebench")})
        if hooks:
            env["G7250_PC_HOOKS"] = "%s,100000,1000000000,%X:exti,zz9:bad" % (pf, h)
        d = json.load(open(os.path.join(E, "tests", "fakebench", "rx-signal.json")))
        d["tests"] = [t for t in d["tests"] if t["id"] == "T-EMU-82"]
        lp = os.path.join(td, "list.json")
        json.dump(d, open(lp, "w"))
        rid = "pchooks-%d-%s" % (os.getpid(), tag)
        r = subprocess.run([sys.executable, "harness/g7250emu/product_run.py", ELF, lp, "--run-id", rid],
                           cwd=E, env=env, capture_output=True, text=True, timeout=1200)
        res = os.path.join(E, ".private", "product-runs", rid, "result.json")
        r0 = json.load(open(res))["results"][0] if os.path.exists(res) else {}
        st = r0.get("status", "no result (%s)" % r.stdout[-200:])
        L = [json.loads(l) for l in open(pf) if l.strip()] if os.path.exists(pf) else None
    return st, L


st, L = run("on", True)
check("T-EMU-82 with the hooks on: pass", st == "pass", st)
L = L or []


def good(x):
    a, e = x.get("svc_us", "m"), x.get("svc_edge_us", "m")
    svc = (a is None and e is None) or (isinstance(a, (int, float)) and isinstance(e, (int, float)) and e <= a)
    try:
        lr = int(x["lr"], 16)
    except (KeyError, TypeError, ValueError):
        return False
    return (x.get("ev") == "pc" and int(x["pc"], 16) == h and x.get("label") == "exti" and x.get("ipsr") == 56
            and x.get("primask") == 0 and x.get("exti10_pending") in (0, 1) and x.get("irq40_pending") in (0, 1)
            and 0xFFFFFFE1 <= lr <= 0xFFFFFFFD and svc and 100000 <= x["t_us"] <= 1000000000)


check("more than 10 hits, each: pc the handler, label exti, ipsr 56, primask 0, pending bits, EXC_RETURN lr, svc fields, inside the window",
      len(L) > 10 and all(good(x) for x in L), (len(L), [x for x in L if not good(x)][:2] or L[:1]))
st2, L2 = run("off", False)
check("without the variable: no file", L2 is None, (st2, L2 and len(L2)))
print("pc_hooks_check: %s" % ("ALL PASS" if not bad else "FAIL: " + ", ".join(bad)))
sys.exit(1 if bad else 0)
