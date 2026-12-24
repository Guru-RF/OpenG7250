"""A3 tests whose catalogue target is the emulator (also the reference model where `also` names host): T-A3-03,
T-A3-15, T-A3-38, T-A3-59, T-A3-60. None needs a calibrated radio except the parts named in each test; an arm
that the radio refuses (TX not calibrated, Annex P) leaves those parts not run.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import re
import time

from .core import Blocked, Ctx, RadioClock, Skip, judge_silent, test
from .p2 import (ARM_MAGIC, LIMIT_FWD_POWER, LIMIT_PA_TEMP, LIMIT_SWR, LIMIT_TX_TIME, PORT_DDC as PORT_STATUS, TX_ARM,
                 TX_ARM_STATE, Host, discovery_silent, need_token, value, wait_reachable, write_status)
from .t_atu import read
from .t_m3_drops import DROP, pushed
from .t_m3_faults import FAULT_CLASS, FAULT_CLEAR, FAULT_CODE, SAFETY_STATE
from .t_tx_locked import NOT_CALIBRATED_ARM, arm_reason, safe, session

WDT_RESET_AT_START = 17  # FAULT_CODE (Table B8-3)
HOLD_OFF_S = 10.0  # A3.5 "Clearing"
# the host-tunable limits (Table B8-2) and a stricter value from the one in force: looser is larger for all four
LIMITS = {"LIMIT_TX_TIME": (LIMIT_TX_TIME, lambda p: p - 1000), "LIMIT_FWD_POWER": (LIMIT_FWD_POWER, lambda p: p // 2),
          "LIMIT_SWR": (LIMIT_SWR, lambda p: p - 500), "LIMIT_PA_TEMP": (LIMIT_PA_TEMP, lambda p: p - 5000)}


def band_of(hz: float) -> int | None:
    """The 0-based tx_band entry (Table A3-0; GET_CONFIG tag 8's band) holding hz, or None."""
    from .p2 import TX_RANGES_HZ
    return next((i for i, (lo, hi) in enumerate(TX_RANGES_HZ) if lo <= hz <= hi), None)


def fwd_persistent(ctx, duc_hz: float = 14.2e6):
    """0118: (the loosest band's persistent power limit, DUC0's band's) in mW, from GET_CONFIG tag 8 (0.1 W per band;
    each at most its built-in value); None where GET_CONFIG gives no band limits. The band's value is None outside
    every TX range."""
    from .mgmt import Mgmt
    from .t_store import get_config
    with Mgmt(ctx.net) as c:
        bands = get_config(c).get(8) or {}
    if not bands:
        return None
    mw = {b: v * 100 for b, v in bands.items()}
    b = band_of(duc_hz)
    return max(mw.values()), (None if b is None else mw.get(b))


def keep_radio(ctx, h: Host, s: float):
    clock = RadioClock(ctx)
    t0 = clock.now()
    while clock.now() - t0 < s:
        h.keepalive()
        h.recv(0.05)


def arm_state(ctx) -> int | None:
    """TX_ARM_STATE as the first read of a new session."""
    with Host(ctx.net) as r:
        session(r)
        st = read(r, TX_ARM_STATE)
        r.stop()
    return st


def drop_is(ctx, label: str, st, reason: str):
    ctx.eq(f"{label}: disarmed, drop reason {DROP[reason]} {reason} (TX_ARM_STATE [3:0], [23:16])",
           None if st is None else (st & 0xF, st >> 16 & 0xFF), (0, DROP[reason]))


def cycle(ctx, label: str):
    ctx.fixture("power.cycle")
    wait_reachable(ctx, label, 40)


@test("T-A3-03")
def t_a3_03(ctx: Ctx):
    """A LIMIT_<name> write looser than the persistent value (C-3) is rejected with LOOSER_LIMIT, a stricter one
    accepted; writing 0 and the session end return to the persistent value; the answer carries the limit in force.
    The persistent value is read as the limit in force at the start of a session without a session limit. While
    S2 and T3 are not held, LIMIT_SWR and LIMIT_PA_TEMP read 0 and every write to them gets NOT_CALIBRATED (Table
    B8-2; A1.12 item 4; 0074). Under 0094 (b), accepted 5 Dec 2026, S2 and T3 are board values the build holds: so
    "not held" is a build without them (the endpoint's build_pwr2 false), whatever the calibration set. For
    LIMIT_FWD_POWER the persistent value compared is the loosest band's, and the answer carries the limit in force
    for DUC0's band (0118)."""
    from .t_flash import build_without_s2t3
    uncalibrated = build_without_s2t3(ctx)
    for name, (reg, stricter) in LIMITS.items():
        with Host(ctx.net) as h:
            session(h)
            p = read(h, reg)
            if uncalibrated and name in ("LIMIT_SWR", "LIMIT_PA_TEMP"):
                # until the set holds S2 and T3 (P-PWR-2; 0074; Table B8-2): reads 0, every write NOT_CALIBRATED
                ctx.eq(f"{name}: before S2 and T3 are held: reads 0", p, 0)
                for v in (1, 0, 0xFFFF):
                    ans = h.write([(reg, v)])
                    ctx.check(f"{name}: before S2 and T3 are held, a write of {v} gets NOT_CALIBRATED",
                              any(a == reg and r == "NOT_CALIBRATED" for a, _, r in write_status(ans)),
                              f"{write_status(ans)}")
                h.stop()
                continue
            if not ctx.check(f"{name}: the limit in force at the session start (the persistent value)", p, f"{p}"):
                h.stop()
                continue
            looser = p + 1
            if name == "LIMIT_FWD_POWER":  # 0118: per band; the session's DUC0 is 14.2 MHz (high_priority's default)
                per = fwd_persistent(ctx)
                if per is None:
                    ctx.part(f"{name}: the loosest band's persistent value not read (GET_CONFIG tag 8): looser judged "
                             "against the value in force")
                else:
                    loosest, band = per
                    ctx.eq(f"{name}: the limit in force at the start is DUC0's band's persistent value (14.2 MHz; 0118)",
                           p, band)
                    looser = loosest + 1  # looser than every band (0118 point 1)
            ans = h.write([(reg, looser)])
            ctx.check(f"{name}: {looser} (looser) rejected with LOOSER_LIMIT",
                      any(a == reg and r == "LOOSER_LIMIT" for a, _, r in write_status(ans)), f"{write_status(ans)}")
            ctx.eq(f"{name}: the answer to the looser write carries the limit in force", value(ans, reg), p)
            s = stricter(p)
            ans = h.write([(reg, s)])
            ctx.eq(f"{name}: {s} (stricter) accepted (no WRITE_STATUS), the answer carries it",
                   ([w for w in write_status(ans) if w[0] == reg], value(ans, reg)), ([], s))
            ans = h.write([(reg, 0)])
            ctx.eq(f"{name}: 0 returns to the persistent value", value(ans, reg), p)
            h.write([(reg, s)])
            h.stop()
        with Host(ctx.net) as h:
            session(h)
            ctx.eq(f"{name}: after the session end the persistent value is in force", read(h, reg), p)
            h.stop()
        if name == "LIMIT_PA_TEMP":
            t3_below_t2(ctx, p)


LIMIT_STATUS, PA_TEMP_ID = 0x0220, 3  # Table B8-2; Table B8-3 limit id
T1_MC, T2_MC = 50_000, 60_000  # the model's simulated T1 and T2 (m degC); params pa_t1_mc, pa_t2_mc elsewhere
ROW_S = 0.15  # Table A3-2 PA temperature: <= 100 ms after the crossing, + margin
POLL_S = 0.1
FILTER_MARGIN = 1.5  # the spec gives the filter's time constant (P-SEN-4), not its form: a first-order bound, x 1.5


def filter_tau_s(ctx) -> float:
    """The PA temperature filter's time constant (P-SEN-4; A3.4a: the rows act on the filtered value), in seconds: tb's
    simulated set's 5000 ms (the set the emulator holds, emu_calibrate; fw-m3 13 Dec: the build's P-SEN-4 5000 ms),
    params p_sen4_ms where given; 0 on the reference model, which has no filter (its raw value is the filtered one)."""
    from .core import is_model
    if is_model(ctx.endpoint):
        return 0.0
    return int(ctx.params.get("p_sen4_ms", 5_000)) / 1000


def cross_s(tau: float, start: int, target: int, level: int) -> float:
    """Seconds for a first-order filter with time constant tau, steady at start, stepped to target, to reach level."""
    import math
    if tau <= 0 or (level - start) * (target - start) <= 0:
        return 0.0
    if abs(target - start) <= abs(level - start):
        return math.inf
    return tau * math.log((target - start) / (target - level))


def bound_s(tau: float, start: int, target: int, level: int) -> float:
    return FILTER_MARGIN * cross_s(tau, start, target, level) + ROW_S


def t3_below_t2(ctx, p_t3: int):
    """0138 (a): a LIMIT_PA_TEMP below T2 lowers T2 and T1 in force. T3 is set half way between T1 and T2; keyed, the
    PA temperature rises: between T1 and T3, WARN (LIMIT_STATUS bit 3) and still keyed, no REDUCE (with T3 at or below
    T2 the T2 in force is T3: REDUCE only together with the UNKEY); above T3 (= T2 in force) the unkey with limit id 3,
    and with it REDUCE (TX_STATE bit 2) and LIMIT_STATUS bit 3, and no REDUCE while keyed before it: no row skipped.
    Writing 0 restores T3 and with it T1 and T2: keyed again, half way between that T3 and T2 gives WARN, no REDUCE
    and no unkey. The rows act on the filtered temperature (P-SEN-4, A3.4a; fw-m3 13 Dec: from 25 degC a 52.5 degC
    reading reaches T1 50 after 12 s on the emulator): each step held and polled up to a first-order bound with
    P-SEN-4 (filter_tau_s; x 1.5, + ROW_S); on the model, with no filter, ROW_S as before. Needs sensor.set and an
    armed owner; else a part."""
    from .t_m3_atu import CLASS_SSB, Owner
    from .t_m3_faults import NORMAL, sensors
    from .t_atu import tx_state
    tag = "LIMIT_PA_TEMP below T2 (0138)"
    if "sensor.set" not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{tag}: needs sensor.set")
        return
    t1, t2 = int(ctx.params.get("pa_t1_mc", T1_MC)), int(ctx.params.get("pa_t2_mc", T2_MC))
    t3 = (t1 + t2) // 2
    if not p_t3 or t3 >= p_t3:
        ctx.part(f"{tag}: the persistent T3 ({p_t3}) is not above {t3}: no stricter T3 below T2 to write")
        return
    tau, cold = filter_tau_s(ctx), NORMAL["pa_temp_mc"]
    warm, mid = (t1 + t3) // 2, (t3 + t2) // 2
    hot = min(t3 + (t3 - warm), (t3 + p_t3) // 2)  # above the lowered T3, below the persistent one
    if tau:
        ctx.notes.append(f"{tag}: the PA temperature filter's time constant {tau:g} s (P-SEN-4, tb's simulated set): "
                         f"each step held up to a first-order bound x {FILTER_MARGIN:g} + {ROW_S:g} s")

    def look(h):
        ts, st = tx_state(h), read(h, LIMIT_STATUS)
        if ts is None or st is None:
            return None
        return ts & 1, ts >> 24, ts >> 2 & 1, st >> PA_TEMP_ID & 1

    def poll(o, h, until, limit, bad=lambda g: False):
        """Idle and look every POLL_S up to limit seconds (radio time): ('ok' | 'bad' | 'timeout', look, seconds)."""
        t, got = 0.0, None
        while True:
            o.idle(POLL_S)
            t += POLL_S
            got = look(h)
            if got is not None and bad(got):
                return "bad", got, t
            if got is not None and until(got):
                return "ok", got, t
            if t >= limit - 1e-9:
                return "timeout", got, t

    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            try:
                o.setup(CLASS_SSB)
            except (Skip, Blocked) as e:
                ctx.part(f"{tag}: not armed here ({e}): the keyed rise not run")
                h.stop()
                return
            try:
                ans = h.write([(LIMIT_PA_TEMP, t3)])
                if not ctx.eq(f"{tag}: T3 = {t3} m degC (between T1 {t1} and T2 {t2}) accepted, the answer carries it",
                              value(ans, LIMIT_PA_TEMP), t3):
                    return
                o.set(ptt=True)
                o.idle(0.1)
                if not ctx.eq(f"{tag}: keyed before the rise", (tx_state(h) or 0) & 1, 1):
                    return
                sensors(ctx, pa_temp_mc=warm)
                lim = bound_s(tau, cold, warm, t1)
                how, got, t = poll(o, h, lambda g: g[3] == 1, lim, lambda g: g[0] != 1 or g[2] == 1)
                ctx.check(f"{tag}: {warm} m degC (above T1, below T3): WARN (LIMIT_STATUS bit 3) within {lim:.2f} s, "
                          "keyed and no REDUCE (TX_STATE bit 2) until then",
                          how == "ok" and got[:1] + got[2:] == (1, 0, 1), f"{how} after {t:.1f} s: {got}")
                if tau:  # held on towards the reading (3 time constants): still only WARN between T1 and T3
                    how, got, t = poll(o, h, lambda g: False, 3 * tau, lambda g: g[0] != 1 or g[2] == 1 or g[3] != 1)
                    ctx.check(f"{tag}: {warm} m degC held {3 * tau:g} s: keyed, WARN, no REDUCE throughout",
                              how == "timeout", f"{how} after {t:.1f} s: {got}")
                sensors(ctx, pa_temp_mc=hot)
                lim = bound_s(tau, t1, hot, t3)
                how, got, t = poll(o, h, lambda g: g[0] == 0, lim, lambda g: g[0] == 1 and g[2] == 1)
                ctx.check(f"{tag}: {hot} m degC: above T3 = T2 in force, UNKEY with limit id 3 (TX_STATE [31:24]) "
                          f"within {lim:.2f} s, REDUCE (TX_STATE bit 2) and LIMIT_STATUS bit 3 set by then, no REDUCE "
                          "while keyed before it: no row skipped",
                          how == "ok" and got == (0, PA_TEMP_ID, 1, 1), f"{how} after {t:.1f} s: {got}")
                ans = h.write([(LIMIT_PA_TEMP, 0)])
                ctx.eq(f"{tag}: 0 returns to the persistent T3", value(ans, LIMIT_PA_TEMP), p_t3)
                sensors(ctx, pa_temp_mc=cold)  # below T3 minus the hysteresis: the inhibit lifts
                lim, t, keyed = bound_s(tau, hot, cold, t1), 0.0, False
                while not keyed and t < lim:  # a new edge every 0.3 s until one keys
                    o.set(ptt=False)
                    o.idle(0.06)
                    o.set(ptt=True)
                    o.idle(0.24)
                    t += 0.3
                    keyed = bool((tx_state(h) or 0) & 1)
                if not ctx.check(f"{tag}: after 0, cooled: keyed again (a new edge) within {lim:.2f} s", keyed,
                                 f"after {t:.1f} s"):
                    return
                sensors(ctx, pa_temp_mc=mid)
                lim = bound_s(tau, cold, mid, t3)  # from the coldest start: by then past the lowered T3
                how, got, t = poll(o, h, lambda g: False, lim, lambda g: g[0] != 1 or g[2] == 1)
                ctx.check(f"{tag}: after 0, {mid} m degC (above the lowered T3, below T2) held {lim:.2f} s: T1 and T2 "
                          "restored with T3: keyed and no REDUCE throughout, WARN at the end",
                          how == "timeout" and got is not None and got[:1] + got[2:] == (1, 0, 1),
                          f"{how} after {t:.1f} s: {got}")
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        sensors(ctx, pa_temp_mc=NORMAL["pa_temp_mc"])


@test("T-A3-78")
def t_a3_78(ctx: Ctx):
    """0118: with C-3 at 50 W on 14 MHz and 100 W on every other band, LIMIT_FWD_POWER = 80 000 mW is accepted; with
    DUC0 at 14.2 MHz the answer and the limit in force are 50 000 mW, at 7.1 MHz 80 000 mW; 120 000 mW gets
    LOOSER_LIMIT (A3.4 rule 2; Table B8-2). The C-3 limit of 14 MHz is put back at the end."""
    from .mgmt import Mgmt
    from .t_dhcpmode import set_config
    from .t_mgmt import secret_of
    from .t_store import get_config
    s = secret_of(ctx)
    b14 = band_of(14.2e6)
    with Mgmt(ctx.net) as c:
        bands = get_config(c).get(8) or {}
    if b14 not in bands:
        raise Skip("GET_CONFIG gives no power limit for the 14 MHz band (tag 8)")
    others = {b: v for b, v in bands.items() if b != b14 and v}
    if max(others.values(), default=0) != 1000:
        ctx.part(f"the other bands are not at 100 W here (tag 8 {bands}): the case needs 100 W as its loosest band")
        return
    old = bands[b14]
    tag8 = lambda w: (8, bytes([b14]) + w.to_bytes(2, "big"))
    if not ctx.eq("C-3: 14 MHz at 50 W (SET_CONFIG tag 8): 0", set_config(ctx, s, tag8(500)), 0):
        return
    try:
        with Host(ctx.net) as h:
            session(h)  # DUC0 14.2 MHz (high_priority's default)
            ans = h.write([(LIMIT_FWD_POWER, 80_000)])
            ctx.eq("80 000 mW accepted (no WRITE_STATUS), on 14.2 MHz the answer is the band's 50 000 mW",
                   ([w for w in write_status(ans) if w[0] == LIMIT_FWD_POWER], value(ans, LIMIT_FWD_POWER)), ([], 50_000))
            ctx.eq("on 14.2 MHz the limit in force is 50 000 mW", read(h, LIMIT_FWD_POWER), 50_000)
            h.keepalive(duc0_hz=7.1e6)
            h.recv(0.1)
            ans = h.write([(LIMIT_FWD_POWER, 80_000)])
            ctx.eq("on 7.1 MHz: the answer is the session's 80 000 mW", value(ans, LIMIT_FWD_POWER), 80_000)
            ctx.eq("on 7.1 MHz the limit in force is 80 000 mW", read(h, LIMIT_FWD_POWER), 80_000)
            ans = h.write([(LIMIT_FWD_POWER, 120_000)])
            ctx.check("120 000 mW (above the loosest band's 100 W) rejected with LOOSER_LIMIT",
                      any(a == LIMIT_FWD_POWER and r == "LOOSER_LIMIT" for a, _, r in write_status(ans)),
                      f"{write_status(ans)}")
            h.stop()
    finally:
        ctx.eq("C-3 of 14 MHz put back", set_config(ctx, s, tag8(old)), 0)


@test("T-A3-15", own_boot=True)
def t_a3_15(ctx: Ctx):
    """A processor watchdog reset seen at start-up gives WDT_RESET_AT_START, class 1, clearable by FAULT_CLEAR
    without another reset; the radio never resets itself to clear a fault."""
    ctx.need("reset.wdt")
    ctx.fixture("reset.wdt")
    wait_reachable(ctx, "after the processor watchdog reset", 40)
    with Host(ctx.net) as h:
        session(h)
        ctx.eq("SAFETY_STATE 1, FAULT_CODE WDT_RESET_AT_START, FAULT_CLASS 1",
               (read(h, SAFETY_STATE), read(h, FAULT_CODE), read(h, FAULT_CLASS)), (1, WDT_RESET_AT_START, 1))
        keep_radio(ctx, h, HOLD_OFF_S + 0.5)  # the hold-off of A3.5, in radio time
        ans = h.write([(FAULT_CLEAR, WDT_RESET_AT_START)], 0.2)
        ctx.eq("FAULT_CLEAR with the code accepted (no WRITE_STATUS)",
               [w for w in write_status(ans) if w[0] == FAULT_CLEAR], [])
        h.recv(0.2)
        ctx.eq("cleared: SAFETY_STATE 0, FAULT_CODE 0", (read(h, SAFETY_STATE), read(h, FAULT_CODE)), (0, 0))
        h.drain(0.05)
        got = h.recv_alive(0.5, PORT_STATUS)
        ctx.check("without another reset: the same session's High Priority status packets go on after the clear",
                  len(got) > 0, f"{len(got)} status packets (port 1025) in 0.5 s")
        h.stop()
    if "power.cycle" in ctx.endpoint.get("fixtures", []):
        cycle(ctx, "a power cycle at the test end")
    ctx.notes.append("'never resets itself': judged by the session and its status packets running on after the clear")


@test("T-A3-38", own_boot=True, whole=True)
def t_a3_38(ctx: Ctx):
    """After a power-on, a processor watchdog reset and a RESTART while armed, the first TX_ARM_STATE of the next
    session reads disarmed with drop reason 5 RESET until the next drop; after the watchdog reset SAFETY_STATE is 1
    with WDT_RESET_AT_START and the drop reason still 5, not 6; the RESTART pushed drop reason 11 MAINTENANCE
    before the reset (A1.9; Table A3-1)."""
    ctx.need("power.cycle")
    ctx.need("reset.wdt")
    cycle(ctx, "power-on")
    drop_is(ctx, "after power-on", arm_state(ctx), "RESET")
    drop_is(ctx, "after power-on, a second session (no drop in between)", arm_state(ctx), "RESET")
    ctx.fixture("reset.wdt")
    wait_reachable(ctx, "after the processor watchdog reset", 40)
    with Host(ctx.net) as h:
        session(h)
        st = read(h, TX_ARM_STATE)
        drop_is(ctx, "after the watchdog reset (5, not 6 FAULT)", st, "RESET")
        ctx.eq("after the watchdog reset: SAFETY_STATE 1, FAULT_CODE WDT_RESET_AT_START",
               (read(h, SAFETY_STATE), read(h, FAULT_CODE)), (1, WDT_RESET_AT_START))
        h.stop()
    cycle(ctx, "a power cycle: the watchdog fault gone")
    # a RESTART while armed
    from .t_update import secret, updating
    try:
        s = secret(ctx)
    except Skip as e:
        ctx.part(f"a RESTART while armed: no management secret ({e})")
        return
    with Host(ctx.net) as h:
        from .t_emu_a3 import tx_path
        tx_path(ctx, h)  # on the emulator, TX locked: tb's simulated set written first (emu_calibrate), as the keyed
        # rows do, so the arm is accepted on an image that keys (the A3 re-audit, 12 Dec); cleared at the test end
        pairs = session(h)
        from .p2 import TX_MODE_CLASS
        h.write([(TX_MODE_CLASS, 1)])  # a mode class set, so that only the calibration can refuse the arm
        tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        if st is None or st & 0xF != 1:
            ctx.part(f"a RESTART while armed: the arm was refused ({arm_reason(st)}): needs TX calibrated")
            h.stop()
            return
        h.drain(0.05)
        with updating(ctx, s):
            pass  # RESTART at the end
        pushed(ctx, "MAINTENANCE", h)
        h.stop(settle=0)
    wait_reachable(ctx, "after the RESTART", 40)
    drop_is(ctx, "after the RESTART while armed", arm_state(ctx), "RESET")


SUPPLY_LINE = re.compile(r"^G7250 FAULT SUPPLY [0-9A-F]{8} (MISMATCH|TIMEOUT)$")


def console_lines(ctx, since: int = 0) -> list:
    out: list = []
    for _ in range(1000):
        r = ctx.fixture("console.log", action="read", **{"from": len(out)}) or {}
        out += r.get("entries", [])
        if len(out) >= r.get("count", 0):
            break
    if any("boot" in e for e in out):
        last = max(e.get("boot", 0) for e in out)
        out = [e for e in out if e.get("boot", 0) == last]
    return [e for e in out if e.get("t_us", 0) >= since]


@test("T-A3-59", own_boot=True)
def t_a3_59(ctx: Ctx):
    """With a simulated supply-configuration mismatch, and with a time-out, the boot stage keeps the A3.6 safe state,
    holds CH394 RST# (PB5, HIS 85) low, writes no flash, answers no discovery or management request, and sends
    `G7250 FAULT SUPPLY <8 hex> MISMATCH` (or TIMEOUT) with CR LF on USART1 once per second (A3.5a; 0040).
    `supply.sim {result: "mismatch"|"timeout"|null}` (proposed): applied at the next power.cycle."""
    for f in ("supply.sim", "power.cycle", "console.log", "hw.observe", "flash.log"):
        ctx.need(f)
    from .mgmt import Mgmt
    try:
        for result, word in (("mismatch", "MISMATCH"), ("timeout", "TIMEOUT")):
            ctx.fixture("supply.sim", result=result)
            ctx.fixture("flash.log", action="start")
            ctx.fixture("power.cycle")
            keep_s = 3.5
            clock = RadioClock(ctx)
            t0 = clock.now()
            while clock.now() - t0 < keep_s:
                time.sleep(0.1)
            safe(ctx, f"{result}: the boot stage holds the safe state")
            pins = (ctx.fixture("hw.observe") or {}).get("pins") or {}
            ctx.eq(f"{result}: CH394 RST# (PB5) held low", (pins.get("PB5") or {}).get("level"), 0)
            with Host(ctx.net) as h:
                ctx.check(f"{result}: no discovery reply (1 s of radio time)",
                          discovery_silent(ctx, h, f"{result}: discovery", 1.0), "a reply came")
            with Mgmt(ctx.net) as c:
                # held for 1 s of radio time, an IDENTIFY about every 0.1 s (group N: radio time, not host time)
                judge_silent(ctx, f"{result}: no management answer (IDENTIFY, 1 s of radio time)", 1.0,
                             lambda: (lambda r: f"answered: status {r.get('status')}" if r else None)(
                                 c.req("IDENTIFY", timeout=0.1)))
            fl = ctx.fixture("flash.log", action="stop") or {}
            ctx.eq(f"{result}: no flash write or erase", fl.get("count", 0), 0)
            lines = [e for e in console_lines(ctx) if word in str(e.get("line", ""))]
            ctx.check(f"{result}: the console line in its exact form", lines and all(
                SUPPLY_LINE.match(str(e["line"])) for e in lines), f"{[e.get('line') for e in lines[:2]]}")
            ts = [e["t_us"] for e in lines]
            gaps = [(b - a) / 1e6 for a, b in zip(ts, ts[1:])]
            ctx.check(f"{result}: once per second (at least 3 lines, 0.9-1.1 s apart)",
                      len(ts) >= 3 and all(0.9 <= g <= 1.1 for g in gaps), f"{len(ts)} lines, gaps {gaps}")
    finally:
        ctx.fixture("supply.sim", result=None)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a power cycle with the supply check passing", 40)


@test("T-A3-60", whole=True)
def t_a3_60(ctx: Ctx):
    """Before P-SYS-9 is set the arm is rejected with NOT_CALIBRATED (A3.5; Annex P; 0050). The fault entry counter
    across a RESTART and a processor watchdog reset needs the radio (P-SYS-9): a part."""
    from .p2 import TX_MODE_CLASS
    from .t_emu_a3 import arm_sensors
    arm_sensors(ctx)  # on the emulator: the supply inside its range, so no supply inhibit refuses the arm first
    with Host(ctx.net) as h:
        pairs = session(h)
        h.write([(TX_MODE_CLASS, 1)])  # a mode class set, so that only the calibration can refuse the arm
        tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        h.stop()
    if st is not None and st & 0xF == 1:
        raise Blocked("armed: P-SYS-9 is set here; the counter part needs the radio")
    ctx.eq("the arm before P-SYS-9: rejected with NOT_CALIBRATED (TX_ARM_STATE [15:8] = 12)",
           None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, NOT_CALIBRATED_ARM))
    ctx.part("after two SWR_REPEATED entries, a RESTART and a processor watchdog reset keep the fault entry counter "
             "and TRIP_COUNT, the third entry class 2; a power cycle clears them: needs the radio (P-SYS-9)")
