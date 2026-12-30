"""A failed sensor reading while keyed, on the emulator (openg7250, 30 Dec; the row's id and text from spec, pending:
spec is answering whether code 9 applies from the failure mark). emu's adc.stall holds an ADC1 conversion so that it
never ends (c06551d6, local, after its read fix): keyed by PTT with DUC I&Q, the forward reading's conversion held
once ({signal: forward, keyed: true}): RF off within Table A3-2's bound (10 ms, the plausibility row, spec 32b32083:
a failed reader with bit 4 = 1 gives SENSOR_IMPLAUSIBLE within 10 ms and unkeys) of the conversion held, with
FAULT_CODE 9 SENSOR_IMPLAUSIBLE (or the code spec names: param adc_fail_code), FAULT_CLASS 2, unkeyed by LIMIT_SENSOR
(TX_STATE reason 4, limit id 9, LIMIT_STATUS bit 25) or by SENSOR_IMPLAUSIBLE (reason 5), whichever first (spec 604f2bc3,
2205d4bd); the next key refused; after {clear: true} (the conversion completes) still refused: the fault holds until a
reset; after a RESTART, keyed again. The same held sticky (every matching conversion held again): still refused 2 s
later, no recovery without a reset; after the RESTART (an MCU reset drops the arm and the hold) keyed again.

The fixture (emu c06551d6; FIXTURES.md): adc.stall {signal (supply, forward, reverse, pa_current, pa_temp, or any,
the default), keyed (default false: only a conversion made while RF is on is held), at_us since boot or in_us from
now (default now), sticky (default false: once)}; {clear: true} lets the held conversion complete and drops the arm;
{read: true}: {state none, armed, held or ended; signal; keyed; at_us; sticky; armed_at_us; held_signal; held_at_us;
ended_at_us; end_by stop, disable, clear or reset; holds; adstart}; hw.trace {kind adc_stall, channel, rank, sticky}.
Blocked until the endpoint offers it. Not registered: the body waits for its row id (adc_fail_body).
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

from .core import Blocked, Ctx
from .p2 import TX_STATE, Host

ADC_STALL = "adc.stall"  # emu c06551d6
SENSOR_IMPLAUSIBLE, FAULT_CLASS_2, UNKEY_FAULT = 9, 2, 5
UNKEY_LIMIT, LIMIT_SENSOR_ID = 4, 9  # spec 604f2bc3, 2205d4bd: the failed reader's limit row LIMIT_SENSOR (id 9)
LIMIT_SENSOR_BIT = 16 + LIMIT_SENSOR_ID  # LIMIT_STATUS bit 16 + id (spec 2205d4bd, as openg7250 relays it)
FAIL_BOUND_MS = 10  # Table A3-2's plausibility row (spec 32b32083): within 10 ms; from the conversion held (pending spec)
HELD_WAIT_S = 0.5  # radio time for the arm to find a forward conversion made while RF is on
STICKY_HOLD_S = 2.0  # sticky: still refused this long after the fault, no recovery without a reset
FWD_MW = 10_000  # the forward reading while keyed, above P_min (tb's simulated P-PWR-2)


def fail_code(ctx) -> int:
    return int(ctx.params.get("adc_fail_code", SENSOR_IMPLAUSIBLE))


def held_point(rec: dict, sticky: bool) -> tuple[bool, str]:
    """adc.stall's read: the forward conversion held (state held, or ended by clear or reset after it), held_at_us
    known, held_signal forward, the arm's sticky as asked."""
    ok = rec.get("state") in ("held", "ended") and rec.get("held_at_us") is not None \
        and rec.get("held_signal") in ("forward", None) and bool(rec.get("sticky")) == sticky
    return ok, (f"state {rec.get('state')}, held_signal {rec.get('held_signal')}, held_at_us {rec.get('held_at_us')}, "
                f"sticky {rec.get('sticky')}, holds {rec.get('holds')}, end_by {rec.get('end_by')}")


