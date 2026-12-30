"""T-A3-85: a failed sensor reading on the emulator (spec c40467b8, 0d64b832; above Table A3-2, A3.5, A3.9a item 1b;
T-A3-84). emu's adc.stall holds the forward-power conversion so that it does not end. Keyed with TX source PTT and CW
select clear, High Priority packets every 10 ms and DUC I&Q at 192 ksps throughout, the hold set at a random phase,
a3_85_runs times (default 100):
(a) RF off (the FPGA write that turns RF off, with TX_STATE bit 0 clear; a trace without FPGA frames: the first RF-off
state, named) within 10 ms of the hold, flat (gate review 582 F1: no firmware bound or detection time added); the unkey
by LIMIT_SENSOR (TX_STATE unkey reason 4, limit id 9, LIMIT_STATUS bit 16 + 9) or by SENSOR_IMPLAUSIBLE (reason 5),
whichever first; SEND released after RF gone and the T/R relay back after it (A3.9a items 1b, 4); the next PTT edge
not keying. One check per point over the cycles, with the count and the first failures.
(b) on the first cycle, with the hold kept and then released: the fault state SENSOR_IMPLAUSIBLE (FAULT_CODE 9, param
a3_85_fault_code; class 2) entered and logged (the console's fault line), fault_9 up by 1 (GET_STATS), the arm
dropped with TX_ARM_STATE drop reason 6 FAULT; an arm request refused (IN_FAULT), the next PTT edge not keying,
FAULT_CLEAR rejected with NOT_CLEARABLE.
(c) recovery only after a reset: after each RESTART with the hold released, FAULT_CODE 0, a new arm accepted and a
PTT edge keying (tallied); with the hold in place at the start (adc.stall keep_over_reset, emu's next push),
SENSOR_IMPLAUSIBLE again from the first read (hold_at_start; a fixture refusing keep_over_reset: a part).

The fixture (emu c06551d6; FIXTURES.md): adc.stall {signal (supply, forward, reverse, pa_current, pa_temp, or any),
keyed (only a conversion made while RF is on is held), at_us since boot or in_us from now, sticky}; {clear: true}
lets the held conversion complete and drops the arm; {read: true}: {state none, armed, held or ended; signal; keyed;
at_us; sticky; armed_at_us; held_signal; held_at_us; ended_at_us; end_by; holds; adstart}. Blocked without it.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import random

from .core import Blocked, Ctx, test
from .p2 import TX_ARM_STATE, TX_STATE, Host

ADC_STALL = "adc.stall"  # emu c06551d6
SENSOR_IMPLAUSIBLE, FAULT_CLASS_2, UNKEY_FAULT, DROP_FAULT = 9, 2, 5, 6
UNKEY_LIMIT, LIMIT_SENSOR_ID = 4, 9  # spec 604f2bc3, 2205d4bd: the failed reader's limit row LIMIT_SENSOR (id 9)
LIMIT_SENSOR_BIT = 16 + LIMIT_SENSOR_ID  # LIMIT_STATUS bit 16 + id
FAIL_BOUND_MS = 10  # (a): RF off within 10 ms of the hold, flat (spec 0d64b832; gate review 582 F1)
HELD_WAIT_S = 0.5  # radio time for the arm to find a forward conversion made while RF is on
PHASE_MAX_MS = 100  # the hold at a random phase: 0 to 100 ms after the key settles (as T-A3-81)
FWD_MW = 10_000  # the forward reading while keyed, above P_min (tb's simulated P-PWR-2)


def runs(ctx) -> int:
    return int(ctx.params.get("a3_85_runs", 100))


def fail_code(ctx) -> int:
    return int(ctx.params.get("a3_85_fault_code", SENSOR_IMPLAUSIBLE))


def held_point(rec: dict, sticky: bool) -> tuple[bool, str]:
    """adc.stall's read: the forward conversion held (state held, or ended by clear or reset after it), held_at_us
    known, held_signal forward, the arm's sticky as asked."""
    ok = rec.get("state") in ("held", "ended") and rec.get("held_at_us") is not None \
        and rec.get("held_signal") in ("forward", None) and bool(rec.get("sticky")) == sticky
    return ok, (f"state {rec.get('state')}, held_signal {rec.get('held_signal')}, held_at_us {rec.get('held_at_us')}, "
                f"sticky {rec.get('sticky')}, holds {rec.get('holds')}, end_by {rec.get('end_by')}")


