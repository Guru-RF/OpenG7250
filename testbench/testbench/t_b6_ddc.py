"""B6 DDC0 stream rows that need DDC0 offered (record streams bit 0, P-RX-2): blocked before, judged on the radio day
and wherever DDC0 runs. T-B6-14 stop of the streams, T-B6-15 a rate change while running, T-B6-16 the ignored fields
of Table B6-2.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, test
from .p2 import (DELIVERY_S, PORT_DDC, PORT_DDC0, PORT_HP, STOP_BOUND_S, STREAM_STATUS, TX_ARM_STATE, TX_STATE, Host,
                 ddc_specific, high_priority, late_streams, need_ddc0, need_record, value)

DDC_RATES = 0x10  # record ddc_rates: bit 0 48, bit 1 96, bit 2 192, bit 3 384 ksps (B4.8)
RATE_BIT = {48: 0, 96: 1, 192: 2, 384: 3}
SAMPLES = 238  # I&Q samples per DDC0 packet (B6.4)
QUIET_S = 0.3  # after the bound of the stop (p2.STOP_BOUND_S, 0132) a quiet window this long
STANDBY_S = 1.1  # B5.6: in standby no later than 1100 ms after the owner's last C&C packet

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


class RadioRates:
    """DDC0 rates in radio time (openg7250, 15 Dec, ek32 on emu-ddc0: T-B6-15 and -16 measured 36.6 to 39.6 ksps in
    host time; in radio time DDC0 ran 807 packets/s, 192 ksps): each window bracketed by hw.observe's t_us, the rate
    from net.log's DDC0 sends (from_radio, port 1035) inside it. Where net.log or hw.observe is not offered (the model,
    the radio), the host-time rate as before."""

    def __init__(self, ctx):
        from .t_a2 import netlog_start
        fx = ctx.endpoint.get("fixtures", [])
        self.ctx, self.entries = ctx, None
        self.on = "hw.observe" in fx and "net.log" in fx and netlog_start(ctx)

    def now(self) -> int | None:
        return int((self.ctx.fixture("hw.observe") or {}).get("t_us", 0)) if self.on else None

    def window(self, h: Host, secs: float = 0.5):
        """steady(h, secs) with its radio-time span: (packets, (start us, end us) or None)."""
        a = self.now()
        pk = steady(h, secs)
        return pk, (None if a is None else (a, self.now()))

    def rate(self, pk, span) -> float:
        if span is None:
            return rate_of(pk)
        if self.entries is None:
            from .t_dhcpmode import netlog_entries
            self.entries = netlog_entries(self.ctx)
        ts = [e["t_us"] for e in self.entries if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_DDC0
              and span[0] <= e["t_us"] <= span[1]]
        return 0.0 if len(ts) < 2 else (len(ts) - 1) * SAMPLES / ((ts[-1] - ts[0]) / 1e6) / 1000

    def basis(self) -> str:
        return "radio time, net.log" if self.on else "host time"


def steady(h: Host, secs: float = 0.5) -> list[tuple[int, float]]:
    """DDC0 packets over a fresh window (the socket drained first, as t_a2.fresh_rate)."""
    h.recv(0.05)
    return ddc0(h.recv_alive(secs, PORT_DDC0))


def quiet_after(ctx, h: Host, label: str) -> None:
    """Past the bound (STOP_BOUND_S, plus DELIVERY_S for the way to the host), no stream packet for QUIET_S."""
    after = late_streams(h.recv(QUIET_S), exempt=(TX_ARM_STATE, TX_STATE))
    ctx.eq(f"{label}: no stream packet later than {STOP_BOUND_S * 1000:.0f} ms (B5.4 'Bound on the stop', 0132), "
           f"for {QUIET_S * 1000:.0f} ms", after[:5], [])


@test("T-B6-14")
def t_b6_14(ctx: Ctx):
    """Clearing the run bit stops all streams: no packet of DDC0, wideband, microphone, High Priority status or
    register pushes to the owner later than 100 ms after the stop is received; discovery and management still
    answered; the same after the watchdog's standby begins (B5.4 "Bound on the stop", B5.6, B6; 0132). Times in radio
    time (Host.recv), plus DELIVERY_S for the way to the host; the time from the stop to the last stream packet is
    noted. The standby begins by 1100 ms after the last C&C packet (B5.6): the bound counts from there. The unkey and
    the arm drop (TX_STATE, TX_ARM_STATE pushes) follow A3.9a and are not bound."""
    from .mgmt import Mgmt, req_retransmit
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
        tail = h.recv(STOP_BOUND_S + DELIVERY_S)
        last = max((t for p, _, t in tail if p in (PORT_DDC0, PORT_DDC)), default=t0)
        ctx.notes.append(f"last stream packet {(last - t0) * 1000:.1f} ms after the stop packet (host clock)")
        quiet_after(ctx, h, "run cleared")
        ctx.check("run cleared: discovery still answered", bool(h.discover()), "no reply")
        with Mgmt(ctx.net) as c:
            r = req_retransmit(c, "IDENTIFY")
        ctx.eq("run cleared: the management channel still answers (IDENTIFY 0)", r["status"] if r else None, 0)
        h.start()
        got = h.recv_alive(0.3)
        ctx.check("again streaming: DDC0", bool(ddc0(got)), f"{len(ddc0(got))} DDC0 packets")
        h.keepalive(**getattr(h, "hp_kw", {}))  # the last C&C packet: the standby begins by STANDBY_S after it
        h.running = False
        h.recv(STANDBY_S + STOP_BOUND_S + DELIVERY_S)
        quiet_after(ctx, h, "the watchdog's standby")
        ctx.check("the watchdog's standby: discovery still answered", bool(h.discover()), "no reply")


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
        rr = RadioRates(ctx)
        h.start(rate=r1)
        before, sp1 = rr.window(h)
        h.send(PORT_DDC, ddc_specific(r2))
        across = ddc0(h.recv_alive(0.3, PORT_DDC0))
        after, sp2 = rr.window(h)
        seqs = [s for s, _ in before + across + after]
        ctx.eq("the sequence counter goes on across the change (no restart, B6.5)",
               [b for b in seq_breaks(seqs) if b[1] < b[0]], [])
        k1, k2 = rr.rate(before, sp1), rr.rate(after, sp2)
        ctx.check(f"{r1} ksps before (10 %; {rr.basis()})", abs(k1 - r1) <= 0.1 * r1, f"{k1:.1f} ksps")
        ctx.check(f"{r2} ksps after the change (10 %; {rr.basis()})", abs(k2 - r2) <= 0.1 * r2, f"{k2:.1f} ksps")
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
        rr = RadioRates(ctx)
        h.start(rate=rate)
        base, sp0 = rr.window(h)
        seen = []
        for label, sets in IGNORED_B6:
            h.send(PORT_DDC, ddc_with(rate, sets))
            now, sp = rr.window(h, 0.3)
            seen.append((label, now, sp, value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)))
            h.send(PORT_DDC, ddc_specific(rate))
        k0 = rr.rate(base, sp0)  # net.log read once, after the windows
        ctx.check(f"{rate} ksps before (10 %; {rr.basis()})", abs(k0 - rate) <= 0.1 * rate, f"{k0:.1f} ksps")
        changed = []
        for label, now, sp, ss in seen:
            bad = []
            k = rr.rate(now, sp)
            if abs(k - rate) > 0.1 * rate:
                bad.append(f"{k:.1f} ksps")
            if [b for b in seq_breaks([s for s, _ in now]) if b[1] < b[0]]:
                bad.append("sequence restarted")
            if ss is None or ss & 0xFF != 0x80:  # bit 7 running, reason 0
                bad.append(f"STREAM_STATUS {ss}")
            if bad:
                changed.append((label, bad))
        ctx.eq(f"none of the {len(IGNORED_B6)} ignored rows of Table B6-2 changed the stream", changed, [])
        h.stop()


ROLL_FROM = 0xFFFF_FFFD  # three packets before the wrap


def rolls_over(seqs: list[int], start: int, n: int = 5) -> list[int] | None:
    """The run of n sequence numbers from `start` on in a received list (None where `start` is not in it)."""
    if start not in seqs:
        return None
    i = seqs.index(start)
    return seqs[i:i + n]


def wrap_run(start: int, n: int = 5) -> list[int]:
    return [(start + k) & 0xFFFF_FFFF for k in range(n)]


@test("T-B6-07")
def t_b6_07(ctx: Ctx):
    """The sequence number rolls over from 0xFFFFFFFF to 0 (B2.7, B6): on the reference model the counter forced near
    the wrap (seq.set, model only): DDC0 (port 1035) from 0xFFFFFFFD runs 0xFFFFFFFE, 0xFFFFFFFF, 0, 1 with no skip
    and no restart, DDC0 still running (STREAM_STATUS); the same for the status packets (port 1025). On the emulator
    a part: the forced counter is the reference model's only (no firmware hook)."""
    from .core import PartSkip
    if "seq.set" not in ctx.endpoint.get("fixtures", []):
        raise PartSkip("the forced counter: reference model only (seq.set; no firmware hook)")
    with Host(ctx.net) as h:
        need_ddc0(ctx, h)
        h.start()
        h.recv_alive(0.1)
        ctx.fixture("seq.set", port=PORT_DDC0, value=ROLL_FROM)
        got = ddc0(h.recv_alive(0.2, PORT_DDC0))
        run = rolls_over([q for q, _ in got], ROLL_FROM)
        ctx.eq("DDC0 (1035): from 0xFFFFFFFD on, 0xFFFFFFFE, 0xFFFFFFFF, 0, 1 (rolled over, no skip, no restart)",
               run, wrap_run(ROLL_FROM))
        ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
        ctx.eq("DDC0 still running after the wrap (STREAM_STATUS DDC0 0x80)", None if ss is None else ss & 0xFF, 0x80)
        ctx.fixture("seq.set", port=PORT_DDC, value=ROLL_FROM)
        st = [int.from_bytes(d[:4], "big") for p, d, _ in h.recv_alive(0.35, PORT_DDC) if p == PORT_DDC]
        ctx.eq("status (1025): from 0xFFFFFFFD on, 0xFFFFFFFE, 0xFFFFFFFF, 0, 1", rolls_over(st, ROLL_FROM),
               wrap_run(ROLL_FROM))
        h.stop()
