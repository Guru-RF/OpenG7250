"""irq_probe_check.py (2026-12-24, the coordinator for fw-m4's hang-window probe): G7250_IRQ_PROBE through the runner on
net_test's Fd (T-EMU-82, DRDY on EXTI10 = exception 56), windowed from 0.1 s, with G7250_IRQ_PROBE_WORDS naming two of
net_test's own counters (from its symbols) and one address that must be left out. Checked: the boot line (sample_us
1370, the two words, return_hook given); buckets inside the window, exception 56 entered; each bucket's words carry the
two addresses, min and max around first and last, net_test's DRDY count (fd_cnt, its EXTI15_10 handler's) grows in some
bucket and its key-line counter ext_cnt[10] (lines 3-9 only) stays as it was; with
the core's interrupt-end hook, exception-56 returns counted and never more than one above its entries in a bucket (an
entry just before the bucket may return inside it); T-EMU-82 still passes with the probe on. Without the
interrupt-end hook the return counts are null: printed, not a failure (the boot line says so). m1_smoke step [2zz3]
(Renode). The fakebench waits 0.5 s of radio time after T-EMU-82's checks (G7250_FAKEBENCH_WAIT_AFTER), so the
window holds buckets.
2026-12-25 (fw-m4's (b)): every bucket gives pe10_edges, and some bucket counts DRDY edges; a second run with
G7250_IRQ_PROBE_LIGHT=1: the boot line says light, bucket_us 10000 and no return hook; buckets of about 10 ms with
entries and returns null, DRDY edges counted, NVIC ISER1 with IRQ 40 (bit 8) enabled and EXTI IMR1 with line 10
unmasked at the end, the words as in the first run; T-EMU-82 passes.
2026-12-27 (fw-m4 through the coordinator, 702f0eaf): a third run with G7250_IRQ_PROBE_FRAME=1 and the window 0.1 to
0.5 s: T-EMU-82 passes; one dump with why "window end" after the window's end line; its ring_entry lines of
exception 56 each carry lr (an EXC_RETURN, 0xFFFFFFE1 to 0xFFFFFFFD), sp in RAM (0x20000000 to 0x3FFFFFFF), a
stacked_pc in the main flash or RAM, stacked_xpsr with the Thumb bit, basepri 0 to 255 and primask 0 (the entry
happened); exception 70 entries carry none of them.
2026-12-28 (fw-m4 through the coordinator, T-B11-18's long no-service gap): the light run's window is 0.1 to 0.6 s;
each bucket has samples_primask, samples_ipsr0_primask, samples_basepri and samples_ispr40 (at most samples); one dump
with why "window end" after the window's end line, its ring_sample lines with pc, ipsr, primask 0 or 1, basepri and
nvic_ispr1."""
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


# always through make: a kept tree's net_test.elf can predate its source (m5's tree 2: an ELF from 29 Nov without the
# counters), and make rebuilds it when net_test.c is newer
subprocess.run(["make", "-s", "-C", "firmware-tests/bench", "../../.private/bench/net_test.elf"], cwd=E, capture_output=True)
a_ext, a_fd = sym("ext_cnt"), sym("fd_cnt")
if a_ext is not None:
    a_ext += 4 * 10          # ext_cnt[10]: a word that stays put (net_test's ext_take counts lines 3-9 only)
check("net_test's counters found in its symbols", a_ext is not None and a_fd is not None, (a_ext, a_fd))
if bad:
    print("irq_probe_check: FAIL: " + ", ".join(bad)); sys.exit(1)