def unkey_by(ts: int | None, ls: int | None) -> tuple[bool, str]:
    """openg7250 (30 Dec; spec 604f2bc3, 2205d4bd; T-A3-84 (a)'s rule): a failed reader unkeys by its limit row,
    TX_STATE unkey reason 4 with limit id 9 (LIMIT_SENSOR) and LIMIT_STATUS bit 16 + 9 set, or by SENSOR_IMPLAUSIBLE
    (reason 5, fault), whichever unkeys first; unkeyed (bit 0 clear) either way."""
    if ts is None or ts & 1:
        return False, f"TX_STATE {None if ts is None else hex(ts)}: not unkeyed"
    r, lid = ts >> 16 & 0xFF, ts >> 24 & 0xFF
    bit = None if ls is None else ls >> LIMIT_SENSOR_BIT & 1
    d = f"TX_STATE {hex(ts)}: unkey reason {r}, limit id {lid}; LIMIT_STATUS {None if ls is None else hex(ls)} (bit " \
        f"{LIMIT_SENSOR_BIT} {bit})"
    if r == UNKEY_LIMIT:
        return lid == LIMIT_SENSOR_ID and bit == 1, d + " (by LIMIT_SENSOR: limit id 9 and the bit wanted)"
    return r == UNKEY_FAULT, d + " (by SENSOR_IMPLAUSIBLE: reason 5 wanted)"


def reaction_point(held_us: int | None, off: int | None, how: str, regs: dict, ts: int | None, code: int,
                   bound_ms: float = FAIL_BOUND_MS, ls: int | None = None) -> list[tuple[str, bool, str]]:
    """Table A3-2's reaction to the failed reading: RF off (a state: rf.log rf 0, drive 0, PB14 low, the FPGA's RF
    off) within bound_ms of the conversion held; the fault state with `code`, class 2; unkeyed by LIMIT_SENSOR or by
    SENSOR_IMPLAUSIBLE, whichever first (unkey_by, LIMIT_STATUS `ls`)."""
    dt = None if held_us is None or off is None else off - held_us
    return [
        (f"RF off within {bound_ms:g} ms of the conversion held (Table A3-2; spec 32b32083)",
         dt is not None and 0 <= dt <= bound_ms * 1000,
         f"RF off ({how}) {None if dt is None else dt / 1000} ms after the conversion held at {held_us} us"),
        (f"FAULT_CODE {code} (SENSOR_IMPLAUSIBLE), FAULT_CLASS 2",
         regs.get("code") == code and regs.get("class") == FAULT_CLASS_2 and bool(regs.get("safety")),
         f"SAFETY_STATE {regs.get('safety')}, FAULT_CODE {regs.get('code')}, FAULT_CLASS {regs.get('class')}"),
        ("unkeyed by LIMIT_SENSOR (reason 4, limit id 9, LIMIT_STATUS bit 25) or by SENSOR_IMPLAUSIBLE (reason 5), "
         "whichever first (spec 604f2bc3, 2205d4bd)", *unkey_by(ts, ls)),
    ]


def refused_point(ts: int | None) -> tuple[bool, str]:
    """A new PTT edge refused: TX_STATE bit 0 clear after it."""
    return ts is not None and not ts & 1, f"TX_STATE after a new PTT edge {None if ts is None else hex(ts)}"


def keyed_point(ts: int | None) -> tuple[bool, str]:
    return ts is not None and bool(ts & 1), f"TX_STATE {None if ts is None else hex(ts)}"


def need_fixture(ctx) -> None:
    if ADC_STALL not in ctx.endpoint.get("fixtures", []):
        raise Blocked("needs adc.stall (emu c06551d6: an ADC1 conversion that never ends, on demand)")


