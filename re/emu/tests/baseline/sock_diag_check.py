"""sock_diag_check.py (2026-12-15, the coordinator for fw-m4's DDC0 stall): G7250_CH394_SOCK_DIAG=<file>,<socket>,<from_us>,
<to_us>, off by default. (1) net_test's UDP echo (runner self-check T-EMU-01, socket 0) with the variable over the whole
run: the file has the image's writes of TX_WR and of SEND (0x20) to Sn_CR, a send line whose length is TX_WR minus TX_RD
before it, and Sn_IR's SEND_OK (0x10) cleared (net_test reads neither Sn_CR nor Sn_IR); no line of
another socket. (2) The same with a window that ends at 1 ms: no send line. (3) net_test's
Fd (T-EMU-82, its own list: DRDY on EXTI10) with the variable, a PC sample every 1000 us and a write watch on the EXTI
mask register: an exti10_mask line with v 1, each with the whole word (imr) and the bits changed (chg, 2026-12-20),
PC samples in flash, the watch's write with bit 10.
(4) Without the variable: no file. (5) G7250_WDT_SNAPSHOT=1 (2026-12-21): T-EMU-10's reset.wdt leaves a wdt_snapshot
record in the hardware trace; without it none. (6) (2026-12-22) a real expiry (T-EMU-89) with the variable: the
snapshot's 100 us ring of the last 2 ms, EXTI pending, NVIC active, the DRDY window; reset.wdt's has none.
(2026-12-27) in (3) the watch takes two ranges joined by '+', the EXTI mask register and NVIC ISER1 (net_test's write
enabling IRQ 40 logged with its PC), and a malformed third range is left out; each watch write has lr and the
FPGA model's last DRDY service (svc_us, svc_edge_us). Since 2026-12-21 each PC sample has lr and ipsr. m1_smoke step [2zy]
(Renode)."""
import json
import os
import subprocess
import sys
import tempfile

E = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
bad = []


def check(what, ok, detail=""):
    print("  %s %s (%s)" % ("ok  " if ok else "FAIL", what, str(detail)[:300]))
    if not ok:
        bad.append(what)


def lines(p):
    if not os.path.exists(p):
        return None
    return [json.loads(l) for l in open(p) if l.strip()]


def run_net(td, name, diag, lst="runner-selfcheck.json", tid="T-EMU-01", extra=None):
    env = dict(os.environ)
    env.pop("G7250_CH394_SOCK_DIAG", None)
    env.pop("G7250_WDT_SNAPSHOT", None)
    if diag:
        env["G7250_CH394_SOCK_DIAG"] = diag
    env.update(extra or {})
    env.update({"G7250_LANE_PORT_BASE": "20250", "G7250_LOG_RING": "0x2401E700", "G7250_NO_FIXED_PORTS": "1",
                "G7250_TESTBENCH": os.path.join(E, "tests", "fakebench")})
    d = json.load(open(os.path.join(E, "tests", "fakebench", lst)))
    d["tests"] = [t for t in d["tests"] if t["id"] == tid]
    lp = os.path.join(td, name + ".json")
    json.dump(d, open(lp, "w"))
    rid = "sockdiag-" + name + "-" + str(os.getpid())
    r = subprocess.run([sys.executable, "harness/g7250emu/product_run.py", ".private/bench/net_test.elf", lp, "--run-id", rid],
                       cwd=E, env=env, capture_output=True, text=True, timeout=900)
    res = os.path.join(E, ".private", "product-runs", rid, "result.json")
    st = json.load(open(res))["results"][0]["status"] if os.path.exists(res) else "no result (%s)" % r.stdout[-200:]
    run_net.folder = os.path.join(E, ".private", "product-runs", rid)
    return st


# net_test.elf: the smoke runs this step before its bench build ([6]), so build it here when missing
if not os.path.exists(os.path.join(E, ".private", "bench", "net_test.elf")):
    subprocess.run(["make", "-s", "-C", "firmware-tests/bench", "../../.private/bench/net_test.elf"], cwd=E, capture_output=True)
if not os.path.exists(os.path.join(E, ".private", "bench", "net_test.elf")):
    print("sock_diag_check: FAIL: no .private/bench/net_test.elf (make failed)")
    sys.exit(1)