def run(light, frame=False):
    tag = "light: " if light else "frame: " if frame else ""
    with tempfile.TemporaryDirectory() as td:
        pf = os.path.join(td, "probe.jsonl")
        env = dict(os.environ)
        for k in ("G7250_CH394_SOCK_DIAG", "G7250_WDT_SNAPSHOT", "G7250_IRQ_PROBE_LIGHT", "G7250_IRQ_PROBE_FRAME"):
            env.pop(k, None)
        # the light run's window ends at 0.6 s since 2026-12-28 (its window-end dump is checked)
        env.update({"G7250_IRQ_PROBE": pf + (",100000,500000" if frame else ",100000,600000" if light else ",100000,1000000000"),
                    "G7250_IRQ_PROBE_WORDS": "0x%08X,0x%08X,0x00000010" % (a_ext, a_fd),
                    # T-EMU-82 alone ends near 0.2 s of radio time: 0.5 s more after its checks, so the window holds
                    # several 100 ms buckets (the smoke at e597e486 had the boot line and no bucket)
                    "G7250_FAKEBENCH_WAIT_AFTER": "T-EMU-82:500000",
                    "G7250_LANE_PORT_BASE": "20250", "G7250_LOG_RING": "0x2401E700", "G7250_NO_FIXED_PORTS": "1",
                    "G7250_TESTBENCH": os.path.join(E, "tests", "fakebench")})
        if light:
            env["G7250_IRQ_PROBE_LIGHT"] = "1"
        if frame:
            env["G7250_IRQ_PROBE_FRAME"] = "1"
        d = json.load(open(os.path.join(E, "tests", "fakebench", "rx-signal.json")))
        d["tests"] = [t for t in d["tests"] if t["id"] == "T-EMU-82"]
        lp = os.path.join(td, "list.json")
        json.dump(d, open(lp, "w"))
        rid = "irqprobe-%d%s" % (os.getpid(), "-light" if light else "-frame" if frame else "")
        r = subprocess.run([sys.executable, "harness/g7250emu/product_run.py", ELF, lp, "--run-id", rid],
                           cwd=E, env=env, capture_output=True, text=True, timeout=1200)
        res = os.path.join(E, ".private", "product-runs", rid, "result.json")
        r0 = json.load(open(res))["results"][0] if os.path.exists(res) else {}
        st = r0.get("status", "no result (%s)" % r.stdout[-200:])
        if st != "pass":
            print("  note %sT-EMU-82: %s" % (tag, str({k: r0.get(k) for k in ("reason", "notes")} if r0 else r.stderr[-300:])[:600]))
            for c in r0.get("checks") or []:
                if not c.get("ok"):
                    print("  note   not: %s" % str(c)[:300])
        check(tag + "T-EMU-82 with the probe on: pass", st == "pass", st)
        L = [json.loads(l) for l in open(pf) if l.strip()] if os.path.exists(pf) else []
    if frame:
        ends = [i for i, e in enumerate(L) if e.get("kind") == "window" and e.get("edge") == "end"]
        dumps = [i for i, e in enumerate(L) if e.get("kind") == "dump" and e.get("why") == "window end"]
        check(tag + "one dump with why window end, after the window's end line",
              len(dumps) == 1 and bool(ends) and dumps[0] > ends[0], (ends, dumps))
        R = [e for e in L if e.get("kind") == "ring_entry"]
        R56 = [e for e in R if e.get("exc") == 56]
        R70 = [e for e in R if e.get("exc") == 70]

        def good(e):
            try:
                lr, sp, pc, xp = (int(e[k], 16) for k in ("lr", "sp", "stacked_pc", "stacked_xpsr"))
            except (KeyError, TypeError, ValueError):
                return False
            return (0xFFFFFFE1 <= lr <= 0xFFFFFFFD and 0x20000000 <= sp <= 0x3FFFFFFF
                    and (0x08000000 <= pc < 0x08100000 or 0x20000000 <= pc <= 0x3FFFFFFF) and xp & (1 << 24) != 0
                    and 0 <= e.get("basepri", -1) <= 255 and e.get("primask") == 0)
        check(tag + "exception 56 ring entries with the frame: lr, sp, stacked_pc, stacked_xpsr, basepri, primask 0",
              len(R56) > 0 and all(good(e) for e in R56), (len(R56), [e for e in R56 if not good(e)][:2] or R56[:1]))
        check(tag + "exception 70 entries carry no frame", all("lr" not in e for e in R70), (len(R70), R70[:1]))
        return
    boot = [e for e in L if e.get("kind") == "boot"]
    B = [e for e in L if e.get("kind") == "bucket"]
    want = ["0x%08X" % a_ext, "0x%08X" % a_fd]
    # what the file holds, for a failure's reading: the line kinds, the window edges, errors, the last time
    kinds = {}
    for e in L:
        kinds[e.get("kind")] = kinds.get(e.get("kind"), 0) + 1
    print("  note %sprobe file: %d lines, kinds %s, window %s, errors %s, last t_us %s" % (
        tag, len(L), kinds, [(e.get("edge"), e.get("t_us")) for e in L if e.get("kind") == "window"][:4],
        [e.get("error") for e in L if e.get("kind") == "error"][:3], max([e.get("t_us") or 0 for e in L] or [None])))
    b0 = boot[0] if boot else {}
    if light:
        check(tag + "boot line: sample_us 1370, the two words (the third left out), light, bucket_us 10000, no return hook",
              b0.get("sample_us") == 1370 and b0.get("words") == want and b0.get("light") is True
              and b0.get("bucket_us") == 10000 and b0.get("return_hook") is False and b0.get("edge_count") is True, boot[:1])
        # the last bucket is closed by the window's end (0.6 s since 2026-12-28), so it may be shorter
        spans = [b["t1_us"] - b["t0_us"] for b in B]
        check(tag + "buckets of about 10 ms (9 to 13 ms; the last, closed by the window's end, at most 13), at least 20 of them",
              len(B) >= 20 and all(9000 <= x <= 13000 for x in spans[:-1]) and 0 < spans[-1] <= 13000,
              (len(B), sorted(set(spans))[:6]))
        check(tag + "entries and returns null (no hooks)", bool(B) and all(b.get("entries56") is None and b.get("returns56") is None for b in B),
              [(b.get("entries56"), b.get("returns56")) for b in B[:3]])
        # 2026-12-28 (fw-m4 through the coordinator, T-B11-18's long no-service gap): PRIMASK per sample, two counts per
        # bucket, and a ring dump at the light window's end with PRIMASK in each ring sample
        check(tag + "each bucket: samples_primask, samples_ipsr0_primask, samples_basepri, samples_ispr40: integers, at most samples",
              bool(B) and all(all(isinstance(b.get(k), int) and b[k] <= b["samples"] for k in ("samples_primask", "samples_ipsr0_primask", "samples_basepri", "samples_ispr40"))
                              and b["samples_ipsr0_primask"] <= b["samples_ipsr0"] for b in B),
              [(b.get("samples"), b.get("samples_primask"), b.get("samples_ipsr0"), b.get("samples_ipsr0_primask")) for b in B[:4]])
        ends = [i for i, e in enumerate(L) if e.get("kind") == "window" and e.get("edge") == "end"]
        dumps = [i for i, e in enumerate(L) if e.get("kind") == "dump" and e.get("why") == "window end"]
        RS = [e for e in L if e.get("kind") == "ring_sample"]
        check(tag + "one dump with why window end after the window's end line; ring samples with pc, ipsr and primask 0 or 1",
              len(dumps) == 1 and bool(ends) and dumps[0] > ends[0] and len(RS) > 20
              and all(e.get("primask") in (0, 1) and isinstance(e.get("basepri"), int) and str(e.get("nvic_ispr1", "")).startswith("0x")
                      and str(e.get("pc", "")).startswith("0x") and isinstance(e.get("ipsr"), int) for e in RS),
              (ends, dumps, len(RS), RS[:1]))
    else:
        check("boot line: sample_us 1370, the two words (the third left out), return_hook given, not light",
              b0.get("sample_us") == 1370 and b0.get("words") == want
              and b0.get("return_hook") in (True, False) and b0.get("light") is False and b0.get("bucket_us") == 100000, boot[:1])
        check("buckets inside the window, exception 56 entered", len(B) >= 2 and sum(b["entries56"] for b in B) > 0,
              (len(B), sum(b.get("entries56", 0) for b in B)))
    check(tag + "each bucket gives the core's instruction rate (core_mips above 0)", bool(B) and all((b.get("core_mips") or 0) > 0 for b in B),
          sorted(set(b.get("core_mips") for b in B)))
    check(tag + "DRDY edges at PE10 counted per bucket, some bucket above 0",
          bool(B) and all(isinstance(b.get("pe10_edges"), int) for b in B) and sum(b["pe10_edges"] for b in B) > 0,
          [(b.get("pe10_edges"), b.get("drdy_blocks")) for b in B[:6]])
    last = B[-1] if B else {}
    iser, imr = last.get("nvic_iser1") or ["0x0", "0x0", 0], last.get("exti_imr1") or ["0x0", "0x0", 0]
    check(tag + "the last bucket: NVIC ISER1 with IRQ 40 enabled (bit 8), EXTI IMR1 with line 10 unmasked",
          bool(B) and int(iser[1], 16) & (1 << 8) != 0 and int(imr[1], 16) & (1 << 10) != 0,
          (iser, imr, last.get("exti_rtsr1"), last.get("samples_ipsr71"), last.get("samples_act71")))
    wok = all([w["addr"] for w in b.get("words", [])] == want and all(w["min"] <= min(w["first"], w["last"])
              and w["max"] >= max(w["first"], w["last"]) for w in b["words"]) for b in B)
    grows = any(b["words"][1]["last"] > b["words"][1]["first"] for b in B)
    steady = all(b["words"][0]["min"] == b["words"][0]["max"] for b in B)
    check(tag + "each bucket's words: the two addresses, min and max around first and last; the DRDY count grows in a bucket, "
          "the key-line counter stays",
          bool(B) and wok and grows and steady, [b.get("words") for b in B[:2]])
    if light:
        return
    hooked = b0.get("return_hook") is True
    if hooked:
        r56 = sum(b["returns56"] for b in B)
        check("exception returns: exception 56's counted, at most one above its entries in each bucket",
              r56 > 0 and all(b["returns56"] <= b["entries56"] + 1 for b in B),
              [(b["entries56"], b["returns56"], b["returns56_b10"], b["returns56_b13"], b["returns"], b.get("return_args"), b.get("return_ipsr")) for b in B[:6]])
    else:
        print("  note no interrupt-end hook in this Renode: returns null (%s)" % [b.get("returns56") for b in B[:3]])


run(False)
run(True)
run(False, frame=True)
print("irq_probe_check: %s" % ("ALL PASS" if not bad else "FAIL: " + ", ".join(bad)))
sys.exit(1 if bad else 0)
