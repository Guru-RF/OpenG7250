"""Bodies for the v1.0 B5 and B11 rows whose target is the emulator or the host and which had none (the coordinator, 1
Dec): the watchdog and the session start, the link speed, session restarts and set-up carry-over, and the rest of
B11. On the reference model first; a part the model cannot judge is named, and such a test is whole.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, Skip, radio_wait, test
from .p2 import (ARM_MAGIC, PORT_DDC, PORT_DDC0, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_ARM, TX_ARM_STATE,
                 WATCHDOG_STATE, Host, ddc_specific, duc_specific, general, high_priority, need_token, parse_regs,
                 value)
from .t_atu import read

WATCHDOG_DISABLED, RUN_CLEARED, TAKEOVER = 3, 2, 4  # TX_ARM_STATE reject [15:8] / drop [23:16] (Table B8-3)
SHORT = {PORT_DISC: general()[:59], PORT_DDC: ddc_specific()[:1443], PORT_DUC: duc_specific()[:59],
         PORT_HP: high_priority()[:1443]}  # one byte under Table B11-1's minimum


def stats_now(ctx) -> dict:
    from .mgmt import Mgmt, stats
    with Mgmt(ctx.net) as c:
        return stats(c) or {}


def status_count(h: Host, secs: float) -> int:
    return len(h.recv(secs, PORT_DDC))


def arm_try(ctx, h: Host, pairs=None):
    """An arm with the session's token: TX_ARM_STATE's (state, reject reason)."""
    pairs = pairs if pairs is not None else sum((parse_regs(d) for _, d, _ in h.recv(0.2, PORT_REG)), [])
    tok = need_token(ctx, h, pairs)
    st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.2), TX_ARM_STATE)
    return None if st is None else (st & 0xF, st >> 8 & 0xFF)


def tx_unlocked(ctx, h: Host) -> bool:
    from .p2 import need_record
    return bool(need_record(ctx, h)[0x20] >> 4 & 1)


# ---- batch 1: the watchdog and the session start (T-B5-03, -06, -07, -08, -14, T-B11-01) ------------------------
@test("T-B5-03")
def t_b5_03(ctx: Ctx):
    """C&C packets from a non-owner do not feed the owner's watchdog; the first one is a takeover. The non-owner:
    another bench socket. Its first C&C packet (a DDC-specific one) takes the session over at once, so it can never
    feed the old owner's watchdog: the old owner's streams stop and GET_STATS takeovers rises by 1."""
    n0 = stats_now(ctx).get("takeovers", 0)
    with Host(ctx.net) as a, Host(ctx.net) as b:
        a.start()
        ctx.check("host A owns a session (status packets)", status_count(a, 0.2) > 0, "no status packet")
        b.send(PORT_DDC, ddc_specific())  # a C&C packet from a non-owner, no run bit
        b.recv(0.1)
        a.drain(0.05)
        ctx.eq("after one C&C packet of B, A gets no more status packets (the session went over)", status_count(a, 0.3),
               0)
        d = a.discover()
        ctx.eq("A's discovery: 0x03 (another host owns the radio)", d[0][4] if d else None, 0x03)
        b.stop()
    ctx.eq("GET_STATS takeovers +1", stats_now(ctx).get("takeovers", 0) - n0, 1)


@test("T-B5-06")
def t_b5_06(ctx: Ctx):
    """General byte 38 bit [0] clear disables the watchdog while not armed; it is ignored while armed; WATCHDOG_STATE
    reports both values (bit 0 as written, bit 1 in force, bit 2 no General yet)."""
    with Host(ctx.net) as h:
        h.send(PORT_HP, high_priority(run=True))  # a session with no General packet yet
        h.running = True
        h.recv(0.1)
        w = read(h, WATCHDOG_STATE)
        ctx.eq("no General packet yet: WATCHDOG_STATE bits (0, 1, 2) = (0, 1, 1)",
               None if w is None else (w & 1, w >> 1 & 1, w >> 2 & 1), (0, 1, 1))
        h.send(PORT_DISC, general(wd=False))
        h.recv(0.1)
        w = read(h, WATCHDOG_STATE)
        ctx.eq("General with byte 38 bit [0] clear, not armed: bits (0, 1, 2) = (0, 0, 0)",
               None if w is None else (w & 1, w >> 1 & 1, w >> 2 & 1), (0, 0, 0))
        radio_wait(ctx, 1.5)  # no C&C for 1.5 s: the watchdog is off
        ctx.check("unarmed with the watchdog disabled: the session goes on past 1.5 s without C&C",
                  status_count(h, 0.2) > 0, "no status packet")
        h.stop()
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            ctx.part("ignored while armed: needs an arm (TX unlocked)")
            return
        h.start(pa=True)
        h.recv(0.1)  # the session first: a register write before it does not apply
        h.write([(0x0204, 1)])  # TX_MODE_CLASS SSB
        w = arm_try(ctx, h)
        if not ctx.eq("armed", None if w is None else w[0], 1):
            return
        h.send(PORT_DISC, general(wd=False, pa=True))
        h.recv(0.1)
        w = read(h, WATCHDOG_STATE)
        ctx.eq("armed, byte 38 bit [0] then cleared: bits (0, 1, 2) = (0, 1, 0): written 0, in force 1",
               None if w is None else (w & 1, w >> 1 & 1, w >> 2 & 1), (0, 1, 0))
        radio_wait(ctx, 1.5)
        h.drain(0.05)
        ctx.eq("armed: the watchdog acts anyway (no status packet after 1.5 s without C&C)", status_count(h, 0.3), 0)
        h.running = False
        h.stop()


@test("T-B5-07")
def t_b5_07(ctx: Ctx):
    """An arm with General byte 38 bit [0] clear is rejected with WATCHDOG_DISABLED."""
    with Host(ctx.net) as h:
        h.start(wd=False, pa=True)
        h.recv(0.1)
        h.write([(0x0204, 1)])
        w = arm_try(ctx, h)
        ctx.eq("byte 38 bit [0] clear: the arm rejected with WATCHDOG_DISABLED", w, (0, WATCHDOG_DISABLED))
        h.stop()


@test("T-B5-08")
def t_b5_08(ctx: Ctx):
    """Clearing the run bit stops all streams, resets sequence counters and drops the arm with RUN_CLEARED."""
    with Host(ctx.net) as h:
        armed = tx_unlocked(ctx, h)
        h.start(pa=True)
        h.recv(0.1)  # the session first: a register write before it does not apply
        if armed:
            h.write([(0x0204, 1)])
            ctx.eq("armed", (arm_try(ctx, h) or (None,))[0], 1)
        got = h.recv(0.3)
        seq0 = [int.from_bytes(d[:4], "big") for p, d, _ in got if p == PORT_DDC0]
        ctx.check("streaming before (DDC0 and status packets)", bool(seq0) and any(p == PORT_DDC for p, _, _ in got),
                  f"{len(seq0)} DDC0 packets")
        h.drain(0.02)
        h.send(PORT_HP, high_priority(run=False))
        pushes = sum((parse_regs(d) for _, d, _ in h.recv(0.2, PORT_REG)), [])
        h.drain(0.05)
        ctx.eq("run cleared: no stream packet afterwards (DDC0, status)", len(h.recv(0.3)), 0)
        if armed:
            st = [v for a, v in pushes if a == TX_ARM_STATE]
            ctx.check("the arm dropped with RUN_CLEARED", bool(st) and st[-1] & 0xF == 0 and st[-1] >> 16 & 0xFF ==
                      RUN_CLEARED, f"{st}")
        else:
            ctx.part("the arm dropped with RUN_CLEARED: needs an arm (TX unlocked)")
        h.send(PORT_HP, high_priority(run=True))
        h.running = True
        got = h.recv_alive(0.3, PORT_DDC0)
        seq1 = [int.from_bytes(d[:4], "big") for _, d, _ in got]
        ctx.check("run again: the sequence numbers start afresh (the first DDC0 number below the last before)",
                  bool(seq1) and bool(seq0) and seq1[0] < seq0[-1] and seq1[0] <= 1, f"before up to {seq0[-1:]}, after "
                  f"from {seq1[:2]}")
        h.stop()


@test("T-B5-14")
def t_b5_14(ctx: Ctx):
    """An arm before any General packet of the session or its set-up phase is rejected with WATCHDOG_DISABLED; after
    the B5.1 order (General with byte 38 bit [0] set, DDC-specific, DUC-specific, then run) it is accepted without a
    further General packet, also with a refused byte 39; a General packet with bit [0] set from another source before
    the run does not count."""
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm (TX unlocked)")
    with Host(ctx.net) as h:
        h.send(PORT_DDC, ddc_specific())
        h.send(PORT_DUC, duc_specific())
        h.send(PORT_HP, high_priority(run=True))  # no General packet in this session
        h.running = True
        h.recv(0.1)
        h.write([(0x0204, 1)])
        ctx.eq("no General packet: the arm rejected with WATCHDOG_DISABLED", arm_try(ctx, h), (0, WATCHDOG_DISABLED))
        h.stop()
    for label, b39 in (("the B5.1 order", 0), ("the B5.1 order with a refused byte 39", 0x80)):
        with Host(ctx.net) as h:
            h.send(PORT_DISC, general(wd=True, pa=True, b39=b39))
            h.send(PORT_DDC, ddc_specific())
            h.send(PORT_DUC, duc_specific())
            h.send(PORT_HP, high_priority(run=True))
            h.running = True
            h.recv(0.1)
            h.write([(0x0204, 1)])
            ctx.eq(f"{label}, no further General: the arm accepted", (arm_try(ctx, h) or (None,))[0], 1)
            h.write([(TX_ARM, 0)])
            h.stop()
    with Host(ctx.net) as h, Host(ctx.net) as other:
        other.send(PORT_DISC, general(wd=True, pa=True))  # another source's General, before the run
        other.recv(0.05)
        h.send(PORT_DDC, ddc_specific())
        h.send(PORT_DUC, duc_specific())
        h.send(PORT_HP, high_priority(run=True))
        h.running = True
        h.recv(0.1)
        h.write([(0x0204, 1)])
        ctx.eq("another source's General before the run does not count: WATCHDOG_DISABLED", arm_try(ctx, h),
               (0, WATCHDOG_DISABLED))
        h.stop()


@test("T-B11-01")
def t_b11_01(ctx: Ctx):
    """Each packet type shorter than Table B11-1 is discarded with no effect (no watchdog feed, no takeover). Each
    C&C packet one byte short: from the owner it does not feed the watchdog (the session ends after 1.1 s); from
    another host it takes nothing over (GET_STATS takeovers unchanged, the owner's session goes on)."""
    n0 = stats_now(ctx).get("takeovers", 0)
    with Host(ctx.net) as a, Host(ctx.net) as b:
        a.start()
        a.recv(0.1)
        for _ in range(3):
            for port, data in SHORT.items():
                b.send(port, data)
            a.keepalive()
            a.recv(0.05)
        ctx.check("short packets of another host: the owner's session goes on", status_count(a, 0.2) > 0,
                  "no status packet")
        ctx.eq("and nothing was taken over (GET_STATS takeovers)", stats_now(ctx).get("takeovers", 0) - n0, 0)
        # the owner's own short packets, every 100 ms for 1.5 s: no watchdog feed
        t0 = time.monotonic()
        while time.monotonic() - t0 < 1.5:
            for port, data in SHORT.items():
                a.send(port, data)
            radio_wait(ctx, 0.1)
        a.drain(0.05)
        ctx.eq("the owner's short C&C packets do not feed the watchdog: the session ended (no status packet)",
               status_count(a, 0.3), 0)
        a.running = False
        a.stop()