with tempfile.TemporaryDirectory() as td:
    f1 = os.path.join(td, "all.jsonl")
    st = run_net(td, "all", f1 + ",0,0,1000000000000")
    check("T-EMU-01 with the variable: pass", st == "pass", st)
    L = lines(f1) or []
    evs = [x["ev"] for x in L]
    sends = [x for x in L if x["ev"] == "send"]
    check("the image's TX_WR writes and SEND commands (0x20) are logged", "tx_wr" in evs and any(x["ev"] == "cmd" and x["v"] == 0x20 for x in L),
          sorted(set(evs)))
    check("a send line with its length TX_WR minus TX_RD", bool(sends) and all(x["len"] == (x["tx_wr"] - x["tx_rd"]) & 0xFFFF and x["len"] > 0 for x in sends),
          sends[:2])
    # 2026-12-28 (T-B11-17's one-number skip): the TX buffer's data writes, tx_data lines closed by the next logged event;
    # the bytes written since the previous send match each send's length (net_test writes the datagram, then TX_WR).
    # fsr_read (TX_FSR reads) is not covered: net_test never reads TX_FSR
    per, acc = [], 0
    for x in L:
        if x["ev"] == "tx_data":
            acc += x["bytes"]
        elif x["ev"] == "send":
            per.append((acc, x["len"])); acc = 0
    check("tx_data lines: the data bytes written before each send equal its length", bool(per) and all(a == l for a, l in per), per[:4])
    i = next((k for k, x in enumerate(L) if x["ev"] == "cmd" and x["v"] == 0x20), None)
    after = L[i + 1:i + 6] if i is not None else []
    check("after a SEND: SEND_OK (0x10) cleared in Sn_IR (net_test does not poll Sn_CR or read Sn_IR; reads are logged where an "
          "image makes them)", any(x["ev"] == "ir_clear" and x["v"] & 0x10 for x in L), after)
    check("only socket 0's lines", all(x.get("socket") == 0 for x in L if "socket" in x), sorted(set(x.get("socket") for x in L)))
    f2 = os.path.join(td, "early.jsonl")
    run_net(td, "early", f2 + ",0,0,1000")
    check("a window that ends at 1 ms (before the first datagram): no send line", not [x for x in (lines(f2) or []) if x.get("ev") == "send"],
          lines(f2))
    f3 = os.path.join(td, "none.jsonl")
    run_net(td, "none", "")
    check("without the variable: no file", not os.path.exists(f3))
    f4 = os.path.join(td, "fd.jsonl")
    st = run_net(td, "fd", f4 + ",0,0,1000000000000,1000,58000080:4+E000E104:4+zz:9+r58021010:4", "rx-signal.json", "T-EMU-82")
    check("T-EMU-82 (net_test's Fd: DRDY on EXTI10) with the variable: pass", st == "pass", st)
    A = lines(f4) or []
    W = [x for x in A if x.get("ev") == "exti10_mask"]
    check("the image's write unmasking EXTI10 logged, v 1", any(x["v"] == 1 for x in W), W[:3])
    # the whole word (2026-12-20): imr the word written, its bit 10 equal to v; chg the XOR with the word before,
    # all bits (0xFFFFFFFF) at the first write (the window starts at 0)
    ok_w = bool(W) and all(isinstance(x.get("imr"), str) and isinstance(x.get("chg"), str) for x in W)
    if ok_w:
        words = [int(x["imr"], 16) for x in W]
        chgs = [int(x["chg"], 16) for x in W]
        ok_w = (all(((w >> 10) & 1) == x["v"] for w, x in zip(words, W)) and chgs[0] == 0xFFFFFFFF
                and all(chgs[i] == words[i] ^ words[i - 1] for i in range(1, len(W)))
                and all(x["changed"] == bool(c & 0x400) for x, c in zip(W[1:], chgs[1:])))
    check("each mask line carries the whole word (imr, bit 10 = v) and the bits changed (chg: the XOR with the word "
          "before, all at the first write; bit 10 of chg = changed)", ok_w, W[:3])
    P = [x for x in A if x.get("ev") == "pc"]
    check("PC samples every 1000 us of emulated time, in the image's flash", len(P) > 10 and all(0x08000000 <= int(x["pc"], 16) < 0x08100000 for x in P),
          (len(P), P[:2]))
    # since 2026-12-21: each sample also has LR (hex) and IPSR (the exception number, 0 = thread mode)
    check("each PC sample carries lr (hex) and ipsr (an integer, 0 to 511)",
          bool(P) and all(isinstance(x.get("lr"), str) and int(x["lr"], 16) >= 0 and isinstance(x.get("ipsr"), int)
                          and 0 <= x["ipsr"] < 512 for x in P), P[:2])
    WW = [x for x in A if x.get("ev") == "watch_write"]
    check("the write watch on the EXTI mask register: the image's write with bit 10 set, with its PC", any(int(x["v"]) & 0x400 for x in WW), WW[:2])
    # since 2026-12-27: a second range joined by '+' (NVIC ISER1: net_test enables IRQ 40, bit 8) and a malformed third
    # one left out
    check("a second watch range (NVIC ISER1): net_test's write enabling IRQ 40 (bit 8), with its PC in flash",
          any(x.get("addr") == "0xE000E104" and int(x["v"]) & 0x100 and 0x08000000 <= int(x["pc"], 16) < 0x08100000 for x in WW),
          [x for x in WW if x.get("addr", "").startswith("0xE000")][:2])
    # since 2026-12-27 (fw-m4's rx WATCH log): each watch write carries lr (hex) and svc_us, svc_edge_us (the FPGA
    # model's last DRDY service and its edge: null before the first service, else numbers with the edge not after it)
    def svc_ok(x):
        a, e = x.get("svc_us", "missing"), x.get("svc_edge_us", "missing")
        return (a is None and e is None) or (isinstance(a, (int, float)) and isinstance(e, (int, float)) and e <= a)
    # since 2026-12-27 (fw-m4's PE10 level question): a range with 'r' watches reads; net_test's Fd reads GPIOE IDR
    # (0x58021010) for each byte of a block, so watch_read lines at that address, with PC in flash and lr
    WR = [x for x in A if x.get("ev") == "watch_read"]
    check("a read watch (r58021010:4): net_test's GPIOE IDR reads logged as watch_read with PC in flash and lr",
          bool(WR) and all(x.get("addr") == "0x58021010" and 0x08000000 <= int(x["pc"], 16) < 0x08100000 and isinstance(x.get("lr"), str) for x in WR),
          (len(WR), WR[:2]))
    check("each watch write carries lr (hex) and the last DRDY service (svc_us, svc_edge_us; null before the first)",
          bool(WW) and all(isinstance(x.get("lr"), str) and int(x["lr"], 16) >= 0 and svc_ok(x) for x in WW), WW[:2])
    # (5) G7250_WDT_SNAPSHOT=1 (2026-12-21): T-EMU-10 (the fixture reset.wdt with the hardware trace) gets a wdt_snapshot
    # record before its watchdog reset: pc in the image's flash, sp in RAM, xpsr and ipsr, 64 stack words, the code-like
    # ones in stack_code; without the variable, none
    import glob

    def snaps(folder):
        out = []
        for f in glob.glob(os.path.join(folder, "*", "trace-*.jsonl")):
            out += [x for x in (json.loads(l) for l in open(f) if l.strip()) if x.get("kind") == "wdt_snapshot"]
        return out
    st = run_net(td, "wdton", "", "runner-selfcheck.json", "T-EMU-10", {"G7250_WDT_SNAPSHOT": "1"})
    S = snaps(run_net.folder)
    check("T-EMU-10 with G7250_WDT_SNAPSHOT=1: pass", st == "pass", st)
    ok_s = bool(S) and all(0x08000000 <= int(x["pc"], 16) < 0x08100000 and x["sp"] and 0x20000000 <= int(x["sp"], 16) < 0x38100000
                           and int(x["xpsr"], 16) & 0x1FF == x["ipsr"] and len(x["stack"]) == 64
                           and all(0x08000000 <= int(c, 16) < 0x08100000 and int(c, 16) % 2 == 0 for c in x["stack_code"]) for x in S)
    check("a wdt_snapshot at the watchdog reset: pc in flash, sp in RAM, ipsr = xpsr bits 8:0, 64 stack words, stack_code in flash",
          ok_s, S[:1])
    st = run_net(td, "wdtoff", "", "runner-selfcheck.json", "T-EMU-10")
    check("T-EMU-10 without the variable: pass, no wdt_snapshot", st == "pass" and not snaps(run_net.folder), st)
    # (6) the extra expiry state (2026-12-22): a real expiry (T-EMU-89, net_test's unfed FW watchdog) with the variable:
    # the snapshot has the 100 us ring of the last 2 ms (pc, lr, ipsr each), the EXTI CPU pending register 1, the eight
    # NVIC active words and the FPGA model's DRDY count over the window; reset.wdt (case 5) has no ring
    st = run_net(td, "wdtreal", "", "runner-selfcheck.json", "T-EMU-89", {"G7250_WDT_SNAPSHOT": "1"})
    S6 = snaps(run_net.folder)
    check("T-EMU-89 with G7250_WDT_SNAPSHOT=1: pass", st == "pass", st)
    ok6 = False
    if S6:
        x = S6[0]
        R = x.get("ring") or []
        ok6 = (14 <= len(R) <= 40 and all(0 <= x["t_us"] - r["t_us"] <= 2200 and isinstance(r.get("ipsr"), int) for r in R)
               and isinstance(x.get("exti_cpupr1"), str) and len(x.get("nvic_active") or []) == 8
               and isinstance(x.get("drdy_window_us"), int) and 1800 <= x["drdy_window_us"] <= 2200
               and isinstance(x.get("drdy_in_window"), int) and x["drdy_in_window"] >= 0)
    check("the real expiry's snapshot: a ring of 14 to 40 samples in the last 2.2 ms, EXTI pending, 8 NVIC active words, "
          "the DRDY window of about 2 ms", ok6, json.dumps(S6[:1])[:600])
    check("reset.wdt's snapshot (case 5) has no ring and null DRDY fields", bool(S) and all(not x.get("ring") and x.get("drdy_window_us") is None for x in S),
          S[:1])
print("sock_diag_check: %s" % ("ALL PASS" if not bad else "FAIL: " + "; ".join(bad)))
sys.exit(1 if bad else 0)
