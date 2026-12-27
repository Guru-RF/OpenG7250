"""M3 safety tests of A3.9b (the ATU tune cycle) that the catalogue puts on the radio: T-A3-17, T-A3-43, T-A3-50.
Checked first on the reference model with TX unlocked (catalogue `also`: host). On a radio before calibration
the setup is blocked by the freeze (Annex P: record tx bit 4 = 0) and the radio target's TX guard refuses
ATU_TUNE = 1, PTT and CWX (testbench/radio.py).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import Ctx, Skip, test
from .p2 import (ARM_MAGIC, PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS,
                 TX_STATE, Host, ddc_specific, duc_specific, general, high_priority, need_record, need_token,
                 parse_regs, value, write_status)
from .t_atu import ATU_STATE, ATU_TUNE, F_TX, NOOP_S, atu_state, read, tx_state
from .t_cw import BREAK_IN, CWX, DOT, pending_reason  # noqa: F401 (unit tests patch it here)

SRC_PTT, SRC_CWX, SRC_ATU = 1, 2, 4  # TX_STATE [11:8] (Table B8-2)
CLASS_SSB, CLASS_CW = 1, 2  # TX_MODE_CLASS
HP_EVERY_S = 0.02


def keyed_by(ts) -> tuple | None:
    """(keyed bit, TX source) of a TX_STATE word."""
    return None if ts is None else (ts & 1, (ts >> 8) & 0xF)


class Owner:
    """One armed owner session on DUC0 = F_TX; `hp` is the High Priority state it keeps sending."""

    def __init__(self, ctx: Ctx, h: Host):
        self.ctx, self.h, self.hp = ctx, h, dict(duc0_hz=F_TX)

    def setup(self, mode_class: int, cw_opts: int = 0, arm: bool = True, hang: int = 0, rate: int = 192,
              before_arm=None):
        """`rate`: DDC0's rate, set here while disarmed, before the arm (0144: a rate set while armed waits for the
        safe state, reason 16). `before_arm`: called after the set-up packets and the mode class, before the arm; a
        false result leaves the session unarmed and setup returns False (T-B6-09: DDC0 streaming at the rate first)."""
        ctx, h = self.ctx, self.h
        from .t_b10_more import route_or_block
        route_or_block(ctx, need_record(ctx, h), h)  # the measurement-build route sets the flag here (0124)
        h.send(PORT_DISC, general(pa=True))
        h.send(PORT_DDC, ddc_specific(rate, True))
        h.send(PORT_DUC, duc_specific(cw=cw_opts, speed=20, weight=50, hang=hang))  # a keyer speed in range (B10.5a)
        h.send(PORT_HP, high_priority(run=True, **self.hp))
        h.running, h.hp_kw = True, dict(self.hp)
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        h.write([(TX_MODE_CLASS, mode_class)])
        if not arm:
            return
        if before_arm is not None and not before_arm():
            return False
        tok = self.tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
        if not ctx.check("armed (TX_ARM_STATE [3:0] = 1)", st is not None and st & 0xF == 1, f"TX_ARM_STATE {st}"):
            raise Skip("arm not accepted")
        self.idle(0.05)  # an edge >= 10 ms after the arm confirmation (B11.6a)
        return True

    def set(self, **kw):
        self.hp = dict(self.hp, **kw)
        self.h.keepalive(**self.hp)

    def idle(self, s: float):
        e = Elapsed(s)  # host and radio time (the host-clock audit, 2 Dec)
        while e.more():
            self.h.keepalive(**self.hp)
            self.h.recv(min(HP_EVERY_S, e.left()))

    def write(self, pairs, timeout: float = 0.05):
        """The answers over `timeout` of radio time (Host.recv_radio)."""
        self.h.hp_kw = dict(self.hp)
        return self.h.write(pairs, timeout, radio=True)


def rejected(ans, reason: str) -> bool:
    return any(r == reason for _, _, r in write_status(ans))


def not_started_after(ctx, o: Owner, label: str, settle: float):
    """After the unkey the rejected start did not run: no cycle, not keyed (not latched; A3.9b item 1)."""
    o.idle(settle)
    ctx.eq(f"{label}: after the unkey no tune cycle starts (ATU_STATE not 2, unkeyed, source not ATU)",
           (atu_state(o.h) == 2, keyed_by(tx_state(o.h))), (False, (0, 0)))


ATU_UNKNOWN = 5  # ATU_STATE 5: unknown, the ATU parameters (P-ATU-1) not in the build (A3.9b; HIS-08)


def uncalibrated(ctx, h: Host, label: str, own: str) -> bool:
    """Spec f16be97d (A3.9b item 1's order: NOT_CALIBRATED before NOT_ARMED, the no-op, KEYED and NOT_KEYABLE): where
    ATU_STATE reads 5 (no P-ATU-1 in the build; HIS-08; every image today, fw-m4 27 Dec), ATU_TUNE = 1 is checked to
    be refused NOT_CALIBRATED with no start (ATU_STATE still 5, unkeyed), and the row's own refusal (own) recorded as
    not shown: a part (no pass), on the emulator and the radio alike. True where it applied (the caller stops)."""
    st = atu_state(h)
    if st != ATU_UNKNOWN:
        return False
    ans = h.write([(ATU_TUNE, 1)])
    ctx.check(f"{label}: ATU not calibrated in this build (ATU_STATE 5): ATU_TUNE = 1 refused NOT_CALIBRATED (first in "
              "A3.9b item 1's order; spec f16be97d)", rejected(ans, "NOT_CALIBRATED"), f"{write_status(ans)}")
    from .p2 import Elapsed
    e = Elapsed(0.3)
    while e.more():
        h.keepalive(**getattr(h, "hp_kw", {}) or {})
        h.recv(min(0.05, e.left()))
    ctx.eq(f"{label}: no start (ATU_STATE still 5, unkeyed)", (atu_state(h), (tx_state(h) or 0) & 1), (ATU_UNKNOWN, 0))
    ctx.part(f"{label}: its own refusal ({own}) not shown: ATU not calibrated in this build (HIS-08; P-ATU-1 not set), "
             "so NOT_CALIBRATED comes first (A3.9b item 1; spec f16be97d)")
    ctx.no_pass = True
    return True


@test("T-A3-17")
def t_a3_17(ctx: Ctx):
    """ATU_TUNE = 1 while the owner is keyed with PTT or CWX: KEYED, not latched, the transmission goes on (A3.9b
    item 1). KEY is never a requester in v1.0 (0030; B10.1), so it cannot key the owner: not a case here."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "no tune cycle starts here: the refusal read from the write's answer, ATU_STATE and TX_STATE")
    # PTT
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_SSB)
        # a start within 2 s of a previous cycle's end is a no-op, which comes before KEYED in A3.9b item 1's
        # order: an earlier test's cycle must lie 2 s back (radio time, with keepalives)
        from .t_m3_faults import wait_radio
        wait_radio(o, 2.2)
        if uncalibrated(ctx, h, "T-A3-17", "KEYED while keyed by PTT or CWX"):
            h.stop()
            return
        o.set(ptt=True)
        o.idle(0.1)
        if ctx.eq("PTT: keyed, source PTT", keyed_by(tx_state(h)), (1, SRC_PTT)):
            ans = o.write([(ATU_TUNE, 1)])
            ctx.check("PTT keyed: ATU_TUNE = 1 rejected with KEYED", rejected(ans, "KEYED"), f"{write_status(ans)}")
            o.idle(0.1)
            ctx.eq("PTT keyed: the transmission goes on (keyed, source PTT)", keyed_by(tx_state(h)), (1, SRC_PTT))
            o.set(ptt=False)
            not_started_after(ctx, o, "PTT", 0.3)
        h.stop()
    # CWX with break-in set: a straight-key element (iambic clear) held under the 1 s cap (B10.5a)
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_CW, cw_opts=BREAK_IN)
        o.set(cwx=CWX | DOT)
        o.idle(0.05)
        if ctx.eq("CWX: keyed, source CWX", keyed_by(tx_state(h)), (1, SRC_CWX)):
            ans = o.write([(ATU_TUNE, 1)])
            ctx.check("CWX keyed: ATU_TUNE = 1 rejected with KEYED", rejected(ans, "KEYED"), f"{write_status(ans)}")
            ctx.eq("CWX keyed: the transmission goes on (keyed, source CWX)", keyed_by(tx_state(h)), (1, SRC_CWX))
            o.set(cwx=0)
            not_started_after(ctx, o, "CWX", 2.5)  # past the hang delay (at most 2000 ms, A3.4d)
        h.stop()
    ctx.notes.append("KEY: not a requester in v1.0 (0030), so the owner cannot be keyed by it")


