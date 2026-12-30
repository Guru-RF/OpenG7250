"""T-A3-83: A3.10 "time base stops" on the emulator (spec 9686ae02; gate review 551 F1, F2, N1). A fixture stops the
time base DL1 counts the sample-ready vector on (on fw-m4's design the core's cycle counter, CYCCNTENA cleared at a
chosen time, as a debugger's trace set-up would): (a) unkeyed, DDC0 at 192 ksps: the fault state with INTERNAL_ERROR
(19, class 2), the log entry dl1-cycle-counter, one console line, fault_19 + 1; an arm refused; FAULT_CLEAR 19
NOT_CLEARABLE; every sample-ready edge shed (DDC0 stopped, its losses in rx_lost); the rest of receive and management
going on; no processor reset for at least 10 s (reset_watchdog, IDENTIFY tag 17, no FAULT 17 at a start); (b) keyed
(emu-keys): as (a) with the unkey, TX_STATE unkey reason 5 and TX_ARM_STATE drop reason 6 FAULT; (c) after a RESTART
with the fixture removed: the RESTART the only reset, SAFETY_STATE 0, DDC0 again, fault_19 kept; with the fixture
still holding, the fault again after the start; (d) no fixture, under T-A3-81's load (the DUC stream) and T-A3-13's
flood, sheds included (cpu.stall's duty form at T-A3-82 (f)'s floor): the fault never raised. How the stop is found
is the firmware's (A3.10, informative): the row judges the effect.

The fixture (emu b700013d, after its read fix ae681de6; FIXTURES.md): cpu.timebase {action: stop, at_us or in_us,
keep_over_reset (default false)}: from that emulated time CYCCNT holds its count and DWT_CTRL's CYCCNTENA reads 0
whatever the image writes, in effect at the image's first DWT access at or after the time; keep_over_reset true keeps
the stop over an MCU reset (RESTART, software, watchdog), a power-on always drops it; answer {armed: true, at_us,
keep_over_reset}. {action: clear}: {cleared, state_before}. {action: read}: {state, at_us, keep_over_reset,
stopped_at_us, cyccnt, cyccntena_written}. Only CYCCNT stops; timers and SysTick run on. Offered only on the
read-fixed model (endpoint emulator.core_time_reads true): the row is blocked without it.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import re

from .core import Blocked, Ctx, Skip, test
from .p2 import ARM_MAGIC, PORT_DDC, PORT_DDC0, TX_ARM, TX_ARM_STATE, Host, need_token, value

TIMEBASE = "cpu.timebase"  # emu b700013d: {action: stop, in_us, keep_over_reset}, {action: clear}, {action: read}
INTERNAL_ERROR, FAULT_CLASS_2 = 19, 2
LOG_WORD = "dl1-cycle-counter"  # A3.10's log entry
# the one console line (gate 556 F1): from fw 357e1353 the stop goes through the fault's own paths, whose console line
# is 'app: FAULT code <code> (class <class>) entered' (the format as fw-m4's fault line, relayed by openg7250; the
# product side does not read the firmware), counted exactly once in the window; fw-m4's earlier
# 'dl1: cycle counter stopped' is dropped there
FAULT_LINE = "app: FAULT code {code} (class {cls}) entered"


def fault_line_re(code: int, cls: int):
    """FAULT_LINE for code and class, matched whole within a console line (code 19 is not code 190)."""
    return re.compile(r"(?<![A-Za-z0-9_])" + re.escape(FAULT_LINE.format(code=code, cls=cls)) + r"(?![A-Za-z0-9_])")


# (d) needs emu's core-time read fix (gate 556 N1): on emu's model before it CYCCNT reads true only at a block's end,
# so DL1 sees zero spans with nothing stopped and rightly raises the fault there. The read-fixed model says so in
# endpoint.json: emulator.core_time_reads true (absent on the stale model and where a run sets G7250_TIM_SYNCED_CNT=1),
# read before the row starts (as emulator.build_pwr2); else (d) is a part named 'stale core-time reads'
HOLD_S = 10.0  # no reset for at least 10 s after the fault (the IWDG's 2.177 s worst case several times over)
SETTLE_S = 0.1  # after the stop: the first sample-ready entry finds it, the state read after this
UNKEY_FAULT, DROP_FAULT = 5, 6  # TX_STATE unkey reason 5, TX_ARM_STATE drop reason 6 FAULT (A3.5 "Effect")
CAUSE_SOFTWARE, CAUSE_WATCHDOG = b"\x02", b"\x03"  # IDENTIFY tag 17
WDT_LINES = ("FAULT code 17", "WDT_RESET_AT_START", "boot: reset cause watchdog")


def d(s0: dict | None, s1: dict | None, k: str):
    return None if not s0 or not s1 or s0.get(k) is None or s1.get(k) is None else s1[k] - s0[k]


def fault_point(regs: dict, log: list[str], console: list[str], s0, s1) -> list[tuple[str, bool, str]]:
    """The fault state at the first entry after the stop: FAULT_CODE 19, FAULT_CLASS 2, the log entry, exactly one
    console line, fault_19 + 1."""
    pat = fault_line_re(INTERNAL_ERROR, FAULT_CLASS_2)
    lines = [x for x in console if pat.search(x)]
    logs = [x for x in log if LOG_WORD in x]
    return [
        ("the fault state with INTERNAL_ERROR (FAULT_CODE 19, FAULT_CLASS 2)",
         regs.get("code") == INTERNAL_ERROR and regs.get("class") == FAULT_CLASS_2 and bool(regs.get("safety")),
         f"SAFETY_STATE {regs.get('safety')}, FAULT_CODE {regs.get('code')}, FAULT_CLASS {regs.get('class')}"),
        (f"the log entry {LOG_WORD}", bool(logs), f"{logs[:2] or 'none'}"),
        (f"one line on the debug console (USART1): '{FAULT_LINE.format(code=INTERNAL_ERROR, cls=FAULT_CLASS_2)}' "
         "exactly once", len(lines) == 1, f"{len(lines)}: {lines[:2]}"),
        ("fault_19 raised by 1 (GET_STATS)", d(s0, s1, "fault_19") == 1, f"fault_19 +{d(s0, s1, 'fault_19')}"),
    ]


def shed_point(ddc0_after: int, status_after: int, s0, s1, answered: bool) -> list[tuple[str, bool, str]]:
    """Every sample-ready edge shed: no DDC0 packet after the settle, rx_lost risen; the rest going on: status
    packets (port 1025) and GET_STATS answered."""
    return [
        ("every sample-ready edge shed: the DDC0 stream stopped, its losses counted in rx_lost",
         ddc0_after == 0 and (d(s0, s1, "rx_lost") or 0) > 0,
         f"{ddc0_after} DDC0 packets after the fault's settle; rx_lost +{d(s0, s1, 'rx_lost')}"),
        ("the rest of receive and management go on (status packets, GET_STATS answered)",
         status_after > 0 and answered, f"{status_after} status packets in the hold; GET_STATS "
                                         f"{'answered' if answered else 'not answered'}"),
    ]


def no_reset_point(s0, s1, cause0, cause1, console: list[str]) -> tuple[bool, str]:
    """No processor reset while the time base stays stopped: reset_watchdog unchanged, IDENTIFY tag 17 unchanged, no
    FAULT 17 WDT_RESET_AT_START (or a watchdog reset cause) line at a start."""
    wdt = [x for x in console if any(w in x for w in WDT_LINES)]
    dw = d(s0, s1, "reset_watchdog")
    ok = dw == 0 and cause1 == cause0 and not wdt
    return ok, f"reset_watchdog +{dw}; IDENTIFY tag 17 {cause0!r} then {cause1!r}; console {wdt[:2] or 'none naming one'}"


def restart_point(s0, s1, cause1) -> tuple[bool, str]:
    """(c): the RESTART the only reset: tag 17 then 2 (software), reset_software + 1, reset_watchdog unchanged."""
    ds, dw = d(s0, s1, "reset_software"), d(s0, s1, "reset_watchdog")
    return (cause1 == CAUSE_SOFTWARE and ds == 1 and dw == 0,
            f"IDENTIFY tag 17 {cause1!r}; reset_software +{ds}; reset_watchdog +{dw}")


def unkey_point(ts: int | None, arm: int | None) -> tuple[bool, str]:
    """(b): unkeyed with TX_STATE unkey reason 5, TX_ARM_STATE drop reason 6 FAULT."""
    ok = ts is not None and arm is not None and not ts & 1 and ts >> 16 & 0xFF == UNKEY_FAULT \
        and arm >> 16 & 0xFF == DROP_FAULT
    return ok, (f"TX_STATE {ts if ts is None else hex(ts)} (keyed {None if ts is None else ts & 1}, unkey reason "
                f"{None if ts is None else ts >> 16 & 0xFF}); TX_ARM_STATE {arm if arm is None else hex(arm)} (drop "
                f"reason {None if arm is None else arm >> 16 & 0xFF})")


def emit(ctx, label: str, results) -> None:
    for name, ok, detail in results:
        ctx.check(f"{label}: {name}", ok, detail)


# ---- the emulator's side ---------------------------------------------------------------------------------------
def cause(ctx):
    from .mgmt import Mgmt, req_retransmit, tlv
    with Mgmt(ctx.net) as c:
        r = req_retransmit(c, "IDENTIFY")
        return tlv(r["payload"]).get(17) if r and r["status"] == 0 else None


def stats(ctx):
    from .t_0142 import stats_now
    return stats_now(ctx)


def console(ctx, n0: int) -> list[str]:
    from .t_emu_measure import console_all
    return [str(e.get("line", "")) for e in (console_all(ctx) or [])[n0:]]


def log_lines(ctx) -> list[str]:
    from .t_log import entries
    return [e[2] for e in entries(ctx)]


def regs_now(h: Host) -> dict:
    from .t_m3_faults import state
    return state(h)


def hold(h: Host, o, secs: float) -> tuple[int, int]:
    """secs of radio time with keepalives: (DDC0 packets, status packets) received."""
    from .p2 import Elapsed
    n_ddc0 = n_st = 0
    e = Elapsed(secs)
    while e.more():
        if o is not None:
            h.keepalive(**o.hp)
        else:
            h.keepalive(**getattr(h, "hp_kw", {}))
        for p_, _, _ in h.recv(min(0.05, e.left())):
            n_ddc0 += p_ == PORT_DDC0
            n_st += p_ == PORT_DDC
    return n_ddc0, n_st


def arm_refused(ctx, h: Host) -> tuple[bool, str]:
    try:
        tok = need_token(ctx, h)
    except Exception as e:  # noqa: BLE001 - no token in the fault state is a refusal too
        return True, f"no token ({e})"
    st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
    return st is not None and st & 0xF != 1, f"TX_ARM_STATE {st}"


def stop_case(ctx, label: str, keyed: bool) -> None:
    """(a) unkeyed or (b) keyed: the stop, the fault, the shed, the hold of HOLD_S with no reset."""
    from .t_emu_measure import console_all
    from .t_m3_faults import clear, owner
    n0 = len(console_all(ctx) or [])
    s0, c0 = stats(ctx), cause(ctx)
    with Host(ctx.net) as h:
        o = owner(ctx, h, arm=keyed)
        feed = None
        if keyed:
            from .t_m3_caps import iq_feed
            feed = iq_feed(ctx, h, 0.05)
            feed.__enter__()
            o.set(ptt=True)
            o.idle(0.2)
        try:
            hold(h, o, 0.3)  # DDC0 streaming before the stop
            ack = ctx.fixture(TIMEBASE, action="stop", in_us=0) or {}
            ctx.check(f"{label}: the time base stop armed (cpu.timebase)", bool(ack.get("armed")), f"{ack}")
            hold(h, o, SETTLE_S)
            rd = ctx.fixture(TIMEBASE, action="read") or {}
            ctx.check(f"information (not judged): {label}: the fixture's state after the settle", True,
                      ", ".join(f"{k} {rd.get(k)}" for k in ("state", "stopped_at_us", "cyccnt", "cyccntena_written")))
            regs = regs_now(h)
            if keyed:
                from .t_atu import read
                from .p2 import TX_STATE
                ok, det = unkey_point(read(h, TX_STATE), read(h, TX_ARM_STATE))
                ctx.check(f"{label}: unkeyed as A3.5 'Effect' says (TX_STATE unkey reason 5, TX_ARM_STATE drop "
                          "reason 6 FAULT)", ok, det)
            ok, det = arm_refused(ctx, h)
            ctx.check(f"{label}: an arm request refused", ok, det)
            got = clear(o, INTERNAL_ERROR)
            ctx.check(f"{label}: FAULT_CLEAR with 19 rejected with NOT_CLEARABLE", got == ["NOT_CLEARABLE"], f"{got}")
            n_ddc0, n_st = hold(h, o, HOLD_S)
            s1 = stats(ctx)
        finally:
            if feed is not None:
                o.set(ptt=False)
                feed.__exit__(None, None, None)
            h.stop()
    con = console(ctx, n0)
    emit(ctx, label, fault_point(regs, log_lines(ctx), con, s0, s1))
    emit(ctx, label, shed_point(n_ddc0, n_st, s0, s1, s1 is not None))
    ok, det = no_reset_point(s0, s1, c0, cause(ctx), con)
    ctx.check(f"{label}: no processor reset while the time base stays stopped, held {HOLD_S:g} s", ok, det)


def restart_case(ctx, label: str) -> None:
    """(c): RESTART with the fixture removed, then with it still holding."""
    from .t_a3_82 import restart
    from .t_m3_faults import owner
    s0 = stats(ctx)
    ctx.fixture(TIMEBASE, action="clear")
    restart(ctx, label)
    s1 = stats(ctx)
    ok, det = restart_point(s0, s1, cause(ctx))
    ctx.check(f"{label}: the RESTART the only reset", ok, det)
    with Host(ctx.net) as h:
        owner(ctx, h, arm=False)
        n_ddc0, _ = hold(h, None, 0.5)
        regs = regs_now(h)
        h.stop()
    ctx.check(f"{label}: SAFETY_STATE 0 after the start", regs.get("safety") == 0, f"{regs}")
    ctx.check(f"{label}: DDC0 streams again", n_ddc0 > 0, f"{n_ddc0} DDC0 packets in 0.5 s")
    ctx.check(f"{label}: fault_19 kept over the RESTART", d(s0, stats(ctx), "fault_19") == 0,
              f"fault_19 +{d(s0, stats(ctx), 'fault_19')}")
    # with the fixture still holding the time base stopped over the reset (keep_over_reset): the fault again after the
    # start
    ctx.fixture(TIMEBASE, action="stop", in_us=0, keep_over_reset=True)
    restart(ctx, label)
    with Host(ctx.net) as h:
        owner(ctx, h, arm=False)
        hold(h, None, SETTLE_S + 0.2)
        regs = regs_now(h)
        h.stop()
    ctx.fixture(TIMEBASE, action="clear")
    ctx.check(f"{label}: with the fixture still holding, the fault again after the start (FAULT_CODE 19)",
              regs.get("code") == INTERNAL_ERROR, f"{regs}")
    restart(ctx, label)


def core_time_reads(ctx) -> tuple[bool, str]:
    """Whether the endpoint states emu's core-time read fix (emulator.core_time_reads true), and how the row knows."""
    v = (ctx.endpoint.get("emulator") or {}).get("core_time_reads")
    if v is True:
        return True, "endpoint.json: emulator.core_time_reads true"
    return False, (f"stale core-time reads: emulator.core_time_reads {v!r} (CYCCNT true only at a "
                   "block's end, where DL1 sees zero spans with nothing stopped)")