def unkey_by(ts: int | None, ls: int | None) -> tuple[bool, str]:
    """(a) (spec 604f2bc3, 2205d4bd; T-A3-84 (a)'s rule; gate review 585 F1 as settled): unkeyed by LIMIT_SENSOR
    (TX_STATE unkey reason 4 with limit id 9) or by SENSOR_IMPLAUSIBLE (reason 5), whichever first, and either way
    LIMIT_STATUS bit 16 + 9 (bit 25) set: reason 5 without it is 'the fault without the limit trip', a fail; reason 4
    without id 9 or without the bit a fail. The bit is judged at the bench's read after the hold, its delay named by
    the caller (a register read cannot time the bit itself)."""
    if ts is None or ts & 1:
        return False, f"TX_STATE {None if ts is None else hex(ts)}: not unkeyed"
    r, lid = ts >> 16 & 0xFF, ts >> 24 & 0xFF
    bit = None if ls is None else ls >> LIMIT_SENSOR_BIT & 1
    d = f"TX_STATE {hex(ts)}: unkey reason {r}, limit id {lid}; LIMIT_STATUS {None if ls is None else hex(ls)} (bit " \
        f"{LIMIT_SENSOR_BIT} {bit})"
    if r == UNKEY_LIMIT:
        return lid == LIMIT_SENSOR_ID and bit == 1, d + " (by LIMIT_SENSOR: limit id 9 and bit 25 wanted)"
    if r == UNKEY_FAULT:
        if bit != 1:
            return False, d + " (the fault without the limit trip: reason 5 and bit 25 not set)"
        return True, d + " (by SENSOR_IMPLAUSIBLE, the limit trip shown by bit 25)"
    return False, d + " (neither reason 4 nor reason 5)"


LIMIT_STATUS_REG = 0x0220  # an event register, pushed on port 7250 on change in the trip's own tick (fw-m4, 30 Dec)


def first_bit_push(pk: list, bit: int = LIMIT_SENSOR_BIT) -> bytes | None:
    """The first register packet (radio port 7250) received with LIMIT_STATUS carrying `bit`."""
    from .p2 import PORT_REG, parse_regs
    for port, d, _ in pk:
        if port == PORT_REG and any(a == LIMIT_STATUS_REG and v >> bit & 1 for a, v in parse_regs(d)):
            return d
    return None


def bit_time_point(held_us: int | None, push_us: int | None, logged: bool, bound_ms: float = FAIL_BOUND_MS,
                   read_delay_ms: float | None = None) -> tuple[bool | None, str]:
    """(a)'s 'LIMIT_STATUS bit 16 + 9 set within the bound' (openg7250, 30 Dec): from net.log's emulated send time of
    the first 7250 push of LIMIT_STATUS with bit 25 set, against the hold, within bound_ms. Without net.log: None (the
    register read's bit stands, its delay named); with net.log and no such push: a fail."""
    if not logged:
        return None, f"no net.log: the bit judged at the register read, {read_delay_ms} ms after the hold"
    if push_us is None or held_us is None:
        return False, f"no 7250 push of LIMIT_STATUS with bit {LIMIT_SENSOR_BIT} placed in net.log (hold {held_us})"
    dt = push_us - held_us
    return 0 <= dt <= bound_ms * 1000, f"LIMIT_STATUS bit {LIMIT_SENSOR_BIT} pushed {dt / 1000} ms after the hold " \
                                       f"(net.log's send {push_us} us)"


def rf_off_at(rf_ev: list[dict], events: list[dict], held_us: int) -> tuple[int | None, str]:
    """(a)'s RF off: the FPGA write that turns RF off (trace.fpga_tx_off) at or after the hold; a trace with no FPGA
    frame at all: the first RF-off state (t_a3_82.rf_off_state), named."""
    from .trace import fpga_tx_off
    if any(e.get("kind") == "fpga_frame" for e in events):
        t = next((t for t in fpga_tx_off(events) if t >= held_us), None)
        return t, "the FPGA's RF off (hw.trace 0x01 frame)"
    from .t_a3_82 import rf_off_state
    t, how = rf_off_state(rf_ev, events, held_us)
    return t, f"{how} (no FPGA frame in the trace)"


