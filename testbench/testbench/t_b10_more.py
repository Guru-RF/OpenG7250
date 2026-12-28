"""B10 tests that spec's M3 evidence (0092 item 1) lists without a body: T-B10-01, T-B10-16, T-B10-18; and the M4
(transmit) bodies of the T-B10 rows whose target is the radio, on the model first (TX unlocked), in batches.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import struct

from .core import Ctx, RadioClock, Skip, is_model, radio_wait, test
from .item4 import item4_after
from .p2 import (ARM_MAGIC, ATU_TUNE, PORT_DUC, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE, Host, duc_specific,
                 need_token, value, write_status)
from .t_atu import read
from .t_cw import CWX, DASH, DOT
from .t_tx_locked import session

KEYED_TIMEOUT = 0x0205  # Table B8-2, ms
TX_NOT_IMPLEMENTED_ARM = 11  # TX_ARM_STATE [15:8] (Table B8-3)


ROUTE_KT_MS = 100  # 0124 route: KEYED_TIMEOUT written, so the provisional underrun time fits the tests' windows


def underrun_floor_us(ctx) -> int:
    """B10.5 under 0153 (a): the underrun time's floor, the key latency (A3.9a item 3's bound t_rf_off + t_settle +
    t_step) plus one DUC packet period (1.25 ms)."""
    from .t_emu_a3 import T_STEP_US
    from .t_m3_rfpath import t_rf_off_us, t_settle_us
    return t_rf_off_us(ctx) + t_settle_us(ctx) + T_STEP_US + 1250


def underrun_us(ctx) -> int:
    """The underrun time (B10.5; P-TIM-2 pending): the model's simulated 75 ms, or params underrun_ms; on the
    measurement-build route (0124) the provisional one, the KEYED_TIMEOUT in force, which the route writes."""
    if ctx.__dict__.get("_flag_route"):
        return ROUTE_KT_MS * 1000
    return int(ctx.params.get("underrun_ms", 75)) * 1000


# spec analysis/m4-test-needs.md section 6 (1d19ef5): the keyed T-B10 tests of the measurement-build route, and the
# two that run on the measurement build's provisional values (noted as such)
ROUTE_TESTS = ("T-B10-07", "T-B10-10", "T-B10-11", "T-B10-12", "T-B10-13", "T-B10-17", "T-B10-21", "T-B10-24",
               "T-B10-25", "T-B10-26", "T-B10-27", "T-B10-29", "T-B10-32", "T-B10-33", "T-B10-34", "T-B10-35",
               "T-B10-36", "T-B10-38", "T-B10-40", "T-B10-43", "T-B10-44", "T-B10-45", "T-B10-46", "T-B10-50",
               "T-B10-51", "T-B10-53")
ROUTE_PROVISIONAL = ("T-B10-09", "T-B10-39")
NOT_M4 = "not M4 evidence (0109)"


def flag_route(ctx) -> bool:
    """The measurement-build route (0105, 0123, 0124; spec m4-test-needs section 6). Where TX is locked (record tx
    bit 4 = 0) and the build is a measurement build, a keyed test keys under the measurement flag, which the session
    set-ups (route_or_block) set before each session (5 W PEP, drive cap 25). T-B10-11, -24 and -32 judge with the
    provisional P-TIM-2: the underrun time is the KEYED_TIMEOUT in force (written to ROUTE_KT_MS). Not M4 evidence
    (0109): the result says so."""
    from .t_mgmt import tx_bit4
    from .t_proposed import measurement_build
    with Host(ctx.net) as h:
        locked = tx_bit4(h) != 1
    route = locked and measurement_build(ctx)
    ctx.__dict__["_flag_route"] = route
    if route:
        ctx.notes.append("the measurement-build route (0105, 0123, 0124): keyed under the measurement flag (5 W PEP, "
                         f"drive cap 25); {NOT_M4}")
    return route


def route_or_block(ctx, rec, h=None) -> None:
    """Before an owner session that arms: TX unlocked (record tx bit 4 = 1), nothing to do; on the measurement-build
    route the flag set first (it clears at every session end); else Blocked with the pending reason, as before. On the
    emulator the supply and PA temperature set for the arm first (t_emu_a3.arm_sensors)."""
    from .t_emu_a3 import arm_sensors
    arm_sensors(ctx, h)  # h's session, where it runs, kept alive during the supply wait
    if (rec[0x20] >> 4) & 1:
        return
    if h is not None and ctx.kind == "emulator":  # tb's simulated set written first (once per run), the record again
        from .p2 import need_record
        from .t_emu_a3 import emu_calibrate
        if emu_calibrate(ctx) == 0 and (need_record(ctx, h)[0x20] >> 4) & 1:
            return
    if not ctx.__dict__.get("_flag_route"):
        from .core import Blocked
        from .t_cw import pending_reason
        raise Blocked(pending_reason(ctx))
    set_route_flag(ctx)


def on_route(fn):
    """A test that may take the measurement-build route (0124): flag_route first; on the route a RESTART at the end,
    so the next test finds 0105's "first setting after a reset" again (T-A1-104)."""
    import functools

    @functools.wraps(fn)
    def run(ctx):
        route = flag_route(ctx)
        try:
            return fn(ctx)
        finally:
            if route:
                from .t_mgmt import secret_of
                from .t_update import updating
                from .p2 import wait_reachable
                with updating(ctx, secret_of(ctx)):  # its RESTART at the end
                    pass
                wait_reachable(ctx, "the RESTART after the measurement-build route", 40)
    run.on_route = True
    return run


def set_route_flag(ctx):
    """The measurement flag set (5 W, drive cap 25) with no session running, for the next session of the route."""
    from .t_mgmt import secret_of
    from .t_proposed import meas_flag
    from .t_update import updating
    with updating(ctx, secret_of(ctx), restart_at_end=False) as u:
        code = meas_flag(u, 5_000, 25)[0]
    if code != 0:
        raise Skip(f"the measurement-build route: the flag not set ({code})")


def route_kt(ctx, h, label: str):
    """On the route: KEYED_TIMEOUT written to ROUTE_KT_MS (the provisional underrun time, 0124)."""
    if ctx.__dict__.get("_flag_route"):
        note = f"the route's provisional P-TIM-2 (0124): the underrun time the KEYED_TIMEOUT in force ({ROUTE_KT_MS} ms)"
        if note not in ctx.notes:
            ctx.notes.append(note)
        ctx.eq(f"{label}: KEYED_TIMEOUT {ROUTE_KT_MS} written (the route's underrun time)",
               value(h.write([(KEYED_TIMEOUT, ROUTE_KT_MS)]), KEYED_TIMEOUT), ROUTE_KT_MS)


def record_tx(h: Host) -> int | None:
    pr = h.cap_request()
    return {a: v for a, v in (pr or [])[1:]}.get(0x20)


@test("T-B10-01")
def t_b10_01(ctx: Ctx):
    """With record tx bit 1 = 0 (TX not implemented in this firmware), no arm is accepted and nothing keys."""
    with Host(ctx.net) as h:
        tx = record_tx(h)
        if tx is None:
            ctx.check("the record's tx entry read", False, "no CAP_REQUEST answer")
            return
        if tx >> 1 & 1:
            raise Skip(f"record tx {tx:#x}: bit 1 = 1, TX implemented here; the claim is about a firmware without TX")
        pairs = session(h, pa=True)
        h.write([(TX_MODE_CLASS, 1)])
        tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        ctx.eq("the arm refused (TX_ARM_STATE [3:0] 0), reason TX_NOT_IMPLEMENTED or an earlier one of B10.2",
               None if st is None else st & 0xF, 0)
        for label, hp in (("PTT", dict(ptt=True)), ("CWX", dict(cwx=CWX | DOT))):
            h.keepalive(**hp)
            radio_wait(ctx, 0.1, every=0.01)
            ts = read(h, TX_STATE)
            ctx.eq(f"{label}: nothing keys (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
            h.keepalive()
        ans = h.write([(ATU_TUNE, 1)])
        ts = read(h, TX_STATE)
        ctx.eq("ATU_TUNE = 1: nothing keys (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
        ctx.notes.append(f"ATU_TUNE = 1 answered {write_status(ans)}")
        h.stop()


@test("T-B10-16", whole=True)
def t_b10_16(ctx: Ctx):
    """A KEYED_TIMEOUT write outside 100-500 is rejected with BAD_VALUE; the value returns to 500 at session end;
    the unkey happens between T and T + 10 ms after the last High Priority packet (B10.5)."""
    with Host(ctx.net) as h:
        session(h)
        ctx.eq("KEYED_TIMEOUT at the session start: 500", read(h, KEYED_TIMEOUT), 500)
        for v in (99, 501, 0):
            ans = h.write([(KEYED_TIMEOUT, v)])
            ctx.check(f"KEYED_TIMEOUT {v}: BAD_VALUE", any(a == KEYED_TIMEOUT and r == "BAD_VALUE"
                                                           for a, _, r in write_status(ans)), f"{write_status(ans)}")
        for v in (100, 500, 200):
            ans = h.write([(KEYED_TIMEOUT, v)])
            ctx.eq(f"KEYED_TIMEOUT {v}: accepted, the answer carries it",
                   ([w for w in write_status(ans) if w[0] == KEYED_TIMEOUT], value(ans, KEYED_TIMEOUT)), ([], v))
        h.stop()
    with Host(ctx.net) as h:
        session(h)
        ctx.eq("after the session end KEYED_TIMEOUT is 500 again", read(h, KEYED_TIMEOUT), 500)
        h.stop()
    # the unkey timing, T = 200 ms: keyed by PTT, then no High Priority packet; rf.log gives the age of the last one
    if "rf.log" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the unkey between T and T + 10 ms: needs rf.log (the age of the last High Priority packet at the "
                 "unkey) and an arm")
        return
    from .core import Blocked
    from .t_m3_atu import CLASS_SSB, Owner
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        try:
            o.setup(CLASS_SSB)
        except (Blocked, Skip) as e:
            ctx.part(f"the unkey between T and T + 10 ms: no arm here ({e})")
            h.stop()
            return
        ctx.fixture("rf.log", action="start")
        from .t_a2 import netlog_start
        logged = netlog_start(ctx)  # the High Priority packets' arrival on the radio's clock (emulator)
        try:
            o.write([(KEYED_TIMEOUT, 200)])
            o.set(ptt=True)
            o.idle(0.1)
            radio_wait(ctx, 0.4)  # no High Priority packet
            label = "KEYED_TIMEOUT 200: unkeyed between 200 and 210 ms after the last High Priority packet"
            if ctx.operator:  # keyed_timeout is the model's own event: no probe shows the last packet's age
                ctx.part("KEYED_TIMEOUT 200: the unkey 200 to 210 ms after the last High Priority packet: not shown by "
                         "a probe on the radio (rf.log's keyed_timeout is the model's)")
            else:
                ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
                ages = [e["value"] for e in ev if e["kind"] == "keyed_timeout"]
                if ages:
                    ctx.check(label, 200_000 <= ages[0] <= 210_000, f"age {ages[0] / 1000} ms")
                elif logged:
                    from .t_dhcpmode import netlog_entries
                    age, why = keyed_timeout_age(ev, netlog_entries(ctx))
                    logged = False
                    from .t_reset_rf import rf_off_guard_us
                    g = rf_off_guard_us(ctx)  # fw-m3, 15 Dec (ek35): key 0 is RF gone, t_rf_off after RF off
                    if age is not None:
                        age -= g
                    ctx.check(f"{label} (RF off: rf.log's key 0" + (f" less t_rf_off {g / 1000:g} ms" if g else "")
                              + " against net.log's last High Priority arrival)",
                              age is not None and 200_000 <= age <= 210_000, why)
                else:
                    ctx.part(f"{label}: this rf.log has no keyed_timeout event and there is no net.log for the last "
                             "High Priority packet's arrival")
                ts = read(h, TX_STATE)
                ctx.eq("KEYED_TIMEOUT 200: TX_STATE unkeyed with reason 2 (keyed timeout; B10.5)",
                       None if ts is None else (ts & 1, ts >> 16 & 0xFF), (0, 2))
        finally:
            if logged:
                try:
                    ctx.fixture("net.log", action="stop")
                except Exception:  # noqa: BLE001
                    pass
            ctx.fixture("rf.log", action="stop")
            o.hp = dict(o.hp, ptt=False)
            h.keepalive(**o.hp)
            h.stop()


def keyed_timeout_age(rf_events: list[dict], net: list[dict]) -> tuple[int | None, str]:
    """B10.5 on an emulator whose rf.log has no keyed_timeout event (the model's own; fw-m3, 14 Dec, ek32): the age
    of the last High Priority packet at the unkey, both on the radio's clock: rf.log's first key 0 after a key 1, less
    the arrival (net.log to_radio, radio port 1027) of the last High Priority packet before it. (us, detail)."""
    from .p2 import PORT_HP
    on = next((e["t_us"] for e in rf_events if e.get("kind") == "key" and e.get("value") == 1), None)
    off = None if on is None else next((e["t_us"] for e in rf_events if e.get("kind") == "key" and e.get("value") == 0
                                        and e["t_us"] > on), None)
    if off is None:
        return None, f"no key 1 then key 0 in rf.log ({[e for e in rf_events if e.get('kind') == 'key'][:4]})"
    hp = [e["t_us"] for e in net if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_HP and e["t_us"] <= off]
    if not hp:
        return None, f"no High Priority arrival in net.log before the unkey at {off}"
    return off - hp[-1], f"key 0 at {off}, the last High Priority arrival at {hp[-1]}: {(off - hp[-1]) / 1000:.3f} ms"


def duc_raw(rate: int, bits: int) -> bytes:
    b = bytearray(duc_specific())
    struct.pack_into(">H", b, 14, rate)
    b[16] = bits
    return bytes(b)


@test("T-B10-18")
def t_b10_18(ctx: Ctx):
    """DUC-specific bytes 14-15 = 0 and byte 16 = 0 are read as 192 ksps and 24 bits: a PTT keys as with 192 and
    24; a rate the G7250 does not offer (48 ksps) refuses the key (A3.1a: PTT with DUC I&Q)."""
    from .t_m3_atu import CLASS_SSB, Owner
    for rate, bits, keys, label in ((0, 0, True, "bytes 14-16 = 0 (read as 192 ksps, 24 bits)"),
                                    (192, 24, True, "192 ksps, 24 bits"),
                                    (48, 24, False, "48 ksps (control: not offered for DUC0)")):
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.setup(CLASS_SSB)
            h.send(PORT_DUC, duc_raw(rate, bits))
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.15)
            ts = read(h, TX_STATE)
            ctx.eq(f"{label}: PTT {'keys' if keys else 'does not key'}", None if ts is None else ts & 1, int(keys))
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


# ---- M4 bodies, batch 1: the arm (T-B10-02, -04, -05, -06, -20) ---------------------------------------------------
# On the model first (TX unlocked); parts named where it cannot judge. TX_ARM_STATE (Table B8-2): [3:0] state, [15:8]
# the last reject reason, [23:16] the last drop reason, [31:24] the arm generation.
BAD_TOKEN, NO_MODE_CLASS = 10, 9  # TX_ARM_STATE [15:8] (Table B8-3)
TX_ARM_TOKEN = 0x0200


def arm_word(st):
    """(state, reject reason, generation) of a TX_ARM_STATE value."""
    return None if st is None else (st & 0xF, st >> 8 & 0xFF, st >> 24 & 0xFF)


EMU_LIMIT = ("on the emulator (the emu-keys build, Annex P \"Emulator keying build\"; tb's simulated calibration set "
             "written first): the image's TX logic judged by its registers, pushes and logs; no RF measured, the TX path "
             "and the PA are the emulator's model")


def emu_limit(ctx, extra: str = "") -> None:
    """The emulator's limits named in the result (openg7250, 27 Dec: the first batch of rows opened to the emulator)."""
    if getattr(ctx, "kind", None) == "emulator":
        ctx.check("information (not judged): the emulator's limits", True, EMU_LIMIT + (f"; {extra}" if extra else ""))


class EmuKept:
    """On the emulator, KeptAlive (t_a2) for the block: a High Priority keepalive every 100 ms carrying the state last
    sent, so an armed or keyed session outlasts the management round trips (the challenge included) that a slow
    emulator stretches past the 1 s watchdog (ek30, T-A1-25). Elsewhere nothing (the model and the radio unchanged).
    start() and stop() for a block that cannot be indented."""

    def __init__(self, ctx, h):
        self.k = None
        if getattr(ctx, "kind", None) == "emulator":
            from .t_a2 import KeptAlive
            self.k = KeptAlive(h)

    def start(self):
        if self.k is not None:
            self.k.__enter__()
        return self

    def stop(self):
        if self.k is not None:
            self.k.__exit__(None, None, None)
            self.k = None


EMU_KEPT = "the armed or keyed session kept alive by a High Priority keepalive every 100 ms during the management " \
           "round trips (KeptAlive), so a slow emulator's watchdog does not end it"


def unarmed_owner(ctx, h, mode_class: int = 1):
    """An owner session (PA enable, DDC0, High Priority running at 14.05 MHz), mode class declared, not armed; needs TX
    unlocked (Owner.setup blocks before the calibration set)."""
    from .t_m3_atu import Owner
    from .t_atu import F_TX
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX)
    o.setup(mode_class, arm=False)
    return o


