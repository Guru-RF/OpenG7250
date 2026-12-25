"""T-B11-18 (0130): GET_STATS's RX loss counters rx_lost and rx_late (Table M-6; B11.7). On the emulator: 0 after a
start; a forced RX overrun raises rx_lost by the packets skipped in the sequence numbers and leaves rx_late; a forced
late read of the sample-ready signal raises rx_late by one per late read and rx_lost by the packets skipped; a DDC0
retune, a rate change and, where the TX path runs, a key and an unkey raise neither.

Fixtures (testlist format, emu/bench e272bf8e): `rx.overrun {ms}` (the DDC0 socket's Sn_TX_FS at 0 for ms, so whole
packets are lost) and `rx.late {count, delay_us}` (no DRDY edge for delay_us in each of the next count gaps, each a
loss of unknown length counted by estimate). Both reach the image only on the emu-ddc0 build (0134). Without one, its
case is a part.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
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


def counted_window(ctx, h: Host, body) -> tuple[dict, dict, list]:
    """The counters before and after body(), and every datagram received between the two GET_STATS (the counter
    window): rx_lost counts every loss in it, so the skips are judged over the same window, not a listen after the
    forced event only (emu's 4c3d31ea: the 0.6 s listen missed most of each loss; the background loss at the rate in
    force falls into the window too). What came before the first GET_STATS is dropped."""
    h.recv(0)
    c0 = counters(ctx)
    got = h.recv(0)
    got += body()
    c1 = counters(ctx)
    got += h.recv(0)
    return c0, c1, got


def flagged_skips(got) -> int:
    """Skips in the DDC0 sequence numbers that byte 30 bit [0] marks as unintended (B11.7): a gap counts where the
    first High Priority status packet received after it carries the bit; a planned pause (a retune, a rate change)
    skips without it (spec 499cbf99) and counts 0."""
    out, last, pending = 0, None, 0
    for p, d, _ in got:
        if p == PORT_DDC0 and len(d) >= 4:
            q = int.from_bytes(d[:4], "big")
            if last is not None:
                gap = ((q - last) & 0xFFFFFFFF) - 1
                if 0 < gap < 1 << 31:
                    pending += gap
            last = q
        elif p == PORT_DDC and len(d) > 30 and pending:
            out += pending if d[30] & 1 else 0
            pending = 0
    return out


def forced(ctx, h: Host, label: str, fixture: str, args: dict, want) -> None:
    """One forced loss: the counters before and after, against want(skipped) -> {rx_lost, rx_late}, the skips counted
    over the whole counter window (counted_window)."""
    if fixture not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: needs the fixture {fixture} (emulator, the emu-ddc0 build)")
        return

    def body():
        got = h.recv_alive(0.1)
        ctx.fixture(fixture, **args)
        got += h.recv_alive(LISTEN_S)
        got += take_loss_flag(h, got)  # byte 30 bit [0] taken in this session, not the next test's (fw-m4 F1)
        return got + h.recv_alive(0.1)
    c0, c1, got = counted_window(ctx, h, body)
    n = skipped(seqs_of(got))
    ctx.eq(f"{label}: rx_lost and rx_late raised as B11.7 counts ({n} packets skipped in the sequence numbers between "
           "the two GET_STATS)", delta(c0, c1), want(n))


def loss_free_rates(offered: list[int]) -> list[int]:
    """The offered DDC0 rates without loss (0149 (a1): 48 and 96 ksps at the 64 MHz core), ascending; the lowest
    offered where none is (T-B11-17, T-B11-18 by spec 4c42f38d)."""
    from .t_radio_bodies import LOSS_FREE_MAX
    return sorted(r for r in offered if r <= LOSS_FREE_MAX) or sorted(offered)[:1]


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
        # spec 4c42f38d: at 96 ksps, a rate without loss (0149 (a1)), so no background loss enters the counter windows
        # (count of dedd9601 at 192: 41 skipped against rx_lost 40); the rate change between the loss-free rates
        rates = loss_free_rates(offered_rates(need_record(ctx, h)))
        h.start(rate=rates[-1])
        h.recv_alive(0.3)
        forced(ctx, h, "a forced RX overrun", "rx.overrun", {"ms": 50}, lambda n: {"rx_lost": n, "rx_late": 0})
        forced(ctx, h, "3 forced late reads of the sample-ready signal", "rx.late", {"count": 3, "delay_us": 2000},
               lambda n: {"rx_lost": n, "rx_late": 3})
        def changes():
            got = []
            for f in (7.2e6, 7.1e6):
                h.send(PORT_HP, high_priority(run=True, ddc0_hz=f))
                h.hp_kw = {"ddc0_hz": f}
                got += h.recv_alive(0.2)
            if len(rates) > 1:
                h.send(PORT_DDC, ddc_specific(rates[-2]))
                got += h.recv_alive(0.2)
                h.send(PORT_DDC, ddc_specific(rates[-1]))
                got += h.recv_alive(0.2)
            else:
                ctx.part(f"a rate change: only {rates} offered here")
            return got + h.recv_alive(0.1)
        c0, c1, got = counted_window(ctx, h, changes)
        n = flagged_skips(got)
        ctx.eq("a DDC0 retune and a rate change raise neither rx_lost nor rx_late: the planned pauses count 0, a loss "
               f"byte 30 bit [0] marks in the window counts ({n} such packets skipped; spec 499cbf99)",
               delta(c0, c1), {"rx_lost": n, "rx_late": 0})
        ctx.part("a key and an unkey raise neither: needs the TX path (M4, or the 0129 keying build)")
        h.stop()
