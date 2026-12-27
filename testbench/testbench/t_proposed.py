"""The rows decisions 0084 to 0110 added (proposed on branch tb/proposed, accepted by ON8ST on 5 Dec 2026, spec
bc0335a): spec text now, judged on every target (core.ACCEPTED). need_proposed and proposed stay for a decision still
proposed: such a row runs only where the endpoint lists it (emulator.proposed, model.proposed).

Batch 1: 0107 (T-A3-68, T-B8-13) and 0091 (T-B8-14).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import re

from .core import Ctx, Skip, test
from .p2 import ARM_MAGIC, TX_ARM, TX_ARM_STATE, Host, need_token, value
from .t_atu import read, tx_state
from .t_m3_atu import CLASS_SSB, Owner
from .t_m3_faults import NORMAL, fresh, leave, on_emulator, sensor_settle, sensors, temp_settle, wait_radio
from .t_tx_locked import session
from .t_b10_more import on_route  # the measurement-build route (spec m4-test-needs section 6)

TRIP_COUNT, LIMIT_STATUS, LIMIT_INHIBIT = 0x0214, 0x0220, 0x0221
PA_TEMP_ID, SUPPLY_ID = 3, 5  # Table B8-3 limit ids
INHIBITED_ARM = 5  # TX_ARM_STATE [15:8]
T1, T3, T4, HYST = 50_000, 70_000, 80_000, 5_000  # the model's simulated thresholds (m degC)
T3_EMU_ABOVE = 5_000  # T-B8-13 on the emulator: the raw word at T3 + 5 degC (below T4), the filtered value crossing T3


def proposed(ctx, sw: str) -> bool:
    from .core import proposed_list
    return sw in proposed_list(ctx.endpoint)


def measurement_build(ctx) -> bool:
    """0105 (accepted 5 Dec 2026): only a measurement build has SET_MEASUREMENT_FLAG; a release build answers it with
    16. Which one the target is, its endpoint says: "measurement_build": true in its emulator or model block, or 0105
    in that block's own list (the reference model's measurement mode). Not core.ACCEPTED: a release build follows
    0105 too, by refusing the flag."""
    for block in ("emulator", "model"):
        b = ctx.endpoint.get(block) or {}
        if b.get("measurement_build") is True or "0105" in (b.get("proposed") or []):
            return True
    return False


def need_proposed(ctx, sw: str):
    if not proposed(ctx, sw):
        raise Skip(f"proposed {sw[:4]} ({sw}) not followed here: needs a reference model started with --proposed {sw}")


def regs(o: Owner) -> dict:
    return {n: read(o.h, a) for n, a in (("trips", TRIP_COUNT), ("status", LIMIT_STATUS), ("inhibit", LIMIT_INHIBIT))}


def bit(v, n) -> int | None:
    return None if v is None else v >> n & 1


def owner(ctx, h, arm=True) -> Owner:
    o = Owner(ctx, h)
    o.setup(CLASS_SSB, arm=arm)
    return o


@test("T-A3-68", own_boot=True)
def t_a3_68(ctx: Ctx):
    """T3 crossed while unkeyed sets LIMIT_INHIBIT bit 3 and leaves TRIP_COUNT unchanged; T4 while unkeyed raises it
    by 1; one sample from below T3 to at or above T4 while keyed raises it by 1 and sets the tripped bit once; at a
    start at 11.0 V supply (under the range, above the lower UNKEY value) no inhibit is set (0107)."""
    from .t_m3_faults import NORMAL_MC, PaFilter
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            f = PaFilter(ctx, NORMAL_MC)  # T1-T4 act on the filtered temperature (Table A3-2; P-SEN-4)
            r0 = regs(o)
            sensors(ctx, pa_temp_mc=T3 + 2_000)
            f.wait(o, T3 + 2_000, T3)
            r = regs(o)
            ctx.eq("T3 crossed unkeyed: LIMIT_INHIBIT bit 3, TRIP_COUNT unchanged",
                   (bit(r["inhibit"], PA_TEMP_ID), r["trips"]), (1, r0["trips"]))
            sensors(ctx, pa_temp_mc=T4 + 2_000)
            f.wait(o, T4 + 2_000, T4)
            ctx.eq("T4 unkeyed: TRIP_COUNT + 1 (the fault entry)", regs(o)["trips"], (r0["trips"] or 0) + 1)
            h.stop()
        from .t_m3_faults import filter_tau_s
        if filter_tau_s(ctx) > 0:
            # fw-m3, 15 Dec (ek35): with P-SEN-4 filtering a step crosses T3 first (UNKEY, +1) and T4 later, unkeyed
            # (FAULT, +1): "one sample below T3 to above T4 while keyed" is a case of a build without the filter
            ctx.part("one sample below T3 to above T4 while keyed (TRIP_COUNT + 1): the PA temperature is filtered "
                     "here (P-SEN-4), so T3 is crossed keyed before T4; the reference model only")
        else:
            fresh(ctx)
            with Host(ctx.net) as h:
                o = owner(ctx, h)
                o.set(ptt=True)
                o.idle(0.1)
                ctx.eq("keyed before the sample", (tx_state(h) or 0) & 1, 1)
                r0 = regs(o)
                sensors(ctx, pa_temp_mc=T4 + 2_000)  # one sample from 25 degC to above T4
                o.idle(0.05)
                r = regs(o)
                ctx.eq("one sample below T3 to above T4 while keyed: TRIP_COUNT + 1, the tripped bit set",
                       (r["trips"], bit(r["status"], 16 + PA_TEMP_ID)), ((r0["trips"] or 0) + 1, 1))
                o.set(ptt=False)
                h.stop()
        sensors(ctx, **dict(NORMAL, supply_mv=11_000))
        ctx.fixture("power.cycle")
        from .p2 import wait_reachable
        wait_reachable(ctx, "a start at 11.0 V", 40)
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            o.idle(0.1)
            ctx.eq("a start at 11.0 V supply: no inhibit (LIMIT_INHIBIT bit 5)", bit(regs(o)["inhibit"], SUPPLY_ID), 0)
            h.stop()
    finally:
        leave(ctx)


@test("T-B8-13", own_boot=True, whole=True)
def t_b8_13(ctx: Ctx):
    """LIMIT_INHIBIT bit 3 is set while the PA temperature is at or above T3 and bit 5 during supply over-voltage,
    each cleared when its inhibit lifts; TX_STATE bit 5 equals the OR of the bits. With 0107: WARN lifts only below
    T1 minus the hysteresis; after a RESTART at a temperature at or above T3 minus the hysteresis an arm gets
    INHIBITED."""
    ctx.need("sensor.set")
    fresh(ctx)
    emu = on_emulator(ctx)
    from .t_b10_more import emu_limit
    from .t_m3_faults import filter_tau_s
    emu_limit(ctx, f"sensors as raw words through tb's simulated set; the PA temperature filtered by the image (P-SEN-4, "
                   f"time constant {filter_tau_s(ctx):g} s): each temperature step held up to 5 time constants of radio "
                   f"time, so 'at T3' is the filtered value crossing T3 under a raw word {T3_EMU_ABOVE // 1000} degC "
                   "above it, below T4")
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)

            def state():
                r, ts = regs(o), tx_state(h)
                return bit(r["inhibit"], PA_TEMP_ID), bit(r["inhibit"], SUPPLY_ID), bit(ts, 5), r

            # the emulator: the raw word above T3 (below T4), the filtered value crossing T3; the model: T3 itself
            temp_settle(ctx, o, T3 + T3_EMU_ABOVE if emu else T3, until=lambda: state()[0] == 1)
            ctx.eq("at T3: bit 3 set, TX_STATE bit 5 the OR", state()[:3], (1, 0, 1))
            temp_settle(ctx, o, T3 - HYST - 1_000, until=lambda: state()[0] == 0)
            ctx.eq("below T3 minus the hysteresis: bit 3 cleared, TX_STATE bit 5 0", state()[:3], (0, 0, 0))
            sensors(ctx, supply_mv=16_500)
            sensor_settle(ctx, o)
            ctx.eq("supply over-voltage: bit 5 set, TX_STATE bit 5 the OR", state()[:3], (0, 1, 1))
            sensors(ctx, supply_mv=13_800)
            wait_radio(o, 2.3)  # with keepalives (the P2 watchdog would end the session)
            ctx.eq("2 s inside the range: bit 5 cleared", state()[:3], (0, 0, 0))
            temp_settle(ctx, o, T1 + 1_000)  # the emulator: held 5 time constants, the filtered value at T1 + 1
            temp_settle(ctx, o, T1 - HYST + 1_000)  # below T1, inside the hysteresis
            warn_kept = bit(state()[3]["status"], PA_TEMP_ID)
            temp_settle(ctx, o, T1 - HYST - 1_000)
            ctx.eq("0107: WARN kept below T1 inside the hysteresis, lifted below T1 minus it",
                   (warn_kept, bit(state()[3]["status"], PA_TEMP_ID)), (1, 0))
            h.stop()
        from .t_update import secret, updating
        try:
            s = secret(ctx)
        except Skip as e:
            ctx.part(f"0107: the arm after a RESTART at T3 minus the hysteresis: no management secret ({e})")
            return
        sensors(ctx, pa_temp_mc=T3 - HYST + 1_000)
        if emu:  # the filtered value settled at the raw word before the RESTART (P-SEN-4), with a session's keepalives
            with Host(ctx.net) as h:
                o = owner(ctx, h, arm=False)
                temp_settle(ctx, o, T3 - HYST + 1_000)
                h.stop()
        with updating(ctx, s):
            pass  # RESTART at the end
        from .p2 import wait_reachable
        wait_reachable(ctx, "after the RESTART", 40)
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            tok = need_token(ctx, h)
            st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
            ctx.eq("0107: after a RESTART at T3 minus the hysteresis + 1 degC, the arm gets INHIBITED",
                   None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, INHIBITED_ARM))
            h.stop()
    finally:
        leave(ctx)


@test("T-B8-14", own_boot=True, whole=True)
def t_b8_14(ctx: Ctx):
    """An under-voltage UNKEY sets LIMIT_INHIBIT bit 5; a TX request does not key until the supply has been inside
    the range for 2 s; an under-voltage REDUCE sets no inhibit. With 0091: while unkeyed, a supply below the lower
    value sets bit 5, an arm is rejected with INHIBITED and an armed radio shows TX_ARM_STATE state 2, and a supply
    between that value and the range sets nothing (reference model)."""
    ctx.need("sensor.set")
    fresh(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the supply as a raw word through tb's simulated set (UNKEY 10.5 V, REDUCE 11.73 V), each change "
                   f"read after {int(1000 * 0.15)} ms of radio time (a few conversions)")
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            o.set(ptt=True)
            o.idle(0.1)
            sensors(ctx, supply_mv=11_000)  # under the range, above the lower value: REDUCE
            sensor_settle(ctx, o)
            ctx.eq("under-voltage REDUCE while keyed: still keyed, no inhibit", ((tx_state(h) or 0) & 1,
                   bit(regs(o)["inhibit"], SUPPLY_ID)), (1, 0))
            sensors(ctx, supply_mv=10_000)  # below the lower value: UNKEY with inhibit
            sensor_settle(ctx, o)
            ctx.eq("under-voltage UNKEY: unkeyed, LIMIT_INHIBIT bit 5", ((tx_state(h) or 0) & 1,
                   bit(regs(o)["inhibit"], SUPPLY_ID)), (0, 1))
            o.set(ptt=False)
            sensors(ctx, supply_mv=13_800)
            o.idle(1.0)  # inside the range for 1 s
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("a TX request 1 s inside the range does not key", (tx_state(h) or 0) & 1, 0)
            o.set(ptt=False)
            wait_radio(o, 1.4)  # with keepalives
            st = read(h, TX_ARM_STATE)
            if st is not None and st & 0xF != 1:
                tok = need_token(ctx, h)
                o.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3)
                o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("after 2 s inside the range a new edge keys", (tx_state(h) or 0) & 1, 1)
            o.set(ptt=False)
            o.idle(0.1)
            sensors(ctx, supply_mv=10_000)
            sensor_settle(ctx, o)
            st = read(h, TX_ARM_STATE)
            ctx.eq("0091: unkeyed below the lower value: bit 5 set, the armed radio shows state 2",
                   (bit(regs(o)["inhibit"], SUPPLY_ID), None if st is None else st & 0xF), (1, 2))
            h.stop()
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            tok = need_token(ctx, h)
            st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
            ctx.eq("0091: an arm while below the lower value: INHIBITED",
                   None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, INHIBITED_ARM))
            sensors(ctx, supply_mv=13_800)
            wait_radio(o, 2.3)
            sensors(ctx, supply_mv=11_000)  # between the lower value and the range, unkeyed
            sensor_settle(ctx, o)
            ctx.eq("0091: unkeyed between the lower value and the range: nothing set",
                   bit(regs(o)["inhibit"], SUPPLY_ID), 0)
            h.stop()
    finally:
        leave(ctx)


# ---- batch 2: 0108 ------------------------------------------------------------------------------------------------


@test("T-B5-24")  # 0108's row (spec b546580; was T-B5-23)
def t_b5_24(ctx: Ctx):
    """Host A runs with DDC0 at 14.2 MHz and stops with a packet that carries DDC0 7.1 MHz: no RF-path relay moves
    after the stop (the stop's fields are not applied; the RF path follows DDC0 while unkeyed, A3.1b). A restart
    packet with DDC0 at 14.2 MHz then moves no relay either, and DDC0 streams (B5.4; 0108)."""
    from .p2 import PORT_DDC0, PORT_HP, high_priority
    from .t_m3_rfpath import F14, F7, Path, mark
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14, arm=False)
        try:
            t0 = mark(ctx)
            h.send(PORT_HP, high_priority(run=False, ddc0_hz=F7, duc0_hz=F14))  # a stop carrying 7.1 MHz
            h.running = False
            h.recv(0.15)
            ctx.eq("after the stop: no RF-path relay moves (the 14 MHz receive state kept)",
                   [e for e in p.events() if e["t_us"] >= t0 and e["kind"] == "relay"], [])
            t1 = mark(ctx)
            got = []
            for _ in range(6):  # the restart with 14.2 MHz, kept alive with the same state (recv_alive would send the
                h.keepalive(ddc0_hz=F14, duc0_hz=F14)  # builder's default DDC0, 7.1 MHz)
                got += h.recv(0.05, PORT_DDC0)
            ctx.eq("the restart with 14.2 MHz: no relay moves", [e for e in p.events() if e["t_us"] >= t1
                                                                  and e["kind"] == "relay"], [])
            from .p2 import EMU_DDC0, ddc0_offered
            if ddc0_offered(ctx, h):
                ctx.check("DDC0 streams after the restart", len(got) > 0, f"{len(got)} DDC0 packets in 0.3 s")
            else:  # openg7250, 14 Dec (ek32): the emu-keys image offers no DDC0
                ctx.part("DDC0 streams after the restart: " + EMU_DDC0)
        finally:
            p.stop()
            h.stop()


# ---- batch 3: 0084 ------------------------------------------------------------------------------------------------

BAND_14 = 4  # the 14 MHz tx_band entry (Table A3-0, index from 0)


def band_limit(ctx, idx: int, watts: float | None) -> float | None:
    """A C-3 band power limit over management (A1.6 C-3, GET_CONFIG/SET_CONFIG tag 8, before a P2 session: a change
    is refused with 57 while one runs). Tag 8 carries the limit in 0.1 W (Table M-3); `watts` and the old value
    returned are in W (before 12 Dec the raw value was taken as W, so T-A3-64's 5 W was 0.5 W). None when there is no
    management secret."""
    import struct
    from .mgmt import config_tlv, req_retransmit, tlv
    from .t_update import secret, updating
    try:
        s = secret(ctx)
    except Skip as e:
        ctx.__dict__["_no_secret"] = str(e)
        return None
    with updating(ctx, s, restart_at_end=False) as u:
        raw = (req_retransmit(u.c, "GET_CONFIG") or {"payload": b""})["payload"]
        old = None
        i = 0
        while i + 2 <= len(raw):  # tag 8 repeats per band: [band, W hi, W lo]
            t, n = raw[i], raw[i + 1]
            v = raw[i + 2:i + 2 + n]
            if t == 8 and len(v) == 3 and v[0] == idx:
                old = struct.unpack(">H", v[1:])[0] / 10
            i += 2 + n
        if watts is not None:
            r = u.req("SET_CONFIG", config_tlv((8, bytes([idx]) + struct.pack(">H", round(watts * 10)))))
            ctx.eq(f"C-3 band {idx} limit set to {watts:g} W (tag 8: {round(watts * 10)} x 0.1 W): status 0",
                   r["status"] if r else None, 0)
    return old


def closed_14(ctx):
    """The 14 MHz band closed (0 W) for the body; the old value back after it."""
    class _C:
        def __enter__(self):
            self.old = band_limit(ctx, BAND_14, 0)
            if self.old is None:
                raise Skip(f"a C-3 band limit needs the management secret ({ctx.__dict__.get('_no_secret')})")
            return self

        def __exit__(self, *a):
            band_limit(ctx, BAND_14, self.old)
            return False
    return _C()


@test("T-A3-63")
def t_a3_63(ctx: Ctx):
    """With a C-3 power limit of 0 W on 14 MHz, set before the arm: a PTT edge with DUC0 at 14.2 MHz does not key,
    moves no T/R relay, asserts no SEND and sets TX_STATE bit 3; keyed on 7.1 MHz, a DUC0 change to 14.2 MHz unkeys
    with reason 4 and LIMIT_TX_FREQ, arm kept (A3.1a, A3.9; 0084)."""
    from .t_m3_rfpath import F14, F7, Path, mark
    with closed_14(ctx):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, duc=F14)
            try:
                t0 = mark(ctx)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                ts = tx_state(h)
                ctx.eq("PTT edge at 14.2 MHz in the closed band: no key, TX_STATE bit 3",
                       None if ts is None else (ts & 1, ts >> 3 & 1), (0, 1))
                ctx.eq("no T/R relay move, no SEND", (p.at("tr", 1, t0), p.at("send", 1, t0)), (None, None))
                p.o.set(ptt=False)
                p.o.set(duc0_hz=F7)
                p.o.idle(0.1)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                ctx.eq("keyed on 7.1 MHz", (tx_state(h) or 0) & 1, 1)
                p.o.set(duc0_hz=F14)
                p.o.idle(0.05)
                ts, st = tx_state(h), read(h, TX_ARM_STATE)
                ctx.eq("a retune to 14.2 MHz: unkeyed, reason 4, LIMIT_TX_FREQ; arm kept",
                       (None if ts is None else (ts & 1, ts >> 16 & 0xFF, ts >> 24), None if st is None else st & 0xF),
                       ((0, 4, 1), 1))
            finally:
                p.o.set(ptt=False)
                p.o.idle(0.06)
                p.stop()
                h.stop()


@test("T-B10-12", whole=True)
@on_route
def t_b10_12(ctx: Ctx):
    """A TX request with DUC0 outside the transmit ranges, or in a band whose limit in force is 0 W, does not key
    (0084). Outside the ranges both ways: set before the arm, and retuned to 15 MHz after it (the case of the body
    this one replaced, t_b10_more's, gate 319 N1)."""
    from .t_b10_more import emu_limit
    from .t_m3_rfpath import F14, F_OUT
    emu_limit(ctx, "the 0 W band set by a C-3 band limit through the emulator's management secret")

    def no_key(label, duc, retune=None):
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=duc)
            o.setup(CLASS_SSB)
            if retune:
                o.set(duc0_hz=retune)
                o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ts = tx_state(h)
            ctx.eq(f"{label}: no key, TX_STATE bit 3", None if ts is None else (ts & 1, ts >> 3 & 1), (0, 1))
            o.set(ptt=False)
            o.idle(0.05)
            h.stop()
    no_key("DUC0 at 13.0 MHz, outside every range", F_OUT)
    no_key("DUC0 retuned after the arm to 15 MHz (between 14.35 and 18.068 MHz), outside every range", F14,
           retune=15_000_000)
    with closed_14(ctx):
        no_key("0084: DUC0 at 14.2 MHz in a band at 0 W", F14)


@test("T-B8-16", own_boot=True, whole=True)
def t_b8_16(ctx: Ctx):
    """ATU_TUNE = 1 while armed and unkeyed but inhibited, or with DUC0 outside the ranges or in a band at 0 W (0084),
    is rejected with NOT_KEYABLE and does not start later; in fault (the arm dropped at the fault entry, A3.5) it is
    rejected with NOT_ARMED and does not start later (gate 319 N1: the in-fault case of the body this one replaced,
    t_radio_bodies 5deac2f8: a fault entry while armed, PA above T4)."""
    from .t_atu import ATU_TUNE, atu_state
    from .t_m3_atu import CLASS_CW, rejected
    from .t_m3_faults import NORMAL_MC, PaFilter
    from .t_m3_rfpath import F14, F_OUT
    ctx.need("sensor.set")

    def refused(label, duc=F14, before=None, after=None, want="NOT_KEYABLE"):
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=duc)
            o.setup(CLASS_CW)
            if before:
                before(o)
            ans = o.write([(ATU_TUNE, 1)])
            ctx.check(f"{label}: ATU_TUNE = 1 rejected with {want}", rejected(ans, want), f"{ans}")
            if after:
                after(o)
            o.idle(0.3)
            ctx.eq(f"{label}: no cycle starts later (ATU_STATE not 2, unkeyed)",
                   (atu_state(h) == 2, (tx_state(h) or 0) & 1), (False, 0))
            h.stop()
    fresh(ctx)
    emu = on_emulator(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, "sensors as raw words through tb's simulated set; the PA temperature filtered by the image (P-SEN-4): "
                   f"inhibited by a raw word {T3_EMU_ABOVE // 1000} degC above T3 held until LIMIT_INHIBIT bit 3 sets, "
                   "and held at normal until it clears before the next case; the 0 W band by a C-3 band limit")

    def inhibit(o):
        if emu:  # the filtered value crossing T3 (below T4), awaited in radio time
            temp_settle(ctx, o, T3 + T3_EMU_ABOVE, until=lambda: bit(regs(o)["inhibit"], PA_TEMP_ID) == 1)
        else:
            sensors(ctx, pa_temp_mc=T3 + 1_000)
            o.idle(0.05)

    def uninhibit(o):
        if emu:  # back below T3 minus the hysteresis, so the next case is not refused for the inhibit
            temp_settle(ctx, o, NORMAL["pa_temp_mc"], until=lambda: bit(regs(o)["inhibit"], PA_TEMP_ID) == 0)
        else:
            sensors(ctx, pa_temp_mc=NORMAL["pa_temp_mc"])
    with Host(ctx.net) as h:  # spec f16be97d: no P-ATU-1 in the build, NOT_CALIBRATED comes first
        Owner(ctx, h).setup(CLASS_CW)
        from .t_m3_atu import uncalibrated
        done = uncalibrated(ctx, h, "T-B8-16", "NOT_KEYABLE when inhibited, out of the ranges or in a 0 W band; "
                                               "NOT_ARMED in fault")
        h.stop()
    if done:
        leave(ctx)
        return
    try:
        refused("DUC0 outside the ranges", duc=F_OUT, after=lambda o: o.set(duc0_hz=F14))
        refused("inhibited (PA at or above T3)", before=inhibit, after=uninhibit)
        with closed_14(ctx):
            refused("0084: DUC0 in a band at 0 W")

        def fault_entry(o):  # armed, then the PA above T4: the fault entry drops the arm (A3.5; Table A3-1)
            sensors(ctx, pa_temp_mc=T4 + 2_000)
            PaFilter(ctx, NORMAL_MC).wait(o, T4 + 2_000, T4)  # T4 acts on the filtered value (P-SEN-4)
        # last: the fault stays until leave's power cycle
        refused("in fault (the arm dropped at the fault entry)", before=fault_entry, want="NOT_ARMED",
                after=lambda o: sensors(ctx, pa_temp_mc=NORMAL["pa_temp_mc"]))
    finally:
        leave(ctx)


# ---- batch 4: 0089, 0090 ------------------------------------------------------------------------------------------

SENSOR_IMPLAUSIBLE, SELFTEST_FAILED = 9, 18  # FAULT_CODE (Table B8-3)


def sen2_detect_s(kind: int, index: int) -> float:
    """The detection time (s) tb's simulated P-SEN-2 gives the sensor (Table P-4, 18 bytes per sensor; 0137)."""
    from .encodings import P4
    v = P4["P-SEN-2"]
    for k in range(v[0]):
        o = 1 + 18 * k
        if (v[o], v[o + 1]) == (kind, index):
            return int.from_bytes(v[o + 10:o + 14], "big") / 1000
    raise Skip(f"tb's simulated P-SEN-2 names no sensor {kind}, {index}")


@test("T-A3-65", own_boot=True)
def t_a3_65(ctx: Ctx):
    """A sensor model missing at start (simulated calibration set) gives FAULT_CODE 9 SENSOR_IMPLAUSIBLE, class 2, at
    start-up; RX goes on; no code 18 is raised (A3.5; 0089). Since 0137 (spec 7182a8db) "missing" is no word read for
    longer than the sensor's P-SEN-2 detection time (the PA temperature's 600 s in tb's simulated P-SEN-2): the radio's
    clock is advanced past it after the start (time.advance), where offered; else a part."""
    from .p2 import PORT_DDC0, wait_reachable
    from .t_m3_faults import FAULT_CLASS, FAULT_CODE
    from .t_mgmt import tx_bit4
    ctx.need("power.cycle")
    with Host(ctx.net) as h:
        if tx_bit4(h) != 1:  # the row's simulated calibration set; RX going on needs P-RX-2 from it (DDC0)
            raise Skip("needs a simulated calibration set (record tx bit 4 = 1): the row runs on the reference model "
                       "with one (0089)")
    fresh(ctx)
    try:
        sensors(ctx, pa_temp_mc=None)  # missing, through the power cycle (hardware outlasts it)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a start with the PA temperature sensor missing", 40)
        detect_s = sen2_detect_s(2, 0)
        if "time.advance" not in ctx.endpoint.get("fixtures", []):
            ctx.part(f"the fault after the PA temperature's detection time ({detect_s:g} s, P-SEN-2; 0137): needs "
                     "time.advance")
            ctx.no_pass = True
            return
        ctx.fixture("time.advance", s=detect_s + 1)  # 'no word read for longer than the detection time'
        with Host(ctx.net) as h:
            h.start()
            got = h.recv_alive(0.4, PORT_DDC0)
            code, cls = read(h, FAULT_CODE), read(h, FAULT_CLASS)
            ctx.eq("at start-up: FAULT_CODE 9 SENSOR_IMPLAUSIBLE, class 2", (code, cls), (SENSOR_IMPLAUSIBLE, 2))
            ctx.check("no code 18 (SELFTEST_FAILED, reserved)", code != SELFTEST_FAILED, f"{code}")
            ctx.check("RX goes on (DDC0 streams in the fault state)", len(got) > 0, f"{len(got)} DDC0 packets in 0.4 s")
            h.stop()
    finally:
        leave(ctx)


@test("T-A3-66", own_boot=True, whole=True)
def t_a3_66(ctx: Ctx):
    """With tx bit 4 = 1 and unarmed, a temperature sensor model that reads out of range gives SENSOR_IMPLAUSIBLE; with
    tx bit 4 = 0 it gives none (Table A3-2; 0090). One model gives one half: an unlocked model (bit 4 = 1) the
    first, a locked one (bit 4 = 0) the second; the half this endpoint cannot give is a part. On the emulator both in
    one run where the image keys: its store is empty at a test's start (bit 4 = 0: the second half), then tb's
    simulated set written (tx_path; on emu-keys bit 4 = 1), the sensors and the fault state fresh again, the first."""
    from .t_mgmt import tx_bit4
    ctx.need("sensor.set")
    fresh(ctx)
    halves = set()
    try:
        with Host(ctx.net) as h:
            bit4 = tx_bit4(h)
        halves.add(a3_66_half(ctx, bit4))
        if ctx.kind == "emulator" and bit4 != 1:
            from .t_emu_a3 import tx_path
            leave(ctx)  # normal sensors, a power cycle: no fault carried into the other half
            with Host(ctx.net) as h:
                if tx_path(ctx, h):
                    halves.add(a3_66_half(ctx, 1))
        if 1 not in halves:
            ctx.part("the other half (tx bit 4 = 1: SENSOR_IMPLAUSIBLE): run on an unlocked model too")
        if 0 not in halves:
            ctx.part("the other half (tx bit 4 = 0: no fault): run on a locked model too")
    finally:
        leave(ctx)


def a3_66_half(ctx, bit4) -> int:
    """T-A3-66's half for record tx bit 4 as read: the PA temperature out of range, unarmed, then FAULT_CODE."""
    from .t_m3_faults import FAULT_CODE
    with Host(ctx.net) as h:
        h.start()
        h.recv(0.1)
        sensors(ctx, pa_temp_mc=200_000)  # outside the sensor's range (the model's simulated -40..150 degC)
        h.keepalive()
        h.recv(0.1)
        code = read(h, FAULT_CODE)
        if bit4 == 1:
            ctx.eq("tx bit 4 = 1, unarmed: SENSOR_IMPLAUSIBLE", code, SENSOR_IMPLAUSIBLE)
        else:
            ctx.eq("tx bit 4 = 0: read, not judged: no fault", code, 0)
        h.stop()
    return 1 if bit4 == 1 else 0


# ---- batch 5: 0099, 0100, 0103 ------------------------------------------------------------------------------------

ATU_MODE, ANT_SELECT, ANT_STATE = 0x0402, 0x0501, 0x0500


def write_answer(h, reg_, v):
    """(the value answered for reg_, the reject reason or None)."""
    from .p2 import write_status
    ans = h.write([(reg_, v)], 0.2)
    rej = [r for a, _, r in write_status(ans) if a == reg_]
    return value(ans, reg_), (rej[0] if rej else None)


def board_held(ctx, pid: str) -> bool | None:
    """A board value of Table P-1 (P-ANT-1, P-RF-4, P-ATU-1 since 0122): under 0094 (b), accepted 5 Dec 2026, the build holds it, not the
    calibration set. The reference model's build holds every board value; an emulator's build says which it holds in
    its endpoint (emulator.board_values); None where that is not given."""
    from .core import is_model
    if is_model(ctx.endpoint):
        if pid == "P-ATU-1":  # 0122: the model's build_patu1 (--build-patu1), default on
            return bool((ctx.endpoint.get("model") or {}).get("build_patu1", True))
        return True
    vals = (ctx.endpoint.get("emulator") or {}).get("board_values")
    return None if vals is None else pid in vals


BOARD_BEFORE = ("needs a build without {pid} (a board value: 0094 (b) puts it in the build); the reference model's "
                "build holds every board value")


def has_param(h, bit_owner: str) -> bool:
    """A unit value (P-ATU-1) in the set: the model's unlocked set holds it; a locked one does not (record tx bit 4)."""
    from .t_mgmt import tx_bit4
    return tx_bit4(h) == 1


@test("T-B8-22", whole=True)
def t_b8_22(ctx: Ctx):
    """Before P-ANT-1, ANT_SELECT = 2 gets READ_ONLY and 0; with a simulated P-ANT-1, ANT_SELECT = 2 gives ANT_STATE
    2; while keyed it gets KEYED; after a stop and a restart by the same host the antenna is kept, after a session by
    another host it is the default (0099). P-ANT-1 is a board value (0094 (b)): "before" is a build without it, a part
    on the reference model (its build holds it); the keyed step needs an arm (record tx bit 4 = 1), a part elsewhere."""
    from .t_mgmt import tx_bit4
    held = board_held(ctx, "P-ANT-1")
    with Host(ctx.net) as h:
        if held is False:
            session(h)
            ctx.eq("before P-ANT-1: ANT_SELECT = 2 gets READ_ONLY and 0", write_answer(h, ANT_SELECT, 2), (0, "READ_ONLY"))
            h.stop()
            ctx.part("with P-ANT-1 (ANT_STATE, KEYED, kept, default): needs a build that holds P-ANT-1")
            return
        if held is None:
            raise Skip("whether this build holds P-ANT-1 (a board value, 0094 (b)) is not in the endpoint "
                       "(emulator.board_values)")
        armed = tx_bit4(h) == 1
        if armed:
            o = owner(ctx, h)
        else:  # no arm: a plain session (Owner.setup blocks where TX is locked); ANT_SELECT needs the owner only
            session(h)
        ctx.eq("ANT_SELECT = 2: answered 2, no reject", write_answer(h, ANT_SELECT, 2), (2, None))
        ctx.eq("ANT_STATE 2", read(h, ANT_STATE), 2)
        if armed:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("keyed: ANT_SELECT = 1 gets KEYED", write_answer(h, ANT_SELECT, 1)[1], "KEYED")
            o.set(ptt=False)
            o.idle(0.1)
        else:
            ctx.part("keyed: ANT_SELECT gets KEYED: needs an arm (record tx bit 4 = 1)")
        h.stop()
        session(h)  # a restart by the same host
        ctx.eq("after a stop and a restart by the same host: antenna 2 kept", read(h, ANT_STATE), 2)
        h.stop()
    with Host(ctx.net, 1) as other:
        session(other)
        ctx.eq("a session by another host: the default antenna (1)", read(other, ANT_STATE), 1)
        other.stop()
    ctx.part("before P-ANT-1 (READ_ONLY): " + BOARD_BEFORE.format(pid="P-ANT-1"))


@test("T-B8-23", whole=True)
def t_b8_23(ctx: Ctx):
    """Before P-ATU-1, ATU_MODE = 1 gets NOT_CALIBRATED; with a simulated P-ATU-1, ATU_MODE 1 and 0 give ATU_STATE 1
    and 0; while keyed KEYED; an ATU_STATE 4 ends at the next in/out change (A3.9b; 0100). P-ATU-1 is a board value
    (0122, accepted 6 Dec 2026): "before" is a build without it (the endpoint's build_patu1 false on the reference
    model, emulator.board_values elsewhere), "with" a build that holds it (on the model a simulated build value); the
    keyed steps need an arm (record tx bit 4 = 1), a part elsewhere, as T-B8-22."""
    from .t_atu import ATU_STATE, ATU_TUNE, atu_state
    from .t_mgmt import SIM_NOTE, tx_bit4
    held = board_held(ctx, "P-ATU-1")
    if held is None:  # no firmware build holds it until HIS-08 is confirmed on the radio (0122 point 4)
        ctx.notes.append("the endpoint does not say whether the build holds P-ATU-1 (emulator.board_values): judged as a "
                         "build without it, as every firmware build is until HIS-08 is confirmed (0122 point 4)")
    with Host(ctx.net) as h:
        if not held:
            session(h)
            ctx.eq("before P-ATU-1: ATU_MODE = 1 gets NOT_CALIBRATED", write_answer(h, ATU_MODE, 1)[1], "NOT_CALIBRATED")
            h.stop()
            ctx.part("with P-ATU-1 (ATU_STATE, KEYED, the end of a 4): needs a build that holds P-ATU-1")
            return
        if ctx.kind == "refmodel":
            ctx.notes.append(SIM_NOTE)
        armed = tx_bit4(h) == 1
        if armed:
            o = owner(ctx, h)
        else:  # no arm: a plain session (Owner.setup blocks where TX is locked); ATU_MODE needs the owner only
            session(h)
        write_answer(h, ATU_MODE, 1)
        ctx.eq("ATU_MODE 1: ATU_STATE 1", atu_state(h), 1)
        write_answer(h, ATU_MODE, 0)
        ctx.eq("ATU_MODE 0: ATU_STATE 0", atu_state(h), 0)
        if not armed:
            h.stop()
            ctx.part("keyed: ATU_MODE gets KEYED, and an ATU_STATE 4 ends at the next in/out change: need an arm "
                     "(record tx bit 4 = 1)")
        else:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("keyed: ATU_MODE = 1 gets KEYED", write_answer(h, ATU_MODE, 1)[1], "KEYED")
            o.set(ptt=False)
            o.idle(0.1)
            from .t_m3_faults import wait_radio
            ctx.fixture("atu.sim", result="none")
            try:
                wait_radio(o, 2.2)
                o.write([(ATU_TUNE, 1)])
                o.idle(0.2)
                o.write([(ATU_TUNE, 0)])  # an abort: ATU_STATE 4
                o.idle(0.1)
                ctx.eq("an aborted cycle: ATU_STATE 4", atu_state(h), 4)
                write_answer(h, ATU_MODE, 1)
                ctx.eq("the next in/out change ends the 4: ATU_STATE 1", atu_state(h), 1)
            finally:
                ctx.fixture("atu.sim", result="tuned")
                h.stop()
    ctx.part("before P-ATU-1 (NOT_CALIBRATED): " + BOARD_BEFORE.format(pid="P-ATU-1"))


@test("T-A3-67")
def t_a3_67(ctx: Ctx):
    """With a simulated P-ATU-1: a tune on 14 MHz, antenna 1, then a key on 7 MHz and back to 14 MHz recalls the 14
    MHz state; after a RESTART the ATU is bypassed on 14 MHz (A3.9b item 7; 0103). From rf.log "atu_recall"."""
    from .t_atu import ATU_TUNE, atu_state
    from .t_m3_atu import CLASS_CW
    from .t_m3_rfpath import F14, F7, Path, mark
    from .t_update import secret, updating
    s = secret(ctx)  # before anything else: the first-secret window
    ctx.fixture("atu.sim", result="tuned", after_ms=300)
    if ctx.kind == "refmodel":
        from .t_mgmt import SIM_NOTE
        ctx.notes.append(SIM_NOTE)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14, cls=CLASS_CW)
        try:
            p.o.write([(ATU_TUNE, 1)])
            p.o.idle(0.5)
            ctx.eq("a tune on 14 MHz, antenna 1: ATU_STATE 3", atu_state(h), 3)
            p.o.set(duc0_hz=F7)
            p.o.idle(0.05)
            t7 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.o.set(duc0_hz=F14)
            p.o.idle(0.05)
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ev = p.events()
            key14 = p.at("key", 1, t0)
            rec = [(e["t_us"], e["value"]) for e in ev if e["t_us"] >= t7 and e["kind"] == "atu_recall"]
            at7 = [v for t, v in rec if t < t0]
            at_key = [v for t, v in rec if key14 is not None and t <= key14]
            ctx.check("the key on 7 MHz bypassed the ATU, and at the key back on 14 MHz the stored 14 MHz state is in "
                      "force (recalled at the return to receive or at the key)", 0 in at7 and bool(at_key)
                      and at_key[-1] != 0, f"recalls {rec}, key on 14 MHz at {key14}")
            p.o.set(ptt=False)
            p.o.idle(0.1)
        finally:
            p.stop()
            h.stop()
    with updating(ctx, s):
        pass  # RESTART at the end
    from .p2 import wait_reachable
    wait_reachable(ctx, "after the RESTART", 40)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14, cls=CLASS_CW)
        try:
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            rec = [e["value"] for e in p.events() if e["t_us"] >= t0 and e["kind"] == "atu_recall"]
            ctx.eq("after a RESTART: no stored state recalled on 14 MHz (bypassed)", [v for v in rec if v != 0], [])
            p.o.set(ptt=False)
            p.o.idle(0.1)
        finally:
            p.stop()
            h.stop()


