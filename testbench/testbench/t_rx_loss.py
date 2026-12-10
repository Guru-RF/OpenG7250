"""T-B11-18 (0130): GET_STATS's RX loss counters rx_lost and rx_late (Table M-6; B11.7). On the emulator: 0 after a
start; a forced RX overrun raises rx_lost by the packets skipped in the sequence numbers and leaves rx_late; a forced
late read of the sample-ready signal raises rx_late by one per late read and rx_lost by the packets skipped; a DDC0
retune, a rate change and, where the TX path runs, a key and an unkey raise neither.

Fixtures (testlist format, emu/bench e272bf8e): `rx.overrun {ms}` (the DDC0 socket's Sn_TX_FS at 0 for ms, so whole
packets are lost) and `rx.late {count, delay_us}` (no DRDY edge for delay_us in each of the next count gaps, each a
loss of unknown length counted by estimate). Both reach the image only on the emu-ddc0 build (0134). Without one, its
case is a part.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

from .core import Ctx, test
from .p2 import (PORT_DDC, PORT_DDC0, PORT_HP, Host, ddc_specific, high_priority, need_ddc0, need_record, take_loss_flag,
                 wait_reachable)

LISTEN_S = 0.6


def skipped(seqs: list[int]) -> int:
    """DDC0 packets skipped in a run of sequence numbers (forward gaps only, mod 2^32)."""
    return sum(((b - a) & 0xFFFFFFFF) - 1 for a, b in zip(seqs, seqs[1:]) if 1 < ((b - a) & 0xFFFFFFFF) < 1 << 31)


def counters(ctx) -> dict:
    from .mgmt import Mgmt, stats
    with Mgmt(ctx.net) as c:
        st = stats(c) or {}
    return {k: st.get(k) for k in ("rx_lost", "rx_late")}


def delta(a: dict, b: dict) -> dict:
    return {k: None if a.get(k) is None or b.get(k) is None else b[k] - a[k] for k in ("rx_lost", "rx_late")}


def seqs_of(got) -> list[int]:
    return [int.from_bytes(d[:4], "big") for p, d, _ in got if p == PORT_DDC0 and len(d) >= 4]


def forced(ctx, h: Host, label: str, fixture: str, args: dict, want) -> None:
    """One forced loss: the counters before and after, against want(skipped) -> {rx_lost, rx_late}."""
    if fixture not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: needs the fixture {fixture} (emulator, the emu-ddc0 build)")
        return
    c0 = counters(ctx)
    h.recv_alive(0.1)
    ctx.fixture(fixture, **args)
    got = h.recv_alive(LISTEN_S)
    n = skipped(seqs_of(got))
    take_loss_flag(h, got)  # byte 30 bit [0] taken in this session, not the next test's (fw-m4 F1)
    h.recv_alive(0.1)
    ctx.eq(f"{label}: rx_lost and rx_late raised as B11.7 counts ({n} packets skipped in the sequence numbers)",
           delta(c0, counters(ctx)), want(n))


@test("T-B11-18", own_boot=True, whole=True)
def t_b11_18(ctx: Ctx):
    """On the emulator: after a start GET_STATS lists rx_lost and rx_late at 0; a forced RX overrun raises rx_lost by
    the packets skipped and leaves rx_late; a forced late read of the sample-ready signal raises rx_late by one per
    late read and rx_lost by the packets skipped; a DDC0 retune, a rate change and, where the TX path runs, a key and
    an unkey raise neither (B11.7; Table M-6; 0130)."""
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)  # first: off the emu-ddc0 build nothing of it runs (spec ad7bb34)
    if "power.cycle" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "T-B11-18: after a start", 40)
        ctx.eq("after a start: GET_STATS lists rx_lost and rx_late at 0", counters(ctx), {"rx_lost": 0, "rx_late": 0})
    else:
        c = counters(ctx)
        ctx.check("GET_STATS lists rx_lost and rx_late", None not in c.values(), f"{c}")
        ctx.part("rx_lost and rx_late at 0 after a start: needs power.cycle")
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)
        from .t_b6_ddc import offered_rates
        rates = offered_rates(need_record(ctx, h))
        h.start(rate=rates[-1])
        h.recv_alive(0.3)
        forced(ctx, h, "a forced RX overrun", "rx.overrun", {"ms": 50}, lambda n: {"rx_lost": n, "rx_late": 0})
        forced(ctx, h, "3 forced late reads of the sample-ready signal", "rx.late", {"count": 3, "delay_us": 2000},
               lambda n: {"rx_lost": n, "rx_late": 3})
        c0 = counters(ctx)
        for f in (7.2e6, 7.1e6):
            h.send(PORT_HP, high_priority(run=True, ddc0_hz=f))
            h.hp_kw = {"ddc0_hz": f}
            h.recv_alive(0.2)
        if len(rates) > 1:
            h.send(PORT_DDC, ddc_specific(rates[-2]))
            h.recv_alive(0.2)
            h.send(PORT_DDC, ddc_specific(rates[-1]))
            h.recv_alive(0.2)
        else:
            ctx.part(f"a rate change: only {rates} offered here")
        ctx.eq("a DDC0 retune and a rate change raise neither rx_lost nor rx_late", delta(c0, counters(ctx)),
               {"rx_lost": 0, "rx_late": 0})
        ctx.part("a key and an unkey raise neither: needs the TX path (M4, or the 0129 keying build)")
        h.stop()
