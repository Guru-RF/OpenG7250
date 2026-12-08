"""B6 DDC0 stream rows that need DDC0 offered (record streams bit 0, P-RX-2): blocked before, judged on the radio day
and wherever DDC0 runs. T-B6-14 stop of the streams, T-B6-15 a rate change while running, T-B6-16 the ignored fields
of Table B6-2.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, test
from .p2 import (PORT_DDC, PORT_DDC0, PORT_HP, PORT_REG, STREAM_STATUS, Host, ddc_specific, high_priority, need_ddc0,
                 need_record, value)

DDC_RATES = 0x10  # record ddc_rates: bit 0 48, bit 1 96, bit 2 192, bit 3 384 ksps (B4.8)
RATE_BIT = {48: 0, 96: 1, 192: 2, 384: 3}
SAMPLES = 238  # I&Q samples per DDC0 packet (B6.4)
STOP_GRACE_S, QUIET_S = 0.25, 0.3  # as T-B5-08: packets already on their way, then a quiet window

# Table B6-2 rows marked ignored (byte, mask); bytes 4 (accepted) and 17 = 0, 18-19, 22 (honoured) are left alone
rng = lambda a, b: [(i, 0xFF) for i in range(a, b + 1)]
IGNORED_B6 = [("5 dither", [(5, 0xFF)]), ("6 random", [(6, 0xFF)]), ("7 bits [1]-[7]", [(7, 0xFE)]),
              ("8-16 enables DDC8-79", rng(8, 16)), ("17 ADC for DDC0, a value other than 0", [(17, 0x01)]),
              ("20-21 CIC", rng(20, 21)), ("23-496 DDC1-79", rng(23, 496)), ("1363-1442 sync", rng(1363, 1442)),
              ("1443 not used", [(1443, 0xFF)])]


def offered_rates(rec) -> list[int]:
    return [r for r, b in RATE_BIT.items() if rec[DDC_RATES] >> b & 1]


def ddc_with(rate: int, sets) -> bytes:
    b = bytearray(ddc_specific(rate))
    for i, m in sets:
        b[i] |= m
    return bytes(b)


def ddc0(got) -> list[tuple[int, float]]:
    """(sequence, host time) of the DDC0 packets in a receive list."""
    return [(int.from_bytes(d[:4], "big"), t) for p, d, t in got if p == PORT_DDC0 and len(d) >= 4]


def seq_breaks(seqs: list[int]) -> list[tuple[int, int]]:
    """Places where a sequence does not go on by one (B2.7: no restart on a rate change, B6.5)."""
    return [(a, b) for a, b in zip(seqs, seqs[1:]) if b != (a + 1) & 0xFFFFFFFF]


def rate_of(pkts: list[tuple[int, float]]) -> float:
    """ksps from DDC0 packets over their own span (the sequence numbers count the packets sent, lost ones too)."""
    if len(pkts) < 2 or pkts[-1][1] <= pkts[0][1]:
        return 0.0
    return (pkts[-1][0] - pkts[0][0]) * SAMPLES / (pkts[-1][1] - pkts[0][1]) / 1000


def steady(h: Host, secs: float = 0.5) -> list[tuple[int, float]]:
    """DDC0 packets over a fresh window (the socket drained first, as t_a2.fresh_rate)."""
    h.recv(0.05)
    return ddc0(h.recv_alive(secs, PORT_DDC0))


@test("T-B6-14")
def t_b6_14(ctx: Ctx):
    """Clearing the run bit stops all streams (B5.4, B6): DDC0 and status running before; after the stop packet no
    stream packet once STOP_GRACE_S has passed, for QUIET_S. The spec names no stop time: the time from the stop to the
    last DDC0 packet is noted, not judged (a spec question)."""
    with Host(ctx.net) as h:
        need_ddc0(ctx, h)
        h.start()
        got = h.recv_alive(0.3)
        ctx.check("streaming before: DDC0 and status", bool(ddc0(got)) and any(p == PORT_DDC for p, _, _ in got),
                  f"{len(ddc0(got))} DDC0 packets")
        h.recv(0.02)
        t0 = time.monotonic()
        h.send(PORT_HP, high_priority(run=False))
        h.running = False
        tail = h.recv(STOP_GRACE_S)
        last = max((t for p, _, t in tail if p in (PORT_DDC0, PORT_DDC)), default=t0)
        ctx.notes.append(f"last stream packet {(last - t0) * 1000:.1f} ms after the stop packet (host clock)")
        after = [(p, len(d)) for p, d, _ in h.recv(QUIET_S) if p != PORT_REG]
        ctx.eq(f"run cleared: no stream packet after {STOP_GRACE_S * 1000:.0f} ms, for {QUIET_S * 1000:.0f} ms",
               after[:5], [])


@test("T-B6-15")
def t_b6_15(ctx: Ctx):
    """A change between two offered rates while running takes effect without a stop (B6.5, B6.7): DDC0 goes on
    across the change with the sequence counter not restarted, the new rate within 10 %, and STREAM_STATUS DDC0 not
    stopped."""
    with Host(ctx.net) as h:
        need_ddc0(ctx, h)
        rates = offered_rates(need_record(ctx, h))
        if len(rates) < 2:
            ctx.part(f"a change between offered rates: only {rates} offered here")
            return
        r1, r2 = rates[-1], rates[-2]  # the two highest offered
        h.start(rate=r1)
        before = steady(h)
        ctx.check(f"{r1} ksps before (10 %)", abs(rate_of(before) - r1) <= 0.1 * r1, f"{rate_of(before):.1f} ksps")
        h.send(PORT_DDC, ddc_specific(r2))
        across = ddc0(h.recv_alive(0.3, PORT_DDC0))
        after = steady(h)
        seqs = [s for s, _ in before + across + after]
        ctx.eq("the sequence counter goes on across the change (no restart, B6.5)",
               [b for b in seq_breaks(seqs) if b[1] < b[0]], [])
        ctx.check(f"{r2} ksps after the change (10 %)", abs(rate_of(after) - r2) <= 0.1 * r2, f"{rate_of(after):.1f} ksps")
        gaps = [b - a for (_, a), (_, b) in zip(across, across[1:])]
        ctx.check("no stop: DDC0 packets throughout the change (no gap of 100 ms)", bool(across) and max(gaps, default=1)
                  < 0.1, f"{len(across)} packets, largest gap {max(gaps, default=0) * 1000:.0f} ms")
        ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
        ctx.eq("STREAM_STATUS DDC0 running, reason 0, after the change", None if ss is None else ss & 0xFF, 0x80)
        h.stop()


@test("T-B6-16")
def t_b6_16(ctx: Ctx):
    """The fields of Table B6-2 marked ignored have no effect on the stream (B1.7, B6.5): each set in a DDC-specific
    packet of its own, DDC0 goes on at the same rate with the sequence not restarted and STREAM_STATUS DDC0 running (0x80)."""
    with Host(ctx.net) as h:
        need_ddc0(ctx, h)
        rate = offered_rates(need_record(ctx, h))[-1]
        h.start(rate=rate)
        base = steady(h)
        ctx.check(f"{rate} ksps before (10 %)", abs(rate_of(base) - rate) <= 0.1 * rate, f"{rate_of(base):.1f} ksps")
        changed = []
        for label, sets in IGNORED_B6:
            h.send(PORT_DDC, ddc_with(rate, sets))
            now = steady(h, 0.3)
            ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
            bad = []
            if abs(rate_of(now) - rate) > 0.1 * rate:
                bad.append(f"{rate_of(now):.1f} ksps")
            if [b for b in seq_breaks([s for s, _ in now]) if b[1] < b[0]]:
                bad.append("sequence restarted")
            if ss is None or ss & 0xFF != 0x80:  # bit 7 running, reason 0
                bad.append(f"STREAM_STATUS {ss}")
            if bad:
                changed.append((label, bad))
            h.send(PORT_DDC, ddc_specific(rate))
        ctx.eq(f"none of the {len(IGNORED_B6)} ignored rows of Table B6-2 changed the stream", changed, [])
        h.stop()
