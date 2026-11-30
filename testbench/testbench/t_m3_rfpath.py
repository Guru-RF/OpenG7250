"""M3 safety tests of the RF path (A3.1b, A3.9, A3.9a) that the catalogue puts on the radio: T-A3-20, -21, -27, -28,
-46, -52. They are judged from the model-only rf.log (format section 4: relay, tr, send, rf, key events on the
radio's clock), so elsewhere they skip (fixture:rf.log) until the RF-path pins are read from hw.trace.

Times: t_settle is P-RF-2, pending; the spec names 20 ms for the reference model (T-A3-56), which the bench takes
unless the run gives params t_settle_ms. The relay states are the model's (each tx_band entry its own, P-RF-1's
placeholder): 3 is the 7 MHz entry, 5 the 14 MHz entry, 7 the 21 MHz entry.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

from .core import Ctx, radio_wait, test
from .p2 import PORT_DUC, TX_ARM, Host, duc_specific
from .t_atu import tx_state
from .t_cw import BREAK_IN, CWX, DOT
from .t_m3_atu import CLASS_CW, CLASS_SSB, Owner

S7, S14, S21 = 3, 5, 7  # the model's relay states of the 7, 14 and 21 MHz tx_band entries
F7, F14, F14B, F21 = 7.1e6, 14.2e6, 14.3e6, 21.2e6
TOL_US = 2_000  # the model ticks every 1 ms


def t_settle_us(ctx) -> int:
    return int(ctx.params.get("t_settle_ms", 20)) * 1000


class Path:
    """An owner with DDC0 and DUC0 set, and rf.log from start."""

    def __init__(self, ctx: Ctx, h: Host, ddc=F7, duc=F14, cls=CLASS_SSB, cw_opts=0, arm=True):
        ctx.need("rf.log")
        self.ctx, self.h = ctx, h
        ctx.fixture("rf.log", action="start")
        self.o = Owner(ctx, h)
        self.o.hp = dict(ddc0_hz=ddc, duc0_hz=duc)
        self.o.setup(cls, cw_opts=cw_opts, arm=arm)
        self.o.idle(0.1)

    def events(self) -> list:
        return (self.ctx.fixture("rf.log", action="read") or {}).get("events") or []

    def at(self, kind: str, v: int, after: int = 0) -> int | None:
        t = [e["t_us"] for e in self.events() if e["kind"] == kind and e["value"] == v and e["t_us"] >= after]
        return t[0] if t else None

    def state(self) -> int | None:
        rel = [e["value"] for e in self.events() if e["kind"] == "relay"]
        return rel[-1] if rel else None

    def now(self) -> int:
        return (self.ctx.fixture("rf.log", action="read") or {}).get("t_us") or max(
            [e["t_us"] for e in self.events()], default=0)

    def stop(self):
        self.ctx.fixture("rf.log", action="stop")


def mark(ctx) -> int:
    """The model's clock now (hw.observe t_us)."""
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


@test("T-A3-27")
def t_a3_27(ctx: Ctx):
    """Split, DDC0 7.1 MHz and DUC0 14.2 MHz: unkeyed the 7 MHz state; a PTT edge switches to the 14 MHz state
    unkeyed, waits t_settle and keys; after the unkey and RF gone back to the 7 MHz state (A3.1b)."""
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            ctx.eq("unkeyed: the 7 MHz state (DDC0)", p.state(), S7)
            t0 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            sw, key = p.at("relay", S14, t0), p.at("key", 1, t0)
            if ctx.check("the edge switches to the 14 MHz state, then keys", sw is not None and key is not None,
                         f"relay {sw}, key {key}"):
                ctx.check("the switch while unkeyed, the key t_settle after it",
                          sw < key and key - sw >= t_settle_us(ctx) - TOL_US, f"{(key - sw) / 1000:.1f} ms")
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            back, gone = p.at("relay", S7, t1), p.at("send", 0, t1)
            ctx.check("after the unkey and RF gone (SEND released): back to the 7 MHz state",
                      back is not None and gone is not None and back >= gone, f"send 0 {gone}, relay 3 {back}")
        finally:
            p.stop()
            h.stop()