def token(h: Host) -> int | None:
    return value(h.write([(TX_ARM_TOKEN, 0)]), TX_ARM_TOKEN)


def arm(h: Host, v: int):
    return value(h.write([(TX_ARM, v)], 0.2), TX_ARM_STATE)


@test("T-B10-02")
def t_b10_02(ctx: Ctx):
    """An arm with the correct token XOR ARM_MAGIC is confirmed by TX_ARM_STATE with a new generation; any other
    value is rejected."""
    emu_limit(ctx)
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        try:
            tok = token(h)
            if not ctx.check("TX_ARM_TOKEN read", tok is not None, "no answer"):
                return
            g0 = arm_word(read(h, TX_ARM_STATE))
            for label, v in (("token XOR ARM_MAGIC with one bit flipped", tok ^ ARM_MAGIC ^ 1), ("the token itself", tok),
                             ("ARM_MAGIC", ARM_MAGIC)):
                w = arm_word(arm(h, v))
                ctx.eq(f"{label}: rejected, BAD_TOKEN, not armed", None if w is None else w[:2], (0, BAD_TOKEN))
            w1 = arm_word(arm(h, tok ^ ARM_MAGIC))
            ctx.eq("the correct value: armed", None if w1 is None else w1[0], 1)
            ctx.eq("with a new generation (+1)", None if None in (w1, g0) else (w1[2] - g0[2]) % 256, 1)
            arm(h, 0)  # disarm
            tok2 = token(h)
            w2 = arm_word(arm(h, (tok2 or 0) ^ ARM_MAGIC))
            ctx.eq("disarmed and armed again with the new token: armed, generation +1 again",
                   None if None in (w1, w2) else (w2[0], (w2[2] - w1[2]) % 256), (1, 1))
        finally:
            arm(h, 0)
            h.stop()


@test("T-B10-20")
def t_b10_20(ctx: Ctx):
    """A repeated correct arm write while armed is answered and does not raise the generation."""
    emu_limit(ctx)
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        try:
            tok = token(h)
            w1 = arm_word(arm(h, (tok or 0) ^ ARM_MAGIC))
            if not ctx.eq("armed", None if w1 is None else w1[0], 1):
                return
            w2 = arm_word(arm(h, tok ^ ARM_MAGIC))
            ctx.check("the repeated arm write answered (TX_ARM_STATE)", w2 is not None, "no answer")
            ctx.eq("still armed, the generation unchanged", None if w2 is None else (w2[0], w2[2]), (1, w1[2]))
        finally:
            arm(h, 0)
            h.stop()


@test("T-B10-05")
def t_b10_05(ctx: Ctx):
    """A stale token from an earlier arm or session does not arm."""
    emu_limit(ctx)
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        old = token(h)
        try:
            ctx.eq("armed with the session's token", (arm_word(arm(h, (old or 0) ^ ARM_MAGIC)) or (None,))[0], 1)
            arm(h, 0)
            new = token(h)
            ctx.check("after the disarm the token changed", None not in (old, new) and new != old, f"{old} -> {new}")
            w = arm_word(arm(h, old ^ ARM_MAGIC))
            ctx.eq("the earlier arm's token: rejected, BAD_TOKEN", None if w is None else w[:2], (0, BAD_TOKEN))
        finally:
            arm(h, 0)
            h.stop()
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        try:
            cur = token(h)
            ctx.check("a new session: a new token", None not in (old, cur) and cur != old, f"{old} -> {cur}")
            w = arm_word(arm(h, old ^ ARM_MAGIC))
            ctx.eq("the earlier session's token: rejected, BAD_TOKEN", None if w is None else w[:2], (0, BAD_TOKEN))
        finally:
            arm(h, 0)
            h.stop()


@test("T-B10-04", whole=True)  # a part the model cannot judge: no pass without it
def t_b10_04(ctx: Ctx):
    """A PTT bit already 1 at confirmation does not key; a later 0->1 edge does (B10.2 item 4). On the model the High
    Priority packet and the arm write are handled in order: a PTT bit held at the arm write gets PTT_ACTIVE (B10.2
    item 3), and nothing keys while it stays 1. The race in which the PTT packet crosses the confirmation (P2 does not
    order the two) runs where the reference model was started with --arm-confirm-delay-ms (the endpoint's
    model.arm_confirm_delay_ms): the confirmation then comes that long after the write; elsewhere it is a part."""
    from .t_atu import tx_state
    delay = ((ctx.endpoint.get("model") or {}).get("arm_confirm_delay_ms") or 0) / 1000
    with Host(ctx.net) as h:
        o = unarmed_owner(ctx, h)
        try:
            o.set(ptt=True)  # the PTT bit at 1 before and at the arm
            o.idle(0.05)
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            o.idle(0.1)
            ctx.eq("PTT held at 1 through the arm: not keyed", (tx_state(h) or 0) & 1, 0)
            if w is not None and w[0] != 1:
                ctx.eq("the arm with PTT 1 rejected with PTT_ACTIVE (B10.2 item 3)", w[:2], (0, 6))
                o.set(ptt=False)
                o.idle(0.05)
                w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
                if delay > 0:  # the confirmation comes `delay` after the write (--arm-confirm-delay-ms)
                    o.idle(delay + 0.05)
                    w = (arm_state(h), 0, 0)
                ctx.eq("PTT 0: the arm confirmed", None if w is None else w[0], 1)
            else:
                o.set(ptt=False)
                o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("a later 0->1 edge: keyed", (tx_state(h) or 0) & 1, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            arm(h, 0)
            h.stop()
    if delay <= 0:
        ctx.part("a PTT bit that crosses the arm confirmation (P2 does not order memory-mapped and High Priority "
                 "packets): needs the emulator's TX path, or the reference model started with --arm-confirm-delay-ms "
                 "(spec 7c8cb34's relabel: B, m4-evidence gap 12)")
        return
    # the model confirms the arm `delay` after the write passed B10.2 item 3: a PTT packet sent in between crosses it
    with Host(ctx.net) as h:
        o = unarmed_owner(ctx, h)
        try:
            from .p2 import PORT_REG, parse_regs, regs
            tok = token(h) or 0
            h.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)]))
            o.set(ptt=True)  # right behind the arm write: inside the delay, so it crosses the confirmation
            got = [v for _, d, _ in h.recv(delay + 0.2, PORT_REG) for a, v in parse_regs(d) if a == TX_ARM_STATE]
            ctx.eq("the arm write: answered accepted, not yet confirmed (the first TX_ARM_STATE: state 0, no reject)",
                   None if not got else arm_word(got[0])[:2], (0, 0))
            ctx.check("then the confirmation pushed (a later TX_ARM_STATE with state 1)",
                      any(v & 0xF == 1 for v in got[1:]), f"{[hex(v) for v in got]}")
            ctx.eq("the PTT bit set across the confirmation: armed (TX_ARM_STATE [3:0] = 1)", arm_state(h), 1)
            ctx.eq("a PTT bit already 1 at confirmation does not key", (tx_state(h) or 0) & 1, 0)
            o.set(ptt=False)
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("a later 0->1 edge keys", (tx_state(h) or 0) & 1, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            arm(h, 0)
            h.stop()


@test("T-B10-06", whole=True)  # a part the model cannot judge: no pass without it
def t_b10_06(ctx: Ctx):
    """An arm without TX_MODE_CLASS is rejected with NO_MODE_CLASS; with class AM at full drive and 100 % sine
    modulation, the carrier estimate settles at or below 25 W plus the margin and the PEP at or below 100 W within
    200 ms, or the radio unkeys; the 100 ms mean is then about 37.5 W and is not reduced to 25 W (A3.4c)."""
    from .p2 import PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, ddc_specific, general, high_priority, parse_regs
    from .t_atu import F_TX
    with Host(ctx.net) as h:
        h.send(PORT_DISC, general(pa=True))
        h.send(PORT_DDC, ddc_specific(192, True))
        h.send(PORT_DUC, duc_specific())
        h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))
        h.running = True
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        w = arm_word(arm(h, tok ^ ARM_MAGIC))
        ctx.eq("no TX_MODE_CLASS: the arm rejected with NO_MODE_CLASS", None if w is None else w[:2], (0, NO_MODE_CLASS))
        h.stop()
    if not {"pa.detector", "pa.observe"} <= set(ctx.endpoint.get("fixtures", [])):
        ctx.part("class AM at full drive, 100 % sine: needs pa.detector and pa.observe (reference model)")
        return
    from .t_m3_power import AM, AM_MW, L_MW, am, at_most, held, measure
    try:
        g = measure(ctx, "AM 100 % sine", AM, am(1.0), "pep_env")
    finally:
        ctx.fixture("pa.detector", kind="mean")
    at_most(ctx, "AM 100 % sine: the carrier estimate at or below 25 W", g.get("carrier_mw"), AM_MW)
    at_most(ctx, "AM 100 % sine: the PEP at or below 100 W", g.get("pep_mw"), L_MW)
    held(ctx, "the 100 ms mean about 37.5 W (25 W carrier, 100 % sine), not reduced to 25 W", g.get("mean_mw"),
         AM_MW * 1.5)
    ctx.part("'within 200 ms': the model's pa.observe gives the settled window, not its time course")


