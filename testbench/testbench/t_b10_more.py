"""B10 tests that spec's M3 evidence (0092 item 1) lists without a body: T-B10-01, T-B10-16, T-B10-18.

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
