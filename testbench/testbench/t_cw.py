"""CWX keyer tests: B10.5a with its keyer timing (0046, spec/draft 7da25a9), T-B10-33 and
T-B10-43..46.

The keyer is judged from the key.log fixture (testlist-format v1.5): the key-on and key-off
times of the keyed state and the arrival of every High Priority packet, both in the radio's
time. Marks, spaces and latencies are measured between those events, so the host's own pacing
does not enter the verdict. The bench only plans its paddle edges well away from the keyer's
decision points and checks that they arrived there; an edge too close to one gives an error
("pacing"), not a verdict.

A test needs TX unlocked (record `tx` bit 4 = 1): before that it is blocked on the calibration
set of the freeze rule (Annex P). Every element keys under all conditions of A3.1a: the bench
sets PA enable, mode class CW, an arm, a TX frequency inside Table A3-0 and break-in, so that
CWX keys by itself (B10.5b).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time
from contextlib import contextmanager

from .p2 import scale  # time_scale, read on p2.Host itself
from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import Blocked, Ctx, RunnerFault, Skip, test
from .mgmt import FREEZE_SET, Mgmt, parse_calibration, read_log, stats
from .p2 import (ARM_MAGIC, PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_ARM, TX_ARM_STATE,
                 TX_MODE_CLASS, TX_STATE, Host, ddc_specific, duc_specific, general, high_priority,
                 need_record, need_token, parse_regs, value)

CWX, DOT, DASH = 0x01, 0x02, 0x04  # High Priority byte 5
REVERSE, IAMBIC, MODE_B, STRICT, BREAK_IN = 0x04, 0x08, 0x20, 0x40, 0x80  # DUC-specific byte 5
F_TX = 14.05e6  # inside Table A3-0
CW_DRIVE = 255  # High Priority byte 345: the drive in force is min(this, the P-PWR-1 cap, L, REDUCE caps); 0 keys
# with no RF, so key.log's rf list stays empty (fw-m4 from the code, 21 Dec)
KEEPALIVE_MS = 20
# A hang delay that holds a test's elements in one continuous transmission (A3.4d): with 0 every element is a
# transmission of its own, each with the key sequence of A3.9a item 4, and the keyer's spacing is not what is judged.
HANG_MS = 500
LATENCY_US = 5_000  # B10.5a item 4 (SF-22): key-on within 5 ms of the packet with the edge
GUARD = 0.2  # a planned edge must arrive at least 0.2 T from a decision point


def tol(nominal_us: float) -> float:
    """B10.5a item 6: each mark and space within +-1 ms or +-2 %, whichever is larger."""
    return max(1000.0, 0.02 * nominal_us)


def char_tol(nominal_us: float) -> float:
    """B10.5a item 6: a whole character within +-2 ms or +-2 %."""
    return max(2000.0, 0.02 * nominal_us)


def unit_us(speed: int) -> float:
    return 1_200_000 / min(speed, 60)


def weight_in_force(w: int) -> int:
    return 50 if w == 0 else min(max(w, 33), 66)


def lengths(speed: int, weight: int) -> tuple[float, float, float]:
    """(dot mark, dash mark, space after a mark) in us (items 1-3)."""
    t = unit_us(speed)
    d = t * (weight_in_force(weight) - 50) / 50
    return t + d, 3 * t + d, t - d


RX_TR = {"PF4": 1, "PF6": 0, "PC7": 0, "PH11": 0}  # T/R lines at their RX levels (HIS 85)
INJECT_LEAD_US = 30_000  # the first injected packet this far after the net.inject call (emulated time)
INJECT_TAIL_US = 10_000  # radio time waited past the last injected packet before key.log is read
HANG_WINDOW_MS = 5600  # T-A3-51: the hang delay's window, past an unclamped 5000 ms
DOT_MS = 60  # T-A3-51: one dot at 20 wpm (1200 / 20 ms), longer than t_settle (P-RF-2, 20 ms in the simulated set)


def injects(ctx) -> bool:
    """The paddle schedules placed in emulated time (net.inject, testlist-format section 7 point 5: 'later the CW
    paddle schedules'; openg7250, 14 Dec, ek32: host pacing on an emulator at 0.59-0.69 of wall time turned a 500 ms
    press into 200-208 ms and delivered each packet 13-45 ms late, so two elements became one long mark)."""
    return "net.inject" in ctx.endpoint.get("fixtures", [])


def hp_train(sched: list[tuple[int, int]], end_ms: int, every_ms: int = KEEPALIVE_MS,
             duc0_hz: float = F_TX, ddc0_hz: float = 7.1e6) -> list[tuple[int, bytes]]:
    """The High Priority packets play() sends for sched [(t_ms, DOT|DASH|0)] until end_ms: one at each change and a
    keepalive every every_ms between them, as (offset us, packet); each with DUC0 at duc0_hz (T-B10-51 (2): another
    RF-path state from the press on)."""
    times = sorted({t for t, _ in sched} | set(range(0, end_ms + 1, every_ms)))
    out, bits, i = [], 0, 0
    for t in times:
        while i < len(sched) and sched[i][0] <= t:
            bits = sched[i][1]
            i += 1
        out.append((t * 1000, high_priority(run=True, ddc0_hz=ddc0_hz, duc0_hz=duc0_hz, drive=CW_DRIVE,
                                            cwx=(CWX | bits) if bits else 0)))
    return out


def inject_train(ctx, h: Host, train: list[tuple[int, bytes]]) -> list[int]:
    """The packets placed on the radio's receive path at their exact emulated offsets (net.inject, one call), then
    radio time waited until the last one plus INJECT_TAIL_US (time.wait where offered, else the host reading in
    radio time). Their emulated placing times; a runner fault where not every packet was placed."""
    r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP,
                    at_us=[INJECT_LEAD_US + us for us, _ in train], payloads=[p.hex() for _, p in train]) or {}
    placed = r.get("t_us") or []
    if len(placed) != len(train):
        raise RunnerFault(f"net.inject placed {len(placed)} of {len(train)} paddle packets: {r}")
    wait_us = INJECT_LEAD_US + train[-1][0] + INJECT_TAIL_US
    if "time.wait" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("time.wait", us=wait_us, _timeout=30.0 + wait_us * 1e-5)
    else:
        from .core import RadioClock
        clock = RadioClock(ctx)
        t0, w0 = clock.now(), time.monotonic()
        while clock.now() - t0 < wait_us * 1e-6 and time.monotonic() - w0 < 8 * wait_us * 1e-6 + 1:
            h.recv(0.02)
    return placed


def cw_marks(entries: list[dict]) -> tuple[list[tuple[float, float]], float | None]:
    """The elements from cw.log (emu/bench 0c3fff91): each store {t_us, mark, n, ...}, mark 1 an element's start, 0
    its end, the same n for both; (marks as (start, end) in radio us, the start of one still open at the log's end)."""
    marks, open_ = [], {}
    for e in sorted(entries, key=lambda e: e["t_us"]):
        if e.get("mark") == 1:
            open_[e.get("n")] = e["t_us"]
        elif e.get("n") in open_:
            marks.append((open_.pop(e.get("n")), e["t_us"]))
    return sorted(marks), (min(open_.values()) if open_ else None)


def cw_log_on(ctx) -> bool:
    return "cw.log" in ctx.endpoint.get("fixtures", [])


def cw_read(ctx, stop: bool = True) -> list[dict]:
    """cw.log's entries, paged (from = next), then stopped; dropped entries fail the test."""
    out, frm = [], 0
    for _ in range(100):
        r = ctx.fixture("cw.log", action="read", **{"from": frm}) or {}
        out += r.get("entries", [])
        if r.get("dropped"):
            ctx.check("cw.log: no entries dropped", False, f"dropped {r.get('dropped')}")
        nxt = r.get("next")
        if nxt is None or nxt <= frm or len(out) >= r.get("count", 0):
            break
        frm = nxt
    if stop:
        ctx.fixture("cw.log", action="stop")
    return out


def after_prime(rep: dict, t_sched: float) -> tuple[dict, bool]:
    """rep with only the entries at or after the schedule's first placed packet (key, hp, cw, rf), and whether the
    priming dot before it formed a mark (cw.log's start and end where offered, else a key.log key-on)."""
    out = dict(rep)
    for k in ("key", "hp", "cw", "rf"):
        if rep.get(k) is not None:
            out[k] = [e for e in rep[k] if e["t_us"] >= t_sched]
    if rep.get("cw") is not None:
        formed = bool(cw_marks([e for e in rep["cw"] if e["t_us"] < t_sched])[0])
    else:
        formed = any(e.get("on") for e in rep["key"] if e["t_us"] < t_sched)
    return out, formed


class Log:
    def __init__(self, rep: dict, guard_us: int = 0):
        """guard_us: what key.log's key 0 lies after the element's end on this build (t_reset_rf.rf_off_guard_us: on a
        guard-time build key 0 is RF gone, t_rf_off after RF off). An element's end is its key-off (B10.5a item 6;
        spec, 20 Dec): cw.log's end mark where cw.log is offered (emu, 21 Dec: stored at the RF off), else key.log's
        key 0 less guard_us."""
        self.key = [(e["t_us"], e["on"]) for e in rep["key"]]
        self.guard_us = guard_us
        # v1.5 entries may carry the other RF signals at the key change: "tr" (the four T/R
        # levels) and "bias_nonzero". At a key-on both must already be in the transmit state
        # (A3.9a: relays switch before RF); at a key-off they are not judged, since the relays
        # return only after RF is gone (A3.9a item 1) and stay between CW elements (A3.4d).
        self.disagree = [e for e in rep["key"] if e.get("on") and (
            ("tr" in e and all(e["tr"].get(k) == v for k, v in RX_TR.items()))
            or ("bias_nonzero" in e and not e["bias_nonzero"]))]
        self.carries_rf = any("tr" in e or "bias_nonzero" in e for e in rep["key"])
        self.marks: list[tuple[float, float]] = []
        self.from_cw = rep.get("cw") is not None
        if self.from_cw:  # the element stores (cw.log): a start and an end with the same n
            self.marks, self.open = cw_marks(rep["cw"])
        else:
            on = None
            for t, v in self.key:
                if v and on is None:
                    on = t
                elif not v and on is not None:
                    self.marks.append((on, t - guard_us))  # key 0 less the guard: the element's key-off
                    on = None
            self.open = on  # keyed at the end of the log
        # paddle edges as the radio received them: (t_us, dot, dash), the CWX bit included; a change from both bits
        # clear, so a keepalive logged after key.log's start and before the press (an idle() packet the emulator took
        # in late) is no edge: edge(0) is the press (emu-keys, 21 Dec: the cap read 68.6 ms early from such an entry)
        self.edges: list[tuple[float, bool, bool]] = []
        prev = (False, False)
        hp0 = [e for e in rep["hp"] if e["b5"] & CWX and e["b5"] & (DOT | DASH)]
        self.before_press = [e for e in rep["hp"] if hp0 and e["t_us"] < hp0[0]["t_us"]]
        for e in rep["hp"]:
            b5 = e["b5"]
            st = (bool(b5 & CWX and b5 & DOT), bool(b5 & CWX and b5 & DASH))
            if st != prev:
                self.edges.append((e["t_us"], *st))
                prev = st
        self.start_t = rep.get("start_t_us")
        self.rf = rep.get("rf")  # rf.log events (model), or None

    def key_on(self, after: float) -> float | None:
        """Key-on (B10.5a item 4): the start of the A3.9a item 4 sequence for the first element of a transmission,
        RF on for an element inside one; from rf.log, the first event at or after `after`. None without rf.log."""
        if self.rf is None:
            return None
        t = [e["t_us"] for e in self.rf if e["t_us"] >= after and (e["kind"] in ("relay", "relay_word", "tr") or e["value"] == 1)]
        return min(t) if t else None

    def key_off(self, after: float) -> float | None:
        """key.log's first key 0 at or after `after`, as logged (RF gone on a guard-time build)."""
        t = [k for k, v in self.key if not v and k >= after]
        return min(t) if t else None

    def end_note(self, t0: float) -> str:
        """The first element's end from t0 by each source: the judged one and the other beside it."""
        out = []
        if self.from_cw and self.marks:
            out.append(f"cw.log end mark {(self.marks[0][1] - t0) / 1000:.2f} ms")
        k = self.key_off(t0)
        if k is not None:
            out.append(f"key.log key off {(k - t0) / 1000:.2f} ms" + (
                f" (less t_rf_off {self.guard_us / 1000:g} ms: {(k - self.guard_us - t0) / 1000:.2f} ms)"
                if self.guard_us else ""))
        return ", ".join(out) or "no end in cw.log or key.log"

    def press_note(self) -> str:
        """What key.log's hp held before the press, if anything (such an entry was edge 0 before 21 Dec)."""
        if not self.before_press or not self.edges:
            return ""
        return (f"; key.log hp: {len(self.before_press)} entries before the press, the first "
                f"{(self.edges[0][0] - self.before_press[0]['t_us']) / 1000:.2f} ms before it, not taken as the press")

    def mark_lens(self):
        return [b - a for a, b in self.marks]

    def space_lens(self):
        return [self.marks[i + 1][0] - self.marks[i][1] for i in range(len(self.marks) - 1)]

    def edge(self, n: int) -> float:
        """Arrival time of the n-th change of the paddle bits (0 = the first press)."""
        if n >= len(self.edges):
            raise RunnerFault(f"pacing: paddle change {n} not in key.log hp ({len(self.edges)} changes)")
        return self.edges[n][0]


def on_route(fn):
    """t_b10_more.on_route (the measurement-build route, spec m4-test-needs section 6), taken when the test runs:
    t_b10_more imports this module, so the decorator is looked up late."""
    import functools

    @functools.wraps(fn)
    def run(ctx):
        from .t_b10_more import on_route as route
        return route(fn)(ctx)
    run.on_route = True
    return run


NO_ELEMENTS = ("the CW elements: the emulator's FPGA bus gate is closed here (record streams bit 0 clear; the emu-keys "
               "build), so an element keys nothing (fw-m3, 15 Dec, ek35); until an element output exists")


def no_element_output(ctx, h: Host) -> bool:
    """On the emulator, a build whose FPGA bus gate is closed (record streams bit 0 clear, as t_flash reads it: DDC0
    offered means the gate open, 0042): the CW elements are a no-op there."""
    if ctx.kind != "emulator" or cw_log_on(ctx):  # cw.log shows the elements (emu/bench 0c3fff91)
        return False
    from .p2 import ddc0_offered
    return not ddc0_offered(ctx, h)


class Cw:
    """One owner session set up for CWX keying."""

    ddc0_hz = 7.1e6  # DDC0 in every packet (high_priority's default); T-B10-51's first-element cases set F_TX, so the
    # receive state is the TX state and a key needs no RF-path change (A3.9a item 3 includes the switch to the TX state)

    def __init__(self, ctx: Ctx, h: Host):
        self.ctx, self.h = ctx, h

    def hp(self, cwx: int = 0, duc0_hz: float = F_TX) -> bytes:
        """A High Priority packet of this session: DDC0 ddc0_hz, DUC0 duc0_hz, drive CW_DRIVE. The host's hp_kw follows
        (Host.write's keepalive repeats it: a default packet would move DUC0 to 14.2 MHz and the drive to 0)."""
        self.h.hp_kw = dict(ddc0_hz=self.ddc0_hz, duc0_hz=duc0_hz, drive=CW_DRIVE)
        return high_priority(run=True, ddc0_hz=self.ddc0_hz, duc0_hz=duc0_hz, drive=CW_DRIVE, cwx=cwx)

    def duc(self, opts: int, speed: int, weight: int = 50):
        self.opts, self.speed, self.weight = opts, speed, weight
        self.h.send(PORT_DUC, duc_specific(cw=opts | BREAK_IN, speed=speed, weight=weight, hang=HANG_MS))
        self.h.drain(0.03)

    def setup(self, opts: int, speed: int, weight: int = 50):
        ctx, h = self.ctx, self.h
        ctx.need("key.log")
        from .t_b10_more import route_or_block
        route_or_block(ctx, need_record(ctx, h), h)  # the measurement-build route sets the flag here
        if no_element_output(ctx, h):
            raise Skip(NO_ELEMENTS)
        self.opts, self.speed, self.weight = opts, speed, weight
        h.send(PORT_DISC, general(pa=True))
        h.send(PORT_DDC, ddc_specific(192, True))
        h.send(PORT_DUC, duc_specific(cw=opts | BREAK_IN, speed=speed, weight=weight, hang=HANG_MS))
        h.send(PORT_HP, self.hp())
        h.running = True
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        h.write([(TX_MODE_CLASS, 2)])  # CW (Table B8-2)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
        if not ctx.check("armed for CWX (TX_ARM_STATE [3:0] = 1)", st is not None and st & 0xF == 1, f"TX_ARM_STATE {st}"):
            raise Skip("arm not accepted: the keyer tests need an armed session")
        self.idle(0.05)  # the first CWX edge comes >= 10 ms after the arm confirmation (B11.6a)

    def idle(self, s: float):
        e = Elapsed(s)  # host and radio time (the host-clock audit, 2 Dec)
        while e.more():
            self.h.send(PORT_HP, self.hp())
            time.sleep(min(KEEPALIVE_MS / 1000, e.left()))

    prime = False  # play() first sends one priming dot (see prime_train)

    def prime_sched(self) -> tuple[list[tuple[int, int]], int]:
        """The priming dot: the paddle held one unit (60 ms at 20 wpm: longer than the key sequence, so a straight
        key keys too, and released before the keyer's first decision point, so the iambic keyer forms one dot), then
        its mark and space and a margin; (schedule, its length in ms). The schedule that follows starts inside the
        same continuous transmission (hang delay HANG_MS), with no key sequence before its first element. Since
        B10.5a item 4 the first element of a transmission waits for the A3.9a item 4 sequence, which a schedule
        planned from the press does not know. openg7250, 21 Dec (emu-keys): a 10 ms press sent apart from the
        schedule held no transmission (the key sequence again in T-B10-33, -44, -45, -46)."""
        unit = unit_us(self.speed) / 1000
        hold = int(round(unit))
        return [(0, DOT), (hold, 0)], int(hold + 4 * unit + 60)

    def prime_transmission(self):
        """The prime sent by the host (no net.inject): the paddle bits held, then keepalives for the rest."""
        psched, length = self.prime_sched()
        hold = psched[1][0]
        h = self.h
        t0 = time.monotonic()
        k = scale()  # the stimulus in radio time on a faster emulator (time_scale; 1 elsewhere)
        while (time.monotonic() - t0) * k * 1000 < hold:
            h.send(PORT_HP, self.hp(CWX | DOT))
            time.sleep(0.005 / k)
        self.idle((length - hold) / 1000)  # the key sequence, the dot's mark and space, a margin

    def play(self, sched: list[tuple[int, int]], end_ms: int, after_train=None, duc0_hz: float = F_TX) -> Log:
        """Send the paddle bits of `sched` [(t_ms, DOT|DASH)] at their times, with keepalives
        every 20 ms, until end_ms; return the key.log of that time. Primed where net.inject is offered: the priming
        dot and the schedule in one injected train, the logs started before it and judged only from the schedule's
        first placed packet on (the prime's mark checked, else a runner fault). after_train: called right after the
        train, before any log is read (the reads take radio time: T-B10-51 reads TX_STATE inside the hang delay); its
        result in log.after. duc0_hz: DUC0 in every packet of the schedule (the prime's stay at F_TX)."""
        ctx, h = self.ctx, self.h
        inj = injects(ctx)
        if self.prime and not inj:
            self.prime_transmission()
        start = ctx.fixture("key.log", action="start") or {}
        if cw_log_on(ctx):  # the element stores (emu-keys: the FPGA bus is closed, key.log shows no element)
            ctx.fixture("cw.log", action="start")
        rf = "rf.log" in ctx.endpoint.get("fixtures", [])
        if rf:  # model only: the A3.9a events, for the start of the key sequence (key-on, B10.5a item 4)
            ctx.fixture("rf.log", action="start")
        t_sched = None
        if inj:
            pre: list[tuple[int, bytes]] = []
            if self.prime:
                psched, plen = self.prime_sched()
                pre = [p for p in hp_train(psched, plen, ddc0_hz=self.ddc0_hz) if p[0] < plen * 1000]
                train = pre + [(us + plen * 1000, pkt) for us, pkt in hp_train(sched, end_ms, duc0_hz=duc0_hz, ddc0_hz=self.ddc0_hz)]
            else:
                train = hp_train(sched, end_ms, duc0_hz=duc0_hz, ddc0_hz=self.ddc0_hz)
            placed = inject_train(ctx, h, train)
            self.h.hp_kw = dict(ddc0_hz=self.ddc0_hz, duc0_hz=duc0_hz, drive=CW_DRIVE)  # the train's last state
            if pre:
                t_sched = placed[len(pre)]
        t0 = time.monotonic()
        bits, last_send, i = 0, -1e9, 0
        k = scale()  # the schedule in radio ms on a faster emulator (time_scale; 1 elsewhere)
        while not inj:
            now = (time.monotonic() - t0) * k * 1000
            changed = False
            while i < len(sched) and sched[i][0] <= now:
                bits = sched[i][1]
                i += 1
                changed = True
            if changed or now - last_send >= KEEPALIVE_MS:
                h.send(PORT_HP, self.hp((CWX | bits) if bits else 0, duc0_hz))
                last_send = now
            if now >= end_ms:
                break
            time.sleep(0.0005)
        after = after_train() if after_train else None
        rep = read_all(ctx)
        rep["cw"] = cw_read(ctx) if cw_log_on(ctx) else None
        rep["rf"] = (ctx.fixture("rf.log", action="stop") or {}).get("events") if rf else None
        rep["start_t_us"] = start.get("t_us")
        if t_sched is not None:
            rep, formed = after_prime(rep, t_sched)
            if not formed:
                raise RunnerFault("pacing: the priming dot formed no mark before the schedule (cw.log, else key.log), "
                                  "so the schedule did not run inside a transmission")
        from .t_reset_rf import rf_off_guard_us
        log = Log(rep, rf_off_guard_us(ctx))  # key.log's key 0 less the guard where cw.log is not offered
        log.after = after
        if log.carries_rf:
            ctx.check("key.log: at every key-on the T/R lines have left their RX levels and the bias is non-zero "
                      "(chain A bit 7 taken as the key signal; T/R and bias must agree)", not log.disagree,
                      f"{len(log.disagree)} key-on entries disagree, first {log.disagree[0]}" if log.disagree else "agree")
        return log


def read_all(ctx: Ctx) -> dict:
    """key.log read with paging (v1.5), then stop; dropped entries fail the test."""
    key, hp = [], []
    for _ in range(1000):
        r = ctx.fixture("key.log", action="read", from_key=len(key), from_hp=len(hp))
        key += r.get("key", [])
        hp += r.get("hp", [])
        if len(key) >= r.get("count_key", 0) and len(hp) >= r.get("count_hp", 0):
            break
    r = ctx.fixture("key.log", action="stop", from_key=len(key), from_hp=len(hp)) or {}
    key += r.get("key", [])
    hp += r.get("hp", [])
    ctx.check("key.log: no entries dropped", not r.get("dropped", 0), f"dropped {r.get('dropped', 0)}")
    return dict(key=key, hp=hp)


def pending_reason(ctx) -> str:
    try:
        with Mgmt(ctx.net) as c:
            g = c.req("GET_CALIBRATION")
        have = set(parse_calibration(g["payload"])[3]) if g and g.get("status") == 0 else set()
    except Exception:
        have = set()
    missing = [p for p in FREEZE_SET if p not in have]
    return "pending:" + ",".join(missing or FREEZE_SET) + " (record tx bit 4 = 0: TX locked until the calibration set is complete, B10; Annex P)"


@contextmanager
def owner(ctx: Ctx):
    with Host(ctx.net) as h:
        try:
            yield Cw(ctx, h)
        finally:
            h.stop()


def guard(ctx, what: str, t_edge: float, points: list[float], unit: float):
    """A planned edge must not lie within GUARD * T of a decision point."""
    near = [p for p in points if abs(p - t_edge) < GUARD * unit]
    if near:
        raise RunnerFault(f"pacing: {what} arrived {abs(near[0] - t_edge) / 1000:.1f} ms from a decision point "
                          f"(needs >= {GUARD * unit / 1000:.1f} ms); emulated time too far from wall time?")


def check_lengths(ctx, label: str, got: list[float], want: float):
    bad = [g for g in got if abs(g - want) > tol(want)]
    ctx.check(f"{label}: every one {want / 1000:.1f} ms +-{tol(want) / 1000:.1f} ms (item 6)", bool(got) and not bad,
              f"{len(got)} measured, {[round(g / 1000, 2) for g in got]}")


def repeated(ctx, cw: Cw, label: str, paddle: int, hold_ms: int, dash: bool):
    """A single paddle held: n equal elements, each mark and space at its length; no element
    starts after the release (mode A or B: nothing else pressed)."""
    dot_m, dash_m, sp = lengths(cw.speed, cw.weight)
    mark = dash_m if dash else dot_m
    period = mark + sp
    # the earlier transmission ended (its hang delay and RF gone), so this one starts with its own key sequence and
    # its key-on is not delayed by the wait for RF gone (A3.9a item 3), whatever the timing between the groups
    cw.idle((HANG_MS + 100) / 1000)
    log = cw.play([(0, paddle), (hold_ms, 0)], hold_ms + int(4 * period / 1000) + 100)
    p, r = log.edge(0), log.edge(1)
    if not ctx.check(f"{label}: keys", bool(log.marks),
                     f"{len(log.marks)} marks" if log.marks else "no key-on in key.log"):
        return log
    m0 = log.marks[0][0]  # the first mark is measured from RF enabled (B10.5a item 6)
    # primed: the press is inside a transmission, so its key-on is the element's RF on, its mark's start (cw.log where
    # offered, else key.log); rf.log keys once per transmission on the emulator, and its next key 1 was the next
    # transmission's (count of dedd9601: 1091 ms). Not primed: the start of the A3.9a key sequence (rf.log)
    k0 = m0 if cw.prime else log.key_on(p)
    if k0 is None:
        ctx.part(f"{label}: first key-on within 5 ms of the press (item 4): key-on is the start of the A3.9a key "
                 "sequence, not RF; not visible here (rf.log is a model fixture)")
    else:
        what = (f"inside a transmission: the element's start, {'cw.log' if log.from_cw else 'key.log'}" if cw.prime
                else "to the start of the key sequence")
        ctx.check(f"{label}: first key-on within 5 ms of the press (item 4: {what})",
                  0 <= k0 - p <= LATENCY_US, f"{(k0 - p) / 1000:.2f} ms after the packet's arrival")
    points = [m0 + k * period for k in range(1, 40)]
    guard(ctx, f"{label}: release", r, points, unit_us(cw.speed))
    n = int((r - m0) // period) + 1
    ctx.eq(f"{label}: elements until the release", len(log.marks), n)
    check_lengths(ctx, f"{label}: marks", log.mark_lens(), mark)
    check_lengths(ctx, f"{label}: spaces", log.space_lens(), sp)
    pairs = [log.marks[i + 1][0] - log.marks[i][0] for i in range(len(log.marks) - 1)]
    bad = [x for x in pairs if abs(x - period) > char_tol(period)]
    ctx.check(f"{label}: mark plus space {period / 1000:.1f} ms", not bad, f"{[round(x / 1000, 2) for x in pairs]}")
    return log


def kinds(cw: Cw, log: Log) -> str:
    dot_m, dash_m, _ = lengths(cw.speed, cw.weight)
    return "".join("." if abs(m - dot_m) < abs(m - dash_m) else "-" for m in log.mark_lens())


@test("T-B10-43")
@on_route
def t_b10_43(ctx):
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20)
        repeated(ctx, cw, "S 20, dot held", DOT, 690, dash=False)
        cw.idle(0.2)
        repeated(ctx, cw, "S 20, dash held", DASH, 850, dash=True)
        cw.idle(0.2)
        cw.duc(IAMBIC, 60)
        repeated(ctx, cw, "S 60 (unit 20 ms), dot held", DOT, 190, dash=False)
        cw.idle(0.2)
        with Mgmt(ctx.net) as c:
            before = stats(c) or {}
            n0 = max([e[0] for e in read_log(c)], default=-1)
            cw.duc(IAMBIC, 70)  # exactly one DUC-specific packet with S = 70
            cw.speed = 70
            # the clamp's line read before the elements (fw-m3, 15 Dec: on emu-keys each unkey logs 8 step lines in a
            # 64-entry READ_LOG window, so a line is read soon after it is made)
            texts = [e[2] for e in read_log(c, n0 + 1)]
            repeated(ctx, cw, "S 70 used as 60, dot held", DOT, 190, dash=False)
            after = stats(c) or {}
        ctx.eq("GET_STATS cw_speed_clamped +1 for one packet with S 70 (item 1)",
               after.get("cw_speed_clamped", 0) - before.get("cw_speed_clamped", 0), 1)
        ctx.check("log: 'CW speed 70 used as 60' (item 1)", any("CW speed 70 used as 60" in t for t in texts),
                  f"{len(texts)} new entries" + (f", e.g. {texts[-1]!r}" if texts else ""))


@test("T-B10-44")
@on_route
def t_b10_44(ctx):
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20, 50)
        cw.prime = True  # decision points planned from the press: run inside a transmission (B10.5a item 4)
        for w, want in ((66, (79_200, 40_800)), (33, (39_600, 80_400)), (80, (79_200, 40_800)), (0, (60_000, 60_000))):
            cw.duc(IAMBIC, 20, w)
            log = repeated(ctx, cw, f"W {w}", DOT, 500, dash=False)
            mk, sp = lengths(20, w)[0], lengths(20, w)[2]
            ctx.eq(f"W {w}: nominal mark and space from the spec text (us)", (round(mk), round(sp)), want)
            cw.idle(0.2)