# ---- M4 bodies, batch 2: unkeys and timeouts (T-B10-07, -09, -25, -27, -32) ----------------------------------------
TX_TIME_ID = 7  # TX_STATE [31:24] with reason 4 (Table B8-3)


def unkey_word(ts):
    """(keyed, unkey reason, limit id) of a TX_STATE value."""
    return None if ts is None else (ts & 1, ts >> 16 & 0xFF, ts >> 24)


def armed_owner(ctx, h, mode_class: int = 1, rate: int = 192, **hp):
    """An armed owner; `rate`: DDC0's rate, set before the arm (0144: a rate set while armed is held, reason 16)."""
    from .t_m3_atu import Owner
    from .t_atu import F_TX
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX, **hp)
    from .emu_sensors import on_emulator
    if on_emulator(ctx) and "drive" not in hp:  # drive 0 gives no RF on: no rf 1 or rf 0 in rf.log (emu, 28 Dec)
        from .t_m3_rfpath import EMU_DRIVE
        o.hp["drive"] = EMU_DRIVE
    o.setup(mode_class, rate=rate)
    return o


def arm_state(h: Host):
    st = read(h, TX_ARM_STATE)
    return None if st is None else st & 0xF


def last_hp_arrival(ctx, h: Host, before_us: int | None) -> int | None:
    """T-B10-07's reference: the last High Priority packet's arrival at the radio's port 1027 from h's port before the
    unkey (net.log, the radio's own clock), where net.log is offered; None elsewhere. The bench's hw.observe read after
    its send can come before the radio takes the datagram (the model's S runs, 27 Dec: 202.14 and 202.83 ms against
    the 202 ms bound, 1 in 3)."""
    if before_us is None or "net.log" not in ctx.endpoint.get("fixtures", []):
        return None
    from .t_a2 import netlog_read
    from .p2 import PORT_HP
    ts = [e["t_us"] for e in netlog_read(ctx) if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_HP
          and str(e.get("peer", "")).endswith(f":{h.port}") and e["t_us"] < before_us]
    return max(ts) if ts else None


@test("T-B10-07")
@on_route
def t_b10_07(ctx: Ctx):
    """While keyed, no High Priority packet for 500 ms (or the written shorter value) unkeys and keeps the arm. Timed
    where rf.log runs: the unkey (RF off) not before KEYED_TIMEOUT and by KEYED_TIMEOUT + 10 ms after the last High
    Priority packet's arrival (B10.5; net.log's arrival where offered, else the bench's mark with a tick each side);
    elsewhere judged by TX_STATE before and after.""" 
    emu_limit(ctx, "the unkey's time from rf.log on the emulator's clock (hw.observe), the last High Priority packet's time read from hw.observe after its send")
    from .p2 import Elapsed
    from .t_atu import tx_state
    from .t_m3_rfpath import mark
    timed = "rf.log" in ctx.endpoint.get("fixtures", [])
    for label, kt in (("the default 500 ms", 500), ("KEYED_TIMEOUT 200 ms", 200)):
        with Host(ctx.net) as h:
            o = armed_owner(ctx, h)
            try:
                if kt != 500:
                    ctx.eq(f"{label}: written", value(h.write([(KEYED_TIMEOUT, kt)]), KEYED_TIMEOUT), kt)
                o.set(ptt=True)
                o.idle(0.1)
                ctx.eq(f"{label}: keyed", (tx_state(h) or 0) & 1, 1)
                if timed:
                    ctx.fixture("rf.log", action="start")
                    if "net.log" in ctx.endpoint.get("fixtures", []):
                        ctx.fixture("net.log", action="start")  # the last packet's arrival (last_hp_arrival)
                h.keepalive(**o.hp)  # the last High Priority packet
                t_last = mark(ctx) if timed else None
                e = Elapsed(kt / 1000 + 0.2)  # host and radio time: on an emulator radio time may run slower
                while e.more():  # no High Priority packet (the I&Q feed goes on); read meanwhile: unread, the DDC0
                    h.recv(min(0.05, e.left()))  # stream fills the receive buffer and the answer below is lost
                ctx.eq(f"{label}: unkeyed, reason 2 (keyed timeout)", (unkey_word(tx_state(h)) or (None,))[:2], (0, 2))
                ctx.eq(f"{label}: the arm kept", arm_state(h), 1)
                if timed:
                    ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
                    # RF off, the unkey's first step (spec 2ba134a1; emu 73a8d45a: rf.log's key 0 is the T and R
                    # return, t_rf_off later: 531.5 against 500), by rf_off_of as in T-B10-32
                    off, how_off = rf_off_of(ctx, ev, t_last, h)
                    t_ref, src = last_hp_arrival(ctx, h, off), "net.log's arrival"
                    if t_ref is None:
                        t_ref, src = t_last, "hw.observe after the bench's send"
                    # B10.5: not before KEYED_TIMEOUT and by KEYED_TIMEOUT + 10 ms, both from the last packet's
                    # arrival at the radio (net.log); from the bench's mark after its send a tick more each side
                    tick = 0 if src == "net.log's arrival" else 2_000
                    lo, hi = kt * 1000 - tick, kt * 1000 + 10_000 + tick
                    d = None if off is None else off - t_ref
                    shown = f"{d / 1000 if d is not None else None} ms after the last packet ({src}; RF off: {how_off})"
                    arrival = src == "net.log's arrival"
                    if arrival or is_model(ctx.endpoint):  # the arrival, or the model's local host (lag small)
                        ctx.check(f"{label}: the unkey (RF off) not before {kt} ms and by {kt} + 10 ms after the last "
                                  "High Priority packet's arrival (B10.5)", d is not None and lo <= d <= hi, shown)
                    else:  # gate 524 N1: from the bench's mark the delivery lag is unknown (up to 107 ms on this bench)
                        ctx.check(f"{label}: the unkey (RF off) by {kt} + 10 ms after the last High Priority packet "
                                  "(B10.5; from the bench's mark, a tick added)", d is not None and d <= hi, shown)
                        ctx.check(f"information (not judged): {label}: not before {kt} ms from the bench's mark (the "
                                  "packet's delivery lag to the radio unknown without net.log)", True, shown)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    if not timed:
        ctx.part("the unkey's time after the last High Priority packet: rf.log (reference model)")


@test("T-B10-09")
@on_route
def t_b10_09(ctx: Ctx):
    """Continuous TX for 5 min (or the stricter value) unkeys and keeps the arm. Judged with the stricter value
    LIMIT_TX_TIME = 1000 ms (Table B8-2), which the row allows. On the measurement-build route (spec m4-test-needs
    section 6) the build's own maximum is the provisional 30 s (Annex P "Measurement build"); 1000 ms is stricter
    still, so the judgement is the same, noted as on the provisional value."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .p2 import LIMIT_TX_TIME
    from .t_atu import tx_state
    if ctx.__dict__.get("_flag_route"):
        ctx.notes.append("on the measurement build's provisional maximum TX time (30 s, Annex P), not the 5 min of "
                         "B10: judged with LIMIT_TX_TIME 1000 ms, stricter than both")
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        try:
            ctx.eq("LIMIT_TX_TIME 1000 ms written", value(h.write([(LIMIT_TX_TIME, 1000)]), LIMIT_TX_TIME), 1000)
            o.set(ptt=True)
            o.idle(0.8)
            ctx.eq("0.8 s of continuous TX: still keyed", (tx_state(h) or 0) & 1, 1)
            o.idle(0.5)
            ctx.eq("1.3 s: unkeyed, reason 4, limit id 7 (TX time)", unkey_word(tx_state(h)), (0, 4, TX_TIME_ID))
            ctx.eq("the arm kept", arm_state(h), 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B10-25")
@on_route
def t_b10_25(ctx: Ctx):
    """General byte 58 bit [0] cleared while keyed unkeys with TX_STATE reason 7, arm kept; setting it again does not
    key without a new 0->1 edge."""
    emu_limit(ctx)
    from .p2 import PORT_DISC, general
    from .t_atu import tx_state
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        try:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("keyed", (tx_state(h) or 0) & 1, 1)
            h.send(PORT_DISC, general(pa=False))
            o.idle(0.1)
            ts = tx_state(h)
            ctx.eq("PA enable cleared while keyed: unkeyed, reason 7", (unkey_word(ts) or (None,))[:2], (0, 7))
            ctx.eq("TX_STATE bit 4 (PA disabled by the host)", None if ts is None else ts >> 4 & 1, 1)
            ctx.eq("the arm kept", arm_state(h), 1)
            h.send(PORT_DISC, general(pa=True))
            o.idle(0.1)
            ctx.eq("PA enable set again, PTT still 1: not keyed", (tx_state(h) or 0) & 1, 0)
            o.set(ptt=False)
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("a new 0->1 edge: keyed", (tx_state(h) or 0) & 1, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B10-27")
@on_route
def t_b10_27(ctx: Ctx):
    """A TX_MODE_CLASS write with another value while keyed unkeys first with TX_STATE reason 10, arm kept, and then
    applies; a write of the value in force while keyed changes nothing."""
    emu_limit(ctx)
    from .t_atu import tx_state
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h, mode_class=1)
        try:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("keyed in class 1 (SSB)", (tx_state(h) or 0) & 1, 1)
            ans = h.write([(TX_MODE_CLASS, 3)])
            o.idle(0.05)
            ctx.eq("class 3 written while keyed: unkeyed, reason 10", (unkey_word(tx_state(h)) or (None,))[:2], (0, 10))
            ctx.eq("the arm kept", arm_state(h), 1)
            ctx.eq("then it applies: TX_MODE_CLASS 3", value(ans, TX_MODE_CLASS) if value(ans, TX_MODE_CLASS) is not None
                   else read(h, TX_MODE_CLASS), 3)
            o.set(ptt=False)
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ts0 = tx_state(h)
            ctx.eq("keyed again (class 3)", (ts0 or 0) & 1, 1)
            ans = h.write([(TX_MODE_CLASS, 3)])
            o.idle(0.05)
            ts1 = tx_state(h)
            ctx.eq("the value in force written while keyed: still keyed, TX_STATE unchanged", ts1, ts0)
            ctx.eq("and the class still 3", read(h, TX_MODE_CLASS), 3)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B10-32", whole=True)
@on_route
def t_b10_32(ctx: Ctx):
    """With TX source PTT, CW select clear and no DUC I&Q at the key, the radio unkeys with TX_STATE reason 3 between
    the underrun time and the underrun time + 10 ms after the key; a host that sends its first DUC I&Q packet 1.25 ms
    after the PTT edge is not cut; while the FIFO is empty the DUC gets zero samples (reference model); the underrun
    time is at least t_rf_off + t_settle + t_step + 1.25 ms (t_step 1 ms, 0153 (a)) and at most KEYED_TIMEOUT (B10.5)."""
    ctx.need("rf.log")
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_rfpath import t_rf_off_us, t_settle_us
    u = underrun_us(ctx)
    from .t_emu_a3 import T_STEP_US
    ctx.check("the underrun time at least t_rf_off + t_settle + t_step + 1.25 ms (t_step 1 ms, 0153 (a)) and at most "
              "KEYED_TIMEOUT (500 ms)", underrun_floor_us(ctx) <= u <= 500_000,
              f"underrun {u / 1000} ms, t_rf_off {t_rf_off_us(ctx) / 1000} ms, t_settle {t_settle_us(ctx) / 1000} ms, "
              f"t_step {T_STEP_US / 1000:g} ms")
    with Host(ctx.net) as h:
        h.mute()  # no DUC I&Q at all
        o = armed_owner(ctx, h)
        route_kt(ctx, h, "no DUC I&Q at the key")
        try:
            ctx.fixture("rf.log", action="start")
            if "net.log" in ctx.endpoint.get("fixtures", []):
                ctx.fixture("net.log", action="start")  # the TX_STATE push of the unkey (rf_off_of's fallback)
            from .t_m3_rfpath import mark
            t_edge = mark(ctx)
            o.set(ptt=True)
            o.idle(0.25)
            ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
            on, how = key_of_a3_1a(ctx, ev, t_edge)
            off, how_off = rf_off_of(ctx, ev, on, h)
            if on is not None and off is None:
                ctx.part(f"the unkey's RF off after the key: {how_off}")
                ctx.no_pass = True
            ctx.eq("no DUC I&Q: unkeyed, reason 3 (TX IQ underrun)", (unkey_word(tx_state(h)) or (None,))[:2], (0, 3))
            ctx.check("the unkey (RF off) between the underrun time and the underrun time + 10 ms after the key of "
                      "A3.1a (spec 2ba134a1)", None not in (on, off) and u <= off - on <= u + 10_000,
                      f"{(off - on) / 1000 if None not in (on, off) else None} ms after the key ({how}; RF off: {how_off}; underrun "
                      f"{u / 1000} ms: {'params underrun_ms' if 'underrun_ms' in ctx.params else 'the simulated set P-TIM-2, 75 000 us'})")
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        route_kt(ctx, h, "the first DUC I&Q right after the edge")
        h.mute()
        try:
            o.set(ptt=True)
            with Load(h, 0.5):  # the host's own I&Q from right after the PTT edge (one 1.25 ms packet period)
                o.idle(0.4)
                ctx.eq("the first DUC I&Q packet right after the PTT edge: not cut (still keyed after 0.4 s)",
                       (tx_state(h) or 0) & 1, 1)
                o.set(ptt=False)
                o.idle(0.06)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    if not is_model(ctx.endpoint) and ctx.endpoint.get("kind") == "emulator":
        stream_stop_underrun(ctx, u)
    ctx.part("the DUC gets zero samples while the FIFO is empty: the model's duc.fifo counts samples, not their values")


IQ_PERIOD_US = 1_250  # one DUC I&Q packet at 192 ksps (240 samples)


def stream_stop_underrun(ctx, u: int) -> None:
    """T-B10-32 on emu-keys (emu, 27 Dec): keyed by PTT beside duc.feed's stream, the feed stopped; duc.feed {stop}
    gives the last packet's radio time; the unkey (rf.log key 0) less that time, plus one packet period (the last
    packet's own samples), is the underrun time as this run shows it. Information, not judged: the FIFO's drain after
    the last packet is the emulator's model of the DUC FIFO, not the radio's (the record's underrun time named)."""
    from .t_m3_caps import DucFeed
    if "duc.feed" not in ctx.endpoint.get("fixtures", []):
        ctx.notes.append("T-B10-32: the underrun after a stream's stop not shown: no duc.feed here")
        return
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        route_kt(ctx, h, "the stream stopped while keyed")
        h.mute()
        try:
            feed = DucFeed(ctx, h, 0.05)
            feed.start()
            o.set(ptt=True)
            o.idle(0.2)
            ctx.fixture("rf.log", action="start")
            r = ctx.fixture("duc.feed", stop=True) or {}
            o.idle(0.3)
            ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
            last = r.get("t_us")  # emu: the stop's reply {count, last_seq, t_us}, t_us the last packet's radio time
            off = None if last is None else next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 0
                                                  and e["t_us"] > last), None)
            got = None if off is None else off - last + IQ_PERIOD_US
            ctx.check("information (not judged): the underrun after the stream stopped while keyed (rf.log's unkey less "
                      "duc.feed's last packet, plus one 1.25 ms period); the FIFO's drain is the emulator's model",
                      True, f"{None if got is None else round(got / 1000, 3)} ms against the record's underrun time "
                      f"{u / 1000} ms (last packet {last} us, unkey {off} us; duc.feed stop {r})")
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