# ---- batch 6: 0101 ------------------------------------------------------------------------------------------------

RX_PREAMP, FRONTEND_STATE = 0x0600, 0x0601


@test("T-B8-24", whole=True)
def t_b8_24(ctx: Ctx):
    """With simulated P-RF-4 steps of 0, 10 and 20 dB: High Priority byte 1443 = 12 gives FRONTEND_STATE 10 dB, 15
    gives 20 dB; a change while keyed applies after the unkey; RX_PREAMP while keyed gets KEYED; before P-RF-4, byte
    1443 changes nothing and group 6 is absent (0101). P-RF-4 is a board value (0094 (b)): "before" is a build without
    it, a part on the reference model (its build holds it); the keyed half needs an arm (record tx bit 4 = 1)."""
    from .p2 import PORT_HP, high_priority, write_status
    from .t_m3_rfpath import F14, F7, Path, mark

    def hp_att(o, att):
        """A High Priority packet with byte 1443 = att; the FRONTEND_STATE it pushes (None: no push). Read back
        through a register write, the keepalive in front of it would carry byte 1443 = 0 and change it again."""
        from .p2 import PORT_REG, parse_regs
        b = bytearray(high_priority(run=True, **o.hp))
        b[1443] = att
        o.h.send(PORT_HP, bytes(b))
        pairs = sum((parse_regs(d) for _, d, _ in o.h.recv(0.05, PORT_REG)), [])
        st = [v for a, v in pairs if a == FRONTEND_STATE]
        return st[-1] & 0xFF if st else None

    from .t_mgmt import tx_bit4
    held = board_held(ctx, "P-RF-4")
    with Host(ctx.net) as h:
        if held is None:
            raise Skip("whether this build holds P-RF-4 (a board value, 0094 (b)) is not in the endpoint "
                       "(emulator.board_values)")
        if held is False:
            session(h)
            hp = bytearray(high_priority(run=True))
            hp[1443] = 20
            h.send(PORT_HP, bytes(hp))
            h.recv(0.05)
            ans = h.write([(FRONTEND_STATE, 0)], 0.2)
            ctx.check("before P-RF-4: group 6 absent (FRONTEND_STATE UNKNOWN_ADDRESS)",
                      any(a == FRONTEND_STATE and r == "UNKNOWN_ADDRESS" for a, _, r in write_status(ans)),
                      f"{write_status(ans)}")
            h.stop()
            ctx.part("with P-RF-4 (the steps, the deferral while keyed, RX_PREAMP KEYED): needs a build that holds it")
            return
        if tx_bit4(h) != 1:  # the steps unkeyed; the keyed half needs an arm
            session(h)  # a plain session (Owner.setup blocks where TX is locked); hp_att needs an Owner's packets only
            o = Owner(ctx, h)
            ctx.eq("byte 1443 = 12: FRONTEND_STATE 10 dB (the nearest step; its push)", hp_att(o, 12), 10)
            ctx.eq("byte 1443 = 15: FRONTEND_STATE 20 dB (a tie: the higher step; its push)", hp_att(o, 15), 20)
            h.stop()
            ctx.part("keyed: a change deferred to the unkey, RX_PREAMP KEYED: needs an arm (record tx bit 4 = 1)")
            ctx.part("before P-RF-4 (byte 1443 changes nothing, group 6 absent): " + BOARD_BEFORE.format(pid="P-RF-4"))
            return
        p = Path(ctx, h, ddc=F14, duc=F14)
        o = p.o
        try:
            ctx.eq("byte 1443 = 12: FRONTEND_STATE 10 dB (the nearest step; its push)", hp_att(o, 12), 10)
            ctx.eq("byte 1443 = 15: FRONTEND_STATE 20 dB (a tie: the higher step; its push)", hp_att(o, 15), 20)
            fe = lambda: (read(h, FRONTEND_STATE) or 0) & 0xFF
            o.hp = dict(o.hp, ptt=True)
            hp_att(o, 15)
            o.idle(0.1)
            t0 = mark(ctx)
            o.hp = dict(o.hp, ptt=True)
            hp_att(o, 0)
            ctx.eq("keyed: a change to 0 dB is deferred (still 20 dB)", fe(), 20)
            ans = h.write([(RX_PREAMP, 1)], 0.2)
            ctx.check("keyed: RX_PREAMP gets KEYED", any(a == RX_PREAMP and r == "KEYED" for a, _, r in write_status(ans)),
                      f"{write_status(ans)}")
            o.hp = dict(o.hp, ptt=False)
            hp_att(o, 0)
            o.idle(0.1)
            un, at = p.at("key", 0, t0), p.at("fe_att", 0, t0)
            ctx.check("applied after the unkey (and RF gone)", None not in (un, at) and at >= un, f"unkey {un}, fe_att {at}")
            ctx.eq("then FRONTEND_STATE 0 dB", fe(), 0)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            p.stop()
            h.stop()
    ctx.part("before P-RF-4 (byte 1443 changes nothing, group 6 absent): " + BOARD_BEFORE.format(pid="P-RF-4"))