@test("T-A3-28")
def t_a3_28(ctx: Ctx):
    """Unkeyed, a DUC0 change into another tx_band entry moves no relay; the switch comes at the next key (A3.1b)."""
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            t0 = mark(ctx)
            p.o.set(duc0_hz=F21)
            p.o.idle(0.1)
            ctx.eq("unkeyed, DUC0 into the 21 MHz entry: no relay moves", [e for e in p.events()
                                                                         if e["kind"] == "relay" and e["t_us"] >= t0], [])
            t1 = mark(ctx)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ctx.check("the switch comes at the next key (the 21 MHz state)", p.at("relay", S21, t1) is not None,
                      f"{p.events()[-6:]}")
            p.o.set(ptt=False)
            p.o.idle(0.06)
        finally:
            p.stop()
            h.stop()
        ctx.notes.append("the TX low-pass filter alone following DUC0 unkeyed (HIS-07) is not modelled: not judged")


@test("T-A3-20")
def t_a3_20(ctx: Ctx):
    """A High Priority packet with DUC0 in another tx_band entry and a PTT edge, unkeyed: the relays switch, t_settle,
    then the key; PTT 0 again before the end of the settle time: nothing keys (A3.9a items 2, 3)."""
    with Host(ctx.net) as h:
        p = Path(ctx, h, duc=F7)
        try:
            t0 = mark(ctx)
            p.o.set(duc0_hz=F14, ptt=True)  # one packet: the new frequency and the edge
            p.o.idle(0.1)
            sw, key = p.at("relay", S14, t0), p.at("key", 1, t0)
            ctx.check("switch, t_settle, key", sw is not None and key is not None and key - sw >= t_settle_us(ctx) - TOL_US,
                      f"relay {sw}, key {key}")
            p.o.set(ptt=False)
            p.o.idle(0.1)
            t1 = mark(ctx)
            p.o.set(duc0_hz=F21, ptt=True)
            radio_wait(ctx, 0.005, every=0.001)  # inside the settle time
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.eq("PTT 0 again before the end of the settle time: nothing keys", p.at("key", 1, t1), None)
        finally:
            p.stop()
            h.stop()


@test("T-A3-21")
def t_a3_21(ctx: Ctx):
    """At a key T/R reaches TX before SEND and RF; at an unkey it returns only after RF gone; at a session end, a
    takeover and a fault entry while keyed the relay set of A3.6 only after RF gone."""
    def keyed_then(label, event):
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14)
            try:
                t0 = mark(ctx)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                tr, send, rf = p.at("tr", 1, t0), p.at("send", 1, t0), p.at("rf", 1, t0)
                if label == "unkey":
                    ctx.check("at a key: T/R before SEND before RF", None not in (tr, send, rf) and tr <= send <= rf,
                              f"tr {tr}, send {send}, rf {rf}")
                t1 = mark(ctx)
                event(p)
                radio_wait(ctx, 0.1)
                off, gone, back = p.at("rf", 0, t1), p.at("send", 0, t1), p.at("tr", 0, t1)
                ctx.check(f"{label} while keyed: RF off, then SEND released and T/R back only after RF gone",
                          None not in (off, gone, back) and off < gone <= back, f"rf 0 {off}, send 0 {gone}, tr 0 {back}")
            finally:
                p.stop()
                h.stop()
    keyed_then("unkey", lambda p: p.o.set(ptt=False))
    keyed_then("session end (run cleared)", lambda p: p.h.stop(settle=0))

    def takeover(p):
        with Host(ctx.net) as b:
            b.keepalive()
            radio_wait(ctx, 0.05)
            b.stop(settle=0)
    keyed_then("takeover", takeover)
    if "sensor.set" in ctx.endpoint.get("fixtures", []) and "power.cycle" in ctx.endpoint.get("fixtures", []):
        from .t_m3_faults import HOT_MC, leave, sensors
        try:
            keyed_then("fault entry", lambda p: sensors(ctx, pa_temp_mc=HOT_MC))
        finally:
            leave(ctx)
    else:
        ctx.part("fault entry while keyed: needs sensor.set and power.cycle")