# ---- M4 bodies, batch 3: DUC refusals and sources (T-B10-10, -11, -12, -17, -21, -24, -38) -------------------------
SR_RATE, SR_SIZE, SR_EER = 3, 4, 12  # STREAM_STATUS reasons (Table B8-3)


def duc0_status(h: Host):
    """(running, reason) of STREAM_STATUS's DUC0 byte."""
    from .p2 import STREAM_STATUS
    v = read(h, STREAM_STATUS)
    return None if v is None else (v >> 15 & 1, v >> 8 & 0x7F)


def refused_case(ctx, label: str, duc: bytes, reason: int):
    from .t_atu import tx_state
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        try:
            h.send(PORT_DUC, duc)
            o.idle(0.05)
            ctx.eq(f"{label}: DUC0 not running, reason {reason}", duc0_status(h), (0, reason))
            o.set(ptt=True)
            o.idle(0.15)
            ctx.eq(f"{label}: a PTT edge does not key (the PA off)", (tx_state(h) or 0) & 1, 0)
            if model_fifo(ctx):
                f0 = ctx.fixture("duc.fifo", action="reset") or {}
                from .t_m3_caps import Load
                with Load(h, 0.5):
                    o.idle(0.1)
                f1 = ctx.fixture("duc.fifo") or {}
                ctx.eq(f"{label}: the host's DUC I&Q not accepted (duc.fifo accepted)", f1.get("accepted"),
                       f0.get("accepted", 0))
            else:
                ctx.part(f"{label}: the host's DUC I&Q not accepted: the reference model's duc.fifo")
                ctx.no_pass = True  # gate 498 N1: a part of the row's claim, so no pass without it (T-B10-17, -10)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B10-10", whole=True)  # the 14-before-3 case needs TX locked: a part on an unlocked target
@on_route
def t_b10_10(ctx: Ctx):
    """A DUC rate other than 192 or bits other than 24 refuses TX IQ and keeps the PA off, STREAM_STATUS DUC0 reason 3
    (rate) or 4 (bits); where several reasons apply, the DUC byte carries the first in the order of Table B8-3 (so 12
    for EER before 3, and 2 or 14 before 3 and 4) (B10.6; Table B8-3; spec 1e52198)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    with Host(ctx.net) as h:
        tx = record_tx(h)
    if tx is not None and not tx >> 4 & 1:  # TX locked: the order case 14 before 3 and 4; no arm here
        for label, duc in (("rate 384", duc_raw(384, 24)), ("bits 16", duc_raw(192, 16))):
            with Host(ctx.net) as h:
                session(h, pa=True)
                h.send(PORT_DUC, duc)
                h.recv(0.1)
                ctx.eq(f"TX not calibrated and {label}: reason 14 before 3 and 4", duc0_status(h), (0, 14))
                h.stop()
        if not ctx.__dict__.get("_flag_route"):
            ctx.part("rate 384 and bits 16 refused with reasons 3 and 4, and EER before 3: need TX unlocked (an arm), "
                     "a target of its own")
            return
        # the measurement-build route: under the flag (0124: it counts as tx bit 4 for the DUC) the unlocked half too
    refused_case(ctx, "DUC0 rate 384", duc_raw(384, 24), SR_RATE)
    refused_case(ctx, "DUC0 bits 16", duc_raw(192, 16), SR_SIZE)
    both = bytearray(duc_raw(384, 24))
    both[5] |= 1  # EER too
    refused_case(ctx, "EER set and rate 384: the first in Table B8-3's order", bytes(both), SR_EER)
    if not (tx is not None and not tx >> 4 & 1):
        ctx.part("2 or 14 before 3 and 4: needs TX locked (record tx bit 4 = 0), a target of its own")


@test("T-B10-17")
@on_route
def t_b10_17(ctx: Ctx):
    """DUC-specific byte 5 bit [0] (EER) set refuses TX IQ with reason 12."""
    emu_limit(ctx)
    refused_case(ctx, "EER set", duc_specific(eer=True), SR_EER)


def underflow_unkey(ctx, label: str, mode_class: int, kt: int | None = None):
    """PTT keyed with the host's own full I&Q, then the I&Q stops: the unkey (reason 3, arm kept) and, with rf.log,
    its time after the underflow starts (duc.fifo: its time plus the samples still in the FIFO at 192 ksps)."""
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_rfpath import mark
    timed = "rf.log" in ctx.endpoint.get("fixtures", [])
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h, mode_class=mode_class)
        h.mute()
        try:
            if kt is None and ctx.__dict__.get("_flag_route"):
                kt = ROUTE_KT_MS  # 0124: the provisional underrun time is the KEYED_TIMEOUT in force
            if kt is not None:
                ctx.eq(f"{label}: KEYED_TIMEOUT {kt} written", value(h.write([(KEYED_TIMEOUT, kt)]), KEYED_TIMEOUT), kt)
            with Load(h, 0.5):
                o.set(ptt=True)
                o.idle(0.2)
                ctx.eq(f"{label}: keyed with the host's I&Q", (tx_state(h) or 0) & 1, 1)
                if timed:
                    ctx.fixture("rf.log", action="start")
            t_stop = None
            if timed:
                # the underflow starts when the FIFO runs empty: the samples still in it after the last packet
                f = ctx.fixture("duc.fifo") if model_fifo(ctx) else None
                t_stop = (f["t_us"] + f["fill"] * 1e6 / 192_000) if f else mark(ctx)
            o.idle(0.25)
            ctx.eq(f"{label}: the underflow unkeys, reason 3, the arm kept",
                   ((unkey_word(tx_state(h)) or (None,))[:2], arm_state(h)), ((0, 3), 1))
            if timed:
                ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
                off = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 0), None)
                return None if off is None else off - t_stop
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    return None


@test("T-B10-11")
@on_route
def t_b10_11(ctx: Ctx):
    """With TX source PTT and CW select clear, a DUC underflow longer than the underrun time unkeys with TX_STATE
    reason 3 and keeps the arm; with KEYED_TIMEOUT = 100 ms the unkey comes no later than 110 ms after the underflow
    starts. On a locked measurement build: the measurement-build route (0124)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    d = underflow_unkey(ctx, "SSB", 1)
    if d is not None:
        ctx.check("the unkey at or after the underrun time from the underflow's start", d >= underrun_us(ctx) - 2_000,
                  f"{d / 1000:.1f} ms")
    d = underflow_unkey(ctx, "SSB, KEYED_TIMEOUT 100 ms", 1, kt=100)
    if d is None:
        ctx.part("'no later than 110 ms after the underflow starts': rf.log (reference model)")
    else:
        ctx.check("KEYED_TIMEOUT 100 ms: the unkey no later than 110 ms after the underflow starts", d <= 110_000,
                  f"{d / 1000:.1f} ms")


