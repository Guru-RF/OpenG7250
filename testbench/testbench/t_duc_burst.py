"""T-B10-54 (B10.7 "DUC I&Q bursts"; 0141, spec 55f4b1e6): on port 1029, keyed, two DUC I&Q packets back to back at
wire speed with no third within 2.5 ms, and 40 packets 1 ms apart: none lost, gap_1029 not rising, High Priority
status byte 30 bit [2] (DUC0 underflow) at 0.

The DUC stream and the High Priority packets are placed in emulated time with net.inject (two calls: port 1029, then
port 1027 against the first call's placing times), so the spacings are exact at any emulation speed. Judged by
net.log (every injected packet taken, none dropped), GET_STATS gap_1029, the status packets sent in the window
(net.log send times) and rf.log (keyed through it).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, RunnerFault, Skip, test
from .item4 import item4_after
from .p2 import PORT_DDC, PORT_DUCIQ, PORT_HP, Host, high_priority

WIRE_US = 121  # a 1444-byte packet's time on a 100 Mbit/s link with its Ethernet framing (as T-B5-20)
PERIOD_US = 1250  # 192 ksps, 240 samples a packet
LEAD_US = 30_000  # the first injected packet this far after the call
LEAD_IN_US = 150_000  # the stream at 1250 us before the pair: the FIFO filled, the key settled
TAIL_US = 150_000  # the stream at 1250 us after the 40, PTT released inside it
HP_EVERY_US = 20_000
AMP = 0.05
UNDERFLOW_BIT = 2  # High Priority status byte 30 bit [2]: DUC0 underflow (B10.7, 0141)


def schedule() -> tuple[list[int], dict]:
    """The DUC packets' offsets (us from the first) and the marks: the pair, the 40 at 1 ms, the end."""
    out = list(range(0, LEAD_IN_US, PERIOD_US))
    t = out[-1] + PERIOD_US
    marks = {"pair": t}
    out += [t, t + WIRE_US]  # two back to back at wire speed
    t += 2_500  # no third within 2.5 ms
    out += list(range(t, t + 40 * PERIOD_US, PERIOD_US))  # back at 1250 us
    t = out[-1] + 1_000
    marks["burst"] = t
    out += [t + k * 1_000 for k in range(40)]  # 40 packets 1 ms apart
    marks["burst_end"] = out[-1]
    t = out[-1] + PERIOD_US
    out += list(range(t, t + TAIL_US, PERIOD_US))
    marks["end"] = out[-1]
    return out, marks


def duc_packets(n: int) -> list[str]:
    from .t_m3_power import packet
    return [packet(k + 1, lambda i: AMP, 240 * k).hex() for k in range(n)]


def judge(ctx, net: list[dict], placed: list[int], window: tuple[int, int], status: list[tuple[int | None, bytes]],
          rf: list[dict] | None, gaps: tuple[int | None, int | None]):
    """The row's four claims from what the logs and the counters gave."""
    taken = [e for e in net if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_DUCIQ]
    dropped = [e for e in net if e.get("dir") == "dropped" and e.get("radio_port") == PORT_DUCIQ]
    ctx.check(f"none of the {len(placed)} DUC I&Q packets lost (net.log: each taken on port 1029, none dropped)",
              len(taken) >= len(placed) and not dropped, f"{len(taken)} taken, {len(dropped)} dropped")
    g0, g1 = gaps
    ctx.eq("gap_1029 does not rise (GET_STATS)", None if None in gaps else g1 - g0, 0)
    inside = [d for t, d in status if t is not None and window[0] <= t <= window[1]]
    under = [d[30] for d in inside if len(d) > 30 and d[30] >> UNDERFLOW_BIT & 1]
    ctx.check("High Priority status byte 30 bit [2] (DUC0 underflow) stays 0 through the pair and the 40 at 1 ms",
              bool(inside) and not under, f"{len(inside)} status packets in the window, {len(under)} with bit 2")
    if rf is None:
        ctx.part("keyed through the pair and the 40: rf.log not offered")
        return
    keys = [(e["t_us"], e["value"]) for e in rf if e.get("kind") == "key"]
    on = [t for t, v in keys if v == 1 and t <= window[0]]
    off = [t for t, v in keys if v == 0 and on and on[-1] < t <= window[1]]
    ctx.check("keyed through the pair and the 40 at 1 ms (rf.log: key 1 before, no key 0 inside)", bool(on) and not off,
              f"key events {keys[:4]}")