@test("T-A3-50")
def t_a3_50(ctx: Ctx):
    """ATU_TUNE = 0 from the owner is accepted while the cycle keys (it ends unkeyed), while unarmed and while no
    cycle runs (a no-op: nothing changes) (A3.9b item 1)."""
    def state(h):
        return (tx_state(h), read(h, TX_ARM_STATE), atu_state(h))
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_CW, arm=False)
        before = state(h)
        ans = o.write([(ATU_TUNE, 0)])
        ctx.eq("unarmed: ATU_TUNE = 0 accepted (no WRITE_STATUS)", write_status(ans), [])
        ctx.eq("unarmed: nothing changes (TX_STATE, TX_ARM_STATE, ATU_STATE)", state(h), before)
        h.stop()
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_CW)
        before = state(h)
        ans = o.write([(ATU_TUNE, 0)])
        ctx.eq("armed, no cycle: ATU_TUNE = 0 accepted (no WRITE_STATUS)", write_status(ans), [])
        ctx.eq("armed, no cycle: nothing changes (TX_STATE, TX_ARM_STATE, ATU_STATE)", state(h), before)
        if "atu.sim" in ctx.endpoint.get("fixtures", []):
            ctx.fixture("atu.sim", result="none")  # the cycle runs until stopped
        ans = o.write([(ATU_TUNE, 1)])
        if ctx.eq("a tune cycle starts (keyed, source ATU)", (write_status(ans), keyed_by(tx_state(h))),
                  ([], (1, SRC_ATU))):
            o.idle(0.2)
            ans = o.write([(ATU_TUNE, 0)])
            ctx.eq("while the cycle keys: ATU_TUNE = 0 accepted (no WRITE_STATUS)", write_status(ans), [])
            ts = tx_state(h)
            ctx.eq("the cycle ends unkeyed, unkey reason 1 (0047)", None if ts is None else (ts & 1, (ts >> 16) & 0xFF),
                   (0, 1))
            ctx.eq("ATU_STATE 4 after the abort (0047)", atu_state(h), 4)
        if "atu.sim" in ctx.endpoint.get("fixtures", []):
            ctx.fixture("atu.sim", result="tuned")
        h.stop()