@test("T-B10-24", whole=True)  # source KEY is a part
@on_route
def t_b10_24(ctx: Ctx):
    """With TX source PTT, CW select clear and TX_MODE_CLASS = 2 (CW), a DUC underflow unkeys after the underrun time,
    as in every other class; with TX source CWX or KEY no underrun check applies. On a locked measurement build: the
    measurement-build route (0124)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_atu import tx_state
    from .t_cw import BREAK_IN
    d = underflow_unkey(ctx, "class CW, source PTT", 2)
    if d is not None:
        ctx.check("class CW: the unkey at or after the underrun time", d >= underrun_us(ctx) - 2_000, f"{d / 1000:.1f} ms")
    with Host(ctx.net) as h:
        from .t_m3_atu import Owner
        from .t_atu import F_TX
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(2, cw_opts=BREAK_IN, hang=500)
        h.mute()  # no DUC I&Q at all
        try:
            o.set(cwx=CWX | DOT)
            o.idle(0.3)  # longer than the underrun time, shorter than the 1 s key-down limit
            ts = tx_state(h)
            ctx.eq("source CWX with no DUC I&Q for 0.3 s: still keyed, source 2 (no underrun check)",
                   None if ts is None else (ts & 1, ts >> 8 & 0xF), (1, 2))
        finally:
            o.set(cwx=0)
            o.idle(0.6)
            h.stop()
    ctx.part("source KEY: the KEY line needs hw.input on the KEY pin (not in this body)")


@test("T-B10-21", whole=True)  # another IP address is a part
@on_route
def t_b10_21(ctx: Ctx):
    """DUC I&Q from a source other than the owner's IP address and port (including the owner's IP on another port) is
    discarded, never fills the FIFO, has no effect on an armed owner's transmission, and is counted in GET_STATS."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .mgmt import Mgmt, stats
    from .p2 import PORT_DUCIQ
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_power import packet
    fifo = model_fifo(ctx)
    with Mgmt(ctx.net) as c:
        n0 = (stats(c) or {}).get("duc_foreign", 0)
    with Host(ctx.net) as h, Host(ctx.net) as other:  # the owner's IP, another port
        o = armed_owner(ctx, h)
        h.mute()
        try:
            f0 = ctx.fixture("duc.fifo", action="reset") if fifo else {}
            for k in range(40):
                other.s.sendto(packet(k + 1, lambda i: 1.0, 240 * k), other.net.dest(PORT_DUCIQ, "unicast"))
            o.idle(0.05)
            if fifo:
                f1 = ctx.fixture("duc.fifo") or {}
                ctx.eq("unkeyed: 40 packets from another port: the FIFO not filled (accepted, fill)",
                       (f1.get("accepted"), f1.get("fill")), (f0.get("accepted", 0), 0))
            with Load(h, 0.5):
                o.set(ptt=True)
                o.idle(0.15)
                ts0 = tx_state(h)
                for k in range(40):
                    other.s.sendto(packet(k + 1, lambda i: 1.0, 240 * k), other.net.dest(PORT_DUCIQ, "unicast"))
                o.idle(0.15)
                ts1 = tx_state(h)
                ctx.eq("keyed: the other source's packets change nothing (TX_STATE)", ts1, ts0)
                ctx.eq("and the owner is still keyed", (ts1 or 0) & 1, 1)
                o.set(ptt=False)
                o.idle(0.06)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    with Mgmt(ctx.net) as c:
        n1 = (stats(c) or {}).get("duc_foreign", 0)
    ctx.eq("GET_STATS duc_foreign counts the 80 packets", n1 - n0, 80)
    if not fifo:
        ctx.part("'never fills the FIFO': duc.fifo (reference model)")
    ctx.part("a source on another IP address: needs a second bench address (net.hosts)")


@test("T-B10-38", whole=True)
@on_route
def t_b10_38(ctx: Ctx):
    """With TX source PTT and CW select clear, a DUC-specific packet with EER set, then one with DUC0 rate 384,
    arriving while keyed: the transmission continues and DUC I&Q is still transmitted; after the PTT release
    STREAM_STATUS shows the refusal and a new PTT 0->1 edge does not key until a valid DUC-specific packet (B10.6,
    refusal arriving while keyed; 0022 §87 item 8)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_atu import tx_state
    from .t_m3_caps import Load
    fifo = model_fifo(ctx)
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        h.mute()
        try:
            with Load(h, 0.5):
                o.set(ptt=True)
                o.idle(0.15)
                h.send(PORT_DUC, duc_specific(eer=True))
                o.idle(0.05)
                h.send(PORT_DUC, duc_raw(384, 24))
                s0 = (ctx.fixture("duc.fifo") or {}).get("sent") if fifo else None
                o.idle(0.15)
                s1 = (ctx.fixture("duc.fifo") or {}).get("sent") if fifo else None
                ctx.eq("the refusals arriving while keyed: the transmission continues", (tx_state(h) or 0) & 1, 1)
                if fifo:
                    ctx.check("and DUC I&Q is still transmitted (duc.fifo sent grows)", None not in (s0, s1) and s1 > s0,
                              f"{s0} -> {s1}")
                o.set(ptt=False)
                o.idle(0.06)
                ctx.eq("after the release STREAM_STATUS shows the refusal (DUC0 not running, reason 3: rate)",
                       duc0_status(h), (0, SR_RATE))
                o.set(ptt=True)
                o.idle(0.15)
                ctx.eq("a new PTT edge does not key", (tx_state(h) or 0) & 1, 0)
                o.set(ptt=False)
                o.idle(0.05)
                h.send(PORT_DUC, duc_specific())
                o.idle(0.05)
                o.set(ptt=True)
                o.idle(0.15)
                ctx.eq("after a valid DUC-specific packet a new edge keys", (tx_state(h) or 0) & 1, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    if not fifo:
        ctx.part("'DUC I&Q is still transmitted': duc.fifo (reference model)")


# ---- M4 bodies, batch 4: the ATU tune cycle (T-B10-14, -22, -23, -28, -30, -31) -------------------------------------
NOT_ARMED_W = "NOT_ARMED"


def atu_owner(ctx, h, arm: bool = True):
    """t_atu.setup's owner (class CW, PA enabled, DUC0 at 14.05 MHz), armed or not."""
    from .p2 import PORT_REG, parse_regs
    from .t_atu import F_TX, NOOP_S, setup
    radio_wait(ctx, NOOP_S + 0.2)  # a cycle of an earlier test may have ended < 2 s ago: a start would be a no-op
    if arm:
        setup(ctx, h)
        return
    from .p2 import need_record
    route_or_block(ctx, need_record(ctx, h), h)
    h.start(pa=True)
    h.keepalive(duc0_hz=F_TX)
    h.recv(0.3, PORT_REG)
    h.write([(TX_MODE_CLASS, 2)])


def need_sim(ctx) -> bool:
    return "atu.sim" in ctx.endpoint.get("fixtures", [])


@test("T-B10-14", whole=True)
def t_b10_14(ctx: Ctx):
    """ATU_TUNE without arm does not tune; with arm it tunes within its time limit."""
    from .t_atu import ATU_STATE, ATU_TUNE, atu_state, ended, start, tx_state, wait
    with Host(ctx.net) as h:
        atu_owner(ctx, h, arm=False)
        try:
            ws = write_status(h.write([(ATU_TUNE, 1)]))
            ctx.check("not armed: ATU_TUNE = 1 rejected with NOT_ARMED", any(r == NOT_ARMED_W for _, _, r in ws), str(ws))
            wait(h, 0.3)
            ts = tx_state(h)
            ctx.check("and no tune: not keyed, ATU_STATE not 2", (ts or 0) & 1 == 0 and atu_state(h) != 2,
                      f"TX_STATE {ts}, ATU_STATE {atu_state(h)}")
        finally:
            h.stop()
    if not need_sim(ctx):
        ctx.part("with arm, a tune that ends within its time limit: needs a way to end it tuned (atu.sim, model)")
        return
    with Host(ctx.net) as h:
        atu_owner(ctx, h)
        try:
            ctx.fixture("atu.sim", result="tuned", after_ms=800)
            if start(ctx, h, "armed"):
                wait(h, 1.0)
                ended(ctx, h, "armed: the tune ends tuned within its time limit", 11, 3)
        finally:
            ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
            h.stop()


@test("T-B10-22")
def t_b10_22(ctx: Ctx):
    """ATU_TUNE = 1 while not armed is rejected with NOT_ARMED and does not start after a later arm."""
    emu_limit(ctx, "no tune cycle starts here: the refusal read from the write's answer, ATU_STATE and TX_STATE")
    from .t_atu import ATU_TUNE, atu_state, tx_state, wait
    with Host(ctx.net) as h:
        from .p2 import PORT_REG, parse_regs
        atu_owner(ctx, h, arm=False)
        from .t_m3_atu import uncalibrated
        if uncalibrated(ctx, h, "T-B10-22", "NOT_ARMED while not armed, and no start after a later arm"):
            h.stop()
            return
        try:
            ws = write_status(h.write([(ATU_TUNE, 1)]))
            ctx.check("not armed: ATU_TUNE = 1 rejected with NOT_ARMED", any(r == NOT_ARMED_W for _, _, r in ws), str(ws))
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            ctx.eq("then armed", None if w is None else w[0], 1)
            wait(h, 0.4)
            ts = tx_state(h)
            ctx.check("the rejected ATU_TUNE does not start after the arm (not keyed, ATU_STATE not 2)",
                      (ts or 0) & 1 == 0 and atu_state(h) != 2, f"TX_STATE {ts}, ATU_STATE {atu_state(h)}")
        finally:
            arm(h, 0)
            h.stop()


@test("T-B10-23")
def t_b10_23(ctx: Ctx):
    """During ATU tuning a PTT edge neither keys nor ends the tune; no High Priority packet for KEYED_TIMEOUT ends the
    tune with ATU_STATE = 4."""
    from .t_atu import F_TX, atu_state, start, tx_state, wait
    with Host(ctx.net) as h:
        atu_owner(ctx, h)
        try:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="none", tune_time_ms=11000)  # the cycle runs until something ends it
            if not start(ctx, h, "tuning"):
                return
            for _ in range(5):
                h.keepalive(duc0_hz=F_TX, ptt=True)  # a PTT edge during the tune
                h.recv(0.02)
            ts = tx_state(h)
            ctx.eq("a PTT edge during the tune: still the tune (keyed, source 4 ATU, ATU_STATE 2)",
                   (None if ts is None else (ts & 1, ts >> 8 & 0xF), atu_state(h)), ((1, 4), 2))
            h.keepalive(duc0_hz=F_TX)  # the last High Priority packet (PTT 0)
            h.recv(0.7)  # none for longer than KEYED_TIMEOUT (500 ms); # read meanwhile (radio-held): unread, the DDC0 stream fills the receive buffer and the answer below is lost
            ts = tx_state(h)
            ctx.eq("no High Priority packet for KEYED_TIMEOUT: the tune ends, unkeyed, reason 2, ATU_STATE 4",
                   ((unkey_word(ts) or (None,))[:2], atu_state(h)), ((0, 2), 4))
        finally:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
            h.stop()


@test("T-B10-28")
def t_b10_28(ctx: Ctx):
    """ATU_TUNE = 1 while a tune cycle runs is a no-op and the cycle continues; ATU_TUNE = 0 aborts it and the cycle
    ends unkeyed."""
    from .t_atu import ATU_TUNE, atu_state, ended, start, tx_state, wait
    with Host(ctx.net) as h:
        atu_owner(ctx, h)
        try:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="none", tune_time_ms=11000)
            if not start(ctx, h, "tuning"):
                return
            wait(h, 0.2)
            ws = write_status(h.write([(ATU_TUNE, 1)]))
            ctx.eq("ATU_TUNE = 1 while the cycle runs: answered without rejection (a no-op)", ws, [])
            wait(h, 0.2)
            ts = tx_state(h)
            ctx.eq("the cycle continues (keyed, source 4, ATU_STATE 2)",
                   (None if ts is None else (ts & 1, ts >> 8 & 0xF), atu_state(h)), ((1, 4), 2))
            ws = write_status(h.write([(ATU_TUNE, 0)]))
            ctx.eq("ATU_TUNE = 0: accepted", ws, [])
            wait(h, 0.1)
            ended(ctx, h, "aborted by ATU_TUNE = 0", 1, 4)
        finally:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
            h.stop()


@test("T-B10-31")
def t_b10_31(ctx: Ctx):
    """ATU_TUNE = 1 repeated 100 ms after a cycle ended is a no-op answered with ATU_STATE; 2 s after the end a new
    cycle starts."""
    from .t_atu import ATU_STATE, ATU_TUNE, atu_state, start, tx_state, wait
    with Host(ctx.net) as h:
        atu_owner(ctx, h)
        try:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="none", tune_time_ms=11000)
            if not start(ctx, h, "first cycle"):
                return
            wait(h, 0.2)
            h.write([(ATU_TUNE, 0)])  # the end of the cycle
            wait(h, 0.1)
            ans = h.write([(ATU_TUNE, 1)])
            ctx.eq("ATU_TUNE = 1 100 ms after the end: no rejection", write_status(ans), [])
            ctx.check("and answered with ATU_STATE", value(ans, ATU_STATE) is not None, f"{ans}")
            wait(h, 0.2)
            ctx.eq("a no-op: not keyed, no new cycle", ((tx_state(h) or 0) & 1, atu_state(h)), (0, 4))
            wait(h, 2.0)
            start(ctx, h, "2 s after the end: a new cycle")
            h.write([(ATU_TUNE, 0)])
            wait(h, 0.1)
        finally:
            if need_sim(ctx):
                ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
            h.stop()


