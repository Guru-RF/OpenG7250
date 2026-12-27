"""M3 safety tests of A3.1a (the key conditions, an edge needed after a blocked request) that the catalogue puts on
the radio: T-A3-08, T-A3-16, T-A3-48. Checked first on the reference model with TX unlocked. The inhibit comes from
a limit (PA temperature above T3, the supply voltage; Table A3-2), so it needs sensor.set: a part until then.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, test
from .p2 import (ARM_MAGIC, ARM_REJECT, PORT_DISC, PORT_DUC, TX_ARM, TX_ARM_STATE, Host, duc_specific, general,
                 need_token, value)
from .t_atu import ATU_TUNE, F_TX, tx_state
from .t_cw import BREAK_IN, CWX, DOT
from .t_m3_atu import CLASS_CW, CLASS_SSB, SRC_CWX, SRC_PTT, Owner, keyed_by, rejected

# the same tx_band entry as F_TX (Table A3-0: 14.000-14.350 MHz) and the same RF-path state: 20 kHz, inside one ATU
# memory slot (the model's 100 kHz placeholder; HIS-08 decides the slot). A retune to a frequency with another stored
# ATU state is a recall and unkeys with reason 6 (A3.9): at 14.20 MHz that happened after any test that tuned there.
F_RETUNE = 14.07e6
F_OUT = 13.5e6  # outside every transmit range of Table A3-0
HANG_MS = 200


def keyed(h: Host):
    return keyed_by(tx_state(h))


@test("T-A3-08", whole=True, iq="quiet")  # "followed" a part (the frequency in use not shown); I&Q holds the key
def t_a3_08(ctx: Ctx):
    """While keyed, a DUC0 retune inside the same transmit range and RF-path state is followed without unkey. The
    retune stays inside one ATU memory slot (F_RETUNE), so no stored ATU state is recalled."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the key on emu-keys judged by TX_STATE; the supply inhibit by a raw word through tb's simulated set; no RF measured")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_SSB)
        o.set(ptt=True)
        o.idle(0.1)
        ts0 = tx_state(h)
        if ctx.eq("keyed by PTT on 14.05 MHz", keyed_by(ts0), (1, SRC_PTT)):
            last = (ts0 >> 16) & 0xFF  # [23:16] is the last unkey reason: it must not change (no unkey)
            for f in (F_RETUNE, F_TX):
                o.set(duc0_hz=f)
                o.idle(0.1)
                ts = tx_state(h)
                ctx.eq(f"retuned to {f / 1e6:.2f} MHz (the same tx_band entry): still keyed by PTT, the last unkey "
                       "reason unchanged", None if ts is None else (ts & 1, (ts >> 8) & 0xF, (ts >> 16) & 0xFF),
                       (1, SRC_PTT, last))
        o.set(ptt=False)
        h.stop()
    ctx.part("that the retune is followed (the DUC0 frequency in use) is not visible here: neither the reference "
             "model nor the emulator offers the frequency in use; judged: no unkey")


def blocked_then_edge(ctx, label: str, block, clear, cw: bool = False):
    """A request held across the condition: no key while it stands, none when it clears, a new 0->1 edge keys."""
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_CW if cw else CLASS_SSB, cw_opts=BREAK_IN if cw else 0, hang=HANG_MS if cw else 0)
        if cw:
            o.write([])  # nothing; the DUC-specific of setup set break-in, iambic clear (a straight key)
        block(o)
        o.set(**({"cwx": CWX | DOT} if cw else {"ptt": True}))
        o.idle(0.1)
        ctx.eq(f"{label}: the request held does not key", keyed(h)[0] if keyed(h) else None, 0)
        clear(o)
        o.idle(0.15)
        ctx.eq(f"{label}: the condition cleared, the request still held: no key", keyed(h)[0] if keyed(h) else None, 0)
        o.set(**({"cwx": 0} if cw else {"ptt": False}))
        o.idle(0.05 if not cw else 0.3)
        o.set(**({"cwx": CWX | DOT} if cw else {"ptt": True}))
        o.idle(0.1)
        ctx.eq(f"{label}: a new 0->1 edge keys", keyed(h), (1, SRC_CWX if cw else SRC_PTT))
        o.set(**({"cwx": 0} if cw else {"ptt": False}))
        h.stop()


def conditions(cw: bool):
    """(label, block, clear) for the conditions of A3.1a a host can set and clear over P2."""
    duc = (lambda o, **k: (o.h.send(PORT_DUC, duc_specific(cw=BREAK_IN if cw else 0, speed=20, weight=50,
                                                           hang=HANG_MS if cw else 0, **k)), o.h.drain(0.03)))
    out = [("PA enable 0 (General byte 58)", lambda o: o.h.send(PORT_DISC, general(pa=False)),
            lambda o: o.h.send(PORT_DISC, general(pa=True))),
           ("DUC0 outside the transmit ranges", lambda o: o.set(duc0_hz=F_OUT), lambda o: o.set(duc0_hz=F_TX))]
    if not cw:
        out += [("EER standing (DUC-specific byte 5 bit 0)", lambda o: duc(o, eer=True), lambda o: duc(o)),
                ("a DUC rate refusal standing", lambda o: duc(o, rate=100), lambda o: duc(o))]
    return out