def no_fixture_case(ctx, label: str) -> None:
    """(d): no fixture, under the DUC stream (T-A3-81's load), cpu.stall's duty form at T-A3-82 (f)'s floor (sheds)
    and T-A3-13's flood where offered: the fault never raised."""
    from .t_m3_caps import iq_feed
    from .t_m3_faults import owner
    s0 = stats(ctx)
    parts = []
    with Host(ctx.net) as h:
        owner(ctx, h, arm=False)
        with iq_feed(ctx, h, 0.05):
            if "cpu.stall" in ctx.endpoint.get("fixtures", []):
                from .t_a3_82 import STALL, duty_args, floor_share
                ctx.fixture(STALL, **duty_args(HOLD_S, floor_share(ctx)))
            else:
                parts.append("no cpu.stall: no sheds")
            try:
                from .t_m3_caps import Flood
                with Flood(ctx):
                    hold(h, None, HOLD_S)
            except (Skip, Blocked) as e:
                parts.append(f"no flood ({e})")
                hold(h, None, HOLD_S)
            regs = regs_now(h)
        if "cpu.stall" in ctx.endpoint.get("fixtures", []):
            from .t_a3_82 import STALL, end_duty
            end_duty(ctx)  # {clear: true} does not end a running duty (emu FIXTURES.md)
            ctx.fixture(STALL, clear=True)
        h.stop()
    df = d(s0, stats(ctx), "fault_19")
    ctx.check(f"{label}: the fault never raised (fault_19 unchanged, FAULT_CODE not 19)",
              df == 0 and regs.get("code") != INTERNAL_ERROR, f"fault_19 +{df}; {regs}")
    for p in parts:
        ctx.part(f"{label}: {p}")