@test("T-B10-30", whole=True)
def t_b10_30(ctx: Ctx):
    """After a tune cycle that fails, is aborted or ends by a takeover, the RF path returns after RF gone to the state
    for the receive frequency, the ATU to its stored state for that frequency or to bypass, and nothing is stored for
    the TX frequency; ATU_STATE stays 4 until the next tune, and a TX request still keys (reference model; A3.9b item
    7)."""
    ctx.need("atu.sim")
    from .t_atu import ATU_TUNE, atu_state, tx_state
    from .t_m3_atu import CLASS_CW
    from .t_m3_rfpath import F7, F14, NO_BAND, RELAY_MOVES, S7, Path, rf_offers
    for how in ("failed", "aborted"):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F7, duc=F14, cls=CLASS_CW)
            try:
                ctx.fixture("atu.sim", result="failed" if how == "failed" else "none",
                            after_ms=300 if how == "failed" else None, tune_time_ms=11000)
                # what the ATU holds before this cycle (an earlier test may have stored states): the recall at 7 MHz
                # (the RX state) and at a key on 14.2 MHz
                rx_before = ([e["value"] for e in p.events() if e["kind"] == "atu_recall"] or [0])[-1]
                tk = p.now()
                p.o.set(ptt=True)
                p.o.idle(0.2)
                tx_before = ([e["value"] for e in p.events() if e["kind"] == "atu_recall" and e["t_us"] >= tk] or [0])[0]
                p.o.set(ptt=False)
                p.o.idle(0.2)
                rx_before = ([e["value"] for e in p.events() if e["kind"] == "atu_recall"] or [rx_before])[-1]
                p.o.idle(2.2)  # a key just ended: an ATU_TUNE within 2 s would be a no-op
                t0 = p.now()
                ws = write_status(h.write([(ATU_TUNE, 1)]))
                if not ctx.eq(f"{how}: ATU_TUNE = 1 starts a cycle", ws, []):
                    continue
                p.o.idle(0.15)
                if how == "aborted":
                    h.write([(ATU_TUNE, 0)])
                p.o.idle(0.4)
                ev = [e for e in p.events() if e["t_us"] >= t0]
                rf_off = max((e["t_us"] for e in ev if e["kind"] == "rf" and e["value"] == 0), default=None)
                rel = [(e["t_us"], e["value"]) for e in ev if e["kind"] in RELAY_MOVES]
                if rf_offers(ctx, "relay"):
                    ctx.eq(f"{how}: the RF path back at the receive frequency's state (7 MHz)", rel[-1][1] if rel else None, S7)
                else:
                    ctx.part(f"{how}: the RF path back at the receive frequency's state (7 MHz): " + NO_BAND)
                ctx.check(f"{how}: and only after RF gone", rf_off is not None and bool(rel) and rel[-1][0] >= rf_off,
                          f"rf 0 at {rf_off}, the last relay change {rel[-1] if rel else None}")
                rec = [e["value"] for e in ev if e["kind"] == "atu_recall"]
                ctx.eq(f"{how}: the ATU to the stored state for 7 MHz, or bypass (as before the cycle)",
                       rec[-1] if rec else rx_before, rx_before)
                ctx.eq(f"{how}: ATU_STATE 4", atu_state(h), 4)
                p.o.idle(0.5)
                ctx.eq(f"{how}: ATU_STATE still 4 later", atu_state(h), 4)
                t1 = p.now()
                p.o.set(ptt=True)
                p.o.idle(0.2)
                ctx.eq(f"{how}: a TX request still keys", (tx_state(h) or 0) & 1, 1)
                rec = [e["value"] for e in p.events() if e["kind"] == "atu_recall" and e["t_us"] >= t1]
                ctx.eq(f"{how}: nothing stored for the TX frequency (the key at 14.2 MHz recalls what it did before)",
                       rec[0] if rec else 0, tx_before)
                p.o.set(ptt=False)
                p.o.idle(0.1)
            finally:
                ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
                p.o.set(ptt=False)
                p.stop()
                h.stop()
    ctx.part("a cycle that ends by a takeover: needs a second bench host taking the session (net.hosts)")


# ---- M4 bodies, batch 5a: the CWX keyer (T-B10-26, -29, -36) -----------------------------------------------------
def hold_b5(cw, b5: int, secs: float):
    """High Priority byte 5 held at `b5` (CWX, dot, dash bits as given, nothing added) for `secs`, every 20 ms."""
    import time as _t
    from .p2 import PORT_HP, high_priority
    from .t_atu import F_TX
    from .t_cw import CW_DRIVE
    end = _t.monotonic() + secs
    while _t.monotonic() < end:
        cw.h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX, drive=CW_DRIVE, cwx=b5))
        _t.sleep(0.02)


def key_events(ctx, start: bool):
    """key.log's key entries between a start and a stop (testlist-format v1.5)."""
    from .t_cw import read_all
    if start:
        ctx.fixture("key.log", action="start")
        return None
    return read_all(ctx)["key"]


@test("T-B10-29")
@on_route
def t_b10_29(ctx: Ctx):
    """With byte 5 bit [0] clear, bits [1] and [2] never key; with bit [0] set, a dot or dash 0->1 keys the keyer,
    whose elements follow the keyer speed of DUC-specific byte 9; bit [0] alone never keys."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_cw import DASH, IAMBIC, owner, repeated
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20)
        for label, b5 in (("dot without CWX", DOT), ("dash without CWX", DASH), ("both without CWX", DOT | DASH),
                          ("CWX alone", CWX)):
            cw.idle(0.6)
            key_events(ctx, True)
            hold_b5(cw, b5, 0.3)
            hold_b5(cw, 0, 0.1)
            keys = [e for e in key_events(ctx, False) if e.get("on")]
            ctx.eq(f"{label} held 300 ms: no key", len(keys), 0)
        cw.idle(0.2)
        repeated(ctx, cw, "CWX with dot, S 20 (unit 60 ms)", DOT, 690, dash=False)
        cw.idle(0.2)
        cw.duc(IAMBIC, 40)
        repeated(ctx, cw, "CWX with dot, S 40 (unit 30 ms)", DOT, 430, dash=False)  # the release mid-period
        cw.idle(0.2)
        repeated(ctx, cw, "CWX with dash, S 40", DASH, 500, dash=True)


@test("T-B10-26", whole=True)
@on_route
def t_b10_26(ctx: Ctx):
    """With byte 5 bit [0] set, a dash bit held at 1 for 720 ms is not cut; held for more than 1 s it unkeys between
    1000 and 1010 ms with TX_STATE reason 9, arm kept, also while the keyer forms elements; it keys again only after
    both bits are 0 and a new 0->1 edge. The unkey's time from rf.log (model): the key event."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_atu import tx_state
    from .t_cw import DASH, HANG_MS, IAMBIC, owner
    with owner(ctx) as cw:
        cw.setup(IAMBIC, 20)
        if "rf.log" not in ctx.endpoint.get("fixtures", []):
            ctx.part("the unkey between 1000 and 1010 ms after the press: rf.log (reference model)")
        cw.idle((HANG_MS + 100) / 1000)
        log = cw.play([(0, DASH), (720, 0)], 720 + HANG_MS + 200)
        p = log.edge(0)
        ctx.check("dash held 720 ms: the keyer forms elements", len(log.marks) >= 2, f"{len(log.marks)} marks")
        ts = tx_state(h=cw.h)
        ctx.check("dash held 720 ms: not cut (no reason 9)", ts is not None and ts >> 16 & 0xFF != 9, f"TX_STATE {ts}")
        cw.idle((HANG_MS + 100) / 1000)
        log = cw.play([(0, DASH)], 1250)  # still held at the end
        p = log.edge(0)
        ts = tx_state(cw.h)
        ctx.eq("dash held 1.25 s: unkeyed, reason 9, the arm kept",
               ((unkey_word(ts) or (None,))[:2], arm_state(cw.h)), ((0, 9), 1))
        if log.rf is not None:
            offs = [e["t_us"] for e in log.rf if e["kind"] == "key" and e["value"] == 0 and e["t_us"] > p]
            ctx.check("the unkey between 1000 and 1010 ms after the press (rf.log key 0)",
                      bool(offs) and 1_000_000 <= offs[0] - p <= 1_010_000,
                      f"{(offs[0] - p) / 1000 if offs else None} ms after the press")
            again = [e for e in log.rf if e["kind"] == "key" and e["value"] == 1 and offs and e["t_us"] > offs[0]]
            ctx.eq("still held after the cut: no new key", len(again), 0)
        log = cw.play([(0, 0), (150, DASH), (400, 0)], 400 + HANG_MS + 200)
        ctx.check("after both bits at 0 and a new 0->1 edge: it keys again", bool(log.marks), f"{len(log.marks)} marks")