# ---- batch 7: 0098, 0102 ------------------------------------------------------------------------------------------

KINDS = {0: "forward", 1: "reverse", 2: "PA temperature", 3: "supply voltage", 4: "supply current", 5: "PA current",
         6: "exciter power"}
SENSOR_OF_KIND = {0: "fwd_power_mw", 1: "rev_power_mw", 2: "pa_temp_mc", 3: "supply_mv", 5: "current_ma"}


def sensors_raw(ctx, entries: list | None = None, times: dict | None = None) -> dict | None:
    """GET_SENSORS_RAW from a socket that holds no session and sends no authentication: {kind: raw}; `entries` gets
    every (kind, index) in reply order; `times` gets {kind: read time (ms of uptime)} and "uptime" the reply's
    (Table M-1: the uptime of the reply, then per entry the raw word as read and its read time)."""
    import struct
    from .mgmt import Mgmt
    with Mgmt(ctx.net) as c:
        r = c.req("GET_SENSORS_RAW")
    if not r or r.get("status") != 0:
        ctx.check("GET_SENSORS_RAW answered with status 0", False, f"{r}")
        return None
    pl = r["payload"]
    n = pl[4]
    out = {}
    if times is not None:
        times["uptime"] = struct.unpack_from(">I", pl, 0)[0]
    for i in range(n):
        kind, idx, raw, t = struct.unpack_from(">BBHI", pl, 5 + 8 * i)
        out[kind] = raw
        if times is not None:
            times[kind] = t
        if entries is not None:
            entries.append((kind, idx))
    return out