@test("T-A3-51", whole=True)
def t_a3_51(ctx):
    """Table B10-1 bytes 11-12 (0022 §83 item 1): the clamp logged and counted (it needs no arm); then the hang
    delay in force (2000 ms) and its end by the keyed timeout (hang_in_force)."""
    with Host(ctx.net) as h, Mgmt(ctx.net) as c:
        h.start()
        try:
            def after(hang: int, until):
                """One DUC-specific packet with break-in and this hang delay; counter rise and new log texts."""
                n = (ctx.got(stats(c), "GET_STATS")).get("cw_hang_clamped", 0)
                last = max([e[0] for e in read_log(c, complete=True)], default=-1)
                h.send(PORT_DUC, duc_specific(cw=BREAK_IN, hang=hang))
                end = time.monotonic() + 5
                while True:
                    h.keepalive()
                    h.drain(0.2)
                    rise = ctx.got(stats(c), "GET_STATS").get("cw_hang_clamped", 0) - n
                    texts = [e[2] for e in read_log(c, last + 1, complete=True)]
                    if until(rise, texts) or time.monotonic() > end:
                        return rise, texts
            said = lambda texts: any("CW hang delay 5000 clamped to 2000" in t for t in texts)
            rise, texts = after(5000, lambda r, t: r > 0 and said(t))
            ctx.check("hang delay 5000 with break-in: logged 'CW hang delay 5000 clamped to 2000'", said(texts), f"{texts}")
            ctx.check("and counted in GET_STATS cw_hang_clamped", rise >= 1, f"+{rise}")
            rise, texts = after(2000, lambda r, t: False)
            ctx.eq("hang delay 2000: neither counted nor logged as clamped", (rise, [t for t in texts if "CW hang delay" in t]), (0, []))
        finally:
            h.stop()
    hang_in_force(ctx)


