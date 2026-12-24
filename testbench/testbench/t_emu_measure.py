"""Measurement rows for the emulator side, uncounted, not judged (as T-EMU-IDLE): decision 0142, the bus load of DDC0
and a DUC stream, unkeyed, at DDC0 192, 96 and 48 kS/s (T-EMU-BUSLOAD-192, -96, -48).

Each: a P2 session with DDC0 at the rate; the emulator's duc.feed (port 1029, 192 kS/s, amplitude 0.05) from the
owner's port; bus.load from the session start, read every 100 ms of radio time until the session ends (or 60 s); the
DDC0 sequence gaps and status byte 30 bit 0 counted from the packets; GET_STATS before and right after the end; a
reset after it (IDENTIFY's uptime) and the log since the start. Reported as information lines (no pass or fail).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, test
from .p2 import PORT_DDC, PORT_DDC0, PORT_DUCIQ, Host

RUN_US = 60_000_000  # 60 s of radio time
COUNTERS = ("busy_pass_max_us", "busy_net_us_ps", "rx_lost", "rx_late", "net_send_dropped", "duc_not_tx",
            "duc_fifo_drop", "gap_1029", "gap_1027")
# openg7250, 15 Dec (fw-m4, to read 1029 loss under the DUC feed): these GET_STATS fields before and after the
# session, both values, each 'absent' where the reply lacks it
FW_M4_FIELDS = ("hp_gap_max_us", "net_send_dropped", "wdg_gap_max_ms")
# and from the net task's console load line ('net: load step_tick_us=.. ...', maxima since the start; once at the
# start, then every 60 s, every 10 s while DDC0 streams), the last line before the session and right after its end
LOAD_FIELDS = ("step_tick_us", "step_duc_iq_us", "step_events_us", "step_send_us")
LOAD_LINE = "net: load"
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


def field(st: dict | None, name: str):
    """A GET_STATS value by name; 'absent' where the reply lacks it, and 'no answer' where GET_STATS did not
    answer."""
    if st is None:
        return "no answer"
    return st.get(name, "absent")


def fields(before: dict | None, after: dict | None) -> str:
    return ", ".join(f"{k} {field(before, k)} -> {field(after, k)}" for k in FW_M4_FIELDS)


def console_all(ctx) -> list | None:
    """Every console.log entry so far, in order (all boots: a reset after the end must not hide the line before
    it); None where console.log is not offered."""
    if "console.log" not in ctx.endpoint.get("fixtures", []):
        return None
    out: list = []
    for _ in range(1000):
        r = ctx.fixture("console.log", action="read", **{"from": len(out)}) or {}
        got = r.get("entries", [])
        out += got
        if not got or len(out) >= r.get("count", 0):
            break
    return out


def load_line(entries: list | None) -> dict | None:
    """The last 'net: load' console line among the entries: its key=value pairs and its t_us; None if none."""
    import re
    for e in reversed(entries or []):
        text = str(e.get("line", ""))
        if LOAD_LINE in text:
            d = {k: int(v) for k, v in re.findall(r"(\w+)=(\d+)", text)}
            d["t_us"] = e.get("t_us")
            return d
    return None


def load_fields(before: dict | None, after: dict | None) -> str:
    v = lambda d, k: "no load line" if d is None else d.get(k, "absent")
    return (", ".join(f"{k} {v(before, k)} -> {v(after, k)}" for k in LOAD_FIELDS)
            + f" (lines at t_us {None if before is None else before.get('t_us')} and "
              f"{None if after is None else after.get('t_us')})")


def radio_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


READ_EVERY_US = 100_000  # bus.load read every 100 ms of radio time while the session runs
SESSION_GONE_US = 1_100_000  # no stream packet for this long, keepalives going on: the session has ended (B5.6)
RESET_WATCH_US = 3_000_000  # after the end, IDENTIFY's uptime watched this long for a reset


def mgmt_try(ctx, what):
    """One management read (what(c)), or None where the radio does not answer (it may be resetting)."""
    from .mgmt import Mgmt
    from .core import RadioClock
    try:
        with Mgmt(ctx.net) as c:
            c.clock = RadioClock(ctx)
            return what(c)
    except Exception:  # noqa: BLE001 (information only: a radio that does not answer gives None)
        return None


def bus_load(ctx, rate: int):
    """openg7250, 15 Dec (ek42, the bus timed): the session ended by the radio's watchdog about 1 s after its start
    and the MCU reset about 1 s later, so a fixed 60 s window measured reboots. Now: bus.load from the session start,
    read every 100 ms of radio time until the session ends (no stream packet for SESSION_GONE_US while the keepalives
    go on) or RUN_US; GET_STATS before and right after the end; then IDENTIFY's uptime watched for a reset, and the
    log's entries since the start. All information, not judged."""
    from contextlib import nullcontext
    from .mgmt import read_log, stats
    from .t_m3_caps import InjectedKeepalive
    from .t_store import uptime
    for f in ("duc.feed", "bus.load", "hw.observe"):
        ctx.need(f)
    inject = "net.inject" in ctx.endpoint.get("fixtures", [])
    info = lambda name, detail: ctx.check(f"information (not judged): {name}", True, detail)
    tally = Tally()
    windows, ended, end_us = [], "the run's limit (60 s of radio time) with the session still running", None
    s0_read = mgmt_try(ctx, stats)
    s0 = s0_read or {}
    up0 = mgmt_try(ctx, uptime)
    con0 = console_all(ctx)
    log0 = max([e[0] for e in (mgmt_try(ctx, read_log) or [])], default=-1)
    with Host(ctx.net) as h:
        h._own_iq = True  # unkeyed throughout: no feed of the host's own
        h.start(rate=rate)
        ctx.fixture("duc.feed", host=0, from_port=h.port, to_port=PORT_DUCIQ, rate_ksps=192, amp=0.05, seq_start=1)
        # the keepalives in radio time (ek42: host-sent ones came 57 s of wall time apart at 0.04 of real time)
        alive = InjectedKeepalive(ctx, h) if inject else nullcontext()
        try:
            alive.__enter__()
            ctx.fixture("bus.load", action="start")
            t0 = last_pkt = next_read = radio_us(ctx)
            w0 = time.monotonic()
            while True:
                now = radio_us(ctx)
                if now >= next_read:
                    windows.append(ctx.fixture("bus.load", action="read") or {})
                    next_read += READ_EVERY_US
                if not inject:
                    h.keepalive()
                got = h.recv(0.02)
                tally.add(got)
                if any(p in (PORT_DDC0, PORT_DDC) for p, _, _ in got):
                    last_pkt = now
                if now - last_pkt > SESSION_GONE_US:
                    ended, end_us = (f"no DDC0 or status packet for {SESSION_GONE_US / 1e6:g} s of radio time while "
                                     "the keepalives went on: the radio ended the session"), last_pkt
                    break
                if now - t0 >= RUN_US or time.monotonic() - w0 > RUN_US / 1e6 * WALL_PER_RADIO:
                    break
        finally:
            alive.__exit__(None, None, None)  # the stop placed after the last keepalive (run = 0)
            feed = ctx.fixture("duc.feed", stop=True) or {}
            if not inject:
                h.stop(settle=0)
    s1 = mgmt_try(ctx, stats)  # right after the end, before a reset where the radio still answers
    con1 = console_all(ctx)
    t_end = radio_us(ctx)
    ups = []
    while radio_us(ctx) - t_end < RESET_WATCH_US:
        ups.append((radio_us(ctx), mgmt_try(ctx, uptime)))
        time.sleep(0.05)
    reset = next(((t, u) for t, u in ups if u is not None and up0 is not None and u < up0), None)
    texts = [e[2] for e in (mgmt_try(ctx, lambda c: read_log(c, log0 + 1)) or [])]
    info(f"DDC0 at {rate} kS/s with duc.feed at 192 kS/s, unkeyed: the session", f"from t_us {t0}; ended: {ended}"
         + (f" (last stream packet at t_us {end_us}, {(end_us - t0) / 1e6:.3f} s after the start)" if end_us else ""))
    info("bus.load every 100 ms of radio time (t_us, window_us, net_bus_busy_us, share)",
         "; ".join(f"{w.get('t_us')}: {w.get('window_us')}, {w.get('net_bus_busy_us')}, {w.get('share')}"
                   for w in windows) or "no read")
    info("GET_STATS differences (before the session, right after its end)",
         diff(s0, s1) if s1 else "GET_STATS did not answer after the end")
    info("GET_STATS fields for 1029 loss under the DUC feed (before the session -> right after its end)",
         fields(s0_read, s1))
    info("the console's net load line (the last before the session -> the last right after its end)",
         load_fields(load_line(con0), load_line(con1)) if con1 is not None else "no console.log")
    info("a reset after the end (IDENTIFY uptime below the one before the session)",
         f"uptime {up0} s before; first lower reading {reset[1]} s at t_us {reset[0]}" if reset else
         f"none seen in {RESET_WATCH_US / 1e6:g} s of radio time ({len(ups)} reads, "
         f"{sum(u is None for _, u in ups)} unanswered)")
    info("the log since the start (READ_LOG; restarts and session ends)", " | ".join(texts[-12:]) or "no entry read")
    for line in tally.lines():
        info("from the packets", line)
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