@test("T-B10-36", whole=True)
@on_route
def t_b10_36(ctx: Ctx):
    """Break-in set, armed: inside a PTT transmission a KEY closure or CWX paddle edge forms no RF, the keyer stops,
    and the PTT transmission continues; during the hang delay of a CWX transmission a PTT 0->1 edge is refused and,
    still held after the hang delay, does not key until a new 0->1 edge; a change of byte 5 bit [7] or bit [1] while
    keyed applies only after the unkey (B10.5b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_atu import F_TX, tx_state
    from .t_cw import BREAK_IN
    from .t_m3_atu import Owner
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(2, cw_opts=BREAK_IN, hang=500)
        try:
            o.set(ptt=True)
            o.idle(0.15)
            key_events(ctx, True)  # from inside the PTT transmission: its own key-on is not an element
            ts0 = tx_state(h)
            ctx.eq("a PTT transmission (break-in set): keyed, source 1", None if ts0 is None else (ts0 & 1, ts0 >> 8 & 0xF),
                   (1, 1))
            o.set(cwx=CWX | DOT)
            o.idle(0.2)
            o.set(cwx=0)
            o.idle(0.1)
            ts1 = tx_state(h)
            ctx.eq("a CWX paddle edge inside it: the PTT transmission continues, source still 1",
                   None if ts1 is None else (ts1 & 1, ts1 >> 8 & 0xF), (1, 1))
            elems = [e for e in key_events(ctx, False) if e.get("on")]
            o.set(ptt=False)
            o.idle(0.1)
            ctx.eq("and the keyer formed no element (key.log: no key-on of an element)", len(elems), 0)
            o.idle(0.6)
            # a CWX transmission, then PTT during its hang delay
            o.set(cwx=CWX | DOT)
            o.idle(0.08)
            o.set(cwx=0)
            o.idle(0.1)  # inside the 500 ms hang delay
            o.set(ptt=True)
            o.idle(0.1)
            ts = tx_state(h)
            ctx.eq("PTT 0->1 during the CWX hang delay: refused (the transmission stays source 2)",
                   None if ts is None else (ts & 1, ts >> 8 & 0xF), (1, 2))
            o.idle(0.6)  # past the hang delay, PTT still held
            ctx.eq("PTT still held after the hang delay: not keyed", (tx_state(h) or 0) & 1, 0)
            o.set(ptt=False)
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.15)
            ts = tx_state(h)
            ctx.eq("a new 0->1 edge: keyed, source 1", None if ts is None else (ts & 1, ts >> 8 & 0xF), (1, 1))
            # break-in cleared while keyed (PTT): applies only after the unkey
            h.send(PORT_DUC, duc_specific(cw=0, speed=20, weight=50, hang=500))
            o.idle(0.05)
            o.set(ptt=False)
            o.idle(0.2)
            o.set(cwx=CWX | DOT)
            o.idle(0.15)
            ctx.eq("after the unkey break-in is clear: a CWX edge with no PTT keys nothing", (tx_state(h) or 0) & 1, 0)
            o.set(cwx=0)
            o.idle(0.1)
        finally:
            o.set(ptt=False, cwx=0)
            o.idle(0.6)
            h.stop()
    ctx.part("a KEY closure: the KEY pin (hw.input); the change of bit [7] or [1] judged while still keyed (its "
             "deferral) beyond the state after the unkey")


# ---- M4 bodies, batch 5b: PTT with CW, and SEND (T-B10-13, -34, -35, -39, -40) ------------------------------------
CW_SELECT = 0x02  # DUC-specific byte 5 bit [1]: hardware CW selected (Table B10-1)


def cw_ptt_owner(ctx, h, cw_select: bool = True, rf_delay_ms: int = 0):
    """Break-in clear, class CW, armed; CW selected or not; rf.log from the start (model)."""
    from .t_atu import F_TX
    from .t_m3_atu import Owner
    ctx.need("rf.log")
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX)
    o.setup(2, cw_opts=CW_SELECT if cw_select else 0)
    if rf_delay_ms:
        b = bytearray(duc_specific(cw=CW_SELECT if cw_select else 0, speed=20, weight=50))
        b[13] = rf_delay_ms
        h.send(PORT_DUC, bytes(b))
        o.idle(0.05)
    ctx.fixture("rf.log", action="start")
    from .t_cw import cw_log_on
    if cw_log_on(ctx):  # the element stores, where the build forms no element RF to see (emu-keys)
        ctx.fixture("cw.log", action="start")
    return o


def element_events(ctx, after: float = 0) -> list[tuple[int, int]]:
    """The CW elements from `after` on as (t_us, 1 start | 0 end): cw.log's stores where offered (emu/bench 0c3fff91:
    the emu-keys build's FPGA bus is closed, so an element forms no RF there), else rf.log's rf events."""
    from .t_cw import cw_log_on, cw_read
    if cw_log_on(ctx):
        return [(e["t_us"], e["mark"]) for e in cw_read(ctx, stop=False) if e["t_us"] >= after]
    return rf_events(ctx, "rf", after)


def rf_off_of(ctx, ev: list, on: int | None, h) -> tuple[int | None, str]:
    """RF off after the key `on` (spec 2ba134a1: the unkey's first step, TX_STATE bit 0 clear; never the T and R
    return): rf.log's rf 0; where rf.log has no rf event (emu-keys' no-I&Q key writes the drive word 0, so no rf 1 and
    no rf 0), hw.trace's FPGA TX enable clear (trace.fpga_tx_off) if offered, else the radio's TX_STATE push with bit 0
    clear (net.log, port 7250 to h's port); else None with why. Never rf.log's key 0. (t_us, how)."""
    if on is None:
        return None, "no key"
    if any(e.get("kind") == "rf" for e in ev):
        t = next((e["t_us"] for e in ev if e["kind"] == "rf" and e["value"] == 0 and e["t_us"] > on), None)
        return t, "rf.log rf 0"
    from .emu_sensors import trace_events
    from .trace import fpga_tx_off
    offs = [t for t in fpga_tx_off(trace_events(ctx)) if t > on]
    if offs:
        return offs[0], "hw.trace FPGA TX enable clear (rf.log has no rf event: the drive word was 0)"
    if "net.log" in ctx.endpoint.get("fixtures", []):
        from .t_a2 import netlog_read
        from .p2 import PORT_REG, parse_regs
        for e in sorted(netlog_read(ctx), key=lambda e: e.get("t_us", 0)):
            if e.get("dir") != "from_radio" or e.get("radio_port") != PORT_REG or e.get("t_us", 0) <= on \
                    or not str(e.get("peer", "")).endswith(f":{h.port}"):
                continue
            pairs = parse_regs(bytes.fromhex(e.get("head", "")))
            if any(a == TX_STATE and not v & 1 for a, v in pairs):
                return int(e["t_us"]), ("the radio's TX_STATE push with bit 0 clear (net.log; rf.log has no rf event): "
                                        "the push leaves after RF off, so the interval reads longer than RF off's")
    return None, ("rf.log has no rf event (the drive word was 0), and neither hw.trace's FPGA TX enable clear nor a "
                  "TX_STATE push with bit 0 clear in net.log was found")


def key_of_a3_1a(ctx, ev: list, t_edge: int) -> tuple[int | None, str]:
    """The key of A3.1a after a PTT edge at t_edge (spec 2ba134a1): with an RF-path change the end of its one settle,
    counted from the LAST relay command inside it (gate 506 N1: later relays are commanded inside the settle, 0.19 ms
    in emu's trace), each relay move before the running settle's end extending it; without one item 4's first step
    (rf.log's key 1); (t_us, how)."""
    from .t_m3_rfpath import RELAY_MOVES, t_settle_us
    ts = t_settle_us(ctx)
    moves = sorted(e["t_us"] for e in ev if e.get("kind") in RELAY_MOVES and e.get("t_us", -1) >= t_edge)
    if moves:
        last = moves[0]
        for m in moves[1:]:
            if m < last + ts:
                last = m
            else:
                break
        kon = last + ts
        return kon, (f"the settle's end from the last relay command in it ({(last - t_edge) / 1000:.2f} ms after the "
                     f"edge, {sum(1 for m in moves if m <= last)} relay commands), {(kon - t_edge) / 1000:.2f} ms after "
                     "the edge")
    k1 = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 1 and e["t_us"] >= t_edge), None)
    return k1, "no RF-path change: the key sequence's first step (rf.log key 1)"


def model_fifo(ctx) -> bool:
    """The reference model's duc.fifo ({} or action reset; fill, accepted, sent): judged only there. emu's duc.fifo is
    another fixture (actions start, read, log, stop; a FIFO model of its own) and no evidence (openg7250, 20 Dec:
    t_0142.EMU_DUC_FIFO_USED), so on the emulator a duc.fifo check is a part (emu, 73a8d45a: T-B10-17's reset refused)."""
    return "duc.fifo" in ctx.endpoint.get("fixtures", []) and is_model(ctx.endpoint)


def rf_events(ctx, kind: str, after: float = 0):
    """(t_us, value) of rf.log's events of kind from after on; SEND on the emulator from hw.trace's SEND lines (PC7, PF6,
    PH11; trace.send_line_changes), which its rf.log does not carry."""
    from .emu_sensors import on_emulator
    if kind == "send" and on_emulator(ctx):
        from .emu_sensors import trace_events
        from .trace import send_line_changes
        return [(t, v) for t, v in send_line_changes(trace_events(ctx), int(after))]
    ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
    return [(e["t_us"], e["value"]) for e in ev if e["kind"] == kind and e["t_us"] >= after]


@test("T-B10-34", whole=True)
@on_route
def t_b10_34(ctx: Ctx):
    """Break-in clear, CW selected, armed: a PTT 0->1 edge keys (T/R relay, SEND, TX_STATE TX source 1) with no RF
    until a KEY closure or CWX paddle edge; the elements form RF, SEND and the T/R relay stay in TX between them; no DUC
    I&Q for 1 s gives no underrun unkey and DUC I&Q sent meanwhile is not transmitted and is counted; [KEY]; with an
    RF delay of 20 ms (byte 13), a CWX paddle edge after the PTT edge but before the T/R relay has settled and the RF
    delay has elapsed forms no RF before the PTT key nor after it until a new edge; at the PTT release the element
    ends with its trailing ramp, then SEND is released after RF gone and the T/R relay returns (B10.5b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .mgmt import Mgmt, stats
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_rfpath import mark
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h)
        h.mute()
        try:
            t0 = mark(ctx)
            o.set(ptt=True)
            o.idle(0.2)
            ts = tx_state(h)
            ctx.eq("a PTT edge keys: TX_STATE keyed, source 1", None if ts is None else (ts & 1, ts >> 8 & 0xF), (1, 1))
            ctx.check("T/R and SEND to TX", bool(rf_events(ctx, "tr", t0)) and (1 in [v for _, v in rf_events(ctx, "send", t0)]),
                      f"tr {rf_events(ctx, 'tr', t0)}, send {rf_events(ctx, 'send', t0)}")
            ctx.eq("no RF before an element", [v for _, v in rf_events(ctx, "rf", t0)], [])
            t1 = mark(ctx)
            for _ in range(3):  # three CWX dots inside the PTT transmission
                o.set(cwx=CWX | DOT)
                o.idle(0.04)
                o.set(cwx=0)
                o.idle(0.15)
            rf = rf_events(ctx, "rf", t1)
            ctx.check("the elements form RF (rf 1 and 0 for each)", sum(v for _, v in rf) >= 3, f"{rf}")
            ctx.eq("SEND and T/R stay in TX between them (no SEND 0, no T/R return)",
                   ([v for _, v in rf_events(ctx, "send", t1) if v == 0], [v for _, v in rf_events(ctx, "tr", t1) if v == 0]),
                   ([], []))
            with Mgmt(ctx.net) as c:
                n0 = (stats(c) or {}).get("duc_cw_drop", 0)
            o.idle(1.0)  # no DUC I&Q for 1 s
            ctx.eq("no DUC I&Q for 1 s: still keyed (no underrun unkey)", (tx_state(h) or 0) & 1, 1)
            f0 = ctx.fixture("duc.fifo", action="reset") if model_fifo(ctx) else None
            with Load(h, 0.5):
                o.idle(0.1)
            f1 = ctx.fixture("duc.fifo") if f0 is not None else None
            with Mgmt(ctx.net) as c:
                n1 = (stats(c) or {}).get("duc_cw_drop", 0)
            if f1 is not None:
                ctx.eq("DUC I&Q sent meanwhile is not transmitted (duc.fifo sent)", f1.get("sent"), f0.get("sent"))
            else:
                ctx.part("'DUC I&Q sent meanwhile is not transmitted': duc.fifo (reference model); counted judged")
            ctx.check("and it is counted (GET_STATS duc_cw_drop)", n1 > n0, f"{n0} -> {n1}")
            # the release: the element ends, then SEND after RF gone, then T/R back
            o.set(cwx=CWX | DASH)
            o.idle(0.05)
            t2 = mark(ctx)
            o.set(ptt=False, cwx=0)
            o.idle(0.2)
            off = [t for t, v in rf_events(ctx, "rf", t2) if v == 0]
            send0 = [t for t, v in rf_events(ctx, "send", t2) if v == 0]
            tr0 = [t for t, v in rf_events(ctx, "tr", t2) if v == 0]
            ctx.check("at the PTT release: RF off, then SEND released, then the T/R relay back",
                      bool(off and send0 and tr0) and off[0] <= send0[0] <= tr0[0], f"rf 0 {off}, send 0 {send0}, tr 0 {tr0}")
        finally:
            o.set(ptt=False, cwx=0)
            o.idle(0.1)
            ctx.fixture("rf.log", action="stop")
            h.stop()
    # an RF delay of 20 ms: a CWX edge right after the PTT edge forms no RF until a new edge
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h, rf_delay_ms=20)
        h.mute()
        try:
            t0 = mark(ctx)
            o.h.keepalive(**dict(o.hp, ptt=True))
            o.set(ptt=True, cwx=CWX | DOT)  # the paddle edge right behind the PTT edge: inside settle + RF delay
            o.idle(0.25)
            ctx.eq("RF delay 20 ms: a paddle edge before settle and delay forms no RF while held",
                   [v for _, v in rf_events(ctx, "rf", t0)], [])
            o.set(cwx=0)
            o.idle(0.1)
            t1 = mark(ctx)
            o.set(cwx=CWX | DOT)
            o.idle(0.1)
            ctx.check("a new edge forms RF", 1 in [v for _, v in rf_events(ctx, "rf", t1)], f"{rf_events(ctx, 'rf', t1)}")
        finally:
            o.set(ptt=False, cwx=0)
            o.idle(0.1)
            ctx.fixture("rf.log", action="stop")
            h.stop()
    ctx.part("KEY closures (formed RF, a closure held at the PTT edge): the KEY pin (hw.input); the trailing ramp: not "
             "in rf.log")


@test("T-B10-35", whole=True)
@on_route
def t_b10_35(ctx: Ctx):
    """Break-in clear, armed, no PTT: KEY closures and CWX paddle edges form no RF, key nothing and are reported in
    status byte 4; a PTT 0->1 edge after them sends no element; with CW not selected, a CWX paddle edge inside a PTT
    transmission forms no RF, is not latched, and the DUC I&Q is transmitted (B10.5b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_rfpath import mark
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h)
        try:
            t0 = mark(ctx)
            for _ in range(3):
                o.set(cwx=CWX | DOT)
                o.idle(0.05)
                o.set(cwx=0)
                o.idle(0.05)
            ctx.eq("no PTT: CWX edges key nothing", (tx_state(h) or 0) & 1, 0)
            ctx.eq("and form no RF", [v for _, v in rf_events(ctx, "rf", t0)], [])
            o.set(ptt=True)
            o.idle(0.2)
            ctx.eq("a PTT edge after them keys (source 1)", ((tx_state(h) or 0) & 1), 1)
            ctx.eq("and sends no element (no RF)", [v for _, v in rf_events(ctx, "rf", t0)], [])
        finally:
            o.set(ptt=False, cwx=0)
            o.idle(0.1)
            ctx.fixture("rf.log", action="stop")
            h.stop()
    fifo = model_fifo(ctx)
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h, cw_select=False)
        h.mute()
        try:
            with Load(h, 0.5):
                o.set(ptt=True)
                o.idle(0.2)
                s0 = (ctx.fixture("duc.fifo") or {}).get("sent") if fifo else None
                t0 = mark(ctx)
                o.set(cwx=CWX | DOT)
                o.idle(0.1)
                o.set(cwx=0)
                o.idle(0.1)
                s1 = (ctx.fixture("duc.fifo") or {}).get("sent") if fifo else None
                rf = rf_events(ctx, "rf", t0)
                ctx.check("CW not selected: a CWX edge inside the PTT transmission forms no RF of its own (RF stays on)",
                          not [v for _, v in rf if v == 0], f"{rf}")
                ctx.eq("the transmission stays source 1", (tx_state(h) or 0) >> 8 & 0xF, 1)
                if fifo:
                    ctx.check("and the DUC I&Q is transmitted (duc.fifo sent grows)", None not in (s0, s1) and s1 > s0,
                              f"{s0} -> {s1}")
                else:
                    ctx.part("'and the DUC I&Q is transmitted': duc.fifo (reference model)")
                o.set(ptt=False)
                o.idle(0.1)
                t1 = mark(ctx)
                o.set(ptt=True)
                o.idle(0.15)
                ctx.eq("not latched: a later key sends no element of it (source 1)", (tx_state(h) or 0) >> 8 & 0xF, 1)
        finally:
            o.set(ptt=False, cwx=0)
            o.idle(0.1)
            ctx.fixture("rf.log", action="stop")
            h.stop()
    ctx.part("KEY closures and their report in status byte 4 (HIS-17): the KEY pin (hw.input)")