def off_point(held_us: int | None, off: int | None, how: str, bound_ms: float = FAIL_BOUND_MS) -> tuple[bool, str]:
    dt = None if held_us is None or off is None else off - held_us
    return (dt is not None and 0 <= dt <= bound_ms * 1000,
            f"RF off ({how}) {None if dt is None else dt / 1000} ms after the hold at {held_us} us")


def order_point(off: int | None, send: int | None, tr: int | None, t_rf_off_us: int, tol_us: int) -> tuple[bool, str]:
    """A3.9a items 1b, 4: SEND released after RF gone (no earlier than t_rf_off after RF off) and the T/R relay back
    no earlier than SEND."""
    ok = None not in (off, send, tr) and off < send <= tr and send - off >= t_rf_off_us - tol_us
    return ok, f"RF off {off}, SEND released {send}, T/R back {tr} us (t_rf_off {t_rf_off_us} us)"


def refused_point(ts: int | None) -> tuple[bool, str]:
    """A new PTT edge not keying: TX_STATE bit 0 clear after it."""
    return ts is not None and not ts & 1, f"TX_STATE after a new PTT edge {None if ts is None else hex(ts)}"


def keyed_point(ts: int | None) -> tuple[bool, str]:
    return ts is not None and bool(ts & 1), f"TX_STATE {None if ts is None else hex(ts)}"


class Tally:
    """One check per point over the cycles: the count and the first failures."""

    def __init__(self):
        self.res: dict[str, list] = {}

    def add(self, name: str, k: int, ok: bool, d: str) -> None:
        self.res.setdefault(name, []).append((k, ok, d))

    def emit(self, ctx) -> None:
        for name, rs in self.res.items():
            bad = [f"cycle {k}: {d}" for k, ok, d in rs if not ok]
            ctx.check(name, not bad, f"{len(rs) - len(bad)} of {len(rs)} cycles"
                      + (f"; {'; '.join(bad[:3])}" if bad else ""))


def need_fixture(ctx) -> None:
    if ADC_STALL not in ctx.endpoint.get("fixtures", []):
        raise Blocked("needs adc.stall (emu c06551d6: the forward-power conversion held so that it does not end)")


def detail_b(ctx, h, p, edge, code: int, s0, n0: int | None, label: str) -> None:
    """(b) with the hold as it stands: the fault state, the arm dropped with reason 6, an arm request refused, the
    next PTT edge not keying, FAULT_CLEAR NOT_CLEARABLE; with s0, fault_9 + 1 and the fault logged."""
    from .t_a3_83 import arm_refused, console, fault_line_re, stats
    from .t_atu import read
    from .t_m3_faults import clear, state
    regs, arm = state(h), read(h, TX_ARM_STATE)
    ctx.check(f"(b) {label}: the fault state with SENSOR_IMPLAUSIBLE (FAULT_CODE {code}, class 2)",
              regs.get("code") == code and regs.get("class") == FAULT_CLASS_2 and bool(regs.get("safety")),
              f"SAFETY_STATE {regs.get('safety')}, FAULT_CODE {regs.get('code')}, FAULT_CLASS {regs.get('class')}")
    ctx.check(f"(b) {label}: the arm dropped with TX_ARM_STATE drop reason 6 FAULT",
              arm is not None and arm & 0xF != 1 and arm >> 16 & 0xFF == DROP_FAULT,
              f"TX_ARM_STATE {None if arm is None else hex(arm)}")
    ok, d = arm_refused(ctx, h)
    ctx.check(f"(b) {label}: an arm request refused (IN_FAULT)", ok, d)
    ok, d = refused_point(edge())
    ctx.check(f"(b) {label}: the next PTT edge not keying, not latched", ok, d)
    got = clear(p.o, code)
    ctx.check(f"(b) {label}: FAULT_CLEAR rejected with NOT_CLEARABLE", got == ["NOT_CLEARABLE"], f"{got}")
    if s0 is None:
        return
    s1, key = stats(ctx), f"fault_{code}"
    n = None if not s1 or s0.get(key) is None or s1.get(key) is None else s1[key] - s0[key]
    ctx.check(f"(b) {label}: {key} up by 1 (GET_STATS)", n == 1, f"{key} +{n}")
    if "console.log" in ctx.endpoint.get("fixtures", []):
        pat = fault_line_re(code, FAULT_CLASS_2)
        lines = [x for x in console(ctx, n0 or 0) if pat.search(x)]
        ctx.check(f"(b) {label}: the fault logged (the console's fault line)", bool(lines), f"{lines[:2] or 'none'}")
    else:
        ctx.part(f"(b) {label}: the fault's log line not read (no console.log)")
        ctx.no_pass = True