def tx_ends(rf: list | None, guard_us: int = 0) -> list[int]:
    """The ends of transmission in rf.log events: key 0 only, less the RF-off guard (never a relay_word, tr or other
    entry: openg7250, 15 Dec, ek43)."""
    return [e["t_us"] - guard_us for e in (rf or []) if e.get("kind") == "key" and e.get("value") == 0]


def hang_in_force(ctx):
    """T-A3-51's second half: with 5000 ms written the hang delay in force is 2000 ms; with the High Priority packets
    stopping inside it, it ends between KEYED_TIMEOUT and KEYED_TIMEOUT + 10 ms after the last packet, unkey reason 2,
    then SEND released and the T/R relay back. Judged on the radio's clock from key.log and rf.log (model)."""
    if "rf.log" not in ctx.endpoint.get("fixtures", []) or "key.log" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the hang delay in force and its end by the keyed timeout: needs key.log and rf.log (the end of the "
                 "transmission, SEND and the T/R relay)")
        return
    with Host(ctx.net) as h:
        cw = Cw(ctx, h)
        try:
            cw.setup(IAMBIC, 20)
        except Blocked as e:
            ctx.part(f"the hang delay in force and its end by the keyed timeout: needs TX ({e})")
            return
        except Skip as e:  # no element output on this build: the first half (clamp) stays judged
            ctx.part(f"the hang delay in force and its end by the keyed timeout: {e}")
            h.stop()
            return
        try:
            h.send(PORT_DUC, duc_specific(cw=IAMBIC | BREAK_IN, speed=20, weight=50, hang=5000))
            cw.idle(0.05)
            # keepalives go on: the transmission ends with the hang delay in force, 2000 ms after the last mark
            # the window covers a hang delay of 5000 ms too (HANG_WINDOW_MS), so an end that comes later than 2000 ms
            # is measured and judged, not missed (openg7250, 15 Dec, ek43: no key 0 in a 2500 ms window)
            # one dot at the speed (20 wpm: the paddle held 60 ms, one unit); an iambic first element is sent whole
            # once key-on has started A3.9a item 4's sequence, whatever the paddle does (B10.5a item 4; spec 6775dca2)
            log = cw.play([(0, DOT), (DOT_MS, 0)], HANG_WINDOW_MS)
            from .t_reset_rf import rf_off_guard_us
            g = rf_off_guard_us(ctx)  # rf.log's key 0 is RF gone on a guard-time build (emu-keys): RF off is g before
            # the dot's end: cw.log's store where offered (emu-keys: an element forms no RF), else rf.log's rf 0
            off = ([b for _, b in log.marks] if log.from_cw else
                   [e["t_us"] for e in (log.rf or []) if e["kind"] == "rf" and e["value"] == 0])
            # the end of the transmission: rf.log's key 0 only (never another kind, such as relay_word)
            end = tx_ends(log.rf, g)
            keys = [e for e in (log.rf or []) if e["kind"] == "key"]
            ctx.check("the dot ended (cw.log's store where offered, else rf.log's rf 0)", bool(off),
                      f"marks {log.marks[:3]}" if log.from_cw else f"{log.rf}")
            if ctx.check(f"the transmission ended within {HANG_WINDOW_MS} ms (rf.log key 0)", bool(off) and bool(end),
                         f"rf.log key entries {keys[:6]} of {len(log.rf or [])} entries; kinds "
                         f"{sorted({e['kind'] for e in (log.rf or [])})}"):
                d = (end[0] - off[0]) / 1000
                ctx.check("with 5000 written the hang delay in force is 2000 ms (end 2000-2010 ms after the mark)",
                          2000 <= d <= 2010, f"{d:.1f} ms")
            cw.idle(0.1)
            # the packets stop inside the hang delay: the keyed timeout ends it (B10.5)
            ctx.fixture("key.log", action="start")
            ctx.fixture("rf.log", action="start")
            # the last packet keeps the key bits, then none for more than KEYED_TIMEOUT (openg7250, 15 Dec, ek35: a
            # released last packet unkeyed the radio 0.43 ms after it, so no 500 ms gap followed a keyed packet)
            if injects(ctx):  # the press (one dot, DOT_MS) in emulated time (ek32: 32.3 ms, reason 1)
                press = [(us, high_priority(run=True, duc0_hz=F_TX, drive=CW_DRIVE, cwx=CWX | DOT))
                         for us in range(0, DOT_MS * 1000 + 1, 5_000)]
                r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP,
                                at_us=[INJECT_LEAD_US + us for us, _ in press], payloads=[p.hex() for _, p in press])
                if len((r or {}).get("t_us") or []) != len(press):
                    raise RunnerFault(f"net.inject placed not every packet of the press: {r}")
            else:
                t0 = time.monotonic()
                k = scale()  # DOT_MS of radio time on a faster emulator
                while (time.monotonic() - t0) * k < DOT_MS / 1000:
                    h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX, drive=CW_DRIVE, cwx=CWX | DOT))
                    time.sleep(0.005 / k)
                h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX, drive=CW_DRIVE, cwx=CWX | DOT))  # the last packet, still keyed
            h.recv(0.9)  # host and radio time: more than KEYED_TIMEOUT (500 ms) with no packet after the keyed one; # read meanwhile (radio-held): unread, the DDC0 stream fills the receive buffer and the answer below is lost
            rep = read_all(ctx)
            ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
            last = max(e["t_us"] for e in rep["hp"]) if rep["hp"] else None
            end = [e["t_us"] - g for e in ev if e["kind"] == "key" and e["value"] == 0]  # RF off
            if ctx.check("the packets stopped: the transmission ended", last is not None and bool(end), f"{ev}"):
                kt = 500  # KEYED_TIMEOUT after a session start (B10.5, Table B8-2)
                d = (end[0] - last) / 1000
                ctx.check(f"it ends {kt}-{kt + 10} ms after the last packet (the keyed timeout)", kt <= d <= kt + 10,
                          f"{d:.1f} ms")
                after = lambda kind, v: [e["t_us"] for e in ev if e["kind"] == kind and e["value"] == v and e["t_us"] >= end[0]]
                from .t_m3_rfpath import rf_offers, t_rf_off_us
                if rf_offers(ctx, "send"):  # the emulator's rf.log has no send event
                    s0, t0_ = after("send", 0), after("tr", 0)
                    ctx.check("then SEND released (after RF gone) and the T/R relay back, in that order",
                              bool(s0) and bool(t0_) and s0[0] <= t0_[0], f"send {s0[:1]}, tr {t0_[:1]}")
                    rf_off_us = t_rf_off_us(ctx)  # P-RF-3: the model's endpoint value, params, else 30 ms
                    ctx.check("SEND released no earlier than t_rf_off after the unkey (A3.9a item 1)",
                              bool(s0) and s0[0] - end[0] >= rf_off_us - 2000,
                              f"{(s0[0] - end[0]) / 1000 if s0 else None} ms")
                else:
                    send_by_seq(ctx, ev, last)  # the emulator: SEND from hw.trace's store-exact lines (rf.log on)
            from .t_atu import tx_state
            ts = tx_state(h)  # the session lasts (watchdog 1 s): read on the owner's host
            ctx.eq("TX_STATE: unkey reason 2 (keyed timeout)", None if ts is None else (ts >> 16) & 0xFF, 2)
        finally:
            h.stop()