@test("T-B10-39")
@on_route
def t_b10_39(ctx: Ctx):
    """With break-in clear, CW selected and t_settle 20 ms (reference model): a CWX paddle bit raised during the settle
    and held, then the other paddle bit raised while the first is still held, forms no RF; after both bits at 0 and a
    new rise it forms RF; with CW not selected, a CWX paddle edge in the PTT transmission forms no RF and is not latched
    (B10.5b items 2.2, 2.3; 0022 §88 item 3). On the measurement-build route (spec m4-test-needs section 6) t_settle
    is the measurement build's own, a provisional value: the model's simulated 20 ms."""
    from .t_m3_faults import wait_radio  # the windows in radio time (fw-m3, 14 Dec, ek32: host time ran at 0.6)
    from .t_m3_rfpath import mark
    if ctx.__dict__.get("_flag_route"):
        ctx.notes.append("on the measurement build's provisional t_settle (the model's simulated 20 ms), not P-RF-2's "
                         "measured value")
    from .t_cw import NO_ELEMENTS, cw_log_on, no_element_output
    with Host(ctx.net) as h:
        if no_element_output(ctx, h):  # fw-m3, 15 Dec (ek35): CWX elements form no RF on this build
            raise Skip(NO_ELEMENTS)
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h)
        h.mute()
        try:
            t0 = mark(ctx)
            o.set(ptt=True, cwx=CWX | DOT)  # the dot bit raised with the PTT edge: inside the 20 ms settle
            wait_radio(o, 0.1)
            o.set(cwx=CWX | DOT | DASH)  # the other bit while the first is still held
            wait_radio(o, 0.15)
            ctx.eq("a bit raised in the settle and held, then the other: no RF", [v for _, v in element_events(ctx, t0)], [])
            o.set(cwx=0)
            wait_radio(o, 0.1)
            t1 = mark(ctx)
            o.set(cwx=CWX | DOT)
            wait_radio(o, 0.1)
            ctx.check("both bits at 0, then a new rise: RF", 1 in [v for _, v in element_events(ctx, t1)],
                      f"{element_events(ctx, t1)}")
        finally:
            o.set(ptt=False, cwx=0)
            wait_radio(o, 0.1)
            ctx.fixture("rf.log", action="stop")
            if cw_log_on(ctx):
                ctx.fixture("cw.log", action="stop")
            h.stop()
    from .t_atu import tx_state
    from .t_m3_caps import Load
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h, cw_select=False)
        h.mute()
        try:
            with Load(h, 0.5):
                o.set(ptt=True)
                wait_radio(o, 0.2)
                t0 = mark(ctx)
                o.set(cwx=CWX | DOT)
                wait_radio(o, 0.1)
                o.set(cwx=0)
                wait_radio(o, 0.1)
                ctx.eq("CW not selected: a CWX edge in the PTT transmission forms no RF of its own (no rf 0/1 change)",
                       element_events(ctx, t0), [])
                ctx.eq("and the transmission stays source 1 (not latched into a keyer)", (tx_state(h) or 0) >> 8 & 0xF, 1)
        finally:
            o.set(ptt=False, cwx=0)
            wait_radio(o, 0.1)
            ctx.fixture("rf.log", action="stop")
            if cw_log_on(ctx):
                ctx.fixture("cw.log", action="stop")
            h.stop()


TX_TIME_RUN_S = 10.6  # T-B10-40: radio s held keyed by PTT (the 10 s limit and a margin)


@test("T-B10-40")
@on_route
def t_b10_40(ctx: Ctx):
    """With break-in clear, CW selected and no element, a PTT bit held by High Priority packets every 50 ms with no DUC
    I&Q is not unkeyed by the underrun check and is unkeyed by the maximum continuous TX time (set stricter, 10 s),
    counted from the key of A3.1a, not from the end of the RF delay (B10.5, A3.4d; 0022 §88 items 2, 4)."""
    import time as _t
    from .p2 import LIMIT_TX_TIME
    from .t_atu import tx_state
    with Host(ctx.net) as h:
        o = cw_ptt_owner(ctx, h, rf_delay_ms=20)
        h.mute()
        try:
            ctx.eq("LIMIT_TX_TIME 10 s", value(h.write([(LIMIT_TX_TIME, 10_000)]), LIMIT_TX_TIME), 10_000)
            hp = dict(o.hp, ptt=True)
            # radio time (fw-m3, 14 Dec, ek32: the limit counts radio time, and 10.6 s of host time were 6.74 s of
            # the emulator's): the clock read every 4th packet, a host cap where it stands still
            clock = RadioClock(ctx)
            r0, w0, mid, k, el = clock.now(), _t.monotonic(), None, 0, 0.0
            while el < TX_TIME_RUN_S and _t.monotonic() - w0 < TX_TIME_RUN_S * 8:
                h.keepalive(**hp)  # every 50 ms (host): more often in radio time on a slower emulator
                h.recv(0.05)
                k += 1
                if k % 4 == 0:
                    el = clock.now() - r0
                    if mid is None and el > 1.0:
                        mid = tx_state(h)
            ctx.eq("1 s in, no DUC I&Q: still keyed (no underrun unkey)", (mid or 0) & 1, 1)
            ctx.eq("10.6 s: unkeyed, reason 4, limit id 7 (TX time)", unkey_word(tx_state(h)), (0, 4, TX_TIME_ID))
            ev = rf_events(ctx, "key")
            on = next((t for t, v in ev if v == 1), None)
            off = next((t for t, v in ev if v == 0 and on is not None and t > on), None)
            from .t_reset_rf import rf_off_guard_us
            g = rf_off_guard_us(ctx)  # fw-m3, 15 Dec (ek35): key 0 is RF gone, t_rf_off after RF off, on emu-keys
            d = None if None in (on, off) else off - on - g
            ctx.check("counted from the key (rf.log key 1 to RF off" + (f", key 0 less t_rf_off {g / 1000:g} ms" if g
                      else ", key 0") + ": 10 s, not 10 s + settle + RF delay)",
                      d is not None and 10_000_000 - 2_000 <= d <= 10_000_000 + 2_000, f"{d / 1000 if d else None} ms")
        finally:
            o.set(ptt=False)
            o.idle(0.1)
            ctx.fixture("rf.log", action="stop")
            h.stop()


def send_changes(ctx, t0: float) -> list[tuple[int, int]]:
    """SEND's changes from t0 on, (t_us, 0 or 1): rf.log's send events where it offers them; else (the emulator) from
    hw.trace, SEND as spec 8686ac46 takes it until P-SYS-8: 1 when any of PC7, PF6, PH11 leaves RX, 0 when all three
    are back (trace.send_line_changes), not chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85), ordered with
    the relays (A3.9a)."""
    from .t_m3_rfpath import rf_offers
    if rf_offers(ctx, "send"):
        return rf_events(ctx, "send", t0)
    from .trace import load, send_line_changes
    return send_line_changes(load(ctx.trace_file), int(t0))


def rf_on_times(ctx, t0: float) -> list[int]:
    """RF on from t0: rf.log's rf 1 where it offers rf, else its key 1 (the emulator: the key-on at RF enabled)."""
    from .t_m3_rfpath import rf_offers
    kind = "rf" if rf_offers(ctx, "rf") else "key"
    return [t for t, v in rf_events(ctx, kind, t0) if v == 1]


TEST_DRIVE = 255  # High Priority byte 345 for T-B10-13's keys (as t_cw.CW_DRIVE): the drive in force is min(this, the caps)


@test("T-B10-13", whole=True)
@item4_after("T-B10-13")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
@on_route
def t_b10_13(ctx: Ctx):
    """SEND is asserted only while armed and keyed, before RF, and released on every drop event, standby and fault;
    the bias and chain A outputs of Table A3-6b leave their safe levels only while keyed (0088, proposed). On the model
    from rf.log: not armed no SEND; at the key SEND before RF; released at a disarm, a session end and a standby."""
    from .t_m3_rfpath import mark, rf_offers
    from .t_tx_locked import watchdog_out
    ctx.need("rf.log")
    if not rf_offers(ctx, "send") and not ctx.trace_file:  # an empty list of SEND events would pass 'no SEND'
        ctx.part("SEND asserted only while armed and keyed, before RF, and released at a disarm, a session end and a "
                 "standby: this rf.log has no send event and there is no hw.trace to read SEND from")
        ctx.part("SEND released at a fault entry: judged with the faults of A3.5 (T-A3-21 and the M3 fault tests)")
        ctx.part("the bias and chain A outputs only while keyed (0088): hw.trace pa_dac on the emulator (T-A3-61)")
        return
    send_events = lambda t0: send_changes(ctx, t0)  # noqa: E731 - rf.log's send, else hw.trace's (emulator)
    if not rf_offers(ctx, "send"):
        ctx.notes.append("T-B10-13: SEND read from hw.trace (PC7, PF6, PH11 until P-SYS-8, spec 8686ac46; as T-A3-81 "
                         "reads it on the emulator), RF on from rf.log's " +
                         ("rf" if rf_offers(ctx, "rf") else "key") + " events")
    with Host(ctx.net) as h:
        o = unarmed_owner(ctx, h)
        o.hp["drive"] = TEST_DRIVE  # a drive that keys RF where armed, so "no SEND" is not a zero drive's
        ctx.fixture("rf.log", action="start")
        try:
            t0 = mark(ctx)
            o.set(ptt=True)
            o.idle(0.15)
            sv = send_events(t0)
            ctx.check("not armed, PTT: no SEND", 1 not in [v for _, v in sv], f"{sv[:4]}")
            o.set(ptt=False)
            o.idle(0.05)
        finally:
            ctx.fixture("rf.log", action="stop")
            h.stop()
    for how in ("disarm", "session end", "standby"):
        with Host(ctx.net) as h:
            # a non-zero drive (count of dedd9601, emu: rf.log's rf 1 needs the key and a non-zero PA drive word; with
            # High Priority byte 345 at 0 the image wrote drive 0, rightly, and no RF came)
            o = armed_owner(ctx, h, drive=TEST_DRIVE)
            ctx.fixture("rf.log", action="start")
            try:
                t0 = mark(ctx)
                o.set(ptt=True)
                o.idle(0.15)
                s1 = [t for t, v in send_events(t0) if v == 1]
                r1 = rf_on_times(ctx, t0)
                ctx.check(f"{how}: SEND asserted at the key, before RF", bool(s1 and r1) and s1[0] <= r1[0],
                          f"send 1 {s1}, rf 1 {r1}")
                t1 = mark(ctx)
                if how == "disarm":
                    arm(h, 0)
                    o.idle(0.15)
                elif how == "session end":
                    h.stop(settle=0)
                    radio_wait(ctx, 0.15)
                else:
                    h.mute()
                    watchdog_out(ctx)  # no packet for the P2 watchdog's 1 s: standby
                sv = send_events(t1)
                ctx.check(f"{how}: SEND released", 0 in [v for _, v in sv], f"{sv[:4]}")
            finally:
                ctx.fixture("rf.log", action="stop")
                h.stop()
    ctx.part("SEND released at a fault entry: judged with the faults of A3.5 (T-A3-21 and the M3 fault tests)")
    ctx.part("the bias and chain A outputs only while keyed (0088): hw.trace pa_dac on the emulator (T-A3-61)")