@test("T-A3-83")
def t_a3_83(ctx: Ctx):
    """A3.10 "time base stops" (spec 9686ae02): cases (a) to (d) of the row. Blocked until emu's fixture that stops
    the time base (TIMEBASE), offered only on the read-fixed model (emulator.core_time_reads true)."""
    if TIMEBASE not in ctx.endpoint.get("fixtures", []):
        raise Blocked(f"needs emu's fixture that stops the time base DL1 counts on ({TIMEBASE}, emu b700013d; "
                      "offered only with emulator.core_time_reads true)")
    ctx.need("console.log")
    from .t_emu_a3 import tx_path
    stop_case(ctx, "(a) unkeyed, DDC0 at 192 ksps", keyed=False)
    restart_case(ctx, "(c) after a RESTART")
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)
        h.stop()
    if unlocked:
        stop_case(ctx, "(b) keyed, DUC I&Q at 192 ksps", keyed=True)
        from .t_a3_82 import restart
        ctx.fixture(TIMEBASE, action="clear")
        restart(ctx, "(b)")
    else:
        ctx.part("(b) keyed: needs the emu-keys build (TX unlocked)")
    exact, how = core_time_reads(ctx)
    if exact:
        ctx.check("information (not judged): (d) runs on the read-fixed model", True, how)
        no_fixture_case(ctx, "(d) no fixture, under load, sheds and the flood")
    else:
        ctx.part(f"(d) no fixture, under load: {how}")
