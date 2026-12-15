"""Measurement rows for the emulator side, uncounted, not judged (as T-EMU-IDLE): decision 0142, the bus load of DDC0
and a DUC stream, unkeyed, at DDC0 192, 96 and 48 kS/s (T-EMU-BUSLOAD-192, -96, -48).

Each: a P2 session with DDC0 at the rate; the emulator's duc.feed (port 1029, 192 kS/s, amplitude 0.05) from the
owner's port; bus.load started and GET_STATS read; 60 s of radio time with the session kept alive, the DDC0 sequence
gaps and status byte 30 bit 0 counted from the packets; bus.load and GET_STATS read again; duc.feed stopped. Reported
as information lines (no pass or fail): the counters' differences, the packet counts and bus.load's share and
net_bus_busy_us.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, test
from .p2 import PORT_DDC, PORT_DDC0, PORT_DUCIQ, Host

RUN_US = 60_000_000  # 60 s of radio time
COUNTERS = ("busy_pass_max_us", "busy_net_us_ps", "rx_lost", "rx_late", "net_send_dropped", "duc_not_tx",
            "duc_fifo_drop", "gap_1029", "gap_1027")
WALL_PER_RADIO = 15  # the wall cap: the emulation runs about ten times slower with the network-chip bus timed


class Tally:
    """DDC0 sequence gaps and status byte 30 bit 0 (B11.7 drop flag) over the packets received."""

    def __init__(self):
        self.ddc0, self.gaps, self.missing, self.status, self.flag0, self.last = 0, 0, 0, 0, 0, None

    def add(self, got):
        for p, d, _ in got:
            if p == PORT_DDC0 and len(d) >= 4:
                s = int.from_bytes(d[:4], "big")
                self.ddc0 += 1
                if self.last is not None and s != (self.last + 1) & 0xFFFFFFFF:
                    self.gaps += 1
                    self.missing += (s - self.last - 1) & 0xFFFFFFFF if s > self.last else 0
                self.last = s
            elif p == PORT_DDC and len(d) > 30:
                self.status += 1
                self.flag0 += d[30] & 1

    def lines(self) -> list[str]:
        return [f"DDC0 packets {self.ddc0}, sequence gaps {self.gaps} ({self.missing} numbers missing)",
                f"status packets {self.status}, byte 30 bit 0 set in {self.flag0}"]


def diff(before: dict, after: dict) -> str:
    out = []
    for k in COUNTERS:
        a, b = before.get(k), after.get(k)
        if k == "busy_pass_max_us":  # a maximum, not a count: both values
            out.append(f"{k} {a} -> {b}")
        else:
            out.append(f"{k} +{b - a}" if a is not None and b is not None else f"{k} {a} -> {b}")
    return ", ".join(out)


def radio_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


def bus_load(ctx, rate: int):
    from .mgmt import Mgmt, stats
    from .core import RadioClock
    for f in ("duc.feed", "bus.load", "hw.observe"):
        ctx.need(f)
    info = lambda name, detail: ctx.check(f"information (not judged): {name}", True, detail)
    tally = Tally()
    with Host(ctx.net) as h:
        h._own_iq = True  # unkeyed throughout: no feed of the host's own
        h.start(rate=rate)
        h.recv(0.2)
        ctx.fixture("duc.feed", host=0, from_port=h.port, to_port=PORT_DUCIQ, rate_ksps=192, amp=0.05, seq_start=1)
        try:
            b0 = ctx.fixture("bus.load", action="start") or {}
            with Mgmt(ctx.net) as c:
                c.clock = RadioClock(ctx)
                s0 = stats(c) or {}
            t0, w0 = radio_us(ctx), time.monotonic()
            while radio_us(ctx) - t0 < RUN_US and time.monotonic() - w0 < RUN_US / 1e6 * WALL_PER_RADIO:
                h.keepalive()
                tally.add(h.recv(0.1))
            t1, w1 = radio_us(ctx), time.monotonic()
            b1 = ctx.fixture("bus.load", action="read") or {}
            with Mgmt(ctx.net) as c:
                c.clock = RadioClock(ctx)
                s1 = stats(c) or {}
        finally:
            feed = ctx.fixture("duc.feed", stop=True) or {}
            h.stop()
    info(f"DDC0 at {rate} kS/s with duc.feed at 192 kS/s, unkeyed: the run", f"t_us {t0} -> {t1} "
         f"({(t1 - t0) / 1e6:.3f} s of radio time), wall {w1 - w0:.1f} s")
    info("GET_STATS differences", diff(s0, s1))
    for line in tally.lines():
        info("from the packets", line)
    info("bus.load", f"share {b1.get('share')}, net_bus_busy_us {b1.get('net_bus_busy_us')}, window_us {b1.get('window_us')} "
         f"(start t_us {b0.get('t_us')}, read t_us {b1.get('t_us')})")
    info("duc.feed", f"{feed}")


@test("T-EMU-BUSLOAD-192")
def t_emu_busload_192(ctx: Ctx):
    """0142: the bus load of DDC0 at 192 kS/s and a DUC stream at 192 kS/s, unkeyed, 60 s of radio time; a measurement."""
    bus_load(ctx, 192)


@test("T-EMU-BUSLOAD-96")
def t_emu_busload_96(ctx: Ctx):
    """0142: the same with DDC0 at 96 kS/s; a measurement."""
    bus_load(ctx, 96)


@test("T-EMU-BUSLOAD-48")
def t_emu_busload_48(ctx: Ctx):
    """0142: the same with DDC0 at 48 kS/s; a measurement."""
    bus_load(ctx, 48)