def radio_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


def gap_1029(ctx) -> int | None:
    from .mgmt import Mgmt, stats
    from .core import RadioClock
    with Mgmt(ctx.net) as c:
        c.clock = RadioClock(ctx)
        return (stats(c) or {}).get("gap_1029")


@test("T-B10-54")
@item4_after("T-B10-54")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_54(ctx: Ctx):
    """B10.7 "DUC I&Q bursts" (0141): keyed, a pair at wire speed (no third within 2.5 ms) and 40 packets 1 ms apart on
    port 1029: none lost, gap_1029 not rising, status byte 30 bit [2] at 0. Placed in emulated time (net.inject)."""
    from .t_a2 import netlog_start
    from .t_b9 import sent_us
    from .t_dhcpmode import netlog_entries
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    from .t_m3_atu import CLASS_SSB, Owner
    for f in ("net.inject", "net.log", "hw.observe"):
        ctx.need(f)
    with Host(ctx.net) as h:
        if not tx_path(ctx, h):
            raise Skip("the DUC I&Q bursts keyed: " + EMU_KEYS + LOCKED)
        h.stop()
    offs, marks = schedule()
    rf_on = "rf.log" in ctx.endpoint.get("fixtures", [])
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_SSB)
        h._own_iq = True  # the host's own quiet feed stays off: the injected stream is the test's
        h._stop_feed()
        g0 = gap_1029(ctx)
        netlog_start(ctx)
        if rf_on:
            ctx.fixture("rf.log", action="start")
        r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_DUCIQ, at_us=[LEAD_US + x for x in offs],
                        payloads=duc_packets(len(offs))) or {}
        placed = r.get("t_us") or []
        if len(placed) != len(offs):
            raise RunnerFault(f"net.inject placed {len(placed)} of {len(offs)} DUC I&Q packets: {r}")
        base = placed[0]
        # the High Priority packets against those times: PTT from 20 ms after the first DUC packet, released 50 ms
        # before the last, a keepalive every 20 ms from now to the end
        now = radio_us(ctx)
        ptt_on, ptt_off, end = base + 20_000, base + marks["end"] - 50_000, base + marks["end"]
        hp_at = list(range(max(now + 5_000, base - 20_000), end + HP_EVERY_US, HP_EVERY_US))
        kw = {k: v for k, v in o.hp.items() if k != "ptt"}
        hp = [high_priority(run=True, ptt=ptt_on <= t < ptt_off, **kw).hex() for t in hp_at]
        r2 = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=[t - now for t in hp_at],
                         payloads=hp) or {}
        if len((r2 or {}).get("t_us") or []) != len(hp_at):
            raise RunnerFault(f"net.inject placed not every High Priority packet: {r2}")
        got = []
        for _ in range(2000):  # the status packets until the schedule's end and 30 ms (a cap where the clock stands)
            got += h.recv(0.05, PORT_DDC)
            if radio_us(ctx) > end + 30_000:
                break
        o.hp = dict(o.hp, ptt=False)
        o.idle(0.05)
        g1 = gap_1029(ctx)
        net = netlog_entries(ctx)
        rf = (ctx.fixture("rf.log", action="stop") or {}).get("events") if rf_on else None
        h.stop()
    pk = [d for _, d, _ in got]
    status = list(zip(sent_us(net, PORT_DDC, h.port, pk), pk))
    window = (base + marks["pair"] - 2_000, base + marks["burst_end"] + 5_000)
    judge(ctx, net, placed, window, status, rf, (g0, g1))