@test("T-A3-16", whole=True)
def t_a3_16(ctx: Ctx):
    """A PTT bit held at 1 under a condition of A3.1a does not key when the condition clears; a new edge keys."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the key on emu-keys judged by TX_STATE; the supply inhibit by a raw word through tb's simulated set; no RF measured")
    ctx.part("0084: a PTT held in a band at 0 W: the band reopens only by a C-3 change, refused with 57 while the "
             "P2 session runs, so the condition cannot clear under a held PTT")
    for label, block, clear in conditions(cw=False):
        blocked_then_edge(ctx, label, block, clear)
    # unarmed: an arm needs PTT 0 (B10.2 item 4), so the condition cannot clear while the PTT is held
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_SSB, arm=False)
        o.set(ptt=True)
        o.idle(0.1)
        ctx.eq("unarmed: the PTT held does not key", keyed(h)[0] if keyed(h) else None, 0)
        tok = need_token(ctx, h)
        st = value(o.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        ctx.eq("unarmed: an arm with the PTT held is rejected with PTT_ACTIVE, nothing keys",
               (None if st is None else (st & 0xF, ARM_REJECT.get((st >> 8) & 0xFF)), keyed(h)[0] if keyed(h) else None),
               ((0, "PTT_ACTIVE"), 0))
        o.set(ptt=False)
        o.idle(0.05)
        tok = need_token(ctx, h)
        st = value(o.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        ctx.eq("unarmed: with the PTT released the arm is accepted", None if st is None else st & 0xF, 1)
        o.idle(0.05)
        o.set(ptt=True)
        o.idle(0.1)
        ctx.eq("unarmed: then a new 0->1 edge keys", keyed(h), (1, SRC_PTT))
        o.set(ptt=False)
        h.stop()
    if "sensor.set" in ctx.endpoint.get("fixtures", []):
        from .t_m3_faults import NORMAL, sensor_settle, sensors, wait_radio

        def over(o):  # an over-voltage: UNKEY with inhibit, no fault (Table A3-2)
            sensors(ctx, supply_mv=20_000)
            sensor_settle(ctx, o)  # 50 ms on the model, a few conversions on the emulator

        def back(o):  # inside the range for 2 s of radio time lifts the inhibit (Table A3-2)
            sensors(ctx, supply_mv=NORMAL["supply_mv"])
            wait_radio(o, 2.3)
        try:
            blocked_then_edge(ctx, "inhibited (supply over-voltage)", over, back)
        finally:
            sensors(ctx, **NORMAL)
    else:
        ctx.part("while inhibited: the inhibit comes from a limit (Table A3-2) and needs sensor.set")


@test("T-A3-48", whole=True)
def t_a3_48(ctx: Ctx):
    """CW break-in, hang delay 200 ms, CWX: an element under a condition of A3.1a does not key, and keys again only
    after a new paddle closure; ATU_TUNE = 1 during the hang delay gets KEYED (A3.1a, A3.4d, A3.9b)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the key on emu-keys judged by TX_STATE; the supply inhibit by a raw word through tb's simulated set; no RF measured")
    for label, block, clear in conditions(cw=True):
        blocked_then_edge(ctx, f"CWX, {label}", block, clear, cw=True)
    if "sensor.set" in ctx.endpoint.get("fixtures", []):
        from .t_m3_faults import NORMAL, sensor_settle, sensors, wait_radio

        def over(o):
            sensors(ctx, supply_mv=20_000)
            sensor_settle(ctx, o)

        def back(o):
            sensors(ctx, supply_mv=NORMAL["supply_mv"])
            wait_radio(o, 2.3)
        try:
            blocked_then_edge(ctx, "CWX, inhibited (supply over-voltage)", over, back, cw=True)
        finally:
            sensors(ctx, **NORMAL)
    else:
        ctx.part("while inhibited: needs sensor.set (a limit inhibit, Table A3-2)")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_CW, cw_opts=BREAK_IN)
        h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=HANG_MS))
        o.set(cwx=CWX | DOT)
        o.idle(0.06)
        o.set(cwx=0)
        o.idle(0.03)  # inside the element or the 200 ms hang delay after it: keyed (A3.4d)
        from .t_m3_atu import uncalibrated
        if not uncalibrated(ctx, h, "ATU_TUNE = 1 during the hang delay", "KEYED"):  # spec f16be97d
            ans = o.write([(ATU_TUNE, 1)])
            ctx.check("ATU_TUNE = 1 during the hang delay: KEYED (A3.9b item 1)", rejected(ans, "KEYED"), f"{ans}")
        h.stop()
    ctx.notes.append("KEY and the hardware keyer: KEY is no requester in v1.0 (0030); CWX only")