def send_by_seq(ctx, ev: list[dict], last_hp: int) -> None:
    """T-A3-51 on the emulator (openg7250's go, 27 Dec; gate 451 F2): after the keyed timeout's RF off, SEND released
    (the last of PF6, PC7, PH11 back at RX in hw.trace, store-exact while rf.log runs, as here) no earlier than t_rf_off
    after RF off, with no tolerance (A3.9a item 1), then the T/R relay back (rf.log tr 0) in a later write: after the
    release's write by seq where they share a us (trace.later_in_same_us). RF off as T-A3-81 and -76 take it
    (trace.rf_off_ref: the FPGA RF-off write where traced, else rf.log's rf 0, the drive DAC 0, a lower bound), the
    first after the last High Priority packet; not rf.log's key 0 less the guard, which moves with an early RF-gone
    clock (gate j4). Without hw.trace, or without any RF off traced, a part."""
    if not ctx.trace_file:
        ctx.part("SEND released after RF gone, then the T/R relay back: SEND is PC7, PF6, PH11 until P-SYS-8, read "
                 "from hw.trace; no hw.trace for this test")
        return
    from .t_m3_rfpath import t_rf_off_us
    from .trace import fpga_tx_off, later_in_same_us, load, rf_off_ref, send_line_changes
    tr = load(ctx.trace_file)
    drive0 = next((e["t_us"] for e in ev if e.get("kind") == "rf" and e.get("value") == 0 and e["t_us"] >= last_hp),
                  None)
    rf_off, note = rf_off_ref(fpga_tx_off(tr), drive0)
    if rf_off is None:
        ctx.part("SEND released no earlier than t_rf_off after RF off, then the T/R relay back: no RF off traced after "
                 "the last packet (no rf.log rf 0, no FPGA RF-off write: the drive in force was 0)")
        ctx.no_pass = True
        return
    rel = next(((t, q) for t, v, q in send_line_changes(tr, with_seq=True) if v == 0 and t >= rf_off), None)
    # the T/R relay back: chain A's frame with its T/R bit (bit 7) cleared after the release (emu 0b86cc4f, 28 Dec:
    # rf.log's tr 0 is all four T/R lines at RX, reached at the release's own write, never a later one)
    from .trace import SEND_BIT, chain_a_frames
    tr0 = None
    if rel is not None:
        tr0 = next((t for t, b in chain_a_frames(tr, rel[0]) if not b & SEND_BIT
                    and (t > rel[0] or later_in_same_us(tr, t, rel[1]))), None)
    later = rel is not None and tr0 is not None
    ctx.check("then SEND released (PC7, PF6, PH11 back at RX, hw.trace) and the T/R relay back (chain A's frame with "
              "its T/R bit cleared) in a later write (by seq in the same us)", later,
              f"SEND released at {None if rel is None else rel[0]} (seq {None if rel is None else rel[1]}), chain A's "
              f"T/R bit cleared at {tr0} us")
    lines = [(e.get("seq"), e.get("pin"), e.get("t_us")) for e in tr if e.get("kind") == "gpio"
             and e.get("pin") in ("PF4", "PF6", "PC7", "PH11") and rel is not None and e.get("t_us") == rel[0]]
    ctx.check("information (not judged): the order among the four T/R lines (PF4, PF6, PC7, PH11) waits for P-SYS-8, "
              "which names SEND's line (A3.6; gate 518 N1)", True, f"(seq, pin, t_us) at the release: {lines[:8]}")
    gap = None if rel is None else rel[0] - rf_off
    ctx.check("SEND released no earlier than t_rf_off after RF off (A3.9a item 1; no tolerance)",
              gap is not None and gap >= t_rf_off_us(ctx), f"{None if gap is None else gap / 1000} ms; RF off {note}")