def one_case(ctx: Ctx, sticky: bool) -> None:
    """One arm of adc.stall on the forward reading while keyed, its reaction, the refusals, then the RESTART and a
    key again."""
    from .t_a3_82 import restart, rf_off_state, trace_events, trace_restart, wait_rf_on
    from .t_atu import read
    from .t_m3_caps import injected, iq_feed
    from .t_m3_faults import NORMAL, sensors, state
    from .t_m3_rfpath import F14, Path, mark
    label = "sticky" if sticky else "once"
    code = fail_code(ctx)
    trace_restart(ctx)
    rec, regs, ts, ls, refused, after_clear, still = {}, {}, None, None, None, None, None
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)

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
                    ctx.part(f"({label}) RF not on (rf.log rf 1) before the arm: not run")
                    ctx.no_pass = True
                    return
                injected(ctx, "fwd_power_mw", FWD_MW, True)
                p.o.idle(0.03)
                ctx.fixture(ADC_STALL, signal="forward", keyed=True, sticky=sticky)
                t0 = mark(ctx)
                while True:  # the arm holds the first forward conversion made while RF is on
                    p.o.idle(0.01)
                    rec = ctx.fixture(ADC_STALL, read=True) or {}
                    if rec.get("state") in ("held", "ended") or mark(ctx) - t0 >= HELD_WAIT_S * 1e6:
                        break
                p.o.idle(FAIL_BOUND_MS / 1000 + 0.05)
                from .t_a3_81 import LIMIT_STATUS
                regs, ts, ls = state(h), read(h, TX_STATE), read(h, LIMIT_STATUS)
                refused = edge()
                if sticky:
                    p.o.idle(STICKY_HOLD_S)
                    still = (edge(), state(h).get("code"))
                ctx.fixture(ADC_STALL, clear=True)
                p.o.idle(0.05)
                after_clear = edge()
                p.o.set(ptt=False)
            rf_ev = p.events()
        finally:
            try:
                ctx.fixture(ADC_STALL, clear=True)
            except Exception:  # noqa: BLE001 - cleared above on the normal path
                pass
            sensors(ctx, **NORMAL)
            p.stop()
            h.stop()
    events = trace_events(ctx)
    ok, d = held_point(rec, sticky)
    ctx.check(f"({label}) adc.stall held the forward reading's conversion while keyed", ok, d)
    held_us = rec.get("held_at_us")
    off, how = rf_off_state(rf_ev, events, held_us) if held_us is not None else (None, "no conversion held")
    for name, ok, d in reaction_point(held_us, off, how, regs, ts, code, ls=ls):
        ctx.check(f"({label}) {name}", ok, d)
    ok, d = refused_point(refused)
    ctx.check(f"({label}) the next key refused", ok, d)
    if sticky:
        ok, d = refused_point(still[0] if still else None)
        ctx.check(f"({label}) still refused {STICKY_HOLD_S:g} s later, FAULT_CODE {code} standing: no recovery "
                  "without a reset", ok and still is not None and still[1] == code,
                  f"{d}; FAULT_CODE {None if still is None else still[1]}")
    ok, d = refused_point(after_clear)
    ctx.check(f"({label}) after {{clear: true}} (the conversion completes) still refused: the fault holds until a "
              "reset (class 2)", ok, d)
    restart(ctx, f"({label}) the RESTART after the failed reading")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            with iq_feed(ctx, h, 0.05):
                p.o.set(ptt=True)
                p.o.idle(0.2)
                ok, d = keyed_point(read(h, TX_STATE))
                p.o.set(ptt=False)
        finally:
            p.stop()
            h.stop()
    ctx.check(f"({label}) after the RESTART keyed again (recovery only after a reset)", ok, d)


def adc_fail_body(ctx: Ctx) -> None:
    """The row's body (registered once spec names the row): blocked without adc.stall; needs an image that keys
    (tx_path, tb's simulated set where TX is locked), hw.trace and rf.log; the once case, then the sticky one."""
    need_fixture(ctx)
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Blocked("a failed reading keyed: " + EMU_KEYS + LOCKED)
    ctx.need("hw.trace")
    for sticky in (False, True):
        one_case(ctx, sticky)
