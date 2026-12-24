"""Flash work and the store (B2.3 "Flash work", A1.6 "Store writes", A1.8 "Torn boot-record
writes"; 0064, 0065): T-B5-22, T-A1-83, T-A1-85, T-A1-86, T-A1-87. Emulator only, with its flash
controller model (format v1.8): flash.log, flash.timing, flash.fault, power.cut, flash.ecc.

The item written is C-3 maximum continuous TX time (Table M-3 tag 7), set to increasing values
at or below its built-in value: a write that tightens or returns towards the built-in value is
allowed (A1.6), and the values order the writes, so "never an older value" can be judged. The
test puts the value back at the end. The store sectors come from IDENTIFY tag 25 (0062).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import struct
import time

from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .core import Ctx, NotShown, PartSkip, RunnerFault, Skip, test
from .mgmt import config_tlv, tlv
from .p2 import Host, value, wait_reachable
from .update import SECTOR, Updater, image, layout

TAG_TX_TIME = 7
FAULT_FLAGS, FAULT_CODE = 0x0212, 0x0211
WDT_RESET_AT_START, INTERNAL_ERROR = 17, 19
FLASH_BASE = 0x0800_0000
REPLY_S = 15.0  # t_flash_reply (0069)
PROGRAM_MAX_US = 580  # one flash word, the datasheet maximum 0069 uses, where the endpoint gives none


def need(ctx, *fx):
    for f in fx:
        ctx.need(f)


ECC_LIMIT = ("limit of the emulator: a double ECC error shows only in the flash flags, the bus fault the chip gives on the "
             "read is not delivered; a pass does not cover 'without a fault or reset'")


def ecc_bus_fault(ctx) -> bool:
    """emu/bench ff87042: flash.ecc {..., bus_fault: true} (opt-in, listed in fixture_options) makes every read of a
    double-marked word a bus fault on the read instruction, with no fault address, as the chip gives it; cleared by an
    erase or flash.fill."""
    return "bus_fault" in ((ctx.endpoint.get("fixture_options") or {}).get("flash.ecc") or [])


def double_ecc(ctx, address: int) -> bool:
    """A double ECC error at `address`, with the bus fault on every read of it where the endpoint offers it
    (ecc_bus_fault); without it the result says what the emulator cannot show (ECC_LIMIT). A mark the emulator
    says is not in force is not judged: PartSkip, and no pass for the test. True: the bus fault is delivered."""
    bus = ecc_bus_fault(ctx)
    kw = dict(bus_fault=True) if bus else {}
    r = ctx.fixture("flash.ecc", _timeout=63, address=address, type="double", **kw)  # in force within 3 s, or not
    if isinstance(r, dict) and r.get("in_force") is False:
        ctx.no_pass = True
        raise PartSkip(f"not judged: the double ECC error at {address:#x} was not in force (flash.ecc in_force false)")
    if not bus and ECC_LIMIT not in ctx.notes:
        ctx.notes.append(ECC_LIMIT)
    if bus:
        ctx.__dict__["_ecc_bus_set"] = True  # a case set a bus-faulting word: T-A1-92 judges FAULT_FLAGS after it
    return bus


def no_fault_or_reset(ctx, label: str, entries: list | None = None):
    """After a double ECC error with its bus fault delivered: FAULT_FLAGS 0 (handled, no A3.5 fault), and, from
    flash.log, no start after the one that saw the error (the fault made no reset)."""
    ff = fault_flags(ctx)
    ctx.check(f"{label}: the bus fault handled, FAULT_FLAGS 0", ff == 0, f"FAULT_FLAGS {ff}")
    if entries is None:
        return
    ecc = [e.get("boot") for e in entries if e.get("op") == "ecc" and e.get("boot") is not None]
    boots = [e.get("boot") for e in entries if e.get("boot") is not None]
    ctx.check(f"{label}: no reset from the bus fault (no start after the one that saw the error, flash.log)",
              bool(ecc) and max(boots) == min(ecc), f"ecc in start {sorted(set(ecc))}, starts {sorted(set(boots))}")


def flog_start(ctx):
    ctx.fixture("flash.log", action="start")


def flog(ctx, first: int = 0) -> list[dict]:
    """The flash.log entries from number `first` on; dropped entries are a failed check."""
    out: list = []
    for _ in range(1000):
        r = ctx.fixture("flash.log", action="read", **{"from": first + len(out)}) or {}
        out += r.get("entries", [])
        if first + len(out) >= r.get("count", 0):
            if r.get("dropped", 0):
                ctx.check("flash.log: no entries dropped", False, f"dropped {r.get('dropped', 0)}")
            return out
    return out


def store_range(u: Updater):
    lay = layout(u.identify())
    if not lay:
        raise Skip("IDENTIFY has no flash layout (tag 25)")
    first, n = lay[2]
    return FLASH_BASE + first * SECTOR, FLASH_BASE + (first + n) * SECTOR


def in_range(e: dict, lo: int, hi: int) -> bool:
    a = e.get("address")
    a = int(a, 0) if isinstance(a, str) else a
    return a is not None and lo <= a < hi


# The item of an ordinary, appended store write: the TCI allow-list (C-7, tag 11) with one entry
# 10.x.y.z/32 that carries a number. It holds no C-3 item, and a C-3 write always compacts (0072),
# so the TX time (tag 7) no longer serves for store mechanics.
TAG_PLAIN = 11


def plain_entry(v: int) -> bytes:
    return bytes([10]) + (v & 0xFFFFFF).to_bytes(3, "big") + bytes([32])


def plain_raw(u: Updater) -> bytes | None:
    """The allow-list as GET_CONFIG gives it (to put it back), or None."""
    from .mgmt import req_retransmit
    r = req_retransmit(u.c, "GET_CONFIG") if isinstance(u, Updater) else u.c.req("GET_CONFIG")
    if not r or r.get("status") != 0:
        return None
    return tlv(r["payload"]).get(TAG_PLAIN)


def plain(u: Updater) -> int | None:
    """The number of the plain item, or None (not one entry of this form)."""
    v = plain_raw(u)
    return int.from_bytes(v[1:4], "big") if v and len(v) == 5 and v[0] == 10 and v[4] == 32 else None


def set_plain(u: Updater, v: int, window: float | None = None):
    return u.req("SET_CONFIG", config_tlv((TAG_PLAIN, plain_entry(v))), window=window)


def put_plain(u: Updater, raw: bytes | None):
    """Put the allow-list back as it was."""
    if raw is not None:
        u.req("SET_CONFIG", config_tlv((TAG_PLAIN, raw)))


def tx_time(u: Updater) -> int | None:
    from .mgmt import req_retransmit
    r = req_retransmit(u.c, "GET_CONFIG") if isinstance(u, Updater) else u.c.req("GET_CONFIG")
    if not r or r.get("status") != 0:
        return None
    v = tlv(r["payload"]).get(TAG_TX_TIME)
    return struct.unpack(">I", v)[0] if v and len(v) == 4 else None


def set_tx_time(u: Updater, ms: int, window: float | None = None):
    return u.req("SET_CONFIG", config_tlv((TAG_TX_TIME, struct.pack(">I", ms))), window=window)


def fault_flags(ctx) -> int | None:
    with Host(ctx.net) as h:
        for _ in range(5):  # an emulator may run slower than the wall clock
            v = value(h.write([(FAULT_FLAGS, 0)], timeout=0.3), FAULT_FLAGS)
            if v is not None:
                return v
    return None


def secret(ctx) -> bytes:
    from .t_mgmt import secret_of
    return secret_of(ctx)


def mg(ctx, s):
    from .t_update import updating
    return updating(ctx, s, restart_at_end=False)


def compaction_writes(ctx, u: Updater, start_ms: int, lo: int, hi: int, limit: int = 5000, window: float | None = None,
                      write=None):
    """SET_CONFIG with increasing values until flash.log shows an erase of a store sector (a
    compaction); (last value written, number of writes) or None, with the reason in
    ctx._compaction. A write that gets no reply, or another status, still looks at flash.log: the
    erase may have run while the bench waited. ctx._reply: the slowest reply (radio time) and the
    most erases seen for one write (flash.log is read after a slow reply and every 20 writes)."""
    v, seen, progs, worst, most = start_ms, 0, 0, 0.0, 0
    clock = getattr(u.c, "clock", None)
    clock = clock if clock is not None and clock.emu else None
    for n in range(limit):
        v += 1
        w0, t0 = time.monotonic(), clock.now() if clock is not None else 0.0
        r = (write or set_plain)(u, v, window)
        st = r["status"] if r else None
        wall = time.monotonic() - w0
        worst = max(worst, clock.now() - t0 if clock is not None else wall)
        if st == 0 and wall < 0.4 and n % 20 != 19:
            continue  # answered at once: no sector erase in this one
        new = flog(ctx, seen)
        seen += len(new)
        progs += len([e for e in new if e.get("op") == "program" and in_range(e, lo, hi)])
        er = [e for e in new if e.get("op") == "erase" and in_range(e, lo, hi)]
        most = max(most, len(er))
        ctx.__dict__["_last_ok"] = v if st == 0 else v - 1
        ctx.__dict__["_reply"] = (worst, most)
        ctx.__dict__["_compaction"] = (f"{n + 1} writes, {progs} store programs and {len(er)} store erases in flash.log; the last write "
                                       f"({v}) answered {st}" + (f": {u.c.why}" if st is None and getattr(u.c, "why", "") else ""))
        if er:
            return v, n + 1
        if st != 0:
            return None
    return None


def near_compaction(ctx, u: Updater, lo: int, hi: int, start_ms: int, left: int = 0):
    """SET_CONFIG writes until the sector being written has room for `left` more of them: the one
    after those is then expected to need a compaction (a store that appends; the test that uses
    it asks flash.log for the erase). The last value written, or None with the reason in ctx._near."""
    def one(v):
        n0 = len(flog(ctx))
        r = set_plain(u, v)
        progs = [e for e in flog(ctx, n0) if e.get("op") == "program" and in_range(e, lo, hi)]
        return (r["status"] if r else None), progs
    flog_start(ctx)
    v = start_ms
    for _ in range(4):  # two would do; a compaction may fall in one of the first
        v += 1
        st, progs = one(v)
        if st != 0 or not progs:
            ctx.__dict__["_near"] = f"a SET_CONFIG answered {st}, {len(progs)} store programs in flash.log"
            return None
        size = sum(int(e.get("len", 32)) for e in progs)
        a = progs[-1]["address"]
        end = (int(a, 0) if isinstance(a, str) else a) + int(progs[-1].get("len", 32))
        room = lo + ((end - lo + SECTOR - 1) // SECTOR) * SECTOR - end
        n = room // size - left
        if n <= 0:
            return v
        if size < 4096:  # an appended write, not a compaction
            break
    for k in range(n):
        v += 1
        r = set_plain(u, v)
        if not r or r["status"] != 0:
            ctx.__dict__["_near"] = f"write {k + 1} of {n} answered {r['status'] if r else None}"
            return None
    ctx.__dict__["_near"] = f"{n} writes of {size} bytes, room for {left} more"
    return v


def is_erase(e: dict) -> bool:
    return e.get("op") == "erase"


def running(e: dict) -> bool:
    """An erase that has not ended: flash.log lists it with result "running" and a predicted end."""
    return is_erase(e) and e.get("result") == "running"


@test("T-B5-22")
def t_b5_22(ctx: Ctx):
    """B2.3 "during flash work" (0065, 0069): every erase stretched to t_erase_max and every word
    program at its maximum."""
    if "flash.delay" in ctx.endpoint.get("fixtures", []):  # the reference model: the host rule of 0069
        from .t_store import host_rule_on_model
        return host_rule_on_model(ctx)
    need(ctx, "flash.log", "flash.timing")
    s = secret(ctx)
    ft = dict(ctx.endpoint.get("flash_timing", {}))
    t_max = ft.get("t_erase_max_us")
    if not t_max:
        raise Skip("the endpoint gives no flash_timing.t_erase_max_us")
    p_max = ft.get("t_program_max_us") or PROGRAM_MAX_US
    back = stretch(ctx, t_max, p_max)
    try:
        flash_work(ctx, s, t_max)
    finally:
        back()


BUS_DURING = "fpga_bus_during"  # emu 6f5a2be7: per erase and program entry of flash.log, the bus over the operation


WORD = "program_word"  # emu ed82657c: one entry per word program (len 32, the bus from its first write to its end)


def is_word(e: dict) -> bool:
    return WORD in (e.get("op"), e.get("kind"))


def start_unseen(e: dict) -> bool:
    """gate 281 N1 (emu 65190cd1): a word programmed again at the address of the last word that ended is flagged
    start_seen false (on the entry or in its fpga_bus_during): its start is not known, so its bus is not judged."""
    d = e.get(BUS_DURING)
    return e.get("start_seen") is False or (isinstance(d, dict) and d.get("start_seen") is False)


def _addr(e: dict) -> int | None:
    a = e.get("address")
    return None if a is None else (int(a, 0) if isinstance(a, str) else int(a))


def runs_without_words(entries: list[dict]) -> list[dict]:
    """gate 273 N2: with per-word entries on, each "program" entry (a run, or one word) must have its words: len / 32
    program_word entries inside it (the run's "words" where given), always by time (from the run's t_us to its
    t_last_us: emu ed82657c) and, where both give one, by
    address too (gate 274 N1: a store page programmed again after a compaction must not lend its words to another
    run). The runs that do not."""
    words = [e for e in entries if is_word(e)]
    out = []
    for r in (e for e in entries if e.get("op") == "program" and not is_word(e)):
        want = int(r.get("words") or max(1, int(r.get("len", FLASH_WORD)) // FLASH_WORD))
        # emu ed82657c (docs/FLASH-model.md): t_us is the end of programming of the run's first word, t_last_us its
        # last word's; each program_word's t_us its own end of programming, so the words lie in [t_us, t_last_us]
        t0, t1 = r.get("t_us"), r.get("t_last_us", r.get("t_end_us", r.get("t_us")))
        inside = [w for w in words if t0 is not None and t0 <= w.get("t_us", -1) <= (t1 or t0)]
        a = _addr(r)
        if a is not None:
            n = int(r.get("len", FLASH_WORD))
            inside = [w for w in inside if _addr(w) is None or a <= _addr(w) < a + n]
        if len(inside) < want:
            out.append(r)
    return out


def bus_during(entries: list[dict], words: bool = False) -> tuple[list[dict], int]:
    """flash.log's entries that carry fpga_bus_during, and how many of those wanted lack it. words False: the erases
    and the program entries (emu 6f5a2be7: an erase from its start to its end, a program run from its first to its
    last word); words True: the erases and the per-word entries (emu ed82657c), not the runs, so no word is judged
    twice."""
    if words:
        ops = [e for e in entries if e.get("op") == "erase" or is_word(e)]
    else:
        ops = [e for e in entries if e.get("op") in ("erase", "program") and not is_word(e)]
    with_ = [e for e in ops if isinstance(e.get(BUS_DURING), dict)]
    return with_, len(ops) - len(with_)


def _n(v) -> int:
    return int(v or 0)


FLASH_WORD = 32  # bytes in one flash word program (a program entry longer than this is a run of words)


def multi_word(e: dict) -> bool:
    """A program entry that covers a run of words (emu: from the first word's end to the last's, so the gap between
    two words of one write lies inside it); an erase or a single word is not."""
    return e.get("op") == "program" and int(e.get("len", FLASH_WORD)) > FLASH_WORD


def bus_held(ops: list[dict]) -> tuple[list[str], list[str]]:
    """Gate open (fw 8b798c0d; gate 248, 249): (1) STB and CMD low from the operation's start to its end
    (low_held_start, low_held_end, no low_breaks); (2) no FPGA bus frame latched across it (no bus_cycles). The
    failures of each, as text. Only erases and single word programs: spec 29b8cae3 (B2.3) judges each erase and each
    word program; bus cycles between the word programs of one write are allowed (multi_word entries go to bus_runs;
    emu's per-word entries, where offered, are single words and judged here)."""
    low_bad, frame_bad = [], []
    for e in ops:
        d, at = e[BUS_DURING], f"{WORD if is_word(e) else e.get('op')} at {e.get('t_us')}"
        if not (d.get("low_held_start") and d.get("low_held_end") and _n(d.get("low_breaks")) == 0):
            low_bad.append(f"{at}: low_held_start {d.get('low_held_start')}, low_held_end {d.get('low_held_end')}, "
                           f"low_breaks {d.get('low_breaks')}")
        if _n(d.get("bus_cycles")) != 0:
            frame_bad.append(f"{at}: bus_cycles {d.get('bus_cycles')}")
    return low_bad, frame_bad


def bus_runs(ctx, runs: list[dict]) -> None:
    """Gate open: a program entry covering a run of words (until emu gives an entry per word) is judged where the
    hold is kept throughout; where it shows breaks or bus cycles they may lie between two words, which spec does not
    judge (B2.3: each word program), so such an entry is a part, not a fail."""
    if not runs:
        return
    open_ = [e for e in runs if _n(e[BUS_DURING].get("low_breaks")) or _n(e[BUS_DURING].get("bus_cycles"))]
    ctx.check(f"information (not judged): {len(runs)} program entries cover a run of words; {len(runs) - len(open_)} "
              "kept the hold throughout", True,
              f"{len(open_)} with breaks or bus cycles, judged as parts" if open_ else "none with breaks")
    if open_:
        e = open_[0]
        ctx.part(f"the bus between the words of one write: {len(open_)} program entries covering a run of words show "
                 f"breaks or bus cycles (first at {e.get('t_us')}: low_breaks {e[BUS_DURING].get('low_breaks')}, "
                 f"bus_cycles {e[BUS_DURING].get('bus_cycles')}), which may lie between two words; judged per word once "
                 "flash.log gives an entry per word")


def bus_driven(ops: list[dict]) -> list[str]:
    """Gate closed: the operations over which PE0-PE10 were driven (driven_start, driven_end, drive_starts)."""
    return [f"{e.get('op')} at {e.get('t_us')}: driven_start {d.get('driven_start')}, driven_end "
            f"{d.get('driven_end')}, drive_starts {d.get('drive_starts')}"
            for e in ops for d in [e[BUS_DURING]]
            if d.get("driven_start") or d.get("driven_end") or _n(d.get("drive_starts")) != 0]


def bus_hold_check(ctx, entries: list[dict], gate_open: bool) -> None:
    """T-B5-22's bus check across flash work (gate 248, 249; fw 8b798c0d), from flash.log's fpga_bus_during (emu
    6f5a2be7; the gpio trace only samples). Gate open (emu-ddc0): STB and CMD low from every erase or program start to
    its end, and no FPGA bus frame latched across it. Gate closed (emu-keys, repro): no drive on PE0-PE10 over each
    of them. A part where no entry carries the field (an older emulator) or some lack it; never a pass by default.
    With the gate open and per-word entries offered (emu ed82657c), each erase and each word is judged and the run
    entries not at all (spec 29b8cae3: each word program, not the gaps between them); with the gate closed the runs
    are judged, words and gaps alike (no drive over any of it), and the per-word entries not, so no word twice."""
    per_word = gate_open and any(is_word(e) for e in entries)
    ops, missing = bus_during(entries, words=per_word)
    if per_word:  # gate 273 N2: a run without its words would go unjudged: a part
        bare = runs_without_words(entries)
        if bare:
            r = bare[0]
            ctx.part(f"the bus across flash work: {len(bare)} program entries without their program_word entries "
                     f"(first at {r.get('t_us')}, len {r.get('len')}), so their words are not judged")
    what = ("STB and CMD low at every erase and program, no frame latched across it" if gate_open else
            "no drive on PE0-PE10 over every erase and program")
    if not ops:
        ctx.part(f"the bus across flash work ({what}): flash.log carries no {BUS_DURING} (emu 6f5a2be7 or later)")
        return
    if missing:
        ctx.part(f"the bus across flash work: {missing} erase or program entries without {BUS_DURING}, not judged")
    if gate_open:
        runs = [] if per_word else [e for e in ops if multi_word(e)]
        ops = [e for e in ops if per_word or not multi_word(e)]
        unseen = [e for e in ops if is_word(e) and start_unseen(e)]
        if unseen:  # gate 281 N1: a part, those words left out of the checks
            ctx.part(f"the bus across flash work: {len(unseen)} program_word entries with start_seen false (a word "
                     f"programmed again at the last ended word's address, first at {unseen[0].get('t_us')}), not judged")
            ops = [e for e in ops if not (is_word(e) and start_unseen(e))]
        bus_runs(ctx, runs)
        if not ops:
            ctx.part("the bus across flash work: no erase or single word program to judge (only runs of words)")
            return
        low, frame = bus_held(ops)
        kinds = "erases and word programs, program_word" if per_word else "operations"
        ctx.check(f"bus gate open: STB and CMD low from every erase or program start to its end (flash.log "
                  f"{BUS_DURING}; {len(ops)} {kinds})", not low, "; ".join(low[:3]) or "all held low")
        ctx.check(f"bus gate open: no FPGA bus frame latched across an erase or program (flash.log {BUS_DURING} "
                  "bus_cycles)", not frame, "; ".join(frame[:3]) or "none")
    else:
        bad = bus_driven(ops)
        ctx.check(f"bus gate closed: no drive on PE0-PE10 over any erase or program (flash.log {BUS_DURING}; "
                  f"{len(ops)} operations)", not bad, "; ".join(bad[:3]) or "none driven")


def stretch(ctx, erase_us: int, program_us: int | None = None):
    """flash.timing at these values; the function that puts it back (null: the datasheet model, or
    the values the endpoint gave)."""
    ft = dict(ctx.endpoint.get("flash_timing", {}))
    r = ctx.fixture("flash.timing", erase_us=erase_us) or {}
    note = f"erase stretched to {r.get('erase_us', erase_us)} us ({r.get('source', ft.get('source', 'source not named'))})"
    programs = False
    if program_us is not None:
        try:
            ctx.fixture("flash.timing", program_us=program_us)
            programs, note = True, note + f", word program to {program_us} us"
        except Skip as e:
            note += f"; word program not stretched: {e}"
    ctx.notes.append(note)

    def back():
        ctx.fixture("flash.timing", erase_us=ft.get("erase_us"))
        if programs:
            ctx.fixture("flash.timing", program_us=ft.get("program_us"))
    return back


def uptime_sample(ctx, u: Updater):
    """(emulated time before, uptime, emulated time after) one IDENTIFY, in ms; or None."""
    t = lambda: (ctx.fixture("hw.observe") or {}).get("t_us")
    a, up, b = t(), u.identify().get(16, b""), t()
    return (a / 1000, struct.unpack(">I", up)[0], b / 1000) if len(up) == 4 and None not in (a, b) else None


UPTIME_RES_MS = 1.0  # tag 16 counts whole ms
CLOCK_PPM = 50  # "plus the tolerance of the clock it is counted from" (0073): a crystal


def uptime_behind(a, b) -> tuple[float, float]:
    """(least, most) ms by which uptime fell behind emulated time between two uptime_sample()s."""
    up = b[1] - a[1]
    return b[0] - a[2] - up - UPTIME_RES_MS, b[2] - a[0] - up + UPTIME_RES_MS


def judge_uptime(ctx, label: str, a, b, n: int):
    """0073: after n requests with flash work uptime is behind by no more than n ms. Judged on the
    least the two samples leave open, never stricter than the spec."""
    if a is None or b is None:
        ctx.part(f"{label}: uptime over flash work not judged: no hw.observe t_us, or no IDENTIFY")
        return
    least, most = uptime_behind(a, b)
    allowed = n + (b[2] - a[0]) * CLOCK_PPM / 1e6
    ctx.check(f"{label}: uptime behind the emulator's time by no more than {n} ms after {n} requests with flash work (0073)",
              least <= allowed, f"behind by {least:.1f} to {most:.1f} ms over {(b[2] - a[0]) / 1000:.1f} s")


def flash_work(ctx, s: bytes, t_max: int):
    from .t_tx_locked import safe
    from .t_update import facts, newer, pkg, restart, rx_works
    with mg(ctx, s) as u:
        lo, hi = store_range(u)
        old = plain_raw(u)
        flog_start(ctx)
        up0 = (u.identify().get(16) or b"\0\0\0\0")
        obs = "hw.observe" in ctx.endpoint.get("fixtures", [])
        s0 = uptime_sample(ctx, u) if obs else None
        with Host(ctx.net) as h:
            h.start()
            h.recv(0.3)
            res = compaction_writes(ctx, u, 200_000, lo, hi)
            ctx.check("a SET_CONFIG compaction (an erase of a store sector) happened", res is not None,
                      ctx.__dict__.get("_compaction", ""))
            safe(ctx, "after the store compaction")
            h.stop()
        s1 = uptime_sample(ctx, u) if obs else None
        if res is not None:
            judge_uptime(ctx, "the SET_CONFIG writes and their compaction", s0, s1, res[1])
        worst = ctx.__dict__.get("_reply", (0.0, 0))
        ctx.check("each SET_CONFIG: the reply within 15 s of the request, at most one sector erase (0069)",
                  worst[0] <= REPLY_S and worst[1] <= 1, f"slowest reply {worst[0]:.2f} s of radio time, most erases {worst[1]}")
        run, other, ver, lay = facts(ctx, u)
        img = image(2148, seed=522)
        # the update request by request: its reply time and its erases
        u.c.timed, rows, n = True, [], len(flog(ctx))
        from .update import block_payload
        st, step = None, "UPDATE_BEGIN"
        for k in range(-1, (len(img) + 511) // 512):
            step = "UPDATE_BEGIN" if k < 0 else f"UPDATE_BLOCK {k}"
            r = u.begin(pkg(img, newer(ver), other)) if k < 0 else u.req("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512]))
            st = r["status"] if r else None
            new = flog(ctx, n)
            n += len(new)
            rows.append((step, st, round(getattr(u.c, "reply_s", 0.0), 2), len([e for e in new if is_erase(e)])))
            if st == 64:  # room made in the store (its one erase): the block again as a new request
                r = u.req("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512]))
                st = r["status"] if r else None
                new = flog(ctx, n)
                n += len(new)
                rows.append((step + " again", st, round(getattr(u.c, "reply_s", 0.0), 2), len([e for e in new if is_erase(e)])))
            if st != 0:
                break
        u.c.timed = False
        judge_uptime(ctx, "the update's requests", s1, uptime_sample(ctx, u) if obs else None, len(rows))
        ctx.check("an update (its slot erases) transferred", st == 0, u.said(step, st))
        ctx.check("each update request: the reply within 15 s, at most one sector erase (0069)",
                  all(t <= REPLY_S and e <= 1 for _, _, t, e in rows), f"{rows}")
        ctx.eq("each block counted once although retransmissions arrive during the work (UPDATE_STATUS received)",
               (u.status() or {}).get("received"), (len(img) + 511) // 512)
        u.req("UPDATE_ABORT")
        safe(ctx, "after the update's erases")
        entries = flog(ctx)
        erases = [e for e in entries if is_erase(e)]
        ctx.check("every erase took the stretched time", bool(erases) and all(
            (e.get("t_end_us", 0) - e.get("t_us", 0)) >= t_max * 0.99 for e in erases), f"{len(erases)} erases")
        from .p2 import need_record
        with Host(ctx.net) as h2:
            gate_open = bool(need_record(ctx, h2)[0x0C] & 1)  # streams bit 0: DDC0 offered, the bus gate open (0042)
        open_ = [e for e in entries if e.get("op") in ("erase", "program") and e.get("fpga_bus") != "idle"]
        if not gate_open:
            ctx.check("bus gate closed: no MCU drive on PE0-PE10 for the whole run, fpga_bus idle at every erase and "
                      "program (B2.3; c602628)", not open_,
                      f"{len(open_)} operations with the bus driven, first {open_[0]}" if open_ else "all idle")
        # gate open: flash.log's older fpga_bus field is not judged (there "not idle" means STB driven low at the
        # start, the hold itself; emu, 22 Dec, on 8b798c0d); fpga_bus_during judges the hold (bus_hold_check)
        bus_hold_check(ctx, entries, gate_open)
        ff = fault_flags(ctx)
        ctx.check("no watchdog reset (FAULT_FLAGS bit 17 clear, WDT_RESET_AT_START)", ff is not None and not ff >> WDT_RESET_AT_START & 1,
                  f"FAULT_FLAGS {ff}")
        up1 = u.identify().get(16) or b"\0\0\0\0"
        ctx.check("no reset at all: uptime went on", struct.unpack(">I", up1)[0] > struct.unpack(">I", up0)[0],
                  f"uptime {struct.unpack('>I', up0)[0]} -> {struct.unpack('>I', up1)[0]} ms")
        if old is not None:
            put_plain(u, old)
    with mg(ctx, s) as u:
        restart(ctx, u)
        ctx.check("after it the management channel goes on", bool(u.identify()), f"no IDENTIFY: {u.c.why}")
    ctx.check("after it RX goes on (a session gets status packets)", rx_works(ctx), "no status packet")
    with Host(ctx.net) as h:
        ctx.check("after it discovery goes on", any(h.discover(0.5) for _ in range(4)), "no discovery reply")
    ctx.notes.append("an installer sector is not run (streaming installer, A1.8a: phase 2)")
    if "gpio.force" in ctx.endpoint.get("fixtures", []):
        erase_force_cases(ctx, s, t_max)
    else:
        ctx.notes.append("TX path check across an erase (f00162e) not run: no gpio.force")


def post_until_erase(ctx, u: Updater, hdr: bytes, img: bytes):
    """Send UPDATE_BEGIN, then the blocks, each without waiting for its reply, until flash.log
    shows an erase (a reply comes only after the erase its request caused, 0069, so waiting for it
    would miss the erase); (the erase entry, the request still unanswered or None)."""
    from .update import begin_payload, block_payload
    cmds = [("UPDATE_BEGIN", begin_payload(0, hdr))]
    cmds += [("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512])) for k in range((len(img) + 511) // 512)]
    for cmd, payload in cmds:
        data = u.post(cmd, payload)
        if data is None:
            return None, None
        w0, reply = time.monotonic(), None
        while reply is None and time.monotonic() - w0 < 60:
            er = [e for e in flog(ctx) if running(e)]
            if er:
                return er[0], data
            got = u.c.listen(data, 0.05)
            reply = got[0] if got else None
        if reply is None:
            reply = u.collect(data, cmd)
        er = [e for e in flog(ctx) if is_erase(e)]
        if er:
            return er[0], None  # already over: the trace check says so
        if not reply or reply["status"] != 0:
            return None, None
    return None, None


def erase_force_cases(ctx, s: bytes, t_max: int):
    """0066 addendum (f00162e): a Table A3-6 pin forced during a stretched erase gives
    TX_PATH_NOT_BLOCKED no later than 20 ms after the erase ends; forced and released within the
    erase (5 ms, under the 10 ms of the check) gives no fault. The erase comes from an update; the
    force is placed once flash.log shows the erase started and checked against its t_us..t_end_us
    by the hw.trace force event of this case; the fault time is the console line naming the pin
    (console.log), on the same clock."""
    from .t_a3 import console_line_t_us, fault16, faults, wait_radio
    from .trace import load
    from .t_update import facts, newer, pkg, restart

    def forces() -> list[dict]:
        return [e for e in load(ctx.trace_file) if e.get("kind") == "force" and e.get("pin") == "PF4"] if ctx.trace_file else []

    for case, kw in (("held", dict(level=0, target="idr")),
                     ("a 5 ms pulse", dict(level=0, target="idr", duration_us=5000))):
        with mg(ctx, s) as u:
            run, other, ver, lay = facts(ctx, u)
            flog_start(ctx)
            before = len(forces())
            img = image(2148, seed=523)
            er, data = post_until_erase(ctx, u, pkg(img, newer(ver), other), img)
            if not ctx.check(f"{case}: an erase started (flash.log)", er is not None, f"no erase in flash.log {u.c.why}"):
                u.req("UPDATE_ABORT")
                restart(ctx, u)
                continue
            ctx.fixture("gpio.force", pin="PF4", **kw)
            try:
                if data is not None:
                    u.collect(data, "the request that caused the erase")  # its reply comes after the erase
                wait_radio(ctx, 50)
                er = [e for e in flog(ctx) if is_erase(e)]
                start, end = er[0].get("t_us", 0), er[0].get("t_end_us", 0)
                mine = forces()[before:]
                inside = None
                if mine:
                    inside = ctx.check(f"{case}: the force fell inside the erase (hw.trace force event)",
                                       start <= mine[0]["t_us"] <= end, f"force at {mine[0]['t_us']} us, erase {start}-{end} us")
                else:
                    ctx.notes.append(f"{case}: the force time not checked against the erase: no hw.trace force event")
                code, flags = faults(ctx)
                if case == "held":
                    ctx.check("held: TX_PATH_NOT_BLOCKED raised", fault16(code, flags), f"FAULT_CODE {code}, FAULT_FLAGS {flags}")
                    t = console_line_t_us(ctx, "PF4", after_us=start)
                    if t is None:
                        ctx.notes.append("held: the fault time not judged: no console.log, or no line naming PF4 since the erase began")
                    else:
                        ctx.check("held: no later than 20 ms after the erase ends (console line vs t_end_us, emulated)",
                                  t - end <= 20_000, f"fault line at {t} us, erase end {end} us")
                elif inside is False:
                    ctx.notes.append("a 5 ms pulse: not judged, it fell outside the erase")
                else:
                    ctx.check("a 5 ms force within the erase gives no fault", not fault16(code, flags),
                              f"FAULT_CODE {code}, FAULT_FLAGS {flags}")
            finally:
                ctx.fixture("gpio.force", pin="PF4", level=None, target="idr")
            u.req("UPDATE_ABORT")
            restart(ctx, u)


def stream_reason10(ctx) -> bool:
    """A run request is answered with STREAM_STATUS reason 10 (update in progress)."""
    from .p2 import PORT_REG, STREAM_STATUS, parse_regs
    with Host(ctx.net) as h:
        for _ in range(20):
            h.keepalive()
            for _, d, _ in h.recv(0.2, PORT_REG):
                v = value(parse_regs(d), STREAM_STATUS)
                if v is not None and v & 0x7F == 10:
                    h.running = False
                    return True
        h.running = False
    return False


def after_write_failure(ctx, s: bytes):
    """A1.8 "Write failure" (0074): the erase that fails is the one of the second sector, 60 s after the
    last block answered 0, so that a 55 that restarted the 10 minutes would show."""
    from .t_update import advance, expect_restart_at, facts, newer, pkg, restart, slot_bytes
    from .update import block_payload
    if "time.advance" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the 10 minutes after a write failure not run: no time.advance")
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        if slot_bytes(lay, other) < 2 * SECTOR:
            ctx.part("after a write failure: the slot has one sector only, no block of a transfer begins another")
            return
        img = image(SECTOR + 1024, seed=853)
        r = u.begin(pkg(img, newer(ver), other))
        if not ctx.eq("after a write failure: UPDATE_BEGIN accepted", r["status"] if r else None, 0):
            restart(ctx, u)
            return
        st, _ = u.blocks(img[:SECTOR])
        if not ctx.eq("after a write failure: the first sector's blocks", st, 0):
            restart(ctx, u)
            return
        clock = u.c.clock
        t0 = clock.now()
        timed = "time.advance" in ctx.endpoint.get("fixtures", [])
        if timed:
            advance(ctx, 60)
        ctx.fixture("flash.fault", op="erase", flag="PGSERR")
        k = SECTOR // 512
        r = u.req("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512]))
        st = r["status"] if r else None
        if st == 0:
            ctx.part("after a write failure: the block that begins the second sector was answered 0, its erase came earlier")
            restart(ctx, u)
            return
        ctx.eq("an UPDATE_BLOCK whose erase ends with an error flag: 55", st, 55)
        ctx.eq("after it UPDATE_STATUS reports idle", (u.status() or {}).get("state"), 0)
        ctx.check("after it a run request gets reason 10 (update in progress)", stream_reason10(ctx), "no STREAM_STATUS with reason 10")
        if timed:
            expect_restart_at(ctx, u, "the last block answered 0, then the 55", 600, clock.now() - t0)
        else:
            restart(ctx, u)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        ctx.fixture("flash.fault", op="erase", flag="PGSERR")
        img = image(2148, seed=854)
        st, step = u.full(img, pkg(img, newer(ver), other))
        if ctx.eq("a second write failure: 55", st, 55):
            r = u.begin(pkg(img, newer(ver), other))
            ctx.eq("after the 55 a new UPDATE_BEGIN is accepted", r["status"] if r else None, 0)
        restart(ctx, u)


T_ERASE_MAX_US = 4_000_000  # t_erase_max where the endpoint gives none (0081: the give-up at 8 s)


def late_erase(ctx) -> bool:
    """Arm the next erase to end without an error flag 100 ms after the firmware's give-up at
    2 x t_erase_max (0081; flash.fault end_after_us: result 'late', duration_us = N). False, and no
    pass for the test, where the runner does not offer it (the case is then a part)."""
    t_max = dict(ctx.endpoint.get("flash_timing", {})).get("t_erase_max_us") or T_ERASE_MAX_US
    try:
        ctx.fixture("flash.fault", op="erase", end_after_us=int(round(2 * t_max)) + 100_000)  # an integer: emu refuses any other
        return True
    except Skip as e:
        ctx.no_pass = True
        ctx.part(f"{LATE_END} ({e})")
        return False


LATE_END = "an erase that ends late (flash.fault end_after_us, 0081) not offered: those cases not run, no pass"


def late_entry(ctx) -> dict | None:
    return next((e for e in flog(ctx) if is_erase(e) and e.get("result") == "late"), None)


def late_end(ctx, s: bytes):
    """T-A1-85, 0081 point 1: an erase that ends without an error flag 100 ms after the give-up, for a
    SET_CONFIG and for an update: 55 within 15 s of the request and within 0.5 s of the erase's end,
    the configuration or the running image as before, INTERNAL_ERROR raised; after the SET_CONFIG RX goes on,
    after the update the update state holds (a run request gets reason 10). The reply
    time is read on the radio's clock right after the reply: an upper bound."""
    from .t_details import c3_rewrite
    from .t_update import facts, newer, pkg, restart, rx_works
    from .update import begin_payload, block_payload

    def judge(label: str, u, st, dt, t_reply, update: bool = False):
        ctx.eq(f"{label}: 55", st, 55)
        ctx.check(f"{label}: the 55 within 15 s of the request (radio time)", dt is not None and dt <= REPLY_S, f"after {dt} s")
        e = late_entry(ctx)
        end = None if e is None else e.get("t_end_us") or (e["t_us"] + e["duration_us"] if "t_us" in e and "duration_us" in e else None)
        if end is None:
            ctx.part(f"{label}: within 0.5 s of the erase's end not judged: no 'late' erase entry with t_end_us in flash.log")
        else:
            ctx.check(f"{label}: the 55 within 0.5 s of the erase's end (radio clock, upper bound)",
                      t_reply is not None and t_reply - end / 1e6 <= 0.5, f"reply by {t_reply} s, erase end {end / 1e6} s")
        ff = fault_flags(ctx)
        ctx.check(f"{label}: INTERNAL_ERROR (class 2) raised", ff is not None and ff >> INTERNAL_ERROR & 1, f"FAULT_FLAGS {ff}")
        if update:  # after the update's 55 the update state holds (B2.3, A1.8 "Write failure"; spec 68c0ff5)
            ctx.check(f"{label}: the update state holds, a run request gets reason 10", stream_reason10(ctx),
                      "no STREAM_STATUS with reason 10")
        else:
            ctx.check(f"{label}: RX goes on", rx_works(ctx), "no status packet")

    def timed(u, cmd, payload):
        u.c.timed = True
        try:
            r = u.req(cmd, payload)
            return (r["status"] if r else None), getattr(u.c, "reply_s", None), u.c.clock.now() if r else None
        finally:
            u.c.timed = False

    with mg(ctx, s) as u:
        old = items(u)
        payload = c3_rewrite(old)
        label = "a SET_CONFIG whose erase ends late (a C-3 write: one compaction)"
        if payload is None:
            ctx.part(f"{label}: not run, GET_CONFIG gives no TX time")
        else:
            flog_start(ctx)
            if not late_erase(ctx):
                return
            st, dt, t_reply = timed(u, "SET_CONFIG", payload)
            judge(label, u, st, dt, t_reply)
            ctx.eq(f"{label}: the configuration read back is the old one", items(u), old)
        restart(ctx, u)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img = image(2148, seed=855)
        label = "an update whose erase ends late"
        steps = [("UPDATE_BEGIN", begin_payload(0, pkg(img, newer(ver), other)))]
        steps += [("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512])) for k in range((len(img) + 511) // 512)]
        flog_start(ctx)
        if not late_erase(ctx):
            return
        st = dt = t_reply = None
        for cmd, payload in steps:
            st, dt, t_reply = timed(u, cmd, payload)
            if st != 0:
                break
        if st == 0:
            ctx.part(f"{label}: not run, every step answered 0 (no erase came)")
        else:
            judge(f"{label} ({cmd}), a write failure", u, st, dt, t_reply, update=True)
            ctx.eq(f"{label}: the running image unchanged", u.identify().get(23, b"")[:1], bytes([run]))
        restart(ctx, u)


def hung_reply(ctx, u: Updater, cmd: str, payload: bytes, label: str):
    """A signed request whose flash work never ends (0081 point 2): sent and retransmitted as a host does
    for 16 s of radio time; no reply comes before the watchdog reset, so the first reply is the one to a
    retransmission after the restart. (the reply or None, whether the request was sent)."""
    data = u.post(cmd, payload)
    if data is None:
        return None, False
    r = u.collect(data, label)
    if r is None:  # the restart came after the 16 s: the same datagram again once it is reachable
        wait_reachable(ctx, label)
        r = u.collect(data, label)
    return r, True


def never_ends(ctx, s: bytes):
    """T-A1-85, 0081 point 2: with an erase that never ends, for a SET_CONFIG and for an update, no reply
    is sent, the watchdog resets the processor, the store and the boot record are as before,
    WDT_RESET_AT_START is reported, and a retransmission after the restart gets 33."""
    from .t_details import c3_rewrite
    from .t_update import facts, newer, pkg, restart
    from .update import begin_payload, block_payload

    def judge(label: str, r, old_store, run: int, tag10):
        st = r["status"] if r else None
        ctx.check(f"{label}: no reply before the reset; a retransmission after the restart gets 33", st == 33,
                  f"answered {st}" + ("" if r else f": {u.c.why}"))
        wait_reachable(ctx, label)
        ff = fault_flags(ctx)
        ctx.check(f"{label}: the watchdog reset the processor, WDT_RESET_AT_START reported", ff is not None and
                  ff >> WDT_RESET_AT_START & 1, f"FAULT_FLAGS {ff}")
        t = u.identify()
        ctx.eq(f"{label}: the boot record as before (running slot, tag 10)", (t.get(23, b"")[:1], t.get(10)), (bytes([run]), tag10))
        ctx.eq(f"{label}: the store as before (GET_CONFIG)", items(u), old_store)

    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        tag10 = u.identify().get(10)
        old = items(u)
        payload = c3_rewrite(old)
        if payload is None:
            ctx.part("a SET_CONFIG whose erase never ends: not run, GET_CONFIG gives no TX time (the C-3 write that compacts)")
        else:
            label = "a SET_CONFIG whose erase never ends (a C-3 write: one compaction)"
            ctx.fixture("flash.fault", op="erase", never_end=True)
            r, sent = hung_reply(ctx, u, "SET_CONFIG", payload, label)
            if not sent:
                ctx.part(f"{label}: not run, no challenge ({u.c.why})")
            else:
                judge(label, r, old, run, tag10)
        restart(ctx, u)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        tag10 = u.identify().get(10)
        old = items(u)
        img = image(2148, seed=852)
        label = "an update whose erase never ends"
        ctx.fixture("flash.fault", op="erase", never_end=True)
        steps = [("UPDATE_BEGIN", begin_payload(0, pkg(img, newer(ver), other)))]
        steps += [("UPDATE_BLOCK", block_payload(k, img[512 * k:512 * k + 512])) for k in range((len(img) + 511) // 512)]
        r = None
        for cmd, payload in steps:
            r, sent = hung_reply(ctx, u, cmd, payload, f"{label} ({cmd})")
            if not sent or (r and r["status"] != 0):
                break
        if r is not None and r["status"] == 0:
            ctx.part(f"{label}: not run, every step answered 0 (no erase came)")
        else:
            judge(label, r, old, run, tag10)
        restart(ctx, u)


@test("T-A1-85", whole=True)
def t_a1_85(ctx: Ctx):
    """B2.3 "flash work that fails" (0065)."""
    need(ctx, "flash.fault")
    s = secret(ctx)
    from .t_update import facts, newer, pkg, restart, rx_works
    with mg(ctx, s) as u:
        old = plain_raw(u)
        ctx.fixture("flash.fault", op="program", flag="PGSERR")
        r = set_plain(u, 200_001)
        ctx.eq("a store write whose flash write ends with an error flag: SET_CONFIG 55", r["status"] if r else None, 55)
        ctx.eq("the configuration read back is the old one", plain_raw(u), old)
        ff = fault_flags(ctx)
        ctx.check("INTERNAL_ERROR (class 2) raised: FAULT_FLAGS bit 19", ff is not None and ff >> INTERNAL_ERROR & 1, f"FAULT_FLAGS {ff}")
        ctx.check("RX goes on", rx_works(ctx), "no status packet")
        restart(ctx, u)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        ctx.fixture("flash.fault", op="erase", flag="PGSERR")
        img = image(2148, seed=851)
        st, step = u.full(img, pkg(img, newer(ver), other))
        ctx.eq("an update whose erase ends with an error flag: a write failure, 55 before UPDATE_VERIFY", (st, step != "UPDATE_VERIFY"), (55, True))
        ff = fault_flags(ctx)
        ctx.check("INTERNAL_ERROR raised", ff is not None and ff >> INTERNAL_ERROR & 1, f"FAULT_FLAGS {ff}")
        ctx.eq("the running image unchanged", u.identify().get(23, b"")[:1], bytes([run]))
        restart(ctx, u)
    after_write_failure(ctx, s)
    late_end(ctx, s)
    never_ends(ctx, s)
    ctx.notes.append("'each is logged': the log text is not specified; judged in the log by a new entry only where the radio was not reset")


def words(e: dict) -> int:
    return int(e.get("len", 32) or 32) // 32


def cuts_of(entries: list[dict]) -> list[dict]:
    """The entries a planned power cut ended, without emu's per-word entries (gate 281 F1, emu 65190cd1: a program cut
    gives the cut word's program_word entry and then the run's program entry, both result 'cut'; the run entry is the
    one judged)."""
    return [e for e in entries if e.get("result") == "cut" and not is_word(e)]


def cut_entry(entries: list[dict], op: str) -> dict | None:
    """The entry of a planned power cut: the one operation of this reading that it ended."""
    cuts = cuts_of(entries)
    return cuts[0] if len(cuts) == 1 and cuts[0].get("op") == op else None


def cut_at_word(entries: list[dict], k: int) -> bool:
    """A program was cut in the k-th word since the reading began: k - 1 words complete (k when the
    torn word is counted), in earlier entries and in the cut one."""
    e = cut_entry(entries, "program")
    if e is None:
        return False
    before = sum(words(x) for x in entries[:entries.index(e)] if x.get("op") == "program" and x.get("result") == "ok")
    w = e.get("words_written")
    return w is not None and (before + w in (k - 1, k) or w in (k - 1, k))


def torn_address(e: dict) -> int | None:
    """The word a program cut tore: the entry's 'torn' field, else its address + words_written words."""
    a = e.get("torn")
    if a is None and e.get("address") is not None and e.get("words_written") is not None:
        b = e["address"]
        a = (int(b, 0) if isinstance(b, str) else b) + 32 * int(e["words_written"])
    return int(a, 0) if isinstance(a, str) else a


def word_addresses(entries: list[dict], lo: int, hi: int) -> list[int]:
    """The addresses of the words programmed in [lo, hi), in order."""
    out = []
    for e in entries:
        if e.get("op") == "program" and in_range(e, lo, hi) and e.get("result") == "ok":
            a = int(e["address"], 0) if isinstance(e["address"], str) else e["address"]
            out += [a + 32 * i for i in range(words(e))]
    return out


def cut_placed(entries: list[dict], k: int, ref: list[int]) -> tuple[bool, str]:
    """A program cut in the k-th word: by the word count (cut_at_word), or by the torn word being the
    k-th word of an uncut reference write of the same kind (ref). (placed, what the entry shows)."""
    e = cut_entry(entries, "program")
    if e is None:
        return False, f"cut entries {cuts_of(entries)[:2]}"
    torn = torn_address(e)
    if cut_at_word(entries, k) or (torn is not None and len(ref) >= k and torn == ref[k - 1]):
        return True, ""
    before = sum(words(x) for x in entries[:entries.index(e)] if x.get("op") == "program" and x.get("result") == "ok")
    return False, (f"words before the cut {before}, words_written {e.get('words_written')}, torn "
                   f"{torn if torn is None else hex(torn)}, word {k} of the reference at {hex(ref[k - 1]) if len(ref) >= k else None}")


def planned_cuts_seen(ctx, missing: list[str]):
    """A planned cut without its own flash.log entry is never a pass: a part with its reason, and no pass
    for the test (the cut did not come where planned, so the case says nothing either way)."""
    if missing:
        ctx.part("power.cut: no flash.log entry of the planned cut, those cases not judged: " + "; ".join(missing))
        ctx.no_pass = True


@test("T-A1-86", whole=True)
def t_a1_86(ctx: Ctx):
    """A1.6 "Store writes" (0065): a power loss after each word of a store write, and during the
    erase of the other store sector in a compaction. Each cut is judged by its own flash.log entry."""
    need(ctx, "flash.log", "power.cut")
    s = secret(ctx)
    with mg(ctx, s) as u:
        old = plain_raw(u)
    v = 210_000
    accepted = v
    with mg(ctx, s) as u:
        r = set_plain(u, v)
        if not ctx.eq("a first write answered 0", r["status"] if r else None, 0):
            return
    rows, missing, armed, whole = [], [], False, False
    for k in range(1, 65):
        v += 1
        with mg(ctx, s) as u:
            flog_start(ctx)
            ctx.fixture("power.cut", after_flash_words=k)  # tears the k-th word after the call (v1.8)
            r = set_plain(u, v, window=3.0)  # the power is cut: no reply is expected
            answered0 = r is not None and r["status"] == 0
        wait_reachable(ctx, f"power cut after word {k}")
        with mg(ctx, s) as u:
            got = plain(u)
            entries = flog(ctx)
        cut = any(e.get("result") == "cut" for e in entries)
        rows.append((k, answered0, cut, got))
        ok = got in (accepted, v) and (not answered0 or got == v)
        if not ok:
            ctx.check(f"after a cut at word {k}: old ({accepted}) or new ({v}) value, a write answered 0 kept", False,
                      f"read {got}, answered 0: {answered0}, cut seen: {cut}")
        if got in (accepted, v):
            accepted = got
        if not cut:
            # the write ended before word k: every word of it has been cut once, if k > 1
            n = sum(words(e) for e in entries if e.get("op") == "program")
            whole = k > 1 and n < k and answered0
            if not whole:
                missing.append(f"word {k} ({n} words programmed, answered 0: {answered0})")
            armed = True
            break
        if not cut_at_word(entries, k):
            missing.append(f"word {k} (cut entry {cuts_of(entries)})")
    ctx.check("every word of a store write cut once, each by its own flash.log entry", whole and not missing,
              f"{len(rows) - 1} words; missing {missing}")
    ctx.check("each item old or new, never a mix or older, a write answered 0 kept, the value never goes back",
              all(g is not None and g >= 210_000 for _, _, _, g in rows), str(rows[-5:]))
    for n in range(8):  # the cut that did not fire is still armed: let it fire in a write of its own
        if not armed:
            break
        v += 1
        with mg(ctx, s) as u:
            flog_start(ctx)
            set_plain(u, v, window=3.0)
        wait_reachable(ctx, "the cut left armed")
        with mg(ctx, s) as u:
            armed = not any(e.get("result") == "cut" for e in flog(ctx))
            got = plain(u)
            ctx.check("after the cut left armed: old or new value", got in (accepted, v), f"read {got}, {accepted} or {v}")
            accepted = got if got in (accepted, v) else accepted
    if armed:
        ctx.notes.append("the last word cut did not fire in 8 more writes: taken as no longer armed")
    for frac in (0.1, 0.5, 0.9):
        with mg(ctx, s) as u:
            lo, hi = store_range(u)
            flog_start(ctx)
            ctx.fixture("power.cut", during_erase=frac)
            res = compaction_writes(ctx, u, accepted, lo, hi)
            last = ctx.__dict__.get("_last_ok", accepted)
        wait_reachable(ctx, f"power cut during a compaction erase at {frac}")
        with mg(ctx, s) as u:
            got = plain(u)
            e = cut_entry(flog(ctx), "erase")
            done = (e or {}).get("fraction_done")
            if e is None or done is None or abs(done - frac) > 0.02 or not in_range(e, lo, hi):
                missing.append(f"erase at {frac} (entry {e}; {ctx.__dict__.get('_compaction', '')})")
                if e is None and not drop_cut(ctx, f"the compaction erase cut at {frac}"):
                    break  # still armed: it would cut a later case's own flash work
                continue
            ctx.check(f"a cut during the erase of the other store sector at {frac}: the last write answered 0, or the one cut, is read",
                      got in (last, last + 1), f"read {got}, last answered {last}")
            if got:
                accepted = got
    with mg(ctx, s) as u:
        if old is not None:
            put_plain(u, old)
    if not still_armed(ctx, "the C-3 writes of 0072"):
        c3_writes(ctx, s, missing)
    planned_cuts_seen(ctx, missing)


# ---------------- T-A1-86, 0072: C-3 writes ----------------
TAG_GW = 4  # the C-1 item of the mixed writes: the gateway, which ends no session (A1.6 C-1)
LOST_LINE = "config: C-3 lost, TX closed until rewritten"


def items(u: Updater) -> dict:
    from .mgmt import req_retransmit
    r = req_retransmit(u.c, "GET_CONFIG") if isinstance(u, Updater) else u.c.req("GET_CONFIG")
    return tlv(r["payload"]) if r and r.get("status") == 0 else {}


def c3_c1(u: Updater) -> tuple:
    """(TX time, gateway) as GET_CONFIG gives them."""
    c = items(u)
    tx = c.get(TAG_TX_TIME)
    return (struct.unpack(">I", tx)[0] if tx and len(tx) == 4 else None), c.get(TAG_GW)


def set_c3_c1(u: Updater, ms: int, gw: bytes | None, window: float | None = None):
    its = [(TAG_TX_TIME, struct.pack(">I", ms))] + ([(TAG_GW, gw)] if gw is not None else [])
    return u.req("SET_CONFIG", config_tlv(*its), window=window)


def lost_lines(ctx, u: Updater, first: int) -> int:
    from .mgmt import read_log
    return sum(e[2] == LOST_LINE for e in read_log(u.c, first))


def log_end(u: Updater) -> int:
    from .mgmt import read_log
    return max([e[0] for e in read_log(u.c)], default=-1)


def drop_cut(ctx, label: str) -> bool:
    """A planned plain cut that did not fire is still armed and would cut a later case's own flash work:
    a power cycle drops it (a plain cut does not survive one). False, with the later cut cases not run,
    where power.cycle is not offered. (v1.11) Where fixture_options offers power.cut's clear, the clear drops it,
    with no power cycle."""
    if "clear" in ((ctx.endpoint.get("fixture_options") or {}).get("power.cut") or []):
        r = ctx.fixture("power.cut", clear=True) or {}
        ctx.notes.append(f"{label}: the unfired cut dropped by power.cut clear (cleared {r.get('cleared')})")
        return True
    if "power.cycle" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("power.cycle")
        wait_reachable(ctx, f"{label}: the unfired cut dropped by a power cycle")
        return True
    ctx.__dict__["_armed"] = label
    return False


def still_armed(ctx, what: str) -> bool:
    label = ctx.__dict__.get("_armed")
    if label:
        ctx.part(f"{what}: not run, the cut of '{label}' did not fire and stays armed (no power.cycle to drop it)")
    return bool(label)


COMPACTION = "store: compaction ({})"  # 0104 (accepted 5 Dec 2026): every compaction is logged with its cause (A1.6, A1.7)


def compaction_cause(ctx, u, n0: int, label: str, cause: str):
    """0104 (accepted 5 Dec 2026): the compaction a write made is logged with its cause, the first that applies:
    C-3, sector full, stale secret, factory reset, calibration cleared."""
    from .mgmt import read_log
    lines = [t for _, _, t in read_log(u.c, n0 + 1, complete=True) if t.startswith("store: compaction")]
    ctx.eq(f"{label}: one compaction logged, with its cause (0104)", lines, [COMPACTION.format(cause)])


CAUSES = ("C-3", "sector full", "stale secret", "factory reset", "calibration cleared")  # 0104 item 2, every build
FORCED = "forced"  # 0104 item 2: a test build only, a compaction the bench asks for


def compaction_causes(ctx, lines: list[str], label: str, forced_asked: bool = False):
    """0104 items 2 and 4 over a test's log: every compaction line names one of the fixed causes; "(forced)" only
    where the bench asked for one (a test build's own trigger). The bench never asks, so "(forced)" in its log fails
    the test on any build, and a release build never logs it (item 4: it would fail T-A1-92)."""
    comp = [t for t in lines if t.startswith("store: compaction")]
    odd = [t for t in comp if t not in {COMPACTION.format(c) for c in CAUSES + (FORCED,)}]
    ctx.check(f"{label}: every compaction line names one of 0104's causes", not odd, f"{odd[:3]}")
    forced = [t for t in comp if t == COMPACTION.format(FORCED)]
    if not forced_asked:
        ctx.check(f"{label}: no 'store: compaction (forced)': the bench forced none, and a release build never logs it "
                  "(0104 item 4)", not forced, f"{len(forced)} forced in {len(comp)} compactions")


def map_commit_k(ctx, smap, erase: dict, ref: list[int], label: str) -> int | None:
    """0104: the commit word of the generation this write made, by the build's store map: the begin record at the
    start of the erased sector names commit_address, whose flash word holds the commit word. Its place (1-based) in
    the words the write programmed; None (and a failed check) when the map's places do not match flash."""
    a = erase.get("address")
    start = int(a, 0) if isinstance(a, str) else a
    head = bytes.fromhex(ctx.fixture("flash.dump", address=start, len=smap.flash_word)["hex"])
    b = smap.begin(start, head)
    if not ctx.check(f"{label}: the begin record at the erased sector's start checks (store map, 0104)", b is not None,
                     head.hex()):
        return None
    w = b["words"]["commit_word"]
    ctx.check(f"{label}: the commit word's flash word was programmed by the write (store map, 0104)", w in ref,
              f"{w:#x}, programmed {[hex(x) for x in ref]}")
    return ref.index(w) + 1 if w in ref else None


def commit_cut_by_map(ctx, smap, entries: list[dict], lo: int, hi: int, why: str) -> tuple[bool, str]:
    """PLAN 25 (run d449c38): the cut write may go into the other store sector than the reference write, whose
    generation has another number of words (the cut tore 0x80c00c0, the reference's commit word was at 0x80e0100).
    The commit-word case is then placed by the store map (0104): the torn word is the commit word that the begin
    record at the start of the sector this write erased names. (placed, what the entries show)."""
    e = cut_entry(entries, "program")
    er = [x for x in entries if is_erase(x) and in_range(x, lo, hi)]
    if e is None or not er:
        return False, why
    a = er[-1].get("address")
    start = int(a, 0) if isinstance(a, str) else a
    head = bytes.fromhex(ctx.fixture("flash.dump", address=start, len=smap.flash_word)["hex"])
    b = smap.begin(start, head)
    torn = torn_address(e)
    if b is None:
        return False, f"{why}; no begin record at {start:#x} by the store map"
    w = b["words"]["commit_word"]
    if torn is not None and smap.word_of(torn) == w:
        ctx.notes.append(f"the commit-word cut placed by the store map: torn {torn:#x} is the commit word of the "
                         f"generation at {start:#x} (0104)")
        return True, ""
    return False, f"{why}; the commit word of the generation at {start:#x} is {w:#x} (store map)"


def cut_phase(ctx, smap, entries: list[dict], lo: int, hi: int) -> tuple[str | None, str]:
    """Where a cut fell in the generation its own write made (fw-m3, 13 Dec, fa2): the store map (0104) fixes no commit
    address; each compaction's begin record, at the start of the sector it erased, names its commit record (u32 at
    the map's commit_address offset) and commit_word = commit_address + 16. So per cut: the sector this write erased,
    its begin record read from flash, and the torn word against that commit word: "before", "commit" or "after";
    "before" too where no begin record checks (the cut came before the begin record was whole: no generation). None
    where the entries show no cut program or no erase in the store. (phase, detail)."""
    e = cut_entry(entries, "program")
    er = [x for x in entries if is_erase(x) and in_range(x, lo, hi)]
    if e is None or not er or not in_range(e, lo, hi):
        return None, f"cut entry {e}, store erases {len(er)}"
    a = er[-1].get("address")
    start = int(a, 0) if isinstance(a, str) else a
    torn = torn_address(e)
    if torn is None:
        return None, f"no torn word in {e}"
    torn_w = smap.word_of(torn)
    head = bytes.fromhex(ctx.fixture("flash.dump", address=start, len=smap.flash_word)["hex"])
    b = smap.begin(start, head)
    if b is None:
        return "before", f"torn {torn_w:#x}; no begin record checks at {start:#x}: no generation"
    w = b["words"]["commit_word"]
    phase = "before" if torn_w < w else "commit" if torn_w == w else "after"
    return phase, f"torn {torn_w:#x}, this compaction's commit word {w:#x} (begin record at {start:#x}, 0104)"


def c3_writes(ctx, s: bytes, missing: list[str]):
    """T-A1-86, A1.6 "C-3 at a start" (0072): a C-3 write is one compaction (one store erase); a power
    loss at each word of a SET_CONFIG with C-3 and C-1 items: before its commit word both old, with
    the commit word cut C-1 old and each C-3 item the stricter of old and new, after it both new;
    and cuts during the erase of a C-1 compaction leave C-3 as it was, with no 'C-3 lost' line. The
    commit word is taken as the last word the write programs (its place is the firmware's choice)."""
    smap = None
    from .storemap import from_fixture
    smap = from_fixture(ctx)
    if smap is None and "store.map" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the places from the build's store map (0104): needs fixture store.map; the commit word is taken "
                 "as the last word programmed")
    commit_k = None  # 0104: the commit word's place in the write's programs, from the map
    with mg(ctx, s) as u:
        lo, hi = store_range(u)
        tx0, gw0 = c3_c1(u)
        ip = bytes(int(x) for x in ctx.endpoint["radio"]["ip"].split("."))
    if tx0 is None or gw0 is None or len(gw0) != 4:
        ctx.part(f"the C-3 writes of 0072: not run, GET_CONFIG gives no TX time or gateway ({tx0}, {gw0!r})")
        return
    gws = (gw0, ip if gw0 != ip else ip[:3] + bytes([ip[3] ^ 1]))
    tx, gw = tx0 - 1000, gw0
    n_words = None
    for label, its in (("a C-3 write", None), ("a SET_CONFIG with C-3 and C-1 items", gws[1])):
        with mg(ctx, s) as u:
            flog_start(ctx)
            n0 = log_end(u)  # 0104: the compaction's log line
            tx -= 1
            r = set_c3_c1(u, tx, its)
            gw = its if its is not None else gw
            entries = flog(ctx)
            if not ctx.eq(f"{label}: 0", r["status"] if r else None, 0):
                return
            er = [e for e in entries if is_erase(e) and in_range(e, lo, hi)]
            ctx.eq(f"{label}: one store erase, a new generation (flash.log)", len(er), 1)
            compaction_cause(ctx, u, n0, label, "C-3")
            n_words = sum(words(e) for e in entries if e.get("op") == "program" and in_range(e, lo, hi))
            ref = word_addresses(entries, lo, hi)
            if smap is not None and er:
                commit_k = map_commit_k(ctx, smap, er[0], ref, label)
            back = c3_c1(u)
            if back == (None, None):  # GET_CONFIG unanswered after A1.4's retransmissions
                ctx.check(f"{label}: the read-back GET_CONFIG answered (A1.4: 5 retransmissions 500 ms apart; A1.11: a "
                          "borrow of the socket lasts at most 2 s)", False, getattr(u.c, "why", ""))
            else:
                ctx.eq(f"{label}: both items read back new", back, (tx, gw))
    if not n_words:
        ctx.part("the cuts of a C-3 write: not run, flash.log shows no program of it")
        return
    if commit_k is None:
        commit_k = n_words
        ctx.notes.append(f"a SET_CONFIG with C-3 and C-1 items programs {n_words} words; the last is taken as its commit word")
    else:
        ctx.notes.append(f"a SET_CONFIG with C-3 and C-1 items programs {n_words} words; its commit word is word {commit_k} "
                         "(the build's store map, 0104)")
    cases = [(k, -1) for k in range(1, n_words + 1)] + [(commit_k, +1)]  # tightened at each word; loosened at the commit word
    for k, way in cases:
        old = (tx, gw)
        new = (tx + 10 * way, gws[0] if gw == gws[1] else gws[1])
        commit = k == commit_k
        label = f"a mixed SET_CONFIG ({'loosening' if way > 0 else 'tightening'} C-3) cut at word {k} of {n_words}" +                 (" (its commit word)" if commit else "")
        with mg(ctx, s) as u:
            flog_start(ctx)
            ctx.fixture("power.cut", after_flash_words=k)
            set_c3_c1(u, *new, window=3.0)  # the power is cut: no reply is expected
        wait_reachable(ctx, label)
        with mg(ctx, s) as u:
            got = c3_c1(u)
            entries = flog(ctx)
        placed, why = cut_placed(entries, k, ref)
        after = k > commit_k
        if smap is not None:
            # the commit word of this cut's own compaction (cut_phase): the cut writes alternate store sectors, whose
            # generations differ in layout from the reference write's (fa2: reference commit word 0x80e0100 in
            # sector 7, the cut's 0x80c00d0 in sector 6)
            phase, pwhy = cut_phase(ctx, smap, entries, lo, hi)
            if phase is not None:
                placed, why = True, ""
                if commit != (phase == "commit"):
                    ctx.notes.append(f"{label}: by this compaction's begin record the cut fell {phase} its commit word "
                                     f"({pwhy}): judged so")
                commit, after = phase == "commit", phase == "after"
            elif not placed:
                why = f"{why}; {pwhy}"
        if not placed:
            missing.append(f"{label} ({why})")
            # no cut entry at all: the cut did not fire (the write programmed fewer than k words) and is still armed;
            # left armed it would cut a later case's or a later test's own flash work
            if not any(e.get("result") == "cut" for e in entries) and not drop_cut(ctx, label):
                break
            continue
        if commit:
            want = (min(old[0], new[0]), old[1])  # a shorter TX time is the stricter value
            ctx.eq(f"{label}: the C-3 item (TX time) the stricter of old {old[0]} and requested {new[0]}, the C-1 "
                   "item (gateway) old: (TX time, gateway)", got, want)
        elif after:  # 0104: words after the commit word (appended records): the generation is committed
            ctx.eq(f"{label}: after the commit word, both items new (TX time {new[0]} requested, was {old[0]}; "
                   "gateway): (TX time, gateway)", got, new)
        else:
            ctx.eq(f"{label}: before the commit word, both items old (TX time {old[0]}, {new[0]} requested; "
                   "gateway): (TX time, gateway)", got, old)
        tx, gw = got if None not in got else old
    # cuts during the erase of a C-1 compaction: C-3 as it was, no 'C-3 lost' line
    def c1_write(u, v, window=None):
        return u.req("SET_CONFIG", config_tlv((TAG_GW, gws[v % 2])), window=window)
    for frac in (() if still_armed(ctx, "the erase cuts of a C-1 compaction") else (0.1, 0.5, 0.9)):
        label = f"a C-1 compaction cut during its erase at {frac}"
        with mg(ctx, s) as u:
            n0 = log_end(u)
            flog_start(ctx)
            ctx.fixture("power.cut", during_erase=frac)
            for attempt in range(5):
                # a write without a reply or with another status ends compaction_writes before an erase
                # came (e.g. no challenge under load): the cut is still armed, so write on
                res = compaction_writes(ctx, u, 1000 * attempt, lo, hi, write=c1_write)
                if res is not None or cut_entry(flog(ctx), "erase") is not None:
                    break
        wait_reachable(ctx, label)
        with mg(ctx, s) as u:
            e = cut_entry(flog(ctx), "erase")
        if e is None or not in_range(e, lo, hi):
            missing.append(f"{label} (entry {e}; {ctx.__dict__.get('_compaction', '')})")
            if e is None and not drop_cut(ctx, label):
                break
            continue
        with mg(ctx, s) as u:
            ctx.eq(f"{label}: the C-3 item as before", c3_c1(u)[0], tx)
            ctx.eq(f"{label}: no '{LOST_LINE}' line", lost_lines(ctx, u, n0 + 1), 0)
    if not still_armed(ctx, "the start check's erase cuts"):
        s = start_check_cuts(ctx, s, tx, missing)
    if not still_armed(ctx, "the erase cuts of what a cut C-3 write left"):
        left_sector_cuts(ctx, s, n_words, ref, gws, missing)
    if still_armed(ctx, "the TX time and the gateway put back"):
        return
    with mg(ctx, s) as u:
        r = set_c3_c1(u, tx0, gw0)
        ctx.eq("the TX time and the gateway put back", r["status"] if r else None, 0)
    first_generation_cases(ctx, s, gws, missing)


def start_check_cuts(ctx, s: bytes, tx: int, missing: list[str]) -> bytes:
    """Cuts at 0.1, 0.5, 0.9 of the start check's erase of the stale sector a CHANGE_SECRET leaves (A1.10):
    the C-3 item as before, no 'C-3 lost' line. The secret in force afterwards."""
    import os
    from .t_store import change_secret
    for frac in (0.1, 0.5, 0.9):
        label = f"the start check's erase cut at {frac}"
        with mg(ctx, s) as u:
            new = os.urandom(32)
            r = change_secret(ctx, u, new)
            if not ctx.eq(f"{label}: a CHANGE_SECRET first (a stale sector): 0", r["status"] if r else None, 0):
                return s
            s = new
            n0 = log_end(u)
            flog_start(ctx)
            ctx.fixture("power.cut", during_erase=frac)
            u.req("RESTART", window=3.0)
        wait_reachable(ctx, label)
        with mg(ctx, s) as u:
            e = cut_entry(flog(ctx), "erase")
        if e is None:
            missing.append(f"{label} (no cut erase entry)")
            if not drop_cut(ctx, label):
                return s
            continue
        with mg(ctx, s) as u:
            ctx.eq(f"{label}: the C-3 item as before", c3_c1(u)[0], tx)
            ctx.eq(f"{label}: no '{LOST_LINE}' line", lost_lines(ctx, u, n0 + 1), 0)
    return s


SETUP_TRIES = 3  # left_sector_cuts: the setup cut at word n - 1, then n - 2, n - 3 where it tore nothing


def torn_unchanged(ctx, e: dict) -> bool | None:
    """The word a program cut tore reads all ones after the power-on (flash.dump): its programming changed no bit
    (ek24, 14 Dec: word 8 of 9 was the C-3 record's second word, unset band limits and padding, all ones), so nothing
    was torn and the start check has nothing to erase. None where flash.dump is not offered or there is no torn word."""
    torn = torn_address(e)
    if torn is None or "flash.dump" not in ctx.endpoint.get("fixtures", []):
        return None
    h = (ctx.fixture("flash.dump", address=torn - torn % 32, len=32) or {}).get("hex", "")
    return bool(h) and set(h.lower()) == {"f"}


def left_sector_cuts(ctx, s: bytes, n_words: int, ref: list[int], gws: tuple, missing: list[str]):
    """T-A1-86's last sentence (0072): the start check's erase of the sector that a mixed SET_CONFIG,
    tightening C-3, left when it was cut before its commit word (at word n - 1 of its n, so that as much
    of it as the write programs before the commit word is there; where its C-3 record lies is the
    firmware's choice), cut in its turn at 0.1, 0.5, 0.9 by power.cut {during_erase, at_power_on: true}
    armed for the power-on after the first cut. C-3, the band limits and the gateway as before, and no
    'C-3 lost' line. The setup cut must tear a word that changes flash, or the start check has nothing to erase
    and the erase cut never fires (openg7250, 14 Dec, ek24: word 8 of 9 was all ones in two of the three cases;
    the cut writes alternate store sectors, so which word that is differs by case): where the torn word reads all
    ones afterwards (torn_unchanged) and no erase was cut, the armed erase cut is dropped and the case runs again
    with the setup cut one word earlier, up to SETUP_TRIES words."""
    if n_words - 1 < 1:
        ctx.part("a sector left by a write cut before its commit word, then a cut in its erase: not run, the write "
                 "programs one word only")
        return
    for frac in (0.1, 0.5, 0.9):
        for k in range(n_words - 1, max(0, n_words - 1 - SETUP_TRIES), -1):
            label = (f"the start check's erase of what a tightening mixed SET_CONFIG cut at word {k} of {n_words} left, "
                     f"cut at {frac}")
            with mg(ctx, s) as u:
                c0 = items(u)
                old = c3_c1(u)
                if None in old:
                    ctx.part(f"{label}: not run, GET_CONFIG gives no TX time or gateway ({old})")
                    return
                new = (old[0] - 10, gws[0] if old[1] == gws[1] else gws[1])  # a shorter TX time: stricter
                n0 = log_end(u)
                flog_start(ctx)
                ctx.fixture("power.cut", after_flash_words=k)
                ctx.fixture("power.cut", during_erase=frac, at_power_on=True)  # for the power-on after that cut
                set_c3_c1(u, *new, window=3.0)  # the power is cut: no reply is expected
            wait_reachable(ctx, label)
            with mg(ctx, s) as u:
                entries = flog(ctx)
                cuts = cuts_of(entries)
                if len(cuts) == 1 and cuts[0].get("op") == "program" and torn_unchanged(ctx, cuts[0]) \
                        and k > max(1, n_words - SETUP_TRIES):
                    ctx.notes.append(f"{label}: the setup cut tore a word that reads all ones (its programming "
                                     f"changed no bit), so the start check erased nothing; again at word {k - 1}")
                    if not drop_cut(ctx, label):  # the erase cut armed for the power-on is still armed
                        return
                    continue
                break
        if len(cuts) != 2 or cuts[0].get("op") != "program" or cuts[1].get("op") != "erase":
            missing.append(f"{label} (cut entries {cuts[:3]})")
            if len(cuts) < 2 and not drop_cut(ctx, label):  # a cut not fired is still armed
                return
            continue
        with mg(ctx, s) as u:
            placed, why = cut_placed(entries[:entries.index(cuts[1])], k, ref)
            torn = torn_address(cuts[0])
            if not placed or torn is None:
                missing.append(f"{label} (the first cut: {why or 'no torn word'})")
                continue
            base = torn - (torn - FLASH_BASE) % SECTOR
            if not in_range(cuts[1], base, base + SECTOR):
                missing.append(f"{label} (the cut erase at {cuts[1].get('address')}, not the sector of the cut write "
                               f"at {base:#x})")
                continue
            c1 = items(u)
            ctx.eq(f"{label}: the C-3 item and the gateway as before", c3_c1(u), old)
            ctx.eq(f"{label}: the band limits as before (TX as before)", c1.get(8), c0.get(8))
            ctx.eq(f"{label}: no '{LOST_LINE}' line", lost_lines(ctx, u, n0 + 1), 0)


FIRST_GEN_WORDS = 16  # first_generation_cases: the most words of a C-1 or a boot-counter write cut one by one
NEED_WIPE = ("flash.dump", "flash.fill", "power.cycle")


def first_generation_cases(ctx, s: bytes, gws: tuple, missing: list[str]):
    """T-A1-86 (0072), the cases with C-3 never written, in a store of their own made as T-A1-92 makes it (its
    snapshot, wipe and put-back): both store sectors dumped, erased (flash.fill), a power cycle, SET_FIRST_SECRET (the
    first generation, C-3 at its built-in values); then a power loss at each word of a C-1 write and of the boot
    counter's write at a start, and at 0.1, 0.5, 0.9 of the start check's erase of the other sector (foreign data put
    there, flash.fill) and of a C-1 compaction's erase of it: each time C-3 at its built-in values, the band limits as
    before (TX as before) and no 'C-3 lost' line. Last, both sectors put back as dumped, a power cycle, and the secret
    of the start authenticates. Not run where a fixture lacks, or where the radio does not run from slot A (IDENTIFY
    tag 23): the boot record is in the store too, as in T-A1-92."""
    import os
    from .t_stale import accepts, dump, fill, ident, which
    from .t_store import BUILT_IN_TX_MS, first_secret, keep_secret, sectors
    what = "the C-3 cases with C-3 never written (a boot-counter or C-1 write cut, the first generation live)"
    lost = [f for f in NEED_WIPE if f not in ctx.endpoint.get("fixtures", [])]
    if lost:
        ctx.part(f"{what}: not run, no {', '.join(lost)} (a store of their own, as T-A1-92 makes it)")
        return
    slot = ident(ctx).get(23, b"")[:1]
    if slot != b"\x01":
        ctx.part(f"{what}: not run, the radio does not run from slot A (tag 23 {slot!r}): the boot record is in the store")
        return
    with mg(ctx, s) as u:
        secs = sectors(u)
        lo, hi = store_range(u)
    snapshot = {x: dump(ctx, x) for x in secs}
    try:
        for x in secs:
            fill(ctx, x)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "an erased store")
        cur = os.urandom(32)
        flog_start(ctx)
        if not ctx.eq("an erased store: SET_FIRST_SECRET answered 0 (the first generation)", first_secret(ctx, cur), 0):
            return
        home = sorted(set(which(secs, [e for e in flog(ctx) if e.get("op") == "program" and in_range(e, lo, hi)])))
        with mg(ctx, cur) as u:
            base = items(u)
            tx, gw = c3_c1(u)
        if not ctx.eq("the first generation: C-3 at its built-in values (TX time; 0072)", tx, BUILT_IN_TX_MS):
            return
        if gw is None or len(gw) != 4:
            ctx.part(f"{what}: not run, GET_CONFIG gives no gateway in the first generation ({gw!r})")
            return
        pair = gws if gw in gws else (gw, gws[1] if gw != gws[1] else gws[0])

        def judge(label: str, n0: int, gw_ok: tuple = ()):
            with mg(ctx, cur) as u:
                t, g = c3_c1(u)
                ctx.eq(f"{label}: C-3 at its built-in values (TX time)", t, BUILT_IN_TX_MS)
                ctx.eq(f"{label}: the band limits as before (TX as before)", items(u).get(8), base.get(8))
                ctx.eq(f"{label}: no '{LOST_LINE}' line", lost_lines(ctx, u, n0 + 1), 0)
                if gw_ok:
                    ctx.check(f"{label}: the gateway old or new", g in gw_ok, f"{g!r}, {gw_ok}")
                return g

        def c1_write(u, v, window=None):
            return u.req("SET_CONFIG", config_tlv((TAG_GW, pair[v % 2])), window=window)

        # a C-1 write cut at each word, then the boot counter's write at a start
        for kind in ("a C-1 write", "the boot counter's write at a start"):
            for k in range(1, FIRST_GEN_WORDS + 1):
                label = f"C-3 never written: {kind} cut at word {k}"
                with mg(ctx, cur) as u:
                    gw = c3_c1(u)[1] or gw  # a write past its last word was not cut: it took its new value
                    n0 = log_end(u)
                    flog_start(ctx)
                    ctx.fixture("power.cut", after_flash_words=k)
                    if kind == "a C-1 write":
                        gw_new = pair[0] if gw == pair[1] else pair[1]
                        u.req("SET_CONFIG", config_tlv((TAG_GW, gw_new)), window=3.0)  # no reply is expected
                    else:
                        u.req("RESTART", window=3.0)
                wait_reachable(ctx, label)
                with mg(ctx, cur) as u:
                    entries = flog(ctx)
                e = cut_entry(entries, "program")
                if e is None:  # the write ended before word k: every word of it cut once
                    if k == 1:
                        missing.append(f"{label} (no cut program entry)")
                    else:
                        ctx.notes.append(f"C-3 never written: {kind} programs {k - 1} words, each cut once")
                    if not drop_cut(ctx, label):
                        return
                    break
                if not in_range(e, lo, hi):
                    missing.append(f"{label} (the cut word {e.get('address')} is not in the store)")
                    continue
                judge(label, n0, (gw, gw_new) if kind == "a C-1 write" else (gw,))
            else:
                ctx.notes.append(f"C-3 never written: {kind} cut at its first {FIRST_GEN_WORDS} words only")
        # the start check's erase of foreign data in the other sector, then a C-1 compaction's erase
        other = [x for x in secs if x not in home]
        if len(home) != 1 or len(other) != 1:
            ctx.part(f"C-3 never written: the start check's erase cuts not run, the first generation is not in one "
                     f"sector (programmed {[hex(x) for x in home]})")
        else:
            for frac in (0.1, 0.5, 0.9):
                label = f"C-3 never written: the start check's erase of the other sector cut at {frac}"
                fill(ctx, other[0], os.urandom(4096))
                with mg(ctx, cur) as u:
                    n0 = log_end(u)
                    flog_start(ctx)
                    ctx.fixture("power.cut", during_erase=frac)
                    u.req("RESTART", window=3.0)
                wait_reachable(ctx, label)
                with mg(ctx, cur) as u:
                    e = cut_entry(flog(ctx), "erase")
                if e is None or not in_range(e, other[0], other[0] + SECTOR):
                    missing.append(f"{label} (entry {e})")
                    if e is None and not drop_cut(ctx, label):
                        return
                    continue
                judge(label, n0)
        for frac in (0.1, 0.5, 0.9):
            label = f"C-3 never written: a C-1 compaction cut during its erase at {frac}"
            with mg(ctx, cur) as u:
                n0 = log_end(u)
                flog_start(ctx)
                ctx.fixture("power.cut", during_erase=frac)
                for attempt in range(5):  # as in c3_writes: an unanswered write ends compaction_writes before the erase
                    res = compaction_writes(ctx, u, 1000 * attempt, lo, hi, write=c1_write)
                    if res is not None or cut_entry(flog(ctx), "erase") is not None:
                        break
            wait_reachable(ctx, label)
            with mg(ctx, cur) as u:
                e = cut_entry(flog(ctx), "erase")
            if e is None or not in_range(e, lo, hi):
                missing.append(f"{label} (entry {e}; {ctx.__dict__.get('_compaction', '')})")
                if e is None and not drop_cut(ctx, label):
                    return
                continue
            judge(label, n0)
    finally:
        ctx.clear_armed("before the store of T-A1-86's C-3 cases is put back")
        for x, data in snapshot.items():
            for k in range(0, SECTOR, 32768):
                fill(ctx, x, data[k:k + 32768], at=k, length=32768)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "the store put back")
        keep_secret(ctx, s)
        ctx.eq("the store put back after the C-3 cases with C-3 never written: the secret of the start authenticates",
               accepts(ctx, s), 0)


LOST = "config: C-3 lost, TX closed until rewritten"
U16, U32 = (lambda v: struct.pack(">H", v)), (lambda v: struct.pack(">I", v))


def lost_on_model(ctx, model: bool = True):
    """T-A1-87, A1.6 "Lost" (0072): the C-3 record unreadable from the next start on (lose_c3: the reference model's
    c3.lose, or on an emulator a double ECC error in the live generation's C-3 record placed by the store map), with a
    complete simulated set (0072 point B), and with none."""
    from .mgmt import SavedCalibration
    from .t_store import get_config
    s = secret(ctx)
    with mg(ctx, s) as u:
        saved = SavedCalibration(ctx, u.c)
        conf0 = get_config(u.c)
        if not ctx.check("GET_CONFIG lists the TX time and a power limit per band", 7 in conf0 and bool(conf0[8]), f"{conf0}"):
            return
        stuck = build_without_s2t3(ctx)
        try:
            for with_set in (True, False):
                if not lost_case(ctx, u, conf0, with_set):
                    break
        finally:
            ctx.clear_armed("before the C-3 put-back")
            saved.restore(s)
            if stuck:  # 0094 (b): the lost state cannot end in a build without S2 and T3
                ctx.notes.append("the instance is left in the C-3 lost state (0094: it cannot end in a build without S2 "
                                 "and T3): run this test on an instance of its own")
            else:
                back = [(7, conf0[7])] + [(8, bytes([i]) + U16(v)) for i, v in sorted(conf0[8].items())]
                back += [(k, conf0[k]) for k in (9, 10) if k in conf0]
                r = u.req("SET_CONFIG", config_tlv(*back))
                ctx.eq("the C-3 limits put back as they were", r["status"] if r else None, 0)
    if model:
        ctx.part("the double ECC error in the C-3 record of the live generation, and the fall-backs: on the emulator only")
        ctx.notes.append("on the model 'TX is closed on every band' is judged by the 0 W limits of GET_CONFIG only: its "
                         "keying model does not apply the band limits")


def proposed_on(ctx, sw: str) -> bool:
    """A decision the target follows: every accepted one (core.ACCEPTED), or one still proposed that its endpoint
    lists (emulator.proposed, model.proposed)."""
    from .core import proposed_list
    return sw in proposed_list(ctx.endpoint)


NO_BUILD_PWR2 = ("0094: the endpoint does not say whether the build holds S2 and T3 (P-PWR-2): no build_pwr2 in its "
                 "emulator or model block")


def build_pwr2(ctx):
    """0094 (b): whether the build holds S2 and T3 (P-PWR-2), as the endpoint states it (emulator.build_pwr2 or
    model.build_pwr2); the model's build holds them unless started with --build-pwr2 off. None: not stated. The
    radio itself shows it only through the GET_CONFIG tags 9 and 10 that T-A1-96 judges."""
    from .core import is_model
    for block in ("emulator", "model"):
        v = (ctx.endpoint.get(block) or {}).get("build_pwr2")
        if isinstance(v, bool):
            return v
    return True if is_model(ctx.endpoint) else None


def need_build_pwr2(ctx) -> bool:
    """build_pwr2 under 0094, or a skip that names the missing endpoint key."""
    from .core import Skip
    v = build_pwr2(ctx)
    if v is None:
        raise Skip(NO_BUILD_PWR2)
    return v


def live_generation(ctx, smap) -> dict | None:
    """0104: the live committed generation by the build's store map: the begin record at each store sector's start
    (flash.dump), and of those whose commit word is programmed (a flash word not all 0xFF), the higher generation
    number. smap.begin's dict with the sector start; None where neither sector holds one."""
    best = None
    for lo, _hi in smap.sectors:
        head = bytes.fromhex((ctx.fixture("flash.dump", address=lo, len=smap.flash_word) or {}).get("hex", ""))
        b = smap.begin(lo, head)
        if b is None:
            continue
        w = b["words"]["commit_word"]
        cw = bytes.fromhex((ctx.fixture("flash.dump", address=w, len=smap.flash_word) or {}).get("hex", ""))
        if not cw or cw == b"\xff" * len(cw):
            continue
        if best is None or b["generation"] > best["generation"]:
            best = dict(b, sector=lo)
    return best



def live_sector(ctx, smap) -> dict | None:
    """The live store sector by the build's store map (0104): the live committed generation (live_generation); without
    one, a first generation (the map's begin record of version 2), where exactly one sector holds one; without that,
    generation 0 (A1.10: "the store's first generation (which has no commit word)"; fw, 7 Dec 2026: no begin record,
    records from the sector start), where exactly one sector holds anything and has no begin record.
    smap.begin's dict with the sector start; None where neither applies."""
    g = live_generation(ctx, smap)
    if g is not None:
        return g
    firsts = []
    for lo, _hi in smap.sectors:
        head = bytes.fromhex((ctx.fixture("flash.dump", address=lo, len=smap.flash_word) or {}).get("hex", ""))
        b = smap.begin(lo, head)
        if b is not None and b["first"]:
            firsts.append(dict(b, sector=lo))
    if firsts:
        return firsts[0] if len(firsts) == 1 else None
    # generation 0 (fw, 7 Dec 2026): a store that never compacted has no begin record at all, its records from the
    # sector start and the other sector erased; it is live where it is the only sector that holds anything
    held = []
    for lo, _hi in smap.sectors:
        head = bytes.fromhex((ctx.fixture("flash.dump", address=lo, len=smap.flash_word) or {}).get("hex", ""))
        if head and head != b"\xff" * len(head) and smap.begin(lo, head) is None:
            held.append(lo)
    if len(held) == 1:
        return {"generation": 0, "first": True, "zero": True, "sector": held[0]}
    return None


def sectors_seen(ctx, smap) -> str:
    """For a failed check: each store sector's start as the map reads it (header fields only), and for a begin record
    its number, version and whether its commit word is programmed."""
    from .storemap import why_not_begin
    out = []
    for lo, _hi in smap.sectors:
        head = bytes.fromhex((ctx.fixture("flash.dump", address=lo, len=smap.flash_word) or {}).get("hex", ""))
        b = smap.begin(lo, head)
        if b is None:
            out.append(f"{lo:#x}: no begin record ({why_not_begin(smap, head)})")
            continue
        cw = bytes.fromhex((ctx.fixture("flash.dump", address=b["words"]["commit_word"], len=smap.flash_word)
                            or {}).get("hex", "")) if not b["first"] else b""
        state = "first generation" if b["first"] else ("commit word programmed" if cw and cw != b"\xff" * len(cw)
                                                         else "commit word erased")
        out.append(f"{lo:#x}: begin record, number {b['generation']}, {state}")
    return "; ".join(out)

def c3_lose_way(ctx) -> str | None:
    """How the C-3 record is made unreadable (A1.6 "Lost", 0072): the reference model's c3.lose; on an emulator a
    double ECC error in the C-3 record of the live generation, placed by the build's store map (store.map, flash.dump,
    flash.ecc); None: neither."""
    fx = set(ctx.endpoint.get("fixtures", []))
    if "c3.lose" in fx:
        return "c3.lose"
    return "store.map" if {"store.map", "flash.dump", "flash.ecc"} <= fx else None


def lose_c3(ctx, label: str) -> bool:
    """The C-3 record unreadable from now on (the next start reads it): c3.lose, or a double ECC error in both flash
    words of the live generation's C-3 record (T-A1-87's own stimulus: "a double ECC error in the C-3 record of the
    live committed generation"). False, with a failed check or a part, where it could not be placed."""
    way = c3_lose_way(ctx)
    if way == "c3.lose":
        ctx.fixture("c3.lose")
        return True
    if way is None:
        ctx.part(f"{label}: not run, needs c3.lose or store.map with flash.dump and flash.ecc")
        return False
    from .storemap import from_fixture
    smap = from_fixture(ctx)
    if smap is None:
        return False
    g = live_generation(ctx, smap)
    if not ctx.check(f"{label}: the live committed generation found by the store map (0104)", g is not None,
                     "no begin record with a programmed commit word in either store sector"):
        return False
    for w in g["words"]["c3_record"]:
        double_ecc(ctx, w)
    ctx.notes.append(f"{label}: the C-3 record of generation {g['generation']} (sector {g['sector']:#x}, words "
                     f"{', '.join(hex(w) for w in g['words']['c3_record'])}) given a double ECC error (flash.ecc; store map, "
                     "0104)")
    return True


def build_without_s2t3(ctx) -> bool:
    """0094 (b): S2 and T3 are board values; True only where the endpoint states a build without them."""
    return build_pwr2(ctx) is False


def ptt_closed(ctx, label: str):
    """0084 in the lost state: a PTT edge on 14.2 MHz does not key; T/R and SEND unchanged (as T-A3-63)."""
    from .p2 import Host
    from .t_atu import tx_state
    from .t_m3_rfpath import F14, Path, mark
    if "rf.log" not in ctx.endpoint.get("fixtures", []) and not ctx.operator:
        # an emulator without rf.log: the key judged by TX_STATE alone
        from .t_m3_atu import CLASS_SSB, Owner
        ctx.part(f"{label}: 'T/R and SEND unchanged' not judged: needs rf.log")
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(ddc0_hz=F14, duc0_hz=F14)
            try:
                o.setup(CLASS_SSB)
                o.set(ptt=True)
                o.idle(0.1)
                ts = tx_state(h)
                ctx.eq(f"{label}: a PTT edge on 14.2 MHz does not key (0084)", None if ts is None else ts & 1, 0)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
        return
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ts = tx_state(h)
            ctx.eq(f"{label}: a PTT edge on 14.2 MHz does not key (0084)", None if ts is None else ts & 1, 0)
            ctx.eq(f"{label}: T/R and SEND unchanged", (p.at("tr", 1, t0), p.at("send", 1, t0)), (None, None))
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.06)
            p.stop()
            h.stop()


def lost_case(ctx, u, conf0: dict, with_set: bool) -> bool:
    from .mgmt import read_log
    from .t_mgmt import simulated_set
    from .t_store import get_config
    from .t_update import restart
    label = "C-3 lost with a complete simulated set" if with_set else "C-3 lost with no calibration set"
    st = lambda *items: (lambda r: r["status"] if r else None)(u.req("SET_CONFIG", config_tlv(*items)))
    r = u.req("CLEAR_CALIBRATION")
    if not ctx.eq(f"{label}: CLEAR_CALIBRATION 0", r["status"] if r else None, 0):
        return False
    if with_set:
        r = u.req("SET_CALIBRATION", simulated_set(ctx))
        if not ctx.eq(f"{label}: the simulated set accepted", r["status"] if r else None, 0):
            return False
    if not lose_c3(ctx, label):
        return False

    def start(what: str) -> list[str]:
        n0 = max([e[0] for e in read_log(u.c, complete=True)], default=-1)
        restart(ctx, u)
        return [e[2] for e in read_log(u.c, n0 + 1, complete=True)]

    texts = start(label)
    ctx.eq(f"{label}: '{LOST}' logged once at the start", texts.count(LOST), 1)
    conf = get_config(u.c)
    zero = lambda c: bool(c[8]) and all(v == 0 for v in c[8].values())
    ctx.check(f"{label}: GET_CONFIG reports 0 W for every band", zero(conf), f"{conf[8]}")
    no_build = build_without_s2t3(ctx)
    # TX calibrated (tx bit 4): the set, and under 0094 (b) the build's S2 and T3 too
    if with_set and not no_build:
        ptt_closed(ctx, label)
    # every C-3 item: the TX time, every band (0 where it was 0 before, the 50 MHz band of 0079), S2 and T3
    every = [(7, U32(250_000))] + [(8, bytes([i]) + U16(900 if v else 0)) for i, v in sorted(conf0[8].items())]
    # S2 and T3 known: with the set, or under 0094 (b) in a build that holds them, with or without a set
    has_s2t3 = not no_build
    s2t3 = [(9, conf[9]), (10, conf[10])] if has_s2t3 else [(9, U16(300)), (10, U16(700))]
    ctx.eq(f"{label}: a SET_CONFIG of one band limit: 48", st(every[1]), 48)
    ctx.eq(f"{label}: a SET_CONFIG of every C-3 item but S2 and T3: 48", st(*every), 48)
    ctx.check(f"{label}: they changed nothing (0 W on every band)", zero(get_config(u.c)), f"{get_config(u.c)[8]}")
    if no_build:  # 0094 (b): in a build without S2 and T3 the lost state cannot end
        ctx.eq(f"{label}, a build without S2 and T3 (0094): a SET_CONFIG of every C-3 item: 62", st(*every, *s2t3), 62)
        ctx.check(f"{label}: still 0 W on every band", zero(get_config(u.c)), f"{get_config(u.c)[8]}")
        return True
    if with_set:  # 0094 (b), accepted: without a set the build's S2 and T3 end the lost state
        texts = start(f"{label}, a RESTART")
        ctx.check(f"{label}: after a RESTART still 0 W on every band, '{LOST}' logged again",
                  zero(get_config(u.c)) and texts.count(LOST) == 1, f"{texts[-3:]}")
    ctx.eq(f"{label}: a SET_CONFIG of every C-3 item: 0", st(*every, *s2t3), 0)
    conf = get_config(u.c)
    want = {i: int.from_bytes(v[1:], "big") for _, v in every[1:] for i in [v[0]]}
    ctx.eq(f"{label}: GET_CONFIG reports the written limits", (conf.get(7), conf[8]), (U32(250_000), want))
    texts = start(f"{label}, rewritten")
    ctx.eq(f"{label}: after it, a start without '{LOST}'", texts.count(LOST), 0)
    return True


@test("T-A1-87")
def t_a1_87(ctx: Ctx):
    """A1.6 "Store writes" (0065): a double ECC error in a store record and in the newest commit
    word. Where flash.ecc offers bus_fault (emu/bench ff87042), every read of the word is a bus fault and
    'without a fault or reset' is judged (FAULT_FLAGS 0, no later start in flash.log); else not covered on
    the emulator: ECC_LIMIT. On the reference model the lost state of 0072 only (c3.lose)."""
    if "c3.lose" in ctx.endpoint.get("fixtures", []):
        return lost_on_model(ctx)
    need(ctx, "flash.log", "flash.ecc", "power.cycle")
    s = secret(ctx)
    from .t_update import restart
    with mg(ctx, s) as u:
        old = plain_raw(u)
        lo, hi = store_range(u)

    def newest_write(base: int):
        """Write base, then base + 1 bracketed in flash.log (v1.8: the program entries between
        a read before the command and one after its answer); (first word, commit word)."""
        with mg(ctx, s) as u:
            set_plain(u, base)
            flog_start(ctx)
            set_plain(u, base + 1)
            progs = [e for e in flog(ctx) if e.get("op") == "program" and in_range(e, lo, hi)]
        if not progs:
            return None
        addr = lambda e: int(e["address"], 0) if isinstance(e["address"], str) else e["address"]
        # a program entry covers a run of back-to-back 32-byte words: the commit word is the
        # last word of the last run
        return addr(progs[0]), addr(progs[-1]) + int(progs[-1].get("len", 32)) - 32

    for i, where in enumerate(("a word of the newest record", "the newest commit word")):
        base = 220_000 + 10 * i
        w = newest_write(base)
        if not ctx.check(f"{where}: the store write of {base + 1} seen in flash.log", w is not None, "no program entry"):
            continue
        addr = w[i]
        try:
            bus = double_ecc(ctx, addr)
        except PartSkip as e:  # the mark may still come: nothing after it in this run is judged
            ctx.part(f"{where}: {e}")
            break
        ctx.fixture("power.cycle")
        wait_reachable(ctx, f"ECC error in {where}")
        with mg(ctx, s) as u:
            got = plain(u)
            ctx.eq(f"{where} unreadable: the store opens and uses the older record or generation", got, base)
            entries = flog(ctx)
            if bus:  # the bus fault on each read of the word: 'without a fault or reset' is judged
                no_fault_or_reset(ctx, where, entries)
            else:
                ff = fault_flags(ctx)
                ctx.check(f"{where}: FAULT_FLAGS 0 (no bus fault is delivered by the emulator, so not 'without a fault or "
                          "reset')", ff == 0, f"FAULT_FLAGS {ff}")
            ecc = [e for e in entries if e.get("op") == "ecc"]
            ctx.check(f"{where}: the ECC error was seen by the radio", bool(ecc), f"{len(ecc)} ecc entries")
            flog_start(ctx)
            set_plain(u, base + 5)
            skipped = all((int(e["address"], 0) if isinstance(e["address"], str) else e["address"]) != addr
                          for e in flog(ctx) if e.get("op") == "program" and "address" in e)
            ctx.check(f"{where}: later writes skip the word", skipped, f"address {addr:#x}")
    with mg(ctx, s) as u:
        if old is not None:
            put_plain(u, old)
    ctx.notes.append("'logged once per start' and 'an item with no readable record takes its Table A1-4 value' not judged yet")
    # 0072 "Lost" on the emulator: the C-3 record of the live generation unreadable, placed by the build's store map
    if c3_lose_way(ctx) != "store.map":
        ctx.part("the C-3 record of the live generation unreadable and the lost state (0072): not run, needs store.map")
    elif build_pwr2(ctx) is not True:
        ctx.part("the C-3 record of the live generation unreadable and the lost state (0072): not run where the build is not "
                 f"known to hold S2 and T3 (build_pwr2 {build_pwr2(ctx)}): the lost state could not end, and the tests after "
                 "this one would find TX closed")
    else:
        lost_on_model(ctx, model=False)
    ctx.part("the fall-backs with C-3 and the generation number's two places (0072): not run on the emulator yet")


@test("T-A1-83", whole=True)
def t_a1_83(ctx: Ctx):
    """A1.8 "Torn boot-record writes" (0064). Each cut is judged by its own flash.log entry."""
    need(ctx, "power.cut", "time.advance", "flash.log")
    s = secret(ctx)
    from .t_a3 import boot_t_us
    from .t_update import advance, facts, trial_package
    if not ctx.trace_file:
        raise Skip("needs hw.trace (the boot event tells UPDATE_ACTIVATE's words from the boot stage's)")
    # a whole activation first: how many words it programs before its reset; the boot stage's
    # trial-attempt write starts with the next one
    flog_start(ctx)
    n0 = 0

    def programs() -> list[dict]:
        return [e for e in flog(ctx) if e.get("op") == "program"]
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = trial_package(ctx, other, ver, 830)
        st, step = u.full(img, hdr)
        if not ctx.check("a first update transferred", (st, step) == (0, "verified"), u.said(step, st)):
            return
        n0 = sum(words(e) for e in programs())
        r = u.req("UPDATE_ACTIVATE", b"\x00")
        if not ctx.eq("the first update activated", r["status"] if r else None, 0):
            return
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    reset, es = boot_t_us(ctx), programs()
    act = sum(words(e) for e in es if e.get("t_us", 0) < reset) - n0
    boot = [e for e in es if e.get("t_us", 0) >= reset]
    if not boot or act < 0:
        raise NotShown(f"neither cut made: the boot stage's trial-attempt write is not seen in flash.log ({act} words at the "
                       f"activation, {len(boot)} programs since the start at {reset} us)")
    ctx.notes.append(f"the activation programs {act} words before its reset; the boot stage's first is word {act + 1}")
    advance(ctx, 11)
    missing: list[str] = []
    # a power loss during the trial-attempt write
    with mg(ctx, s) as u:
        if not ctx.eq("the first update confirmed", u.identify().get(10), b"\x00"):
            return
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = trial_package(ctx, other, ver, 831)
        st, step = u.full(img, hdr)
        if not ctx.check("the second update transferred", (st, step) == (0, "verified"), u.said(step, st)):
            return
        flog_start(ctx)
        ctx.fixture("power.cut", after_flash_words=act + 1)
        u.req("UPDATE_ACTIVATE", b"\x00", window=3.0)
    wait_reachable(ctx, "power loss in the trial-attempt write")
    if not cut_at_word(flog(ctx), act + 1):
        missing.append(f"trial-attempt write, word {act + 1}")
    else:
        with mg(ctx, s) as u:
            t = u.identify()
            slot = t.get(23, b"")[:1]
            ctx.check("one bootable image starts: the trial image as a trial, or the previous image",
                      (slot == bytes([other]) and t.get(10) == b"\x01") or slot == bytes([run]), f"slot {slot!r}, tag 10 {t.get(10)!r}")
            ctx.check("the store is readable", plain_raw(u) is not None, "GET_CONFIG unanswered")
    advance(ctx, 11)
    # a power loss during the self-confirmation write
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        img, hdr, _ = trial_package(ctx, other, ver, 832)
        st, step = u.full(img, hdr)
        if not ctx.check("the third update transferred", (st, step) == (0, "verified"), u.said(step, st)):
            return
        r = u.req("UPDATE_ACTIVATE", b"\x00")
        if not ctx.eq("the third update activated", r["status"] if r else None, 0):
            return
    time.sleep(0.3)
    wait_reachable(ctx, "UPDATE_ACTIVATE")
    with mg(ctx, s) as u:
        t = u.identify()
        if t.get(10) != b"\x01":
            planned_cuts_seen(ctx, missing)
            raise PartSkip(f"the torn confirmation: the trial was no longer unconfirmed when reached (tag 10 {t.get(10)!r})")
        flog_start(ctx)
        ctx.fixture("power.cut", after_flash_words=1)
        advance(ctx, 11)  # the confirmation write comes after 10 s
    wait_reachable(ctx, "power loss in the confirmation write")
    if not cut_at_word(flog(ctx), 1):
        missing.append("confirmation write, word 1")
    else:
        with mg(ctx, s) as u:
            t = u.identify()
            ctx.eq("a torn confirmation: the previous image starts (rolled back, tag 10 = 2)", (t.get(23, b"")[:1], t.get(10)),
                   (bytes([run]), b"\x02"))
            ctx.check("the store is readable", plain_raw(u) is not None, "GET_CONFIG unanswered")
            from .t_update import rollback_logged
            rollback_logged(ctx, u, run)
    planned_cuts_seen(ctx, missing)


# ---------------- T-A1-77 ----------------
def sectors_of(first_count) -> tuple[int, int]:
    first, n = first_count
    return FLASH_BASE + first * SECTOR, FLASH_BASE + (first + n) * SECTOR


def judge_77(ctx, label: str, entries: list[dict], staging: tuple[int, int], store: tuple[int, int]):
    """A1.8 "Slot size and the store" (0061): every erase and program in the staging slot or the store;
    in the store no erase of the sector that holds the newest store program (the live one). Whole
    records of the store format are not judged: the format is the firmware's choice."""
    outside, live_erased, live = [], [], None
    for e in entries:
        if e.get("op") not in ("erase", "program") or "address" not in e:
            continue
        a = int(e["address"], 0) if isinstance(e["address"], str) else e["address"]
        z = a + int(e.get("len", 32) or 32)
        if staging[0] <= a and z <= staging[1]:
            continue
        if store[0] <= a and z <= store[1]:
            sec = FLASH_BASE + (a - FLASH_BASE) // SECTOR * SECTOR
            if e["op"] == "program":
                live = sec
            elif sec == live:
                live_erased.append(f"{a:#x}")
            continue
        outside.append(f"{e['op']} {a:#x}+{z - a}")
    ctx.check(f"{label}: no erase or program outside the staging slot and the store (IDENTIFY tag 25)", not outside, f"{outside[:4]}")
    ctx.check(f"{label}: no erase of the live store sector (the one with the newest store program)", not live_erased, f"{live_erased[:4]}")


def abort_image_len(slot_sectors: int) -> int:
    """The image of T-A1-77's aborted update: into a second sector of the staging slot where it has
    two, and always within the slot (a length over it gets 61 at UPDATE_BEGIN)."""
    return SECTOR + 100 if slot_sectors >= 2 else SECTOR // 2


@test("T-A1-77")
def t_a1_77(ctx: Ctx):
    """A1.8 "Slot size and the store" (0061): flash.log during a complete update (to the confirmed trial
    boot) and during an aborted one."""
    need(ctx, "flash.log")
    from .t_update import activate_new, facts, image, newer, pkg, restart
    s = secret(ctx)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
    staging, store = sectors_of(lay[other - 1]), sectors_of(lay[2])
    flog_start(ctx)
    a = activate_new(ctx, s, 770)
    if not ctx.check("a complete update activated", a is not None, ctx.__dict__.get("_upd_fail", "")):
        return
    confirmed = False
    for _ in range(30):  # the trial confirms itself (0044)
        with mg(ctx, s) as u:
            if u.identify().get(10) == b"\x00":
                confirmed = True
                break
        radio_pause(1.0)  # host and radio time (the host-clock audit, 2 Dec)
    ctx.check("the trial boot confirmed itself", confirmed, "tag 10 not 0 within 30 s")
    judge_77(ctx, "UPDATE_BEGIN to the confirmed trial boot", flog(ctx), staging, store)
    with mg(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        staging = sectors_of(lay[other - 1])
        flog_start(ctx)
        img = image(abort_image_len(lay[other - 1][1]), seed=771)
        r = u.begin(pkg(img, newer(ver), other))
        if ctx.eq("a second update begun", r["status"] if r else None, 0):
            u.blocks(img, 512)
            r = u.req("UPDATE_ABORT")
            ctx.eq("UPDATE_ABORT: 0", r["status"] if r else None, 0)
        restart(ctx, u)
    judge_77(ctx, "an aborted update and its RESTART", flog(ctx), staging, store)
    ctx.part("'whole store records of the store format': not judged, the format is the firmware's choice")