def one_dot_then(ctx, cw: Cw, label: str, press_ms: int, release_ms: int):
    """One dot (press 0, release 30: inside the mark), then the dot paddle again from press_ms
    to release_ms."""
    return cw.play([(0, DOT), (30, 0), (press_ms, DOT), (release_ms, 0)], release_ms + 500)


@test("T-B10-45")
@on_route
def t_b10_45(ctx):
    t = unit_us(20)
    with owner(ctx) as cw:
        cw.setup(IAMBIC | STRICT, 20)
        cw.prime = True  # decision points planned from the press: run inside a transmission (B10.5a item 4)
        # strict, pressed at 1.5 T after the end of the first mark and held into the element
        log = one_dot_then(ctx, cw, "strict", 150, 290)
        if ctx.check("strict: two elements", len(log.marks) == 2, f"{len(log.marks)} marks"):
            e1, p2 = log.marks[0][1], log.edge(2)
            guard(ctx, "strict: second press", p2, [e1 + t, e1 + 3 * t], t)
            ctx.check("strict: pressed between 1 T and 3 T after the end of the mark (as planned)", t < p2 - e1 < 3 * t,
                      f"{(p2 - e1) / 1000:.1f} ms")
            gap = log.marks[1][0] - e1
            ctx.check("strict: the element starts 3 T after the end of the mark (item 5)", abs(gap - 3 * t) <= tol(3 * t),
                      f"{gap / 1000:.2f} ms, want {3 * t / 1000:.0f} ms +-{tol(3 * t) / 1000:.1f}")
        cw.idle(0.2)
        # strict, pressed at 1.5 T and released at 2.5 T: inside the wait, nothing starts
        log = one_dot_then(ctx, cw, "strict, released in the wait", 150, 210)
        e1 = log.marks[0][1] if log.marks else 0
        guard(ctx, "strict: release inside the wait", log.edge(3), [e1 + 3 * t], t)
        ctx.eq("strict: pressed and released inside the 3 T wait starts nothing (item 5)", len(log.marks), 1)
        cw.idle(0.2)
        # clear: pressed at 1.5 T, starts at once
        cw.duc(IAMBIC, 20)
        log = one_dot_then(ctx, cw, "clear", 150, 180)
        if ctx.check("clear: two elements", len(log.marks) == 2, f"{len(log.marks)} marks"):
            d = log.marks[1][0] - log.edge(2)
            ctx.check("clear: the element starts at once, within 5 ms of the press (items 4, 5)", 0 <= d <= LATENCY_US,
                      f"{d / 1000:.2f} ms")


