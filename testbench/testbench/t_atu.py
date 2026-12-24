"""ATU tune cycle and its unkey reasons: A3.9b item 6 (0047), T-B10-47.

The test needs TX unlocked (record tx bit 4 = 1) and a way to make a cycle end tuned, end
failed or run into the ATU tune time. On the reference model that is the model-only fixture
atu.sim; the abort by ATU_TUNE = 0 runs without it. The "stop request" of item 1 is the TCI
command of part C C5.7: not on P2.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import Blocked, Ctx, Skip, test
from .p2 import (ARM_MAGIC, PORT_REG, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE, Host, need_record,
                 need_token, parse_regs, value, write_status)
from .t_cw import pending_reason

ATU_TUNE, ATU_STATE = 0x0400, 0x0401
F_TX = 14.05e6
NOOP_S = 2.0  # a start within 2 s of the end of the previous cycle is a no-op (item 1)
LIMIT_ATU_TIME = 8


def read(h: Host, a: int):
    """A read-only register read by a write (B8.4a); the answer comes within 5 ms (B8.4). The answers are collected
    for 50 ms of radio time (Host.recv_radio), so a slow emulator does not lose a late answer. A writable LIMIT_*
    register is read from a second host (read_limit): the owner's write of 0 would put the persistent value back."""
    from .p2 import LIMIT_FWD_POWER, LIMIT_PA_TEMP, LIMIT_SWR, LIMIT_TX_TIME
    if a in (LIMIT_TX_TIME, LIMIT_FWD_POWER, LIMIT_SWR, LIMIT_PA_TEMP):
        return read_limit(h, a)
    return known(h.write([(a, 0)], timeout=0.05, radio=True), a)


def known(ans, a: int):
    """The value of `a` in a register answer; None where the answer says UNKNOWN_ADDRESS for it (fw point 10: the
    value then carried is no reading)."""
    from .p2 import write_status
    if any(w[0] == a and w[2] == "UNKNOWN_ADDRESS" for w in write_status(ans)):
        return None
    return value(ans, a)


def read_limit(h: Host, a: int):
    """The limit in force, unchanged (fw's cross-check point 7, 2 Dec): a register packet from another source port, a
    non-owner's, is answered with the value in force and WRITE_STATUS NOT_OWNER, and changes nothing (B8.4a). fw
    answers a non-owner at most once per 100 ms per source; each read is a new source."""
    with Host(h.net) as other:
        return known(other.write([(a, 0)], timeout=0.05, radio=True), a)


def tx_state(h: Host):
    return read(h, TX_STATE)


def atu_state(h: Host):
    return read(h, ATU_STATE)


def setup(ctx, h: Host):
    """The ATU rows' armed owner (class CW). TX unlocked through route_or_block, as Owner.setup: on the emulator tb's
    simulated set written first and the arm sensors set (emu-keys: unlocked); on the measurement-build route its flag;
    else Blocked with the pending reason, as before."""
    from .t_b10_more import route_or_block
    route_or_block(ctx, need_record(ctx, h), h)
    h.start(pa=True)
    h.keepalive(duc0_hz=F_TX)
    pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
    tok = need_token(ctx, h, pairs)
    h.write([(TX_MODE_CLASS, 2)])
    st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
    if not ctx.check("armed (TX_ARM_STATE [3:0] = 1)", st is not None and st & 0xF == 1, f"TX_ARM_STATE {st}"):
        raise Skip("arm not accepted")


def wait(h: Host, s: float):
    e = Elapsed(s)  # host and radio time (the host-clock audit, 2 Dec)
    while e.more():
        h.keepalive(duc0_hz=F_TX)
        h.recv(min(0.1, e.left()))


def start(ctx, h: Host, label: str) -> bool:
    ans = h.write([(ATU_TUNE, 1)], timeout=0.05, radio=True)
    ok = ctx.eq(f"{label}: ATU_TUNE = 1 starts a cycle (no rejection)", write_status(ans), [])
    ts = tx_state(h)
    ctx.eq(f"{label}: keyed, TX source 4 ATU, ATU_STATE 2", (None if ts is None else (ts & 1, (ts >> 8) & 0xF), atu_state(h)),
           ((1, 4), 2))
    return ok


def ended(ctx, h: Host, label: str, reason: int, atu: int, limit: int | None = None):
    ts = tx_state(h)
    want = (0, reason) if limit is None else (0, reason, limit)
    got = None if ts is None else ((ts & 1, (ts >> 16) & 0xFF) if limit is None else (ts & 1, (ts >> 16) & 0xFF, ts >> 24))
    ctx.eq(f"{label}: unkeyed, TX_STATE unkey reason {reason}" + (f", limit id {limit}" if limit else "") + " (0047)", got, want)
    ctx.eq(f"{label}: ATU_STATE {atu}", atu_state(h), atu)


ATU_NOT_CALIBRATED = 5  # ATU_STATE: P-ATU-1 not set (Table B8 group 4; 0122)


def no_atu_board_value(h: Host) -> bool:
    """The build holds no P-ATU-1 (a built-in board value, never data of a set; Annex P P-ATU-1, 0122): ATU_STATE 5,
    and ATU_TUNE is rejected with NOT_CALIBRATED until it is set (Table B8 group 4). fw-m3, 14 Dec (ek32 on
    5a33f2a7-emu-keys): the emu-keys build holds none."""
    return atu_state(h) == ATU_NOT_CALIBRATED


@test("T-B10-47")
def t_b10_47(ctx: Ctx):
    with Host(ctx.net) as h:
        setup(ctx, h)
        if no_atu_board_value(h):
            from .core import Skip
            h.stop()
            raise Skip("the tune cycle needs P-ATU-1, a built-in board value (Annex P; 0122): this build holds none "
                       "(ATU_STATE 5, ATU_TUNE rejected with NOT_CALIBRATED, Table B8 group 4); a reference-model row")
        sim = "atu.sim" in ctx.endpoint.get("fixtures", [])
        if sim:
            for result, atu in (("tuned", 3), ("failed", 4)):
                ctx.fixture("atu.sim", result=result, after_ms=800)
                if start(ctx, h, f"ends {result}"):
                    wait(h, 1.0)
                    ended(ctx, h, f"ends {result} by itself", 11, atu)
                wait(h, NOOP_S + 0.2)
            ctx.fixture("atu.sim", result="none")
        else:
            ctx.notes.append("tuned, failed and tune-time parts not run: no way to choose the outcome (atu.sim is a reference-model fixture)")
        # abort by ATU_TUNE = 0
        if start(ctx, h, "abort"):
            wait(h, 0.2)
            ans = h.write([(ATU_TUNE, 0)])
            ctx.eq("abort: ATU_TUNE = 0 accepted", write_status(ans), [])
            ended(ctx, h, "aborted by ATU_TUNE = 0", 1, 4)
        ctx.notes.append("abort by a stop request: the TCI command of part C C5.7, not on P2")
        if sim:
            wait(h, NOOP_S + 0.2)
            ctx.fixture("atu.sim", result="none", tune_time_ms=2000)
            if start(ctx, h, "tune time"):
                wait(h, 1.4)
                ts = tx_state(h)
                ctx.eq("tune time: still keyed before the limit", None if ts is None else ts & 1, 1)
                wait(h, 0.8)
                ended(ctx, h, "stopped by the ATU tune time", 4, 4, LIMIT_ATU_TIME)
            ctx.fixture("atu.sim", result="tuned", tune_time_ms=11000)
        h.stop()