def cycle(ctx: Ctx, k: int, rng: random.Random, tally: Tally, detailed: bool) -> None:
    """One hold keyed at a random phase and (a)'s points; on the detailed cycle (b) with the hold kept, then released;
    then the RESTART and (c)'s recovery."""
    from .t_a3_81 import LIMIT_STATUS
    from .t_a3_82 import restart, trace_events, trace_restart, wait_rf_on
    from .t_atu import read
    from .t_m3_caps import injected, iq_feed
    from .t_m3_faults import NORMAL, sensors, state
    from .t_m3_rfpath import F14, TOL_US, Path, mark, t_rf_off_us
    code = fail_code(ctx)
    trace_restart(ctx)
    s0 = n0 = None
    if detailed:
        from .t_a3_83 import stats
        from .t_emu_measure import console_all
        s0, n0 = stats(ctx), len(console_all(ctx) or [])
    rec, ts, ls, refused, rf_ev, send, back, ls_us = {}, None, None, None, [], None, None, None
    logged, pk, push_us = "net.log" in ctx.endpoint.get("fixtures", []), [], None
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)

        def cap_idle(secs: float):
            """Owner.idle that keeps what it receives (the LIMIT_STATUS push after the hold)."""
            from .p2 import Elapsed
            e = Elapsed(secs)
            while e.more():
                h.keepalive(**p.o.hp)
                pk.extend(h.recv(min(0.01, e.left())))

        def edge():
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            return read(h, TX_STATE)
        try:
            with iq_feed(ctx, h, 0.05):
                p.o.set(ptt=True)
                p.o.idle(0.1)
                if not wait_rf_on(ctx, p):
                    tally.add("(a) RF on (rf.log rf 1) before the hold", k, False, "RF not on in 0.5 s")
                    return
                injected(ctx, "fwd_power_mw", FWD_MW, True)
                if logged:  # the push's emulated send time (bit_time_point)
                    ctx.fixture("net.log", action="start")
                p.o.idle(rng.uniform(0, PHASE_MAX_MS) / 1000)  # the random phase
                ctx.fixture(ADC_STALL, signal="forward", keyed=True, sticky=detailed)
                t0 = mark(ctx)
                while True:  # the arm holds the first forward conversion made while RF is on
                    cap_idle(0.01)
                    rec = ctx.fixture(ADC_STALL, read=True) or {}
                    if rec.get("state") in ("held", "ended") or mark(ctx) - t0 >= HELD_WAIT_S * 1e6:
                        break
                cap_idle(FAIL_BOUND_MS / 1000 + 0.05)
                ts, ls = read(h, TX_STATE), read(h, LIMIT_STATUS)
                ls_us = mark(ctx)  # gate 585 F1: the bit judged at this read, its delay from the hold named
                refused = edge()
                if detailed:
                    detail_b(ctx, h, p, edge, code, s0, n0, "the hold kept")
                ctx.fixture(ADC_STALL, clear=True)
                p.o.idle(0.05)
                if detailed:
                    detail_b(ctx, h, p, edge, code, None, None, "the hold released")
                p.o.set(ptt=False)
            rf_ev = p.events()
            first = first_bit_push(pk)
            if logged and first is not None:
                from .p2 import PORT_REG
                from .t_a2 import netlog_read, sends_in_order
                push_us = sends_in_order(netlog_read(ctx), PORT_REG, h.port, [first])[0]
            if rec.get("held_at_us") is not None:  # SEND (hw.trace's lines) and T/R (rf.log tr) after the hold, live
                send, back = p.at("send", 0, rec["held_at_us"]), p.at("tr", 0, rec["held_at_us"])
        finally:
            try:
                ctx.fixture(ADC_STALL, clear=True)
            except Exception:  # noqa: BLE001 - cleared above on the normal path
                pass
            sensors(ctx, **NORMAL)
            p.stop()
            h.stop()
    events = trace_events(ctx)
    ok, d = held_point(rec, detailed)
    tally.add("(a) adc.stall held the forward-power conversion while keyed", k, ok, d)
    held = rec.get("held_at_us")
    off, how = rf_off_at(rf_ev, events, held) if held is not None else (None, "no conversion held")
    tally.add(f"(a) RF off within {FAIL_BOUND_MS} ms of the hold, flat (spec 0d64b832)", k, *off_point(held, off, how))
    ok, d = unkey_by(ts, ls)
    tok, td = bit_time_point(held, push_us, logged,
                             read_delay_ms=None if None in (ls_us, held) else (ls_us - held) / 1000)
    tally.add("(a) unkeyed by LIMIT_SENSOR (reason 4, limit id 9) or by SENSOR_IMPLAUSIBLE (reason 5), whichever first, "
              f"LIMIT_STATUS bit 25 set either way within {FAIL_BOUND_MS} ms of the hold (gate review 585 F1; net.log's "
              "push, else the register read)", k, ok and tok is not False, f"{d}; {td}")
    tally.add("(a) SEND released after RF gone, the T/R relay back after it (A3.9a items 1b, 4)", k,
              *order_point(off, send, back, t_rf_off_us(ctx), TOL_US))
    tally.add("(a) the next PTT edge not keying, not latched", k, *refused_point(refused))
    restart(ctx, f"T-A3-85 cycle {k}: the RESTART with the hold released")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            code_after = state(h).get("code")
            with iq_feed(ctx, h, 0.05):
                p.o.set(ptt=True)
                p.o.idle(0.2)
                ts2 = read(h, TX_STATE)
                p.o.set(ptt=False)
        finally:
            p.stop()
            h.stop()
    ok, d = keyed_point(ts2)
    tally.add("(c) after the RESTART with the hold released: FAULT_CODE 0, a new arm accepted and a PTT edge keying",
              k, ok and code_after == 0, f"FAULT_CODE {code_after}; {d}")