@test("T-B10-46")
@on_route
def t_b10_46(ctx):
    t = unit_us(20)
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20)
        cw.prime = True  # decision points planned from the press: run inside a transmission (B10.5a item 4)
        for mode_b in (False, True):
            m = "B" if mode_b else "A"
            cw.duc(IAMBIC | (MODE_B if mode_b else 0), 20)
            # (a) dash held, dot pressed in the dash mark, both released before its end
            log = cw.play([(0, DASH), (30, DOT | DASH), (120, 0)], 900)
            if log.marks:
                e1 = log.marks[0][1]
                guard(ctx, f"(a) mode {m}: release", log.edge(2), [e1], t)
                ctx.check(f"(a) mode {m}: dot pressed and both released inside the dash mark (as planned)",
                          log.marks[0][0] < log.edge(1) < log.edge(2) < e1, f"edges {[round(e[0]) for e in log.edges]}, mark {log.marks[0]}")
            ctx.eq(f"(a) mode {m}: elements (item 4)", kinds(cw, log), "-." if mode_b else "-")
            if mode_b and len(log.marks) == 2:
                gap = log.marks[1][0] - log.marks[0][1]
                ctx.check("(a) mode B: the dot after the 1 T space", abs(gap - t) <= tol(t), f"{gap / 1000:.2f} ms")
            cw.idle(0.2)
            # (b) dot pressed and released inside the dash mark, dash held to 700 ms
            log = cw.play([(0, DASH), (60, DOT | DASH), (100, DASH), (700, 0)], 1400)
            if log.marks:
                e1 = log.marks[0][1]
                ctx.check(f"(b) mode {m}: dot pressed and released inside the dash mark (as planned)",
                          log.marks[0][0] < log.edge(1) < log.edge(2) < e1, f"edges {[round(e[0]) for e in log.edges]}")
                pts = [e1 + t + k * 4 * t for k in range(4)] + [e1 + t + 2 * t + k * 4 * t for k in range(4)]
                guard(ctx, f"(b) mode {m}: dash release", log.edge(3), pts, t)
            ctx.eq(f"(b) mode {m}: elements (item 4: mode A no memory, mode B the dot from memory)",
                   kinds(cw, log), "-.--" if mode_b else "---")
            cw.idle(0.2)
            # (c) dash released in its mark; dot pressed and released only in the space after it
            log = cw.play([(0, DASH), (100, 0), (195, DOT), (225, 0)], 900)
            if log.marks:
                e1 = log.marks[0][1]
                ctx.check(f"(c) mode {m}: dot pressed and released inside the space (as planned)",
                          e1 < log.edge(2) < log.edge(3) < e1 + t, f"edges {[round(e[0]) for e in log.edges]}, mark end {e1}")
            ctx.eq(f"(c) mode {m}: no dot from a press in the space (item 4)", kinds(cw, log), "-")
            cw.idle(0.2)