@test("T-A3-46")
def t_a3_46(ctx: Ctx):
    """CW break-in, hang delay 200 ms: SEND and T/R stay in TX between elements 100 ms apart and return only after
    200 ms without an element and RF gone; a drop event in the hang delay releases SEND at once after RF gone."""
    def elements(p, n, gap_ms=100, hold_ms=30):
        for _ in range(n):
            p.o.set(cwx=CWX | DOT)
            p.o.idle(hold_ms / 1000)
            p.o.set(cwx=0)
            p.o.idle((gap_ms - hold_ms) / 1000)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
        try:
            h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=200))
            t0 = mark(ctx)
            elements(p, 4)
            last_off = max([e["t_us"] for e in p.events() if e["kind"] == "rf" and e["value"] == 0 and e["t_us"] >= t0],
                           default=None)
            p.o.idle(0.4)
            ev = [e for e in p.events() if e["t_us"] >= t0]
            ons = [e["t_us"] for e in ev if e["kind"] == "rf" and e["value"] == 1]
            first_tr = p.at("tr", 1, t0)
            send0, tr0 = p.at("send", 0, t0), p.at("tr", 0, t0)
            ctx.check("four elements", len(ons) >= 4, f"{len(ons)} RF-on")
            ctx.check("SEND and T/R stay in TX between the elements", send0 is not None and send0 > ons[-1],
                      f"send 0 {send0}, last element {ons[-1] if ons else None}")
            if last_off is not None and send0 is not None:
                ctx.check("they return only after 200 ms without an element and RF gone",
                          send0 - last_off >= 200_000 and tr0 is not None and tr0 >= send0,
                          f"send 0 {(send0 - last_off) / 1000:.1f} ms after the last mark, tr 0 {tr0}")
            # a drop event in the hang delay: the owner disarms
            t1 = mark(ctx)
            elements(p, 1)
            t2 = mark(ctx)
            p.o.write([(TX_ARM, 0)])
            radio_wait(ctx, 0.1)
            s0 = p.at("send", 0, t1)
            ctx.check("a drop event (TX_ARM = 0) in the hang delay: SEND released at once after RF gone, not after the "
                      "200 ms", s0 is not None and s0 - t2 < 150_000, f"send 0 {(s0 - t2) / 1000 if s0 else None} ms "
                      "after the drop")
        finally:
            p.stop()
            h.stop()
        ctx.notes.append(f"first T/R move {first_tr}")


@test("T-A3-52")
def t_a3_52(ctx: Ctx):
    """Split: a PTT edge while the RF path returns to the 7 MHz state keys one t_settle after the switch to the
    14 MHz state, never later than t_rf_off + t_settle after the edge; a DDC0-only change meanwhile waits for the
    next unkey (A3.9a item 3a)."""
    with Host(ctx.net) as h:
        p = Path(ctx, h)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t0 = mark(ctx)
            p.o.set(ptt=False)
            # wait for the return to the 7 MHz state to start, then the edge inside its settle time
            for _ in range(100):
                if p.at("relay", S7, t0) is not None:
                    break
                radio_wait(ctx, 0.002)
            back = p.at("relay", S7, t0)
            p.o.set(ptt=True)  # the edge
            edge = mark(ctx)
            radio_wait(ctx, 0.005, every=0.001)
            p.o.set(ddc0_hz=3.6e6)  # a DDC0-only change during the wait (A3.9a item 3)
            p.o.idle(0.15)
            sw, key = p.at("relay", S14, edge - 1000), p.at("key", 1, edge - 1000)
            ctx.check("the return was under way at the edge", back is not None, f"relay 3 at {back}")
            if ctx.check("the edge keys", sw is not None and key is not None, f"relay 5 {sw}, key {key}"):
                ctx.check("one t_settle after the switch to the 14 MHz state", key - sw >= t_settle_us(ctx) - TOL_US,
                          f"{(key - sw) / 1000:.1f} ms")
                ctx.check("never later than t_rf_off + t_settle after the edge (model: 30 + 20 ms)",
                          key - edge <= 50_000 + TOL_US, f"{(key - edge) / 1000:.1f} ms")
            ctx.eq("the DDC0-only change during the wait and keyed waits (no 3.6 MHz state, entry 2)",
                   p.at("relay", 2, edge - 1000), None)
            t1 = mark(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ctx.check("applied at the next unkey (the 3.6 MHz state, entry 2)", p.at("relay", 2, t1) is not None,
                      f"{p.events()[-5:]}")
        finally:
            p.stop()
            h.stop()