READ_AFTER_S = 2.0  # radio s: the bench's wait for a read made after a sensor.set (the read rates are P-SEN-2, pending)


def raw_after_set(ctx, kinds, entries: list | None = None, wait_s: float = READ_AFTER_S, step_s: float = 0.05):
    """GET_SENSORS_RAW until each of `kinds` carries a word read after the sensor.set before this call: its read time
    later than the uptime of the first reply here, which came after the set (ek30, 5a33f2a7-repro: a word asked for at
    once after the set was the earlier input's, 0x654 for 0x76c; Table M-1 gives the word "as read" with its read
    time, and the read rates are P-SEN-2's, pending). Up to wait_s of radio time. ({kind: raw} of the last reply, the
    kinds not read again in that time), or (None, kinds) where GET_SENSORS_RAW did not answer."""
    from .core import RadioClock
    from .p2 import radio_pause
    clock = RadioClock(ctx)
    t0 = clock.now()
    times: dict = {}
    first = sensors_raw(ctx, entries, times)
    if first is None:
        return None, list(kinds)
    u1, got = times["uptime"], first
    for _ in range(int(8 * wait_s / step_s) + 1):  # a host cap where the radio clock stands still
        stale = [k for k in kinds if k in got and times.get(k, -1) <= u1]
        if not stale or clock.now() - t0 > wait_s:
            break
        radio_pause(step_s)
        times = {}
        got = sensors_raw(ctx, None, times)
        if got is None:
            return None, list(kinds)
    return got, [k for k in kinds if k in got and times.get(k, -1) <= u1]


def conv_of(ctx, name: str):
    """The endpoint's conversion for name (model.sensor_conv, else sensor_conv: [scale, offset]), or None."""
    return ((ctx.endpoint.get("model") or {}).get("sensor_conv") or {}).get(name) \
        or (ctx.endpoint.get("sensor_conv") or {}).get(name)


