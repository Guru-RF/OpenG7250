"""Branch tb/proposed (item 4): the bench side of the proposed decisions 0084-0108 (spec's dry run applied/all). A
new row runs only on a reference model that follows its decision (`--proposed <id>`, listed in the endpoint's
`model.proposed`); a changed row judges its new part only there and names it a part elsewhere. Nothing here changes
what tb/v1.1 judges.

Batch 1: 0107 (T-A3-68, T-B8-13) and 0091 (T-B8-14).

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

from .core import Ctx, Skip, test
from .p2 import ARM_MAGIC, TX_ARM, TX_ARM_STATE, Host, need_token, value
from .t_atu import read, tx_state
from .t_m3_atu import CLASS_SSB, Owner
from .t_m3_faults import NORMAL, fresh, leave, sensors, wait_radio

TRIP_COUNT, LIMIT_STATUS, LIMIT_INHIBIT = 0x0214, 0x0220, 0x0221
PA_TEMP_ID, SUPPLY_ID = 3, 5  # Table B8-3 limit ids
INHIBITED_ARM = 5  # TX_ARM_STATE [15:8]
T1, T3, T4, HYST = 50_000, 70_000, 80_000, 5_000  # the model's simulated thresholds (m degC)


def proposed(ctx, sw: str) -> bool:
    return sw in ((ctx.endpoint.get("model") or {}).get("proposed") or [])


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
    need_proposed(ctx, "0107a")
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            r0 = regs(o)
            sensors(ctx, pa_temp_mc=T3 + 2_000)
            o.idle(0.05)
            r = regs(o)
            ctx.eq("T3 crossed unkeyed: LIMIT_INHIBIT bit 3, TRIP_COUNT unchanged",
                   (bit(r["inhibit"], PA_TEMP_ID), r["trips"]), (1, r0["trips"]))
            sensors(ctx, pa_temp_mc=T4 + 2_000)
            o.idle(0.05)
            ctx.eq("T4 unkeyed: TRIP_COUNT + 1 (the fault entry)", regs(o)["trips"], (r0["trips"] or 0) + 1)
            h.stop()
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
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)

            def state():
                r, ts = regs(o), tx_state(h)
                return bit(r["inhibit"], PA_TEMP_ID), bit(r["inhibit"], SUPPLY_ID), bit(ts, 5), r

            sensors(ctx, pa_temp_mc=T3)
            o.idle(0.05)
            ctx.eq("at T3: bit 3 set, TX_STATE bit 5 the OR", state()[:3], (1, 0, 1))
            sensors(ctx, pa_temp_mc=T3 - HYST - 1_000)
            o.idle(0.05)
            ctx.eq("below T3 minus the hysteresis: bit 3 cleared, TX_STATE bit 5 0", state()[:3], (0, 0, 0))
            sensors(ctx, supply_mv=16_500)
            o.idle(0.05)
            ctx.eq("supply over-voltage: bit 5 set, TX_STATE bit 5 the OR", state()[:3], (0, 1, 1))
            sensors(ctx, supply_mv=13_800)
            wait_radio(o, 2.3)  # with keepalives (the P2 watchdog would end the session)
            ctx.eq("2 s inside the range: bit 5 cleared", state()[:3], (0, 0, 0))
            if proposed(ctx, "0107a"):
                sensors(ctx, pa_temp_mc=T1 + 1_000)
                o.idle(0.05)
                sensors(ctx, pa_temp_mc=T1 - HYST + 1_000)  # below T1, inside the hysteresis
                o.idle(0.05)
                warn_kept = bit(state()[3]["status"], PA_TEMP_ID)
                sensors(ctx, pa_temp_mc=T1 - HYST - 1_000)
                o.idle(0.05)
                ctx.eq("0107: WARN kept below T1 inside the hysteresis, lifted below T1 minus it",
                       (warn_kept, bit(state()[3]["status"], PA_TEMP_ID)), (1, 0))
            h.stop()
        if proposed(ctx, "0107a"):
            from .t_update import secret, updating
            try:
                s = secret(ctx)
            except Skip as e:
                ctx.part(f"0107: the arm after a RESTART at T3 minus the hysteresis: no management secret ({e})")
                return
            sensors(ctx, pa_temp_mc=T3 - HYST + 1_000)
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
        else:
            ctx.part("0107's parts (WARN's hysteresis; the inhibit kept over a RESTART): needs --proposed 0107a")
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
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            o.set(ptt=True)
            o.idle(0.1)
            sensors(ctx, supply_mv=11_000)  # under the range, above the lower value: REDUCE
            o.idle(0.05)
            ctx.eq("under-voltage REDUCE while keyed: still keyed, no inhibit", ((tx_state(h) or 0) & 1,
                   bit(regs(o)["inhibit"], SUPPLY_ID)), (1, 0))
            sensors(ctx, supply_mv=10_000)  # below the lower value: UNKEY with inhibit
            o.idle(0.05)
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
            if proposed(ctx, "0091a"):
                sensors(ctx, supply_mv=10_000)
                o.idle(0.05)
                st = read(h, TX_ARM_STATE)
                ctx.eq("0091: unkeyed below the lower value: bit 5 set, the armed radio shows state 2",
                       (bit(regs(o)["inhibit"], SUPPLY_ID), None if st is None else st & 0xF), (1, 2))
                h.stop()
            else:
                h.stop()
                ctx.part("0091's parts (the unkeyed under-voltage inhibit): needs --proposed 0091a")
                return
        if proposed(ctx, "0091a"):
            with Host(ctx.net) as h:
                o = owner(ctx, h, arm=False)
                tok = need_token(ctx, h)
                st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
                ctx.eq("0091: an arm while below the lower value: INHIBITED",
                       None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, INHIBITED_ARM))
                sensors(ctx, supply_mv=13_800)
                wait_radio(o, 2.3)
                sensors(ctx, supply_mv=11_000)  # between the lower value and the range, unkeyed
                o.idle(0.05)
                ctx.eq("0091: unkeyed between the lower value and the range: nothing set",
                       bit(regs(o)["inhibit"], SUPPLY_ID), 0)
                h.stop()
    finally:
        leave(ctx)