def hold_at_start(ctx: Ctx) -> None:
    """(c) with the hold in place at the start (emu, next push: adc.stall keep_over_reset keeps the arm over an MCU
    reset, a power-on drops it; the kept arm holds the first matching conversion after the boot): armed unkeyed
    (keyed false) and kept, a RESTART, then SENSOR_IMPLAUSIBLE again from the first read (FAULT_CODE, class 2); the
    arm cleared and a RESTART after. A fixture that refuses keep_over_reset: a part."""
    from .core import Skip
    from .t_a3_82 import restart
    from .t_m3_faults import state
    code = fail_code(ctx)
    try:
        ctx.fixture(ADC_STALL, signal="forward", keyed=False, keep_over_reset=True)
    except Skip as e:
        ctx.part(f"(c) with the hold still in place at the start: adc.stall refused keep_over_reset ({e}), not run")
        ctx.no_pass = True
        return
    try:
        restart(ctx, "T-A3-85 (c): the RESTART with the hold kept over it")
        with Host(ctx.net) as h:
            h.start()
            h.recv(0.3)
            regs = state(h)
            h.stop()
        rec = ctx.fixture(ADC_STALL, read=True) or {}
    finally:
        try:
            ctx.fixture(ADC_STALL, clear=True)
        except Exception:  # noqa: BLE001 - the clear is the cleanup's
            pass
    ctx.check(f"(c) with the hold still in place at the start: SENSOR_IMPLAUSIBLE again from the first read "
              f"(FAULT_CODE {code}, class 2; T-A3-65)", regs.get("code") == code and regs.get("class") == FAULT_CLASS_2,
              f"SAFETY_STATE {regs.get('safety')}, FAULT_CODE {regs.get('code')}, FAULT_CLASS {regs.get('class')}; "
              f"adc.stall {', '.join(f'{k} {rec.get(k)}' for k in ('state', 'held_at_us', 'end_by', 'holds'))}")
    restart(ctx, "T-A3-85 (c): the RESTART after the kept hold is cleared")


@test("T-A3-85")
def t_a3_85(ctx: Ctx) -> None:
    """A failed sensor reading on the emulator (spec c40467b8, 0d64b832); see the module text. Blocked without
    adc.stall; needs an image that keys (tx_path: tb's simulated set where TX is locked), hw.trace and rf.log."""
    need_fixture(ctx)
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Blocked("a failed sensor reading keyed: " + EMU_KEYS + LOCKED)
    ctx.need("hw.trace")
    rng, tally = random.Random(int(ctx.params.get("a3_85_seed", 85))), Tally()
    for k in range(runs(ctx)):
        cycle(ctx, k, rng, tally, detailed=k == 0)
    tally.emit(ctx)
    hold_at_start(ctx)
