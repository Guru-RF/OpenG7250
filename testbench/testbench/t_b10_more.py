"""B10 tests that spec's M3 evidence (0092 item 1) lists without a body: T-B10-01, T-B10-16, T-B10-18; and the M4
(transmit) bodies of the T-B10 rows whose target is the radio, on the model first (TX unlocked), in batches.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import struct

from .core import Ctx, Skip, radio_wait, test
from .p2 import (ARM_MAGIC, ATU_TUNE, PORT_DUC, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE, Host, duc_specific,
                 need_token, value, write_status)
from .t_atu import read
from .t_cw import CWX, DOT
from .t_tx_locked import session

KEYED_TIMEOUT = 0x0205  # Table B8-2, ms
TX_NOT_IMPLEMENTED_ARM = 11  # TX_ARM_STATE [15:8] (Table B8-3)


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
        try:
            o.write([(KEYED_TIMEOUT, 200)])
            o.set(ptt=True)
            o.idle(0.1)
            radio_wait(ctx, 0.4)  # no High Priority packet
            ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
            ages = [e["value"] for e in ev if e["kind"] == "keyed_timeout"]
            ctx.check("KEYED_TIMEOUT 200: unkeyed between 200 and 210 ms after the last High Priority packet",
                      bool(ages) and 200_000 <= ages[0] <= 210_000, f"age {ages[0] / 1000 if ages else None} ms")
        finally:
            ctx.fixture("rf.log", action="stop")
            o.hp = dict(o.hp, ptt=False)
            h.keepalive(**o.hp)
            h.stop()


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
    item 3), and nothing keys while it stays 1; the race in which the PTT packet crosses the confirmation (P2 does not
    order the two) is named a part."""
    from .t_atu import tx_state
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
    ctx.part("a PTT bit that crosses the arm confirmation (P2 does not order memory-mapped and High Priority packets): "
             "the model handles them in order, so that race needs the radio")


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


def armed_owner(ctx, h, mode_class: int = 1, **hp):
    from .t_m3_atu import Owner
    from .t_atu import F_TX
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX, **hp)
    o.setup(mode_class)
    return o


def arm_state(h: Host):
    st = read(h, TX_ARM_STATE)
    return None if st is None else st & 0xF


@test("T-B10-07")
def t_b10_07(ctx: Ctx):
    """While keyed, no High Priority packet for 500 ms (or the written shorter value) unkeys and keeps the arm. Timed
    from rf.log where the model gives it: the unkey (key 0) comes the timeout after the last High Priority packet,
    within the keepalive period and a tick; elsewhere judged by TX_STATE before and after."""
    from .t_atu import tx_state
    from .t_m3_atu import HP_EVERY_S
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
                h.keepalive(**o.hp)  # the last High Priority packet
                t_last = mark(ctx) if timed else None
                radio_wait(ctx, kt / 1000 + 0.2)  # no High Priority packet (the I&Q feed goes on)
                ctx.eq(f"{label}: unkeyed, reason 2 (keyed timeout)", (unkey_word(tx_state(h)) or (None,))[:2], (0, 2))
                ctx.eq(f"{label}: the arm kept", arm_state(h), 1)
                if timed:
                    ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
                    off = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 0), None)
                    lo, hi = kt * 1000 - HP_EVERY_S * 1e6 - 2_000, kt * 1000 + 2_000
                    ctx.check(f"{label}: the unkey {kt} ms after the last High Priority packet (rf.log; within the "
                              "keepalive period and a tick)", off is not None and lo <= off - t_last <= hi,
                              f"{(off - t_last) / 1000 if off is not None else None} ms after the last packet")
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    if not timed:
        ctx.part("the unkey's time after the last High Priority packet: rf.log (reference model)")


@test("T-B10-09")
def t_b10_09(ctx: Ctx):
    """Continuous TX for 5 min (or the stricter value) unkeys and keeps the arm. Judged with the stricter value
    LIMIT_TX_TIME = 1000 ms (Table B8-2), which the row allows."""
    from .p2 import LIMIT_TX_TIME
    from .t_atu import tx_state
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
def t_b10_25(ctx: Ctx):
    """General byte 58 bit [0] cleared while keyed unkeys with TX_STATE reason 7, arm kept; setting it again does not
    key without a new 0->1 edge."""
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
def t_b10_27(ctx: Ctx):
    """A TX_MODE_CLASS write with another value while keyed unkeys first with TX_STATE reason 10, arm kept, and then
    applies; a write of the value in force while keyed changes nothing."""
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


def underrun_us(ctx) -> int:
    """The underrun time (B10.5; P-TIM-2 pending): the model's simulated 75 ms, or params underrun_ms."""
    return int(ctx.params.get("underrun_ms", 75)) * 1000


@test("T-B10-32", whole=True)
def t_b10_32(ctx: Ctx):
    """With TX source PTT, CW select clear and no DUC I&Q at the key, the radio unkeys with TX_STATE reason 3 between
    the underrun time and the underrun time + 10 ms after the key; a host that sends its first DUC I&Q packet 1.25 ms
    after the PTT edge is not cut; while the FIFO is empty the DUC gets zero samples (reference model); the underrun
    time is at least t_rf_off + t_settle + 1.25 ms and at most KEYED_TIMEOUT (B10.5)."""
    ctx.need("rf.log")
    from .t_atu import tx_state
    from .t_m3_caps import Load
    from .t_m3_rfpath import t_rf_off_us, t_settle_us
    u = underrun_us(ctx)
    ctx.check("the underrun time at least t_rf_off + t_settle + 1.25 ms and at most KEYED_TIMEOUT (500 ms)",
              t_rf_off_us(ctx) + t_settle_us(ctx) + 1250 <= u <= 500_000,
              f"underrun {u / 1000} ms, t_rf_off {t_rf_off_us(ctx) / 1000} ms, t_settle {t_settle_us(ctx) / 1000} ms")
    with Host(ctx.net) as h:
        h.mute()  # no DUC I&Q at all
        o = armed_owner(ctx, h)
        try:
            ctx.fixture("rf.log", action="start")
            o.set(ptt=True)
            o.idle(0.25)
            ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
            on = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 1), None)
            off = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 0 and on is not None
                        and e["t_us"] > on), None)
            ctx.eq("no DUC I&Q: unkeyed, reason 3 (TX IQ underrun)", (unkey_word(tx_state(h)) or (None,))[:2], (0, 3))
            ctx.check("the unkey between the underrun time and the underrun time + 10 ms after the key",
                      None not in (on, off) and u <= off - on <= u + 10_000,
                      f"{(off - on) / 1000 if None not in (on, off) else None} ms after the key (underrun {u / 1000} ms)")
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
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
    ctx.part("the DUC gets zero samples while the FIFO is empty: the model's duc.fifo counts samples, not their values")