@test("T-B10-33")
@on_route
def t_b10_33(ctx):
    t = unit_us(20)
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20)
        # iambic, both held (dot first): alternating dots and dashes
        log = cw.play([(0, DOT), (30, DOT | DASH), (800, 0)], 1500)
        k = kinds(cw, log)
        ctx.check("iambic, both held: alternating, dot first", len(k) >= 3 and all(k[i] != k[i + 1] for i in range(len(k) - 1)) and k[0] == ".", k)
        cw.idle(0.2)
        # mode B: the opposite element after a squeeze release
        cw.duc(IAMBIC | MODE_B, 20)
        log = cw.play([(0, DASH), (30, DOT | DASH), (120, 0)], 900)
        ctx.eq("mode B: squeeze released in a dash gives one dot after it", kinds(cw, log), "-.")
        cw.idle(0.2)
        # reverse keys set: changes nothing for CWX (dot bit gives dots)
        cw.duc(IAMBIC | REVERSE, 20)
        log = cw.play([(0, DOT), (290, 0)], 800)
        ctx.check("reverse keys set: the dot bit still gives dots", bool(log.marks) and set(kinds(cw, log)) == {"."}, kinds(cw, log))
        cw.idle(0.2)
        # iambic clear: a straight key, one key-down for as long as held; inside a transmission (primed), so the
        # first element's A3.9a key sequence does not shorten it (B10.5a item 4; emu, 21 Dec: the mark 22.9 ms after
        # the key on in a new transmission). The element ends at its key-off (item 6): cw.log's end mark, else
        # key.log's key 0 less the guard.
        cw.duc(0, 20)
        cw.prime = True
        log = cw.play([(0, DOT), (300, 0)], 800)
        cw.prime = False
        if ctx.eq("iambic clear, dot held 300 ms: one key-down", len(log.marks), 1):
            want = log.edge(1) - log.edge(0)
            got = log.mark_lens()[0]
            ctx.check("iambic clear: key-down as long as the bit is held (no element timing)",
                      abs(got - want) <= LATENCY_US, f"key-down {got / 1000:.1f} ms, held {want / 1000:.1f} ms")
            ctx.notes.append(f"T-B10-33 iambic clear: from the press, {log.end_note(log.edge(0))}{log.press_note()}")
        cw.idle(0.2)
        # held over 1 s: unkeyed between 1000 and 1010 ms, reason 9
        log = cw.play([(0, DOT), (1300, 0)], 1600)
        if ctx.eq("dot held 1.3 s: one key-down", len(log.marks), 1):
            # the cap's end is the unkey's RF off (B10.5a item 6; spec, 20 Dec): cw.log's end mark (emu, 21 Dec:
            # stored at the RF off, press + 1001.46 ms), else key.log's key 0 less the guard (key 0 is RF gone)
            d = log.marks[0][1] - log.edge(0)
            src = "cw.log end mark" if log.from_cw else f"key.log key off less t_rf_off {log.guard_us / 1000:g} ms"
            ctx.check(f"cut by the 1 s cap: not before 1000 ms, by 1010 ms (B10.5a; {src})", 1_000_000 <= d <= 1_010_000,
                      f"{d / 1000:.1f} ms after the press")
            ctx.notes.append(f"T-B10-33 1 s cap: from the press, {log.end_note(log.edge(0))}{log.press_note()}")
        ts = value(cw.h.write([(TX_STATE, 0)]), TX_STATE)
        ctx.eq("TX_STATE unkey reason 9 (CW key-down over 1 s)", None if ts is None else (ts >> 16) & 0xFF, 9)
        cw.idle(0.2)
        # speed 0: CWX keys nothing, iambic set or clear
        for opts, name in ((IAMBIC, "iambic set"), (0, "iambic clear")):
            cw.duc(opts, 0)
            log = cw.play([(0, DOT), (300, 0)], 700)
            ctx.eq(f"speed 0, {name}: no key-down", len(log.marks) + (1 if log.open else 0), 0)
            cw.idle(0.1)