def raw_of(ctx, name: str, eng: int) -> int:
    """The raw word of an engineering value by the endpoint's conversion (eng = raw x scale + offset), clamped to 12
    bits. On the emulator without one (emu's endpoint gives no sensor_conv): the word core.sensor_raw_args sent, from
    tb's simulated set (encodings.sim_raw); a sensor that set gives no law for: a skip that names it."""
    conv = conv_of(ctx, name)
    if conv is None and ctx.kind == "emulator":
        from .encodings import sim_raw
        r = sim_raw(name, eng)
        if r is not None:
            return r
    if conv is None:
        raise Skip(f"no conversion known: {name}")
    scale, off = conv
    return max(0, min(4095, int((eng - off) // scale)))


NO_LAW_RAW = 1_200  # the raw word sent on the emulator for a sensor tb's simulated set gives no law for (PA current)


def inject(ctx, name: str, eng: int) -> int:
    """sensor.set of an engineering value; the raw word the radio is given (raw_of). On the emulator a sensor with no
    conversion and no law in tb's simulated set (the PA current) gets NO_LAW_RAW as a raw word: GET_SENSORS_RAW
    reports words, so the word is what is judged."""
    if ctx.kind == "emulator" and conv_of(ctx, name) is None:
        from .encodings import sim_raw
        if sim_raw(name, eng) is None:
            ctx.fixture("sensor.set", name=name, raw=NO_LAW_RAW)
            return NO_LAW_RAW
    ctx.fixture("sensor.set", name=name, value=eng)
    return raw_of(ctx, name, eng)


def not_read(ctx, label: str, stale: list):
    """Kinds with no read after the set within READ_AFTER_S: noted as a part (no read rate is fixed yet, P-SEN-2), and
    the words compared are those of before."""
    if stale:
        ctx.part(f"{label}: no read after the set within {READ_AFTER_S:g} s of radio time for sensor kinds {stale} "
                 "(Table M-1's read time; the read rates are P-SEN-2, pending): their words are judged as reported")
        ctx.no_pass = True


@test("T-A1-103")
def t_a1_103(ctx: Ctx):
    """With no calibration set, GET_SENSORS_RAW from a host without a session and without authentication lists one
    entry per sensor the record's `telemetry` field reports: forward and reverse power, PA temperature index 0 only,
    supply voltage and PA current, with raw words that follow the simulated inputs; no entry for PA temperature 1-3
    or for a separate supply current (bit 4 = 0); the radio's state does not change (B9.5; 0098, item 2 and the
    test as amended 2026-12-01)."""
    from .t_mgmt import tx_bit4
    ctx.need("sensor.set")
    from .p2 import need_record
    with Host(ctx.net) as h:
        if tx_bit4(h) == 1:
            raise Skip("the claim is about a radio with no calibration set: run on a locked model")
        state0 = h.discover()
        tel = need_record(ctx, h).get(0x1F, 0)  # record `telemetry` (B4.8): bit k = sensor kind k
    vals = dict(fwd_power_mw=0, rev_power_mw=0, pa_temp_mc=31_000, supply_mv=13_700, current_ma=1_200)
    try:
        sent = {k: inject(ctx, k, v) for k, v in vals.items()}  # the raw word each sensor was given
        entries: list = []
        got, stale = raw_after_set(ctx, (0, 1, 2, 3, 5), entries)
        if got is None:
            return
        not_read(ctx, "the simulated inputs", stale)
        ctx.eq("one entry per sensor of the record's telemetry field, each at index 0 (PA temperature index 0 only, "
               "none for 1-3; no supply current with bit 4 = 0)",
               sorted(entries), [(k, 0) for k in range(6) if tel >> k & 1])
        ctx.eq("the kinds listed: forward, reverse, PA temperature, supply voltage, PA current",
               sorted(got), [0, 1, 2, 3, 5])
        want = {k: sent[SENSOR_OF_KIND[k]] for k in (0, 1, 2, 3, 5)}
        ctx.eq("the raw words follow the simulated inputs (the endpoint's conversion)", got, want)
        sensors(ctx, pa_temp_mc=45_000)
        got2, stale = raw_after_set(ctx, (2,))
        got2 = got2 or {}
        not_read(ctx, "a new PA temperature", stale)
        ctx.eq("a new PA temperature: its raw word follows", got2.get(2), raw_of(ctx, "pa_temp_mc", 45_000))
        with Host(ctx.net) as h:
            ctx.eq("the radio's state did not change (its discovery reply, no session started)", h.discover(), state0)
    finally:
        sensors(ctx, **NORMAL)


@test("T-B9-07", whole=True)
def t_b9_07(ctx: Ctx):
    """With a simulated P-SEN-6, a raw temperature word gives the expected m degC in TLM_PA_TEMP and sets the sensor's
    bit in SENSOR_VALID; without it the register stays invalid (0102). The stored set says which half runs: with a
    P-SEN-6 (Table P-4) that gives PA temperature 0 a law, the first, judged by that law; without one, the second. On
    the emulator both in one run: its store is empty at a test's start (emu_uncalibrate clears it at each end), so the
    second half first, then tb's simulated set written (emu_calibrate) and the first under its law."""
    from .t_emu_a3 import emu_calibrate
    ctx.need("sensor.set")
    halves = set()
    try:
        sensors(ctx, pa_temp_mc=41_234)
        halves.add(b9_07_half(ctx))
        if ctx.kind == "emulator" and halves == {"without"} and emu_calibrate(ctx) == 0:
            halves.add(b9_07_half(ctx))
        if "with" not in halves:
            ctx.part("with P-SEN-6 (the conversion): run on an unlocked model too")
        if "without" not in halves:
            ctx.part("without P-SEN-6 (the register invalid): run on a locked model too")
    finally:
        sensors(ctx, **NORMAL)


def b9_07_half(ctx) -> str:
    """One half of T-B9-07 by the stored set's P-SEN-6: 'with' (TLM_PA_TEMP by its law, SENSOR_VALID bit 2 set) or
    'without' (SENSOR_VALID bit 2 clear)."""
    from .encodings import sen6_law
    from .mgmt import Mgmt, parse_calibration, req_retransmit
    TLM_PA_TEMP, SENSOR_VALID = 0x0300, 0x0307
    with Mgmt(ctx.net) as c:  # the stored set's P-SEN-6 and its law for PA temperature 0 (Table P-4; 0102 point 4)
        g = req_retransmit(c, "GET_CALIBRATION")
    entries = parse_calibration(g["payload"])[3] if g and g.get("status") == 0 else {}
    law = sen6_law(entries.get("P-SEN-6", b""))
    with Host(ctx.net) as h:
        session(h)
        t, v = read(h, TLM_PA_TEMP), read(h, SENSOR_VALID)
        h.stop()
    if law is not None:
        want = law(raw_of(ctx, "pa_temp_mc", 41_234))
        ctx.eq("with P-SEN-6: TLM_PA_TEMP the raw word converted by the stored P-SEN-6's law (m degC, signed)",
               None if t is None else (t - (1 << 32) if t >= 1 << 31 else t), want)
        ctx.eq("and SENSOR_VALID bit 2 (PA temperature) set", None if v is None else v >> 2 & 1, 1)
        return "with"
    ctx.eq("without P-SEN-6: SENSOR_VALID bit 2 clear (the register invalid)", None if v is None else v >> 2 & 1, 0)
    return "without"


# ---- batch 8: 0095, 0106 ------------------------------------------------------------------------------------------

# the encodings: testbench/encodings.py (shared with simulated_set())
from .encodings import P4 as P4_EXAMPLES  # noqa: E402
from .encodings import sen1 as sen1_valid  # noqa: E402
from .encodings import u32 as _u32  # noqa: E402,F401


def cal_write(ctx, u, entries: dict) -> int | None:
    """SET_CALIBRATION of `entries`; its status. 57 (a P2 session still runs: the test before it may leave one, until
    its watchdog ends it in a radio second) is retried, as SavedCalibration.restore does."""
    from .mgmt import calibration_payload
    from .p2 import radio_pause
    for _ in range(4):
        r = u.req("SET_CALIBRATION", calibration_payload(entries, date=1_764_547_200))
        if not r or r.get("status") != 57:
            break
        radio_pause(0.6)
    return r["status"] if r else None


def cal_read(u) -> bytes | None:
    from .mgmt import req_retransmit
    r = req_retransmit(u.c, "GET_CALIBRATION")
    return r["payload"] if r and r.get("status") == 0 else None


@test("T-A1-102")
def t_a1_102(ctx: Ctx):
    """A SET_CALIBRATION with a P-SEN-1 value of the wrong length, or one that breaks a rule of Table P-2, gets 48 and
    changes nothing; a valid one fills cal_info, cal_supply_c, cal_power and coupler in the record of the next
    session, and in that session SENSOR_VALID has bits 0, 1 and 3 set and bits 2, 5 and 7 clear; with "filled" bit 3
    clear, bit 3 stays clear and cal_supply_c is 0 (A1.12 item 1; Annex P Table P-2; B4.7; 0095; row of applied/all
    b4dbdc0, 0095 point 6). The instance's calibration set is read first and put back at the end, in a write
    session of its own (the sessions judged in between need the test's own set in force)."""
    from .t_update import secret, updating
    s = secret(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        original = cal_read(u)
    try:
        _t_a1_102(ctx, s)
    finally:
        with updating(ctx, s, restart_at_end=False) as u:
            put_back_calibration(ctx, u, original)


def _t_a1_102(ctx, s):
    from .t_update import updating
    good = sen1_valid()
    bad_rule = bytearray(good)
    bad_rule[1] = 3  # coupler 3: not 1 or 2
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
        ctx.eq("P-SEN-1 one byte short: 48", cal_write(ctx, u, {"P-SEN-1": good[:-1]}), 48)
        ctx.eq("P-SEN-1 with coupler 3 (a rule of Table P-2 broken): 48", cal_write(ctx, u, {"P-SEN-1": bytes(bad_rule)}), 48)
        ctx.eq("and nothing changed (GET_CALIBRATION)", cal_read(u), before)
        ctx.eq("a valid P-SEN-1: 0", cal_write(ctx, u, {"P-SEN-1": good}), 0)
    want = {0x57: 1 << 1 | 1 << 2 | 1 << 4 | 1 << 8 | 4095 << 16, 0x58: 20_475_000,
            0x59: 100_000_000, 0x5A: 50_000_000, 0x5B: 100_000_000, 0x5C: 50_000_000, 0xBB: 1}
    rec, sv = next_session(ctx)
    ctx.eq("the record of the next session: cal_info, cal_supply_c, cal_power[0] (forward, reverse) and coupler",
           {a: rec.get(a) for a in want}, want)
    judge_valid(ctx, "filled bits 0, 1, 3", sv, supply=True)
    # "filled" bit 3 clear: no supply constant (supply c 0, a rule of Table P-2)
    no_supply = bytearray(good)
    no_supply[2] = 0b0011
    no_supply[5:9] = bytes(4)
    with updating(ctx, s, restart_at_end=False) as u:
        ctx.eq("a valid P-SEN-1 with filled bit 3 clear (supply c 0): 0", cal_write(ctx, u, {"P-SEN-1": bytes(no_supply)}), 0)
    rec, sv = next_session(ctx)
    ctx.eq("filled bit 3 clear: cal_supply_c 0 in the record of the next session", rec.get(0x58), 0)
    judge_valid(ctx, "filled bits 0, 1", sv, supply=False)


SENSOR_VALID = 0x0307  # Table B8-2


def next_session(ctx):
    """The record (CAP_REQUEST) and SENSOR_VALID of a new session."""
    with Host(ctx.net) as h:
        pr = h.cap_request()
        rec = {a: v for a, v in (pr or [])[1:]}
        h.start()
        h.recv(0.2)
        sv = read(h, SENSOR_VALID)
        h.stop()
    return rec, sv


def judge_valid(ctx, label: str, sv, supply: bool):
    """0095 point 6: bits 0 and 1 set, bit 3 set with a supply constant, bits 2, 5 and 7 clear."""
    want = (1, 1, int(supply), 0, 0, 0)
    got = None if sv is None else tuple(sv >> b & 1 for b in (0, 1, 3, 2, 5, 7))
    ctx.eq(f"{label}: SENSOR_VALID in that session, bits (0, 1, 3, 2, 5, 7)", got, want)


@test("T-A1-105")
def t_a1_105(ctx: Ctx):
    """Each encoding of Annex P Table P-4 decodes on the reference model; a value of the wrong length gets 48 and
    changes nothing (A1.12 item 1; 0106). Point 5 (added 2026-12-01, before acceptance; decisions/0106 at spec/draft
    6fb7f87): P-PWR-4 is always 5 bytes (flag 0 with time 0, flag 1 with a time above 0); P-SEN-5's sets are receive
    ranges (n 1-16, start, stop, level), rising and not overlapping; a P-SEN-2 count or time of 0, a P-SEN-2 kind and
    index pair given twice, a P-SEN-2 plausible range with low at or above high (0137), a P-TIM-2 FIFO capacity of 0 and a
    flag outside its values each get 48. The instance's
    calibration set is read first and put back at the end (in the same write session), so the tests after it run on
    the set they would have had."""
    from .t_update import secret, updating
    from .t_mgmt import UNIT_IDS
    # 0094 (b) point 6: a set holds unit ids only; Table P-4's board values are built in, their encoding serving the
    # build and the model (0106 item 4), so under 0094 only the unit values are written and the board ones are a part
    ex = {k: v for k, v in P4_EXAMPLES.items() if k in UNIT_IDS}
    if len(ex) < len(P4_EXAMPLES):
        ctx.part("Table P-4's board values (" + ", ".join(k for k in P4_EXAMPLES if k not in ex) + ") in a set: under "
                 "0094 (b) built in, not data of a set (0094 point 6; 0106 item 4)")
    s = secret(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
        try:
            _t_a1_105(ctx, u, ex)
        finally:
            put_back_calibration(ctx, u, before)


def put_back_calibration(ctx, u, payload: bytes | None):
    """The set read before the test's writes, written back (its entries, date and source), or cleared where there was
    none; a failure is a note (the tests after it would run on another set)."""
    from .mgmt import calibration_payload, parse_calibration
    if payload is None:
        ctx.notes.append("calibration set not put back: it could not be read before the test")
        return
    set_id, date, source, entries = parse_calibration(payload)
    if set_id == bytes(32):
        r = u.req("CLEAR_CALIBRATION")
    else:
        r = u.req("SET_CALIBRATION", calibration_payload(entries, date, source))
    if not r or r.get("status") != 0:
        ctx.notes.append(f"calibration set not put back: {None if not r else r.get('status')}")
    else:
        back = cal_read(u)
        if set_id == bytes(32):
            same = back is not None and back[:32] == bytes(32)
        else:  # the content compared (date, source, entries): the set id is the radio's for each write
            same = back is not None and len(back) > 37 and parse_calibration(back)[1:] == (date, source, entries)
        if not same:
            ctx.notes.append("calibration set put back, but GET_CALIBRATION's content differs from before the test")


def _t_a1_105(ctx, u, ex: dict):
    ctx.eq(f"all {len(ex)} values of Table P-4 a set may hold, in their encodings: 0", cal_write(ctx, u, dict(ex)), 0)
    held = cal_read(u)
    for pid, v in ex.items():
        ctx.eq(f"{pid} one byte too long: 48", cal_write(ctx, u, dict(ex, **{pid: v + b"\x00"})), 48)
    from .encodings import u32
    def sen2(*sensors):  # per sensor kind, index, read, response, detection [, low, high] (0137: low 0, high 4000)
        return bytes([len(sensors)]) + b"".join(
            bytes([x[0], x[1]]) + u32(x[2]) + u32(x[3]) + u32(x[4]) + (x[5] if len(x) > 5 else 0).to_bytes(2, "big")
            + (x[6] if len(x) > 6 else 4000).to_bytes(2, "big") for x in sensors)
    rng = lambda *sets: bytes([len(sets)]) + b"".join(u32(a) + u32(b) + u32(lv) for a, b, lv in sets)
    for label, pid, v in (
            ("P-PWR-4 in the old 1-byte form", "P-PWR-4", b"\x00"),
            ("P-PWR-4 flag 1 with a reaction time of 0", "P-PWR-4", b"\x01" + u32(0)),
            ("P-PWR-4 flag 0 with a reaction time (an unused field not 0)", "P-PWR-4", b"\x00" + u32(5)),
            ("P-PWR-4 a flag of 2", "P-PWR-4", b"\x02" + u32(5)),
            ("P-SEN-5 in the old per-tx_band form", "P-SEN-5", b"\x01" + u32(-1000)),
            ("P-SEN-5 with 0 ranges", "P-SEN-5", rng()),
            ("P-SEN-5 with 17 ranges", "P-SEN-5", rng(*[(1_000_000 * (2 * i + 1), 1_000_000 * (2 * i + 2), -1000)
                                                         for i in range(17)])),
            ("P-SEN-5 with overlapping ranges", "P-SEN-5", rng((500_000, 30_000_000, -1000),
                                                               (20_000_000, 54_000_000, -1000))),
            ("P-SEN-5 a range whose stop is not above its start", "P-SEN-5", rng((30_000_000, 500_000, -1000))),
            ("P-SEN-2 a count of 0", "P-SEN-2", b"\x00"),
            ("P-SEN-2 a read period of 0", "P-SEN-2", sen2((2, 0, 0, 2_000, 5))),
            ("P-SEN-2 a detection time of 0", "P-SEN-2", sen2((2, 0, 1_000, 2_000, 0))),
            ("P-SEN-2 a kind and index pair given twice", "P-SEN-2", sen2((2, 0, 1_000, 2_000, 5),
                                                                          (2, 0, 1_000, 2_000, 5))),
            ("0137: P-SEN-2 a plausible range with low at high", "P-SEN-2", sen2((2, 0, 1_000, 2_000, 5, 4000, 4000))),
            ("0137: P-SEN-2 a plausible range with low above high", "P-SEN-2", sen2((2, 0, 1_000, 2_000, 5, 4001, 4000))),
            ("0137: P-SEN-2 in the old 14-byte form", "P-SEN-2", sen2((2, 0, 1_000, 2_000, 5))[:-4]),
            ("P-TIM-2 a FIFO capacity of 0", "P-TIM-2", u32(0) + u32(75_000))):
        if pid in ex:  # under 0094 a board id gets 48 for being one: its encoding rule is not what is shown
            ctx.eq(f"0106 point 5: {label}: 48", cal_write(ctx, u, dict(ex, **{pid: v})), 48)
    ctx.eq("and nothing changed by the refused ones (GET_CALIBRATION as after the first write)", cal_read(u), held)
    ctx.eq("a P-SEN-5 of two receive ranges in rising order: accepted with the rest, 0",
           cal_write(ctx, u, dict(ex, **{"P-SEN-5": rng((500_000, 30_000_000, -1000),
                                                                 (50_000_000, 54_000_000, -1200))})), 0)


# ---- batch 9: 0085, 0086 ------------------------------------------------------------------------------------------

def pa_full_mw(ctx) -> float:
    """The PA transfer the model simulates for P-PWR-1: P = pa_full_mw x (drive / 255)^2 (endpoint model.pa_full_mw)."""
    v = (ctx.endpoint.get("model") or {}).get("pa_full_mw")
    if not v:
        raise Skip("fixture:pa_full_mw (the model's simulated P-PWR-1 is not in the endpoint)")
    return float(v)


def watch(ctx, o, secs: float, step: float = 0.025) -> list[dict]:
    """pa.observe every `step` of radio time for `secs`."""
    out = []
    for _ in range(int(secs / step)):
        o.idle(step)
        out.append(ctx.fixture("pa.observe") or {})
    return out


@test("T-A3-64")
def t_a3_64(ctx: Ctx):
    """With L = 5 W (a C-3 limit) and drive 255 (reference model with a simulated P-PWR-1): from the first 100 ms
    window after the key, no window shows forward power above 5 W plus the margin of P-PWR-3; the closed loop does
    not act (A3.4 rule 4; 0085). The model has no P-PWR-3: the margin is 0, with the bench's 3 % tolerance."""
    for f in ("pa.detector", "pa.observe"):
        ctx.need(f)
    from .t_atu import F_TX
    from .t_m3_caps import Load
    from .t_m3_power import at_most
    old = band_limit(ctx, BAND_14, 5)
    if old is None:
        raise Skip(f"a C-3 band limit needs the management secret ({ctx.__dict__.get('_no_secret')})")
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                with Load(h, 1.0):
                    o.set(ptt=True)
                    obs = watch(ctx, o, 0.4)
                    o.set(ptt=False)
                    o.idle(0.06)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
        peps = [x.get("pep_mw") for x in obs if x.get("pep_mw")]
        ctx.check("windows observed while keyed", len(peps) >= 10, f"{len(peps)} windows")
        at_most(ctx, "the highest window PEP from the key on: at most L = 5 W", max(peps, default=None), 5_000.0)
        ctx.eq("the closed loop does not act (pa.observe reduce 1 in every window)",
               sorted({x.get("reduce") for x in obs if x}), [1.0])
    finally:
        ctx.fixture("pa.detector", kind="mean")
        band_limit(ctx, BAND_14, old)


@test("T-B10-48")
def t_b10_48(ctx: Ctx):
    """With CWX at drive 128 and at drive 255 (reference model with a simulated P-PWR-1), the forward power is the
    power P-PWR-1 maps each drive to, bounded by L (A3.4); REDUCE lowers it on the same path (B10.8; 0086). Row text
    of applied/all 514924e (spec/draft 613c619): the model's simulated P-PWR-1 maps 255 to 150 W, above L. Point 4
    (added 2026-12-01, before acceptance; decisions/0086 at spec/draft 6fb7f87): REDUCE lowers the drive in force,
    not byte 345 (the host still sends 255); the ATU tune carrier is under the same caps and loop, its drive the
    lower of the tune power and the reduced drive, and a limit unkey ends the cycle (A3.9b item 6). How far each step
    lowers the drive is the firmware's choice: the times are judged, not the step."""
    for f in ("sensor.set", "pa.detector", "pa.observe"):
        ctx.need(f)
    from .t_atu import F_TX
    from .t_cw import BREAK_IN, CWX, DOT
    from .t_m3_atu import CLASS_CW
    from .t_m3_caps import P_SWR_MW, SWR_25, keyed_sensors
    from .t_m3_power import L_MW, held
    full = pa_full_mw(ctx)
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        for drive, sw, label in ((128, False, "drive 128"), (255, False, "drive 255"),
                                 (255, True, "drive 255, SWR 2.5 (REDUCE to P_swr)")):
            with Host(ctx.net) as h:
                o = Owner(ctx, h)
                o.hp = dict(duc0_hz=F_TX, drive=drive)
                o.setup(CLASS_CW, cw_opts=BREAK_IN, hang=500)  # break-in: CWX keys by itself (B10.5b)
                try:
                    if sw:
                        keyed_sensors(ctx, **SWR_25)
                    o.set(cwx=CWX | DOT)
                    o.idle(0.3)
                    got = ctx.fixture("pa.observe") or {}
                    o.set(cwx=0)
                    o.idle(0.6)
                finally:
                    o.set(cwx=0)
                    o.idle(0.06)
                    h.stop()
                    sensors(ctx, **NORMAL)
            want = P_SWR_MW if sw else min(full * (drive / 255) ** 2, L_MW)
            held(ctx, f"CWX {label}: the PEP", got.get("pep_mw"), want)
            if sw:
                ctx.check(f"CWX {label}: REDUCE acts on the CWX path", (got.get("reduce") or 1) < 1,
                          f"reduce {got.get('reduce')}")
                dif = got.get("drive_in_force")
                ctx.check(f"CWX {label}: REDUCE lowers the drive in force (below the host's byte 345 of 255, which the "
                          "host still sends; 0086 point 4)", dif is not None and dif < 255 and o.hp.get("drive") == 255,
                          f"drive in force {dif}, byte 345 {o.hp.get('drive')}")
        tune_carrier(ctx)
    finally:
        ctx.fixture("pa.detector", kind="mean")


def tune_carrier(ctx):
    """0086 point 4: the ATU tune carrier under the same caps and loop. With LIMIT_FWD_POWER 5 W, below the tune
    power (10 W, the model's ATU profile), its PEP is held to 5 W; an SWR above S2 during the cycle is a limit unkey,
    which ends the cycle (A3.9b item 6)."""
    if "atu.sim" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the ATU tune carrier under the caps and its end by a limit unkey: needs atu.sim")
        return
    from .p2 import LIMIT_FWD_POWER
    from .t_atu import ATU_STATE, F_TX, read, start, tx_state
    from .t_m3_atu import CLASS_SSB
    from .t_m3_caps import keyed_sensors
    from .t_m3_power import held
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX, drive=255)
        o.setup(CLASS_SSB)
        try:
            ctx.fixture("atu.sim", result="none", tune_time_ms=11000)  # the cycle runs on until something ends it
            o.write([(LIMIT_FWD_POWER, 5_000)], 0.1)
            if not start(ctx, h, "tune carrier, L 5 W"):
                return
            o.idle(0.3)
            got = ctx.fixture("pa.observe") or {}
            held(ctx, "the tune carrier with L 5 W, below the tune power: its PEP held to 5 W (the lower of the tune "
                      "power and the reduced drive)", got.get("pep_mw"), 5_000.0)
            keyed_sensors(ctx, fwd_power_mw=5_000, rev_power_mw=1_600)  # SWR about 3.6: above S2 (3.0)
            o.idle(0.3)
            ts = tx_state(h)
            ctx.eq("an SWR above S2 while tuning: unkeyed, reason 4 (limit), limit id 2 (SWR)",
                   None if ts is None else (ts & 1, ts >> 16 & 0xFF, ts >> 24), (0, 4, 2))
            ctx.check("and the limit unkey ended the cycle (ATU_STATE not 2, tuning; A3.9b item 6)",
                      read(h, ATU_STATE) not in (None, 2), f"ATU_STATE {read(h, ATU_STATE)}")
        finally:
            sensors(ctx, **NORMAL)
            ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


# ---- batch 10: 0105 -----------------------------------------------------------------------------------------------

NOT_CALIBRATED_ARM = 12  # TX_ARM_STATE [15:8] (Table B8-3)


def meas_flag(u, cap_mw: int | None, drive_cap: int = 25, raw: bytes | None = None):
    """SET_MEASUREMENT_FLAG (0x0070; 0105, item 4 as spec a321d95): the power cap (u32, mW PEP), then the drive cap
    (u8, the P2 drive scale). (status, power cap in force, drive cap in force) of the reply."""
    r = u.req("SET_MEASUREMENT_FLAG", raw if raw is not None else cap_mw.to_bytes(4, "big") + bytes([drive_cap]))
    if not r:
        return None, None, None
    p = r.get("payload") or b""
    return (r["status"], int.from_bytes(p[:4], "big") if len(p) >= 4 else None, p[4] if len(p) >= 5 else None)


def bare_owner(ctx, h, arm: bool):
    """An owner session set up as Owner.setup does, without its check of record tx bit 4 (a measurement build arms
    with bit 4 at 0). Returns (Owner, TX_ARM_STATE after the arm, the record)."""
    from .p2 import PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_MODE_CLASS, ddc_specific, duc_specific, \
        general, high_priority, need_record, parse_regs
    from .t_atu import F_TX
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX, drive=255)
    rec = need_record(ctx, h)
    h.send(PORT_DISC, general(pa=True))
    h.send(PORT_DDC, ddc_specific(192, True))
    h.send(PORT_DUC, duc_specific(cw=0, speed=20, weight=50, hang=0))
    h.send(PORT_HP, high_priority(run=True, **o.hp))
    h.running, h.hp_kw = True, dict(o.hp)
    pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
    h.write([(TX_MODE_CLASS, CLASS_SSB)])
    st = None
    if arm:
        tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
        o.idle(0.05)
    return o, st, rec


F_50 = 50_100_000  # 0128: protocol 5's 50 MHz step


def keyed_50(ctx, ts50: int | None, obs50: list[dict], rec, cap_mw: int):
    """0128: keyed at 50.1 MHz under the flag (TX_STATE bit 0 while PTT is held, pa.observe windows with forward
    power), each window's PEP within the flag's cap, and the record's 50 MHz tx_band maximum (entry 10, the last)
    still 0 W (0079)."""
    from .t_m3_power import at_most
    p50 = [x.get("pep_mw") for x in obs50 if x.get("pep_mw")]
    ctx.check("0128: keyed at 50.1 MHz under the flag (TX_STATE bit 0, windows with forward power)",
              ts50 is not None and ts50 & 1 == 1 and len(p50) >= 5, f"TX_STATE {ts50}, {len(p50)} windows")
    at_most(ctx, f"0128: at 50.1 MHz the highest window PEP within the flag's cap ({cap_mw / 1000:g} W)",
            max(p50, default=None), float(cap_mw))
    ctx.eq("0128: the record's 50 MHz tx_band maximum stays 0 W", rec[0x22 + 3 * 9 + 2] >> 16, 0)


@test("T-A1-104", own_boot=True, whole=True)
def t_a1_104(ctx: Ctx):
    """A release build answers SET_MEASUREMENT_FLAG with 16; a measurement build (reference model, no calibration
    set) accepts an arm while the flag is set and rejects it with NOT_CALIBRATED without it; tx bit 4 stays 0; the
    flag is refused with 57 during a P2 session and is gone after a RESTART; a first cap above 5 W gets 48; keyed,
    forward power stays within the cap (Annex P, "Measurement build"; A1.12 item 3; B10.2 item 3; 0105). Item 4 as
    spec a321d95: the request is 5 bytes (power cap, drive cap; any other length 17); a first drive cap above 25 gets
    48; with no P-PWR-1 the drive stays at or below the drive cap (pa.observe `drive`); a later setting between
    sessions may raise it. 0128 (accepted 6 Dec 2026; no spec test text): under the flag 50 MHz keys at the flag's
    cap, the cap in force there, while the record's 50 MHz entry and GET_CONFIG tag 8 keep 0 W.
    The release half runs on a release build, the measurement half on a measurement build (the endpoint's
    measurement_build; the model started with --build measurement --tx locked); each names the other a part."""
    from .t_stored import restart_cmd
    from .t_update import secret, updating
    s = secret(ctx)
    if not measurement_build(ctx):
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("a release build: SET_MEASUREMENT_FLAG answered 16", meas_flag(u, 5_000)[0], 16)
        ctx.part("the measurement build's half: judged on a measurement build")
        return
    rf = all(f in ctx.endpoint.get("fixtures", []) for f in ("pa.detector", "pa.observe"))
    from .p2 import wait_reachable
    from .t_m3_caps import Load
    from .t_m3_power import at_most
    with Host(ctx.net) as h:
        o, st, rec = bare_owner(ctx, h, arm=True)
        if rec[0x20] >> 4 & 1:
            raise Skip("TX calibrated here (record tx bit 4 = 1): the measurement build needs a model without a "
                       "calibration set (--tx locked)")
        ctx.eq("no flag: the arm rejected with NOT_CALIBRATED", None if st is None else (st & 0xF, st >> 8 & 0xFF),
               (0, NOT_CALIBRATED_ARM))
        h.stop()
    with updating(ctx, s, restart_at_end=False) as u:
        ctx.eq("a payload of 3 bytes: 17", meas_flag(u, None, raw=b"\x00\x13\x88")[0], 17)
        ctx.eq("a payload of 4 bytes (the power cap alone): 17", meas_flag(u, None, raw=(5_000).to_bytes(4, "big"))[0], 17)
        ctx.eq("a first cap above 5 W (6000 mW): 48", meas_flag(u, 6_000)[0], 48)
        ctx.eq("a first drive cap above 25 (26): 48", meas_flag(u, 5_000, 26)[0], 48)
        ctx.eq("a first cap of 5 W, drive cap 25: 0, in force 5000 mW and 25", meas_flag(u, 5_000, 25), (0, 5_000, 25))
    if not rf:  # the emulator's measurement image: no RF, so forward power and the drive in force are parts
        with Host(ctx.net) as h:
            o, st, rec = bare_owner(ctx, h, arm=True)
            ctx.eq("the flag set: the arm accepted", None if st is None else st & 0xF, 1)
            ctx.eq("tx bit 4 stays 0 (the record of this session)", rec[0x20] >> 4 & 1, 0)
            with updating(ctx, s, restart_at_end=False) as u:
                ctx.eq("the flag during a P2 session: 57", meas_flag(u, 5_000)[0], 57)
            h.stop()
        ctx.part("keyed: forward power within the cap, the drive in force at or below the drive cap, 0128's 50 MHz "
                 "at the cap: need pa.detector and pa.observe (no RF here)")
    else:
        ctx.fixture("pa.detector", kind="pep_env")
        try:
            with Host(ctx.net) as h:
                o, st, rec = bare_owner(ctx, h, arm=True)
                ctx.eq("the flag set: the arm accepted", None if st is None else st & 0xF, 1)
                ctx.eq("tx bit 4 stays 0 (the record of this session)", rec[0x20] >> 4 & 1, 0)
                with updating(ctx, s, restart_at_end=False) as u:
                    ctx.eq("the flag during a P2 session: 57", meas_flag(u, 5_000)[0], 57)
                try:
                    with Load(h, 1.0):
                        o.set(ptt=True)
                        obs = watch(ctx, o, 0.3)
                        o.set(ptt=False)
                        o.idle(0.06)
                        o.set(duc0_hz=F_50)  # 0128: 50 MHz under the flag's cap
                        o.idle(0.06)
                        o.set(ptt=True)
                        obs50 = watch(ctx, o, 0.3)
                        ts50 = tx_state(h)
                        o.set(ptt=False)
                        o.idle(0.06)
                finally:
                    o.set(ptt=False)
                    o.idle(0.06)
                    h.stop()
            peps = [x.get("pep_mw") for x in obs if x.get("pep_mw")]
            ctx.check("keyed under the flag: windows with forward power", len(peps) >= 5, f"{len(peps)} windows")
            at_most(ctx, "keyed: the highest window PEP within the cap (5 W)", max(peps, default=None), 5_000.0)
            drives = [x.get("drive") for x in obs if x.get("drive") is not None]
            ctx.check("no P-PWR-1, the host's drive 255: the drive in force at or below the drive cap 25 (pa.observe)",
                      bool(drives) and max(drives) <= 25, f"drives {sorted(set(drives))}")
            keyed_50(ctx, ts50, obs50, rec, 5_000)
        finally:
            ctx.fixture("pa.detector", kind="mean")
    # the session end cleared the flag (0105); set it again, then RESTART
    with updating(ctx, s, restart_at_end=False) as u:
        from .t_store import get_config
        ctx.eq("0128: GET_CONFIG tag 8 for the 50 MHz entry stays 0 W", (get_config(u.c).get(8) or {}).get(9), 0)
        ctx.eq("set again between sessions (5 W): 0", meas_flag(u, 5_000)[0], 0)
        ctx.eq("a later setting between sessions may raise the drive cap (64): 0, in force 5000 mW and 64",
               meas_flag(u, 5_000, 64), (0, 5_000, 64))
    if not restart_cmd(ctx, s):
        return
    wait_reachable(ctx, "RESTART", 40)
    with Host(ctx.net) as h:
        o, st, rec = bare_owner(ctx, h, arm=True)
        ctx.eq("after the RESTART the flag is gone: the arm rejected with NOT_CALIBRATED",
               None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, NOT_CALIBRATED_ARM))
        h.stop()
    ctx.part("a release build answers 16: judged on a release build")


PWR5 = (0x0123, 0x00A5, 0x03FF)  # three 10-bit DAC codes for bias channels 2, 7, 8 (P-PWR-5: 3 x u16)
BIAS_IDX = (1, 6, 7)  # hw.observe pa_dac.ch index = channel - 1


def bias_now(ctx) -> tuple | None:
    """The bias channels 2, 7, 8 from hw.observe pa_dac.ch (the last word latched per channel)."""
    ch = ((ctx.fixture("hw.observe") or {}).get("pa_dac") or {}).get("ch")
    return None if not ch or len(ch) < 8 else tuple(ch[i] for i in BIAS_IDX)


def keyed_bias(ctx, s: bytes, label: str, want: tuple):
    """Under the measurement flag: an armed owner, the bias unkeyed (0), keyed by PTT (want), unkeyed again (0)."""
    from .t_atu import tx_state
    from .t_update import updating
    with updating(ctx, s, restart_at_end=False) as u:
        if not ctx.eq(f"{label}: the measurement flag set (5 W, drive cap 25): 0", meas_flag(u, 5_000, 25)[0], 0):
            return
    with Host(ctx.net) as h:
        o, st, _ = bare_owner(ctx, h, arm=True)
        try:
            if not ctx.eq(f"{label}: the flag set: the arm accepted", None if st is None else st & 0xF, 1):
                return
            zero = (0, 0, 0)
            ctx.check(f"{label}: unkeyed, the bias channels at 0 (or never written)",
                      bias_now(ctx) in (zero, (None, None, None)), f"{bias_now(ctx)}")
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq(f"{label}: keyed by PTT", (tx_state(h) or 0) & 1, 1)
            ctx.eq(f"{label}: keyed, the bias channels 2, 7, 8", bias_now(ctx), want)
            o.set(ptt=False)
            o.idle(0.1)
            ctx.eq(f"{label}: unkeyed again, the bias channels at 0", bias_now(ctx), zero)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-A1-106", own_boot=True, whole=True)
def t_a1_106(ctx: Ctx):
    """In a measurement build with the flag set (reference model, or the emulator with the measurement image), a
    calibration set holding only P-PWR-5 gives its DAC codes on bias channels 2, 7 and 8 while keyed and 0 unkeyed;
    with no P-PWR-5 in the set the codes stay 0 while keyed; a release build with the same set refuses the arm with
    NOT_CALIBRATED (Annex P "Measurement build"; A1.12; 0105, 0112). The bias read from hw.observe pa_dac.ch. The set in
    force before is put back."""
    from .t_update import secret, updating
    ctx.need("hw.observe")
    s = secret(ctx)
    pwr5 = b"".join(c.to_bytes(2, "big") for c in PWR5)
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
    try:
        with updating(ctx, s, restart_at_end=False) as u:
            if not ctx.eq("a set holding only P-PWR-5: 0", cal_write(ctx, u, {"P-PWR-5": pwr5}), 0):
                return
        if not measurement_build(ctx):
            with Host(ctx.net) as h:
                _, st, rec = bare_owner(ctx, h, arm=True)
                ctx.eq("a release build, the set with only P-PWR-5 (tx bit 4 = 0): the arm refused with NOT_CALIBRATED",
                       None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, NOT_CALIBRATED_ARM))
                h.stop()
            ctx.part("the bias codes keyed and unkeyed: judged on a measurement build")
            return
        keyed_bias(ctx, s, "only P-PWR-5 in the set", PWR5)
        with updating(ctx, s, restart_at_end=False) as u:
            other = {k: v for k, v in P4_EXAMPLES.items() if k == "P-RF-2"}
            if not ctx.eq("a set without P-PWR-5 (only P-RF-2): 0", cal_write(ctx, u, other), 0):
                return
        keyed_bias(ctx, s, "no P-PWR-5 in the set", (0, 0, 0))
        ctx.part("a release build with the same set refuses the arm with NOT_CALIBRATED: judged on a release build")
    finally:
        with updating(ctx, s, restart_at_end=False) as u:
            put_back_calibration(ctx, u, before)


# ---- 0119, 0120 (accepted 5 Dec 2026): set values against build values; a stored set this build does not accept ----
def encoded_entries(sen3_mw: int | None = None, sen6: bytes | None = None) -> dict:
    """The simulated set's entries (every encoded unit value of the freeze rule, spec point 7) as a dict, with
    P-SEN-3's threshold (its first u32, mW) or P-SEN-6 replaced where given."""
    from .encodings import simulated
    from .mgmt import FREEZE_SET
    from .t_mgmt import UNIT_IDS, simulated_prx2
    e = {p: (simulated_prx2() if p == "P-RX-2" else simulated(p)) for p in FREEZE_SET if p in UNIT_IDS}
    if sen3_mw is not None:
        e["P-SEN-3"] = _u32(sen3_mw) + e["P-SEN-3"][4:]
    if sen6 is not None:
        e["P-SEN-6"] = sen6
    return e


def plant(ctx, entries: dict, how: str = "power.cycle"):
    """cal.plant (reference model): the set stored as an earlier build wrote it, outside SET_CALIBRATION; then a
    start, at which the firmware checks it (0120)."""
    from .mgmt import calibration_payload
    from .p2 import wait_reachable
    ctx.fixture("cal.plant", set=calibration_payload(entries, date=1_764_547_200, source="earlier build").hex())
    ctx.fixture(how)
    wait_reachable(ctx, f"the start after the planted set ({how})", 40)


def start_lines(ctx, pid: str) -> int:
    """How many entries of the running run's log name the id."""
    from .t_stale import run_texts
    return sum(1 for t in run_texts(ctx) if pid in t)


@test("T-A1-107")
def t_a1_107(ctx: Ctx):
    """0119: with a simulated build P-RF-3 in mode 0, P_rf_off 500 mW (reference model), a set with a P-SEN-3 threshold
    of 600 mW gets 48 and changes nothing, one of 400 mW is accepted; a stored set with 600 mW written under a build
    without P-RF-3 counts P-SEN-3 as not held after the start, so tx bit 4 stays 0; with P-RF-3 in mode 1 the
    threshold has no such bound (A1.12 items 1 and 3)."""
    from .t_mgmt import SIM_NOTE, set_completes, tx_bit4
    from .t_update import secret, updating
    for fx in ("build.prf3", "cal.plant", "power.cycle"):
        ctx.need(fx)
    build0 = (ctx.endpoint.get("model") or {}).get("build_prf3", "mode1")
    s = secret(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
    try:
        ctx.fixture("build.prf3", value="mode0:500")
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("build P-RF-3 mode 0, P_rf_off 500 mW: a P-SEN-3 threshold of 600 mW gets 48",
                   cal_write(ctx, u, encoded_entries(600)), 48)
            ctx.eq("and changes nothing (GET_CALIBRATION as before)", cal_read(u), before)
            ctx.eq("a threshold of 400 mW: 0", cal_write(ctx, u, encoded_entries(400)), 0)
        if set_completes(ctx):
            ctx.notes.append(SIM_NOTE)
            with Host(ctx.net) as h:
                ctx.eq("with 400 mW the set completes the rule here: tx bit 4 = 1 (the control)", tx_bit4(h), 1)
        plant(ctx, encoded_entries(600))
        with Host(ctx.net) as h:
            ctx.eq("a stored set with 600 mW (an earlier build's): P-SEN-3 not held after the start, tx bit 4 = 0",
                   tx_bit4(h), 0)
        ctx.eq("the start logs P-SEN-3 (once)", start_lines(ctx, "P-SEN-3"), 1)
        ctx.fixture("build.prf3", value="mode1")
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("build P-RF-3 mode 1: a threshold of 600 mW has no such bound: 0",
                   cal_write(ctx, u, encoded_entries(600)), 0)
    finally:
        ctx.fixture("build.prf3", value=build0)
        with updating(ctx, s, restart_at_end=False) as u:
            put_back_calibration(ctx, u, before)


@test("T-A1-108")
def t_a1_108(ctx: Ctx):
    """0120: a stored set with a valid P-RX-2 and a P-SEN-6 this build refuses (a linear scale of 0, written under an
    earlier build; reference model): after the start DDC0 runs with P-RX-2, the P-SEN-6 registers stay invalid in
    SENSOR_VALID, tx bit 4 is 0, GET_CALIBRATION returns the set unchanged, and the log names P-SEN-6 once per start
    (A1.12 item 2; A1.7)."""
    from .mgmt import parse_calibration
    from .p2 import PORT_DDC0, ddc0_offered
    from .t_mgmt import tx_bit4
    from .t_update import secret, updating
    for fx in ("cal.plant", "power.cycle"):
        ctx.need(fx)
    SENSOR_VALID = 0x0307
    s = secret(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
    bad6 = bytes([1, 2, 0, 0]) + _u32(-50_000) + _u32(0)  # linear, scale 0: refused since spec dcfccb3
    planted = encoded_entries(sen6=bad6)
    try:
        for n, how in enumerate(("power.cycle", "power.cycle")):
            if n == 0:
                plant(ctx, planted, how)
            else:
                ctx.fixture(how)
                from .p2 import wait_reachable
                wait_reachable(ctx, f"a second start ({how})", 40)
            label = "after the start" if n == 0 else f"after a second start ({how})"
            with Host(ctx.net) as h:
                ctx.check(f"{label}: DDC0 offered by the stored P-RX-2 (record streams bit 0)", ddc0_offered(ctx, h), "")
                h.start()
                got = h.recv_alive(0.3, PORT_DDC0)
                ctx.check(f"{label}: DDC0 runs", len(got) > 0, f"{len(got)} DDC0 packets in 0.3 s")
                v = read(h, SENSOR_VALID)
                ctx.eq(f"{label}: the P-SEN-6 registers invalid (SENSOR_VALID bit 2)", None if v is None else v >> 2 & 1, 0)
                h.stop()
            with Host(ctx.net) as h:
                ctx.eq(f"{label}: tx bit 4 = 0", tx_bit4(h), 0)
            with updating(ctx, s, restart_at_end=False) as u:
                got = cal_read(u)
            ctx.eq(f"{label}: GET_CALIBRATION returns the set as stored (entries, date, source)",
                   None if got is None else parse_calibration(got)[1:], (1_764_547_200, "earlier build", planted))
            ctx.eq(f"{label}: the log names P-SEN-6 once in this start", start_lines(ctx, "P-SEN-6"), 1)
    finally:
        with updating(ctx, s, restart_at_end=False) as u:
            put_back_calibration(ctx, u, before)


# ---- 0146 (accepted 20 Dec 2026): P-RX-2's byte 0 bit 2, the FPGA's TX enable ([HIS] HIS 80) ------------------------
PRX2_TX_ENABLE, PRX2_RX_ENABLE = 0b100, 0b001  # byte 0 bits 2 and 0 of a rate's entry ([HIS] HIS 80, PROBABLE)
PRX2_RATE_INDEX = 1  # the entry the bench changes: the second, rate index 1 (byte 18 bits 7:6), 192 ksps (HIS 80)
INTERNAL_ERROR = 19  # Table B8-3, class 2
SENSOR_VALID = 0x0307


def prx2_entries(byte0: int, index: int = PRX2_RATE_INDEX) -> dict:
    """The simulated set with byte 0 of P-RX-2's entry for one offered rate replaced (Table P-1: flags, offset, two
    u32, then per rate byte 23, byte 0, bytes 9-18, the entry's rate in byte 18 bits 7:6 since spec 9b27f505; the
    simulated value has entries for rates 0 to 2, in that order)."""
    e = encoded_entries()
    v = bytearray(e["P-RX-2"])
    v[10 + 12 * index + 1] = byte0
    e["P-RX-2"] = bytes(v)
    return e


DDC_RATES = 0x10  # record ddc_rates (B4.8): bit 0 48, 1 96, 2 192, 3 384 ksps


def rate_bit(index: int) -> int:
    """The ddc_rates bit of a P-RX-2 entry's rate index ([HIS] HIS 80: 0 to 3 for 384 to 48 ksps)."""
    return 3 - index


def prx2_rate_cases(offered: int) -> dict[str, bytes]:
    """Spec d62e87bf: each offered rate exactly one entry, matched by byte 18 bits 7:6. From the simulated value (one
    entry per rate 0-3) and the lowest offered rate o: "a duplicate rate", another entry renamed to o; "a missing
    rate", o's entry left out. Each is a whole P-RX-2 value."""
    from .t_mgmt import simulated_prx2
    v = simulated_prx2()
    head, ents = v[:10], [bytearray(v[10 + 12 * i:22 + 12 * i]) for i in range((len(v) - 10) // 12)]
    o = next(i for i in range(4) if offered >> rate_bit(i) & 1)
    k = next(i for i, e in enumerate(ents) if e[11] >> 6 != o)
    dup = [bytearray(e) for e in ents]
    dup[k][11] = (dup[k][11] & 0x3F) | o << 6
    return {"a duplicate rate": head + b"".join(dup),
            "a missing rate": head + b"".join(e for e in ents if e[11] >> 6 != o)}


FRAME_LINE = re.compile(r"fpga: 0x01 frame written: rate index (\d+) byte 0 0x([0-9a-f]{2})")


def log_mark(ctx) -> int | None:
    """The reference model's last log entry number now (None elsewhere): frames_byte0 reads the lines after it."""
    from .core import is_model
    if not is_model(ctx.endpoint):
        return None
    from .t_log import entries
    log = entries(ctx)
    return log[-1][0] if log else -1


def frames_byte0(ctx, after: int | None = None) -> list[int | None] | None:
    """Byte 0 of every 0x01 frame written: on the reference model its log lines after entry `after` (log_mark, taken
    before the session; its record of the bus), else hw.trace (trace.frames_01) where the test has one; None where
    neither is there. Not "since the start entry": in a long run the start entry has left the model's log ring (512
    entries), and the full run of ec0b531c read no frame so."""
    from .core import is_model
    if is_model(ctx.endpoint):
        from .t_log import entries
        return [int(m.group(2), 16) for n, _, t in entries(ctx)
                if (after is None or n > after) and (m := FRAME_LINE.search(t))]
    if not ctx.trace_file:
        return None
    from .trace import frames_01, load
    return [b for _, b in frames_01(load(ctx.trace_file))]


def ddc0_session(ctx, rate: int = 192, then=None) -> tuple[int, int | None]:
    """A session with DDC0 at `rate` for 0.3 s (its set-up writes a frame where DDC0 is offered); `then(h)` after it,
    in the same session. (DDC0 packets received, STREAM_STATUS DDC0 reason)."""
    from .p2 import PORT_DDC0
    from .t_0142 import ddc0_reason
    with Host(ctx.net) as h:
        h.start(rate=rate)
        got = h.recv_alive(0.3, PORT_DDC0)
        reason = ddc0_reason(h)
        if then:
            then(h)
        h.stop()
    return len(got), reason


@test("T-A1-112")
def t_a1_112(ctx: Ctx):
    """0146: P-RX-2's byte 0 bit 2 (reference model; the bus on the emulator DDC0 build's hw.trace). SET_CALIBRATION
    with a P-RX-2 whose entry for one offered rate has byte 0 bit 2 set gets 48 and changes nothing; the same set with
    bit 2 clear and bit 0 set is accepted and its byte 0 written as stored; (spec d62e87bf) one with two entries naming
    the same rate, or an offered rate (record ddc_rates) with none, by byte 18 bits 7:6, gets 48 and changes nothing; a stored set with bit 2 set in one entry
    (cal.plant, as an earlier build would have written it) makes P-RX-2 not held at the next start, logged once with
    its id, DDC0 not offered (streams bit 0 = 0, STREAM_STATUS reason 2), the other entries used (SENSOR_VALID bits 0
    and 1 from P-SEN-1); with frame.fault setting bit 2 in a frame after the check at the write, the frame is not
    written and the radio enters the fault state with INTERNAL_ERROR (19, class 2); no 0x01 frame with bit 2 set is
    written in any case (A1.12 items 1 and 2, B6.1, A3.5, Table P-1 P-RX-2; [HIS] HIS 80). The set in force before is
    put back, after a power cycle that ends the class 2 fault. On the model the frames are its log lines, which a
    start empties: each phase's frames are read before the next start."""
    from .core import is_model
    from .p2 import PORT_DDC, ddc0_offered, ddc_specific, wait_reachable
    from .t_m3_faults import state
    from .t_update import secret, updating
    for fx in ("cal.plant", "power.cycle"):
        ctx.need(fx)
    from .p2 import need_record
    with Host(ctx.net) as h:
        offered = need_record(ctx, h).get(DDC_RATES, 0) & 0x0F
    if not offered:
        raise Skip("no DDC0 rate offered (record ddc_rates 0)")
    s = secret(ctx)
    with updating(ctx, s, restart_at_end=False) as u:
        before = cal_read(u)
    written: list[int | None] = []
    faulted = False
    try:
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq(f"P-RX-2 with byte 0 bit 2 set in the entry of rate index {PRX2_RATE_INDEX}: SET_CALIBRATION 48",
                   cal_write(ctx, u, prx2_entries(PRX2_TX_ENABLE | PRX2_RX_ENABLE)), 48)
            ctx.eq("and changes nothing (GET_CALIBRATION as before)", cal_read(u), before)
            for name, v in prx2_rate_cases(offered).items():  # spec d62e87bf: each offered rate exactly one entry
                e = dict(prx2_entries(0), **{"P-RX-2": v})
                ctx.eq(f"P-RX-2 with {name} (byte 18 bits 7:6; offered ddc_rates {offered:#x}): SET_CALIBRATION 48",
                       cal_write(ctx, u, e), 48)
                ctx.eq(f"and changes nothing ({name})", cal_read(u), before)
            ok = ctx.eq("the same set with bit 2 clear and bit 0 set: 0",
                        cal_write(ctx, u, prx2_entries(PRX2_RX_ENABLE)), 0)
        if ok:
            mark = log_mark(ctx)
            n, reason = ddc0_session(ctx)
            ctx.check("with it DDC0 runs (a session at 192 ksps)", n > 0, f"{n} DDC0 packets, reason {reason}")
            b0 = frames_byte0(ctx, mark)
            if b0 is None:
                ctx.part("byte 0 written as stored: no record of the bus here (no hw.trace for this test)")
            else:
                written += b0
                ctx.check("its byte 0 written as stored (0x01) in the frame of the set-up", PRX2_RX_ENABLE in b0,
                          f"byte 0 of the frames written: {[None if b is None else hex(b) for b in b0]}")
        plant(ctx, prx2_entries(PRX2_TX_ENABLE))
        with Host(ctx.net) as h:
            ctx.check("a stored P-RX-2 with bit 2 set in one entry: not held after the start, DDC0 not offered "
                      "(record streams bit 0 = 0)", not ddc0_offered(ctx, h), "")
        held = {}
        mark = log_mark(ctx)
        n, reason = ddc0_session(ctx, then=lambda h: held.update(sv=read(h, SENSOR_VALID)))
        ctx.eq("STREAM_STATUS DDC0 reason 2 (not offered)", reason, 2)
        ctx.eq("no DDC0 packet", n, 0)
        sv = held.get("sv")
        ctx.check("the other entries used: P-SEN-1 in force (SENSOR_VALID bits 0 and 1)",
                  sv is not None and sv & 0b11 == 0b11, f"SENSOR_VALID {sv if sv is None else hex(sv)}")
        ctx.eq("the start logs P-RX-2 once", start_lines(ctx, "P-RX-2"), 1)
        if is_model(ctx.endpoint):  # the trace holds the whole test: read once at the end there
            written += frames_byte0(ctx, mark) or []
        if "frame.fault" not in ctx.endpoint.get("fixtures", []):
            ctx.part("a fault setting bit 2 after the check at the write: needs frame.fault (reference model)")
        else:
            with updating(ctx, s, restart_at_end=False) as u:
                ok = ctx.eq("a set with bit 2 clear written again: 0", cal_write(ctx, u, prx2_entries(PRX2_RX_ENABLE)), 0)
            if ok:
                st = {}

                def inject(h):
                    ctx.fixture("frame.fault")
                    h.send(PORT_DDC, ddc_specific(96))  # a new set-up: its frame gets bit 2 after the write check
                    h.recv_alive(0.3)
                    st.update(state(h))
                mark = log_mark(ctx)
                ddc0_session(ctx, then=inject)
                faulted = True
                ctx.eq("bit 2 set in a frame after the check at the write: the fault state with INTERNAL_ERROR, class 2 "
                       "(SAFETY_STATE, FAULT_CODE, FAULT_CLASS)", (st.get("safety"), st.get("code"), st.get("class")),
                       (1, INTERNAL_ERROR, 2))
                if is_model(ctx.endpoint):
                    from .t_log import entries
                    ctx.check("and that frame not written (the log)",
                              any(n > mark and "bit 2 set not written" in t for n, _, t in entries(ctx)), "")
                    written += frames_byte0(ctx, mark) or []
        if not is_model(ctx.endpoint):
            written += frames_byte0(ctx) or []
        bad = [b for b in written if b is None or b & PRX2_TX_ENABLE]
        ctx.check("no 0x01 frame with byte 0 bit 2 set written in any case", bool(written) and not bad,
                  f"{len(written)} frames, byte 0 {sorted({hex(b) for b in written if b is not None})}, "
                  f"{len(bad)} with bit 2 set or not read")
    finally:
        if "frame.fault" in ctx.endpoint.get("fixtures", []):
            ctx.fixture("frame.fault", clear=True)
        if faulted:
            ctx.fixture("power.cycle")  # the class 2 fault ends only by a reset
            wait_reachable(ctx, "a power cycle after INTERNAL_ERROR", 40)
        with updating(ctx, s, restart_at_end=False) as u:
            put_back_calibration(ctx, u, before)


# ---- 0125 (accepted 6 Dec 2026): RF_PATH_TEST ---------------------------------------------------------------------
RX_LEVELS = {"PF4": 1, "PF6": 0, "PC7": 0, "PH11": 0}  # HIS 85's T/R lines at their receive levels (Table A3-6b)


def rf_outputs(ctx) -> tuple:
    """(T/R lines, chain A output enable PA10 as its pin level, 1 high = outputs disabled (testlist-format hw.observe,
    HIS 85), its last frame, PB14, bias ever non-zero) from hw.observe."""
    o = ctx.fixture("hw.observe") or {}
    a, dac = o.get("spi1_a") or {}, o.get("pa_dac") or {}
    return o.get("tr_lines"), a.get("oe_PA10"), a.get("last_frame"), dac.get("reset_PB14"), dac.get("bias_nonzero_ever")


@test("T-A1-109", whole=True)
def t_a1_109(ctx: Ctx):
    """A release build answers RF_PATH_TEST with 16. A measurement build (reference model) accepts it with the flag
    cleared and no session, and its reply carries the uptime. During the test state the TX path check raises no
    TX_PATH_NOT_BLOCKED for the T/R lines and PA10 it sets, but still judges PB14 low and the bias DAC at 0. The outputs
    return to their Table A3-6b levels 2 s after the last command, at frame 0 with T/R state 0, and at a session start.
    It is refused with 57 in a session, 50 while armed, 48 under the flag, 48 while SAFETY_STATE is 1 (fault, no output
    driven; 6e087db) and 17 for a wrong length (Table A1-2; Annex P "Measurement build"; Table A3-6b; 0125). The
    outputs are read with hw.observe."""
    from .core import radio_wait
    from .t_m3_faults import FAULT_CODE
    from .t_update import secret, updating
    s = secret(ctx)
    st = lambda r: r["status"] if r else None
    if not measurement_build(ctx):
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("a release build: RF_PATH_TEST answered 16 (unknown command)", st(u.req("RF_PATH_TEST", b"\x41\x01")), 16)
        ctx.part("the measurement build's half: judged on a measurement build")
        return
    ctx.need("hw.observe")
    tx_levels = {k: 1 - v for k, v in RX_LEVELS.items()}
    with updating(ctx, s, restart_at_end=False) as u:
        meas_flag(u, 0)  # the flag cleared
        r = u.req("RF_PATH_TEST", b"\x41\x01")
        ctx.eq("a measurement build, flag cleared, no session: accepted", st(r), 0)
        ctx.eq("the reply carries the uptime (u64, us)", len((r or {}).get("payload") or b""), 8)
        tr, pa10, frame, pb14, bias = rf_outputs(ctx)
        ctx.eq("in the test state: the T/R lines at their transmit levels (T/R state 1)", tr, tx_levels)
        ctx.eq("chain A: the frame latched with PA10 enabled (low, 0)", (pa10, frame), (0, 0x41))
        ctx.eq("PB14 held low, the bias DAC never above 0", (pb14, bias), (0, False))
        u.req("GET_CHALLENGE")  # keeps the state (0125; 92bc86d)
    radio_wait(ctx, 2.3)
    tr, pa10, frame, pb14, bias = rf_outputs(ctx)
    ctx.eq("2 s after the last RF_PATH_TEST: the T/R lines at their receive levels, PA10 disabled (high, 1)", (tr, pa10),
           (RX_LEVELS, 1))
    with updating(ctx, s, restart_at_end=False) as u:
        ctx.eq("a second test state (frame 0x02, T/R 0): accepted", st(u.req("RF_PATH_TEST", b"\x02\x00")), 0)
        ctx.eq("then frame 0 with T/R 0: accepted", st(u.req("RF_PATH_TEST", b"\x00\x00")), 0)
        ctx.eq("frame 0 with T/R 0 ends it: PA10 disabled (high, 1)", rf_outputs(ctx)[1], 1)
        ctx.eq("a test state again (frame 0x04, T/R 1)", st(u.req("RF_PATH_TEST", b"\x04\x01")), 0)
        ctx.eq("a wrong length: 17", st(u.req("RF_PATH_TEST", b"\x04")), 17)
    with Host(ctx.net) as h:
        session(h)  # a session start ends it
        tr, pa10 = rf_outputs(ctx)[:2]
        ctx.eq("a session start ends the test state: receive levels, PA10 disabled (high, 1)", (tr, pa10), (RX_LEVELS, 1))
        ctx.check("no TX_PATH_NOT_BLOCKED from the test state (FAULT_CODE not 16)", read(h, FAULT_CODE) != 16,
                  f"FAULT_CODE {read(h, FAULT_CODE)}")
        with updating(ctx, s, restart_at_end=False) as u:
            h.keepalive()
            ctx.eq("while a P2 session runs: 57", st(u.req("RF_PATH_TEST", b"\x04\x01")), 57)
        h.stop()
    with updating(ctx, s) as u:  # a RESTART at the end: 0105's "first setting after a reset" back for the next test
        code, _, _ = meas_flag(u, 5_000, 25)
        if ctx.eq("the measurement flag set (5 W, drive cap 25)", code, 0):
            ctx.eq("under the flag: 48", st(u.req("RF_PATH_TEST", b"\x04\x01")), 48)
        meas_flag(u, 0)
    forced(ctx, s, st)
    in_fault(ctx, s, st)
    ctx.part("50 while armed: an armed owner always has a P2 session, so 57 comes first (Table A1-3)")


BIAS_CHANNELS = (2, 7, 8)  # the PA bias DAC channels (A3.6b; Table A3-6)
FORCE_MS = 40  # radio ms a force is held: the fault comes within 20 ms of a mismatch of 20 ms or more (A3.6b, c245f5e)
BIAS_FORCED = 1023  # the 10-bit DAC's top word (dac.force refuses values outside 0..1023; emu/bench 4a5336e), above the
# PA model's dead zone on every bias channel (channel 2 above 450, 7 and 8 above 800: emu's placeholders)


def forced(ctx, s: bytes, st):
    """T-A1-109: during the test state the TX path check still judges PB14 low and the bias DAC at 0 (A3.6b; 0125).
    Emulator: PB14 held high from outside (gpio.force, the pin level) and each bias channel given a non-zero word
    (dac.force with hold: the image's next latch would otherwise replace a single write; emu/bench 4a5336e) for 40 ms
    of radio time in a test state with T/R state 1, then released. The fault is class 2 and
    stays until a reset, so FAULT_CODE is read in the session whose start ends the test state: 16
    (TX_PATH_NOT_BLOCKED). A RESTART clears it, and the next case starts clean."""
    from .t_a3 import fault16, faults, wait_radio
    from .t_update import updating
    fx = ctx.endpoint.get("fixtures", [])
    cases = []
    if "gpio.force" in fx:
        cases.append(("PB14 held high (gpio.force)", lambda: ctx.fixture("gpio.force", pin="PB14", level=1, target="idr"),
                      lambda: ctx.fixture("gpio.force", pin="PB14", level=None, target="idr")))
    else:
        ctx.part("'still judges PB14 low' in the test state: needs gpio.force (emulator)")
    if "dac.force" in fx:
        for ch in BIAS_CHANNELS:
            cases.append((f"bias DAC channel {ch} non-zero (dac.force)",
                          lambda ch=ch: ctx.fixture("dac.force", channel=ch, value=BIAS_FORCED, hold=True),
                          lambda ch=ch: ctx.fixture("dac.force", channel=ch, value=None)))
    else:
        ctx.part("'still judges the bias DAC at 0' in the test state: needs dac.force (emulator)")
    for label, force, release in cases:
        with updating(ctx, s, restart_at_end=False) as u:
            if not ctx.eq(f"{label}: a test state with T/R state 1 first: accepted", st(u.req("RF_PATH_TEST", b"\x41\x01")), 0):
                continue
            force()
            try:
                wait_radio(ctx, FORCE_MS)
            finally:
                release()
        code, flags = faults(ctx)  # its session start ends the test state; the class 2 fault stays
        ctx.check(f"in the test state, {label}: FAULT_CODE 16 TX_PATH_NOT_BLOCKED", fault16(code, flags),
                  f"FAULT_CODE {code}, FAULT_FLAGS {flags}")
        with updating(ctx, s):  # a RESTART ends the fault
            pass
        code, flags = faults(ctx)
        ctx.check(f"{label}: after a RESTART with the force released the fault is gone", not fault16(code, flags),
                  f"FAULT_CODE {code}, FAULT_FLAGS {flags}")


LATCHES = ("PD13", "PG2", "PG5")  # the ATU latch strobes, in RF_PATH_TEST's order (0127)


def in_fault(ctx, s: bytes, st):
    """T-A1-109 (6e087db): while SAFETY_STATE is 1 (fault), RF_PATH_TEST gets 48 and drives nothing. The fault: a
    processor watchdog reset, seen at the start as WDT_RESET_AT_START (class 1, A3.5); asked with no session (57 comes
    first), then SAFETY_STATE read in a session; a power cycle ends it (t_m3_faults.leave)."""
    from .t_m3_faults import SAFETY_STATE
    from .t_update import updating
    label = "while SAFETY_STATE is 1 (a fault)"
    if not all(f in ctx.endpoint.get("fixtures", []) for f in ("reset.wdt", "power.cycle", "sensor.set")):
        ctx.part(f"{label}: 48 not judged: needs reset.wdt, power.cycle and sensor.set")
        return
    from .p2 import wait_reachable
    ctx.fixture("reset.wdt")
    wait_reachable(ctx, "a watchdog reset")
    try:
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq(f"{label}: 48", st(u.req("RF_PATH_TEST", b"\x41\x01")), 48)
        tr, pa10, frame = rf_outputs(ctx)[:3]
        ctx.eq(f"{label}: nothing driven (receive levels, PA10 disabled, high, 1)", (tr, pa10), (RX_LEVELS, 1))
        with Host(ctx.net) as h:
            session(h)
            ctx.eq(f"{label}: the setup: SAFETY_STATE 1 after the watchdog reset", read(h, SAFETY_STATE), 1)
            h.stop()
    finally:
        leave(ctx)


def latch_obs(ctx) -> tuple[dict, dict | None, dict]:
    """hw.observe: the strobe pulses per latch, the latched values where the runner gives them (atu_latch_values,
    reference model), and the pins."""
    o = ctx.fixture("hw.observe") or {}
    return o.get("atu_latch_writes") or {}, o.get("atu_latch_values"), o


@test("T-A1-111", whole=True)
def t_a1_111(ctx: Ctx):
    """A measurement build (reference model) accepts the 5-byte RF_PATH_TEST with T/R state 0: the three latch values
    reach PD13, PG2 and PG5 with one strobe pulse each, PB14 stays low, and the log names the three values. With T/R
    state 1 it gets 48; 3 or 4 bytes get 17. After the test state ends, the strobes are inactive, ATU_STATE reads 5,
    and an arm under the measurement flag is rejected with NOT_CALIBRATED until the next start; after a RESTART the
    arm is accepted again. A 2-byte command writes no latch (Table A1-2; Annex P "Measurement build"; A3.9b; 0127).
    Ends with a RESTART: the latches' arm lock and 0105's "first setting after a reset" are back for the next test."""
    from .core import radio_wait
    from .mgmt import read_log
    from .t_atu import atu_state
    from .t_stored import restart_cmd
    from .t_update import secret, updating
    s = secret(ctx)
    st = lambda r: r["status"] if r else None
    values = b"\x5a\xa5\x0f"
    if not measurement_build(ctx):
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("a release build: the 5-byte RF_PATH_TEST answered 16", st(u.req("RF_PATH_TEST", b"\x00\x00" + values)), 16)
        ctx.part("the measurement build's half: judged on a measurement build")
        return
    ctx.need("hw.observe")
    w0 = latch_obs(ctx)[0]
    try:
        with updating(ctx, s, restart_at_end=False) as u:
            meas_flag(u, 0)  # the flag cleared
            ctx.eq("a 2-byte command: accepted", st(u.req("RF_PATH_TEST", b"\x41\x01")), 0)
            ctx.eq("a 2-byte command writes no latch (hw.observe atu_latch_writes)", latch_obs(ctx)[0], w0)
            ctx.eq("the 5-byte form with T/R 1: 48", st(u.req("RF_PATH_TEST", b"\x41\x01" + values)), 48)
            for n in (3, 4):
                ctx.eq(f"{n} bytes: 17", st(u.req("RF_PATH_TEST", (b"\x41\x00" + values)[:n])), 17)
            ctx.eq("the refused commands write no latch", latch_obs(ctx)[0], w0)
            first = len(read_log(u.c))
            r = u.req("RF_PATH_TEST", b"\x00\x00" + values)
            ctx.eq("the 5-byte form with T/R 0 (frame 0): accepted", st(r), 0)
            ctx.eq("its reply carries the uptime (u64, us)", len((r or {}).get("payload") or b""), 8)
            w1, v1, o = latch_obs(ctx)
            ctx.eq("one strobe pulse each on PD13, PG2 and PG5", {k: w1.get(k, 0) - w0.get(k, 0) for k in LATCHES},
                   {k: 1 for k in LATCHES})
            if v1 is None:
                ctx.part("the latched values: the runner's hw.observe gives no atu_latch_values")
            else:
                ctx.eq("the three values latched in PD13, PG2, PG5", [v1.get(k) for k in LATCHES], list(values))
            ctx.eq("PB14 stays low", (o.get("pa_dac") or {}).get("reset_PB14"), 0)
            texts = [t for _, _, t in read_log(u.c, first)]
            at = next((i for i, t in enumerate(texts) if t.startswith("rf-path test: frame 0x00 tr 0 source ")), None)
            ctx.check("the log names the three values: 'rf-path test: frame 0x00 tr 0 source ...', then as the next "
                      "entry 'rf-path test latches 0x5a 0xa5 0x0f' (A1.7; 6e087db)",
                      at is not None and texts[at + 1:at + 2] == ["rf-path test latches 0x5a 0xa5 0x0f"], f"{texts[-4:]}")
        radio_wait(ctx, 2.3)  # the test state ends 2 s after the last command
        o = latch_obs(ctx)[2]
        pins = o.get("pins") or {}
        ctx.eq("after the test state: the strobes inactive (high)", [(pins.get(k) or {}).get("level") for k in LATCHES],
               [1, 1, 1])
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("the measurement flag set (5 W, drive cap 25)", meas_flag(u, 5_000, 25)[0], 0)
        with Host(ctx.net) as h:
            o_, arm, rec = bare_owner(ctx, h, arm=True)
            ctx.eq("ATU_STATE reads 5", atu_state(h), 5)
            ctx.eq("an arm under the flag: rejected with NOT_CALIBRATED", None if arm is None else (arm & 0xF, arm >> 8 & 0xFF),
                   (0, NOT_CALIBRATED_ARM))
            h.stop()
        if not restart_cmd(ctx, s):
            return
        from .p2 import wait_reachable
        wait_reachable(ctx, "RESTART")
        with updating(ctx, s, restart_at_end=False) as u:
            ctx.eq("after the RESTART: the flag set again", meas_flag(u, 5_000, 25)[0], 0)
        with Host(ctx.net) as h:
            o_, arm, rec = bare_owner(ctx, h, arm=True)
            ctx.eq("after the RESTART: the arm under the flag accepted", None if arm is None else arm & 0xF, 1)
            h.stop()
    finally:
        with updating(ctx, s):  # a RESTART at the end: the next test starts with no latch lock and a fresh flag
            pass
    ctx.notes.append("ATU_STATE 5 is also the state of a build without P-ATU-1; on such a build the read shows no change")
