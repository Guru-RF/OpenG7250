"""Bodies for the v1.0 B5 and B11 rows whose target is the emulator or the host and which had none (the coordinator, 1
Dec): the watchdog and the session start, the link speed, session restarts and set-up carry-over, and the rest of
B11. On the reference model first; a part the model cannot judge is named, and such a test is whole.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, Skip, radio_wait, test
from .p2 import (ARM_MAGIC, collect_for, none_for, PORT_DDC, PORT_DDC0, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_ARM, TX_ARM_STATE,
                 WATCHDOG_STATE, Host, ddc0_offered, ddc_specific, duc_specific, general, high_priority, need_token,
                 parse_regs, value)
from .p2 import DELIVERY_S, STOP_BOUND_S, TX_STATE, late_streams  # B5.4 "Bound on the stop" (0132)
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


NO_DDC0 = "needs DDC0 (record streams bit 0 = 0: not offered until P-RX-2 is set, B6.1; 0042)"


def tx_unlocked(ctx, h: Host) -> bool:
    """Record tx bit 4 (TX unlocked) through t_emu_a3.tx_path: on the emulator with TX locked tb's simulated set is
    written first (emu_calibrate) and the arm sensors set, so an emu-keys image unlocks (the store is cleared at each
    test's end); on the model the record bit as before. Call it before a session starts (SET_CALIBRATION gets 57 while
    one runs)."""
    from .t_emu_a3 import tx_path
    return tx_path(ctx, h)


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
        none_for(ctx, a, "after one C&C packet of B, A gets no more status packets (the session went over; 0.3 s of "
                 "radio time)", 0.3, PORT_DDC)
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
        h.recv(1.5)  # read meanwhile: an overflowing buffer would drop late packets and fake the silence below
        h.drain(0.05)
        none_for(ctx, h, "armed: the watchdog acts anyway (no status packet after 1.5 s without C&C; 0.3 s of radio "
                 "time)", 0.3, PORT_DDC)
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
    """Clearing the run bit stops all streams within the bound of B5.4 (no stream packet later than 100 ms after the
    stop; 0132), resets sequence counters and drops the arm with RUN_CLEARED (B5.3, B5.4). The bound in radio time
    (Host.recv) plus DELIVERY_S for the way to the host; the arm drop's push follows A3.9a and is not bound."""
    with Host(ctx.net) as h:
        armed = tx_unlocked(ctx, h)
        rx = ddc0_offered(ctx, h)
        h.start(pa=True)
        h.recv(0.1)  # the session first: a register write before it does not apply
        if armed:
            h.write([(0x0204, 1)])
            ctx.eq("armed", (arm_try(ctx, h) or (None,))[0], 1)
        got = h.recv(0.3)
        seq0 = [int.from_bytes(d[:4], "big") for p, d, _ in got if p == PORT_DDC0]
        if rx:
            ctx.check("streaming before (DDC0 and status packets)", bool(seq0) and any(p == PORT_DDC for p, _, _ in got),
                      f"{len(seq0)} DDC0 packets")
        else:
            ctx.check("streaming before (status packets)", any(p == PORT_DDC for p, _, _ in got), "no status packet")
            ctx.part(f"DDC0 streaming before and its sequence numbers starting afresh after run again: {NO_DDC0}")
        h.drain(0.02)
        h.send(PORT_HP, high_priority(run=False))
        h.running = False
        within = h.recv(STOP_BOUND_S + DELIVERY_S)
        after = h.recv(0.3)
        pushes = sum((parse_regs(d) for p, d, _ in within + after if p == PORT_REG), [])
        ctx.eq(f"run cleared: no stream packet later than {STOP_BOUND_S * 1000:.0f} ms after the stop (B5.4, 0132), "
               "for 300 ms", late_streams(after, exempt=(TX_ARM_STATE, TX_STATE))[:5], [])
        if armed:
            st = [v for a, v in pushes if a == TX_ARM_STATE]
            ctx.check("the arm dropped with RUN_CLEARED", bool(st) and st[-1] & 0xF == 0 and st[-1] >> 16 & 0xFF ==
                      RUN_CLEARED, f"{st}")
        else:
            ctx.part("the arm dropped with RUN_CLEARED: needs an arm (TX unlocked)")
        h.send(PORT_HP, high_priority(run=True))
        h.running = True
        if not rx:
            h.stop()
            return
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
            a.recv(0.1)  # read meanwhile: an overflowing buffer would fake the silence judged below
        a.drain(0.05)
        none_for(ctx, a, "the owner's short C&C packets do not feed the watchdog: the session ended (no status packet; "
                 "0.3 s of radio time)", 0.3, PORT_DDC)
        a.running = False
        a.stop()


# ---- batch 2: the link speed (T-B5-09, -12, -13; link.set) ---------------------------------------------------------
LINK_STATUS, STREAM_STATUS, CAP_REQUEST = 0x0102, 0x0101, 0x0100
LINK_DOWN = 8  # TX_ARM_STATE drop reason


LINK_UP_S = 5.0  # the bench's bound on a renegotiation (emulator a33fd61: 1.5 s down, IEEE 802.3 auto-negotiation)


def link(ctx, mbit: int):
    """link.set, then (speed > 0) the link up again at that speed before anything is judged: a speed change
    renegotiates, the link is down meanwhile (emulator a33fd61, as a real PHY). 0: the link down, no wait."""
    ctx.fixture("link.set", speed=mbit)
    if mbit:
        link_up(ctx, mbit)


def link_up(ctx, mbit: int) -> bool:
    """Polls LINK_STATUS (RO; [15:0] the speed in Mbit/s, 0 = down) every 100 ms until it reads `mbit`, within
    LINK_UP_S of host and radio time (p2.Elapsed). A read of a read-only register changes nothing (B8.4a). False where
    the link did not come up: noted, the test's own checks then judge."""
    from .p2 import Elapsed, radio_pause
    e = Elapsed(LINK_UP_S)
    seen = None
    while e.more():
        with Host(ctx.net) as h:
            ans = h.write([(LINK_STATUS, 0)], timeout=0.1)
        seen = find(ans, LINK_STATUS)
        if seen is not None and seen & 0xFFFF == mbit:
            return True
        radio_pause(0.1)
    ctx.notes.append(f"link.set {mbit} Mbit/s: LINK_STATUS {seen} after {LINK_UP_S:g} s (not up at that speed)")
    return False


def reg_answers(got) -> list[tuple[float, list]]:
    """The register packets among recv() tuples: (time, pairs)."""
    return [(t, parse_regs(d)) for p, d, t in got if p == PORT_REG]


def link_answers(got) -> list[tuple[float, bytes]]:
    """The register packets among recv() tuples that carry LINK_STATUS, as (receive time, raw packet): the raw bytes
    keep the sequence number that finds each in net.log (t_a2.judge_spacing)."""
    return [(t, d) for p, d, t in got if p == PORT_REG and find(parse_regs(d), LINK_STATUS) is not None]


def find(pairs, addr):
    return next((v for a, v in pairs if a == addr), None)


RATE_BITS = ((48, 0), (96, 1), (192, 2), (384, 3), (768, 4), (1536, 5))  # record ddc_rates bit per rate (B4.8)


def arm_reason_for(tx: int, measurement: bool) -> tuple[int, int]:
    """(TX_ARM_STATE [3:0], reject reason) an arm with a mode class must get by record tx (B10.2 item 3; Table B8-3
    order): TX_NOT_IMPLEMENTED without bit 1, NOT_CALIBRATED without bit 4 outside a measurement build's flag, else
    armed."""
    if not tx >> 1 & 1:
        return 0, 11
    if not tx >> 4 & 1 and not measurement:
        return 0, 12
    return 1, 0


@test("T-B4-09", whole=True)
def t_b4_09(ctx: Ctx):
    """ddc_rates, num_ddc, streams, duc_format, wb_format, wb_frame, link and tx match the behaviour of B5, B6 and B10:
    num_ddc as discovery byte 20; each rate runs DDC0 at rate / 238 packets per second where streams bit 0 and its
    ddc_rates bit are set, else is refused (reason 2 before P-RX-2, 3 after); no stream on a port B2.4a does not list
    (no DDC audio, microphone or wideband while streams says so); wb_format, wb_frame 0 without wideband; streams bit 1
    as tx bit 1; tx bits 2, 3 (arm and mode class required) by the arm without a mode class (NO_MODE_CLASS) and bits
    1, 4 by the arm with one; link by a 10 Mbit/s link (link.set: no stream; B5.8). duc_format's 192 ksps, 24 bits
    keyed is a part (the TX path)."""
    from .p2 import PORT_DDC0, PORT_HP, TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, ARM_MAGIC, need_record, need_token, value
    with Host(ctx.net) as h:
        unlocked = tx_unlocked(ctx, h)  # on the emulator tb's simulated set first (emu-keys: tx bit 4 = 1, the arm accepted)
        d = h.discover()
        rec = need_record(ctx, h)
        streams, rates, tx = rec[0x0C], rec[0x10], rec[0x20]
        ctx.eq("num_ddc 1, as discovery byte 20", (rec[0x0E], d[0][20] if d else None), (1, 1))
        ctx.eq("ddc_rates bits 4, 5 (768, 1536 ksps) 0", rates & 0x30, 0)
        ctx.eq("streams bits 2, 3, 5 (DDC audio, microphone, time stamps) 0", streams & 0x2C, 0)
        ctx.eq("streams bit 1 (TX IQ) as tx bit 1", streams >> 1 & 1, tx >> 1 & 1)
        ctx.eq("tx bits 0, 2, 3 (TX present, arm and mode class required) 1", tx & 0x0D, 0x0D)
        ctx.eq("duc_format: 192 ksps, 24 bits", rec[0x11], 0x00C00018)
        ctx.eq("link: 100 Mbit/s minimum", rec[0x54] & 0xFFFF, 100)
        if not streams >> 4 & 1:
            ctx.eq("no wideband (streams bit 4 = 0): wb_format and wb_frame 0", (rec[0x55], rec[0x56]), (0, 0))
        else:
            ctx.part("wideband offered (streams bit 4 = 1): wb_format and wb_frame against its packets (from M2)")
        h.start(192)
        h.recv_alive(0.2)
        ports = set()
        for rate, bit in RATE_BITS:
            h.send(PORT_DDC, ddc_specific(rate))
            h.recv(0.1)
            ss = find(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
            got = h.recv_alive(0.5)
            ports |= {p for p, _, _ in got}
            n = sum(1 for p, _, _ in got if p == PORT_DDC0)
            if streams & 1 and rates >> bit & 1:
                want = rate * 1000 / 238 * 0.5
                ctx.check(f"{rate} ksps offered: DDC0 runs (STREAM_STATUS bit 7) at about rate / 238 per second",
                          ss is not None and ss >> 7 & 1 == 1 and abs(n - want) <= 0.15 * want,
                          f"STREAM_STATUS {ss}, {n} packets in 0.5 s, about {want:.0f} wanted")
            else:
                ctx.check(f"{rate} ksps not offered: refused, no DDC0 (reason {3 if streams & 1 else 2})",
                          ss is not None and ss & 0x7F == (3 if streams & 1 else 2) and n == 0,
                          f"STREAM_STATUS {ss}, {n} packets")
        ctx.check("only the ports B2.4a lists (no DDC audio, microphone or wideband stream)", ports <= {1025, 1035, 7250},
                  f"{sorted(ports)}")
        h.send(PORT_DDC, ddc_specific(192))
        pairs = sum((parse_regs(x) for _, x, _ in h.recv(0.2, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
        ctx.eq("tx bit 3: an arm without a mode class refused with NO_MODE_CLASS",
               None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, 9))
        h.write([(TX_MODE_CLASS, 1)])
        st = value(h.write([(TX_ARM, need_token(ctx, h) ^ ARM_MAGIC)]), TX_ARM_STATE)
        want = arm_reason_for(tx, False)  # the measurement flag is not set here: a measurement build refuses too
        got = None if st is None else (st & 0xF, st >> 8 & 0xFF if st & 0xF != 1 else 0)
        ctx.eq(f"tx bits 1 and 4 ({tx >> 1 & 1}, {tx >> 4 & 1}): the arm with a mode class gives {want}", got, want)
        if got and got[0] == 1:
            h.write([(TX_ARM, 0)])
        h.stop()
    if "link.set" in ctx.endpoint.get("fixtures", []):
        link(ctx, 10)
        try:
            with Host(ctx.net) as h:
                h.start(192)
                got = h.recv_alive(0.5)
                ctx.eq("link 100: on a 10 Mbit/s link no stream starts (no status or DDC0 packet)",
                       sum(1 for p, _, _ in got if p in (PORT_DDC, PORT_DDC0)), 0)
                h.stop()
        finally:
            link(ctx, 100)
    else:
        ctx.part("link: a 10 Mbit/s link refuses the session (B5.8): needs link.set")
    duc_format_keyed(ctx, unlocked)


def duc_format_keyed(ctx, unlocked: bool):
    """T-B4-09's duc_format keyed: an owner armed and keyed by PTT with DUC0 at 192 ksps and 24 bits (the bench's I&Q
    feed) has DUC0 running with no refusal reason (STREAM_STATUS DUC0 byte: running, reason 0). Where TX stays locked,
    or the key does not come, a part."""
    what = "duc_format keyed: DUC I&Q at 192 ksps, 24 bits on the TX path"
    if not unlocked:
        ctx.part(what + " (needs a key)")
        return
    from .t_b10_more import duc0_status
    from .t_radio_bodies import keyed_owner
    with Host(ctx.net) as h:
        try:
            o = keyed_owner(ctx, h)
        except Skip as e:
            ctx.part(f"{what}: the key did not come ({e})")
            h.stop()
            return
        try:
            ctx.eq(what + ": keyed, DUC0 running with no reason (STREAM_STATUS DUC0 byte)", duc0_status(h), (1, 0))
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


def paced_requests(ctx, h: Host, port: int, payload: bytes, every_s: float, total_s: float) -> tuple[list, str]:
    """`payload` from h to the radio's `port` every `every_s` for `total_s`, paced in radio time where the bench offers
    it: net.inject placing them all (with time.wait over them), else each sent and followed by time.wait, else paced
    on the host clock (the model and the radio, where it is the radio's). Returns the datagrams received over it and
    after (the answers; with the first two read once the requests are placed, so their receive times carry nothing:
    the spacing is judged on net.log's send times, t_a2.send_times) and how they were paced. (openg7250, 16 Dec: on
    emu's 1c2f46b2 count, requests paced 20 ms apart on the host came 42 to 101 ms apart in radio time on a slower
    emulator, so an image limited to one answer per 100 ms answered every third.)"""
    from .p2 import Elapsed
    fx = ctx.endpoint.get("fixtures", [])
    n = max(1, int(round(total_s / every_s)))
    every_us = int(every_s * 1e6)
    if "net.inject" in fx and "time.wait" in fx:
        at = [1_000 + k * every_us for k in range(n)]
        ctx.fixture("net.inject", host=0, from_port=h.port, to_port=port, at_us=at, payloads=[payload.hex()] * n)
        ctx.fixture("time.wait", _timeout=total_s + 60, us=at[-1] + every_us)
        return h.recv(0.05), "radio time (net.inject)"
    if "time.wait" in fx:
        got = []
        for _ in range(n):
            h.send(port, payload)
            ctx.fixture("time.wait", _timeout=60, us=every_us)
            got += h.recv(0.0001)
        return got + h.recv(0.05), "radio time (time.wait)"
    got, e = [], Elapsed(total_s)
    while e.more():
        h.send(port, payload)
        got += h.recv(min(every_s, e.left()))
    return got, "host time"


@test("T-B4-16")
def t_b4_16(ctx: Ctx):
    """On a 10 Mbit/s link a CAP_REQUEST is answered with the record and with LINK_STATUS and STREAM_STATUS; the
    status answers are at most one per 100 ms per source and 10 per second in total (B5.8; B11.14). One source sends a
    CAP_REQUEST every 20 ms for 1 s, paced in radio time where offered (paced_requests); then 20 sources for 1 s
    (judged only at most, so host-paced). Times from net.log where offered (t_a2.send_times)."""
    from .p2 import Elapsed, regs as h_regs
    from .t_a2 import floor_of, netlog_start, send_times
    from .t_p2 import most_in_window
    ctx.need("link.set")
    link(ctx, 10)
    try:
        radio_wait(ctx, 1.1)  # the CAP_REQUEST allowance of earlier tests
        with Host(ctx.net) as h:
            h.send(PORT_REG, h_regs([(CAP_REQUEST, 1)]))
            prs = [pr for _, pr in reg_answers(h.recv(0.3, PORT_REG))]  # the record and the status may come apart
            ctx.check("10 Mbit/s: a CAP_REQUEST answered with the record",
                      any(pr and pr[0] == (CAP_REQUEST, 1) and find(pr, 0) == 0x47373235 for pr in prs),
                      f"{len(prs)} register packets")
            ctx.check("and with LINK_STATUS and STREAM_STATUS",
                      any(find(pr, LINK_STATUS) is not None and find(pr, STREAM_STATUS) is not None for pr in prs),
                      f"{len(prs)} register packets")
        logged = netlog_start(ctx)
        radio_wait(ctx, 1.1)
        with Host(ctx.net) as h:
            got, how = paced_requests(ctx, h, PORT_REG, h_regs([(CAP_REQUEST, 1)]), 0.02, 1.0)
            got = [x for x in got + h.recv(0.2) if x[0] == PORT_REG]
            st = link_answers(got)
            ctx.check("one source, a request every 20 ms for 1 s: status answered about every 100 ms (8 to 11; B5.8: each "
                      "CAP_REQUEST answered, at most once per 100 ms)", 8 <= len(st) <= 11, f"{len(st)} answers (paced in {how})")
            r = send_times(ctx, "one source: status at most once per 100 ms", st, h.port, logged)
            if r:
                ts, basis = r
                gaps = [y - x for x, y in zip(ts, ts[1:])]
                ctx.check("one source: the status answers at most one per 100 ms",
                          all(g >= floor_of(basis, 0.1) for g in gaps), f"gaps {[round(g * 1000) for g in gaps]} ms ({basis})")
        radio_wait(ctx, 1.1)
        hs = []
        try:
            for _ in range(20):
                hs.append(Host(ctx.net))
            ans = {x.port: [] for x in hs}
            e = Elapsed(1.0)
            while e.more():
                for x in hs:
                    x.send(PORT_REG, h_regs([(CAP_REQUEST, 1)]))
                for x in hs:
                    ans[x.port] += link_answers(x.recv(0.004, PORT_REG))
            for x in hs:
                ans[x.port] += link_answers(x.recv(0.05, PORT_REG))
        finally:
            for x in hs:
                x.close()
        all_ts, basis = [], None
        for port, a in ans.items():
            r = send_times(ctx, f"20 sources: the status answers to port {port}", a, port, logged)
            if r is None:
                return
            all_ts += r[0]
            basis = r[1]
        if basis:
            w = 1.0 - (0.001 if basis.startswith("net.log") and "model" not in basis else 0.1)
            most = most_in_window(all_ts, w)
            ctx.check("20 sources: at most 10 status answers per second in total", most <= 10,
                      f"{most} in the busiest {w:g} s, {len(all_ts)} in all ({basis})")
    finally:
        link(ctx, 100)


def slow_link_status_ok(ls, mbit: int) -> bool:
    """LINK_STATUS on a link below 100 Mbit/s: refusal reason 1, speed `mbit`; a link down for any cause (a CH394
    reset by the firmware included) reads speed 0 with reason 1 (B5.8; spec b57999f), which is no speed fault."""
    return ls is not None and ls >> 24 & 0xFF == 1 and ls & 0xFFFF in (mbit, 0)


@test("T-B5-09")
def t_b5_09(ctx: Ctx):
    """On a 10 Mbit/s link discovery is answered, no stream starts, and LINK_STATUS gives the reason."""
    ctx.need("link.set")
    link(ctx, 10)
    try:
        with Host(ctx.net) as h:
            ctx.check("10 Mbit/s: discovery answered", bool(h.discover()), "no reply")
            h.start()
            got = collect_for(ctx, h, 0.4, what="the 10 Mbit/s window")  # 0.4 s of radio time
            ctx.eq("no stream starts (no DDC0, no status packet; 0.4 s of radio time)", [p for p, _, _ in got if p in (PORT_DDC0, PORT_DDC)], [])
            ls = next((find(pr, LINK_STATUS) for _, pr in reg_answers(got) if find(pr, LINK_STATUS) is not None), None)
            ctx.check("LINK_STATUS: refusal reason 1, speed 10 (or 0 while the link is down, B5.8; spec b57999f)",
                      slow_link_status_ok(ls, 10), "no LINK_STATUS" if ls is None else
                      f"speed {ls & 0xFFFF}, reason {ls >> 24 & 0xFF}")
            h.stop()
    finally:
        link(ctx, 100)


ALL_8 = 8 | 8 << 8 | 8 << 16 | 8 << 24  # 0110: every stream byte reads 8 (LINK)
ALL_9 = 9 | 9 << 8 | 9 << 16 | 9 << 24  # run bit clear in every byte (Table B8-3 reason 9; radio-wide order 10, 8, 9)


def ss_write(ctx, h) -> tuple[int | None, list]:
    """A host's write of 0 to STREAM_STATUS (RO): (the value answered, the WRITE_STATUS reasons for it)."""
    from .p2 import write_status
    h.send(PORT_REG, h_regs([(STREAM_STATUS, 0)]))
    prs = [pr for _, pr in reg_answers(h.recv(0.3, PORT_REG))]
    v = next((find(pr, STREAM_STATUS) for pr in prs if find(pr, STREAM_STATUS) is not None), None)
    why = [r for pr in prs for a, _, r in write_status(pr) if a == STREAM_STATUS]
    return v, why


def run_bit_9s(ctx) -> None:
    """T-B5-12's 100 Mbit/s counterpart (fw's bench proposal B8-SS-d, 6 Dec 2026): with no session, a STREAM_STATUS
    write is answered with the value in force, 9 in every byte (run bit clear), and NOT_OWNER (B8.4: NOT_OWNER comes
    before READ_ONLY); a session (General, run, no DDC-specific) gives DDC0 reason 1 and no byte 9, read from a write's answer; after the run bit
    is cleared a write is answered with 9s again."""
    hx = lambda v: None if v is None else f"{v:#010x}"
    with Host(ctx.net) as h:
        h.recv(0.15)
        v, why = ss_write(ctx, h)
        ctx.eq("100 Mbit/s, no session: a STREAM_STATUS write is answered 0x09090909 (run bit clear; Table B8-3)",
               hx(v), hx(ALL_9))
        ctx.check("100 Mbit/s, no session: the write gets WRITE_STATUS NOT_OWNER (no owner; B8.4)", "NOT_OWNER" in why,
                  f"WRITE_STATUS reasons {why}")
        h.send(PORT_DISC, general())
        h.send(PORT_HP, high_priority(run=True))
        h.running = True
        got = h.recv_alive(0.4, PORT_REG)
        vals = [find(pr, STREAM_STATUS) for _, pr in reg_answers(got) if find(pr, STREAM_STATUS) is not None]
        now, why = ss_write(ctx, h)  # the value in force, from the owner's write (READ_ONLY); a push may not come
        ctx.check("a session (General, run, no DDC-specific): STREAM_STATUS has DDC0 reason 1 and no byte 9",
                  now is not None and now & 0xFF == 1 and all((now >> 8 * i) & 0x7F != 9 for i in range(4)),
                  f"in force {hx(now)} (WRITE_STATUS {why}); pushed {[hx(x) for x in vals]}")
        h.stop(settle=0.15)
        v, why = ss_write(ctx, h)
        ctx.eq("after the run bit is cleared: a STREAM_STATUS write is answered 0x09090909 again", hx(v), hx(ALL_9))


@test("T-B5-12", whole=True)  # the reason value: 0110, accepted 5 Dec 2026
def t_b5_12(ctx: Ctx):
    """On a 10 Mbit/s link no High Priority status is sent; each run request and CAP_REQUEST is answered with
    LINK_STATUS and STREAM_STATUS, at most once per 100 ms; every stream byte of STREAM_STATUS reads 8, also for a
    CAP_REQUEST before any run bit (0110, accepted 5 Dec 2026). First, at 100 Mbit/s, the run-bit-clear 9s
    (run_bit_9s; fw's proposal B8-SS-d); last, back at 100 Mbit/s with no session, the 9s recomputed (recomputed_9s)."""
    ctx.need("link.set")
    from . import p2
    if p2.scale() > 1:  # its burst and its answer count are host-timed by design (a quiet-part test)
        raise Skip(f"a quiet timing test: its run-request burst and its answers are timed on the host clock, so it "
                   f"needs time_scale 1 (here {p2.scale():g})")
    run_bit_9s(ctx)  # at 100 Mbit/s first (the link the test starts on)
    link(ctx, 10)  # waits for the link up at 10 Mbit/s (the renegotiation, emulator a33fd61), outside the window
    from .p2 import radio_pause
    radio_pause(0.15)  # past link_up's last LINK_STATUS answer: the 100 ms spacing starts fresh
    try:
        with Host(ctx.net) as h:
            h.send(PORT_REG, h_regs([(CAP_REQUEST, 1)]))  # before any run bit
            first = [pr for _, pr in reg_answers(h.recv(0.3, PORT_REG))]
            ss0 = next((find(pr, STREAM_STATUS) for pr in first if find(pr, STREAM_STATUS) is not None), None)
            ctx.eq("0110: a CAP_REQUEST before any run bit: every STREAM_STATUS byte reads 8",
                   None if ss0 is None else f"{ss0 & 0x7F7F7F7F:#010x}", f"{ALL_8:#010x}")
            h.recv(0.15)
            from .t_a2 import judge_spacing, netlog_start
            logged = netlog_start(ctx)  # the answers' send times in emulated time (judge_spacing)
            # a run request every 20 ms for 1 s, in radio time where offered (paced_requests; openg7250, 16 Dec)
            got, how = paced_requests(ctx, h, PORT_HP, high_priority(run=True), 0.02, 1.0)
            h.running = True
            ctx.eq("no High Priority status packet (port 1025)", sum(1 for p, _, _ in got if p == PORT_DDC), 0)
            ans = [(t, pr) for t, pr in reg_answers(got) if find(pr, LINK_STATUS) is not None]
            both = all(find(pr, STREAM_STATUS) is not None for _, pr in ans)
            ctx.check("run requests answered with LINK_STATUS and STREAM_STATUS", bool(ans) and both, f"{len(ans)} answers")
            ctx.check("50 run requests in 1 s: 6 to 11 answers", 6 <= len(ans) <= 11, f"{len(ans)} answers (paced in {how})")
            judge_spacing(ctx, "at most once per 100 ms", link_answers(got), h.port, logged)
            # the reason value: decision 0110 (accepted 5 Dec 2026): every stream byte reads 8 on a slow link
            vals = sorted({f"{find(pr, STREAM_STATUS) & 0x7F7F7F7F:#010x}" for _, pr in ans})
            ctx.eq("0110: every run request's answer: every STREAM_STATUS byte reads 8", vals, [f"{ALL_8:#010x}"])
            h.recv(0.15)
            h.send(PORT_REG, h_regs([(CAP_REQUEST, 1)]))
            got = h.recv(0.3, PORT_REG)
            prs = [pr for _, pr in reg_answers(got)]
            ctx.check("CAP_REQUEST answered with LINK_STATUS and STREAM_STATUS (and the record)",
                      any(find(pr, LINK_STATUS) is not None and find(pr, STREAM_STATUS) is not None for pr in prs)
                      and any(pr and pr[0] == (CAP_REQUEST, 1) for pr in prs), f"{len(prs)} register packets")
            h.stop()
    finally:
        link(ctx, 100)
    recomputed_9s(ctx)


def recomputed_9s(ctx: Ctx) -> None:
    """fw-m4's B8-SS-d (gap map, 12 Dec): STREAM_STATUS is recomputed at every step with or without a session, in the
    reason order 10 (update), 8 (slow link), 9 (run clear): back at 100 Mbit/s with no run, after the 8s of the slow
    link, a write is answered 9 in every byte again. Reason 10 before 8 needs an update during the slow link: a note."""
    hx = lambda v: None if v is None else f"{v:#010x}"
    with Host(ctx.net) as h:
        h.recv(0.15)
        v, why = ss_write(ctx, h)
        ctx.eq("back at 100 Mbit/s, no session: STREAM_STATUS recomputed from 8 to 9 in every byte (reason order 10, 8, "
               "9; Table B8-3; B8-SS-d)", hx(v), hx(ALL_9))
    ctx.notes.append("B8-SS-d: reason 10 (an update) before 8 (a slow link) not forced here: it needs an update during "
                     "the 10 Mbit/s link")


def h_regs(pairs):
    from .p2 import regs
    return regs(pairs)


@test("T-B5-13")
def t_b5_13(ctx: Ctx):
    """A link renegotiation from 100 to 10 Mbit/s while armed and keyed unkeys, disarms with LINK_DOWN, stops the
    streams and sets LINK_STATUS refusal reason 1; back at 100 Mbit/s nothing restarts until a High Priority packet with
    run = 1, which from the last owner restarts with its RX settings (B5.4)."""
    ctx.need("link.set")
    from .t_radio_bodies import keyed_owner
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm and a key (TX unlocked)")
    ddc0 = ddc0_here(ctx)
    try:
        with Host(ctx.net) as h:
            o = keyed_owner(ctx, h)
            h.send(PORT_DDC, ddc_specific(96))  # an RX setting to come back: DDC0 at 96 ksps
            o.idle(0.1)
            h.drain(0.02)
            link(ctx, 10)
            h.recv(0.3)
            # B5.8: on the slow link the radio answers a High Priority packet with run (and a CAP_REQUEST) with a
            # register packet holding LINK_STATUS, and sends nothing else; the session's end (unkey, disarm with
            # LINK_DOWN) is not pushed there (openg7250, 15 Dec, ek36: no push came): it is read in the next session
            h.send(PORT_HP, high_priority(run=True))
            pr = sum((pairs for _, pairs in reg_answers(h.recv(0.3, PORT_REG))), [])
            ls = [v for a, v in pr if a == LINK_STATUS]
            ctx.check("on the slow link a run is answered with LINK_STATUS refusal reason 1 (B5.8)",
                      bool(ls) and ls[-1] >> 24 & 0xFF == 1, f"{ls}")
            h.drain(0.05)
            stream = lambda g: g[0] in (PORT_DDC0, PORT_DDC)
            none_for(ctx, h, "the streams stop (no DDC0, no status; 0.3 s of radio time)", 0.3, keep=stream)
            link(ctx, 100)
            h.drain(0.05)
            none_for(ctx, h, "back at 100 Mbit/s nothing restarts by itself (0.4 s of radio time)", 0.4, keep=stream)
            h.send(PORT_HP, high_priority(run=True))
            got = h.recv(1.0, PORT_DDC0)
            rate = len(got)
            if ddc0:
                ctx.check("a run = 1 from the last owner restarts with its RX settings (DDC0 at 96 ksps: about 403 "
                          "packets/s)", 300 <= rate <= 500, f"{rate} DDC0 packets in 1 s")
            else:
                from .p2 import EMU_DDC0
                ctx.part("a run = 1 from the last owner restarts with its RX settings (DDC0 at 96 ksps): " + EMU_DDC0)
            # the session's end, read in the restarted session: the drop reason stays until the next drop (Table A3-1)
            st = read(h, TX_ARM_STATE)
            ts = read(h, TX_STATE)
            ctx.eq("the session ended disarmed with LINK_DOWN (TX_ARM_STATE [3:0] 0, drop reason [23:16] 8; B5.8)",
                   None if st is None else (st & 0xF, st >> 16 & 0xFF), (0, LINK_DOWN))
            ctx.eq("and unkeyed (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
            h.running = False
            h.stop()
    finally:
        link(ctx, 100)


def ddc0_here(ctx) -> bool:
    """DDC0 offered by this build (record streams bit 0, B4.8; P-RX-2): openg7250, 14 Dec (ek32): the emu-keys image
    offers none, so the DDC0 halves of T-B5-13, -17 and -24 are parts there (the emu-ddc0 build judges them)."""
    from .p2 import ddc0_offered
    with Host(ctx.net) as h:
        return ddc0_offered(ctx, h)


# ---- batch 3: session restarts and set-up carry-over (T-B5-15, -16, -17, -18, -19) ---------------------------------
TX_STATE = 0x0203
DDC0_NOT_ENABLED = 1  # STREAM_STATUS reason


def ddc0_reason(h: Host):
    v = read(h, STREAM_STATUS)
    return None if v is None else v & 0x7F


def pa_disabled(h: Host):
    ts = read(h, TX_STATE)
    return None if ts is None else ts >> 4 & 1


def seqs(got) -> list[int]:
    return [int.from_bytes(d[:4], "big") for p, d, _ in got if p == PORT_DDC0]


@test("T-B5-15")
def t_b5_15(ctx: Ctx):
    """Host A sends General (byte 58 bit [0] = 1) and DUC-specific packets, then run: PA enable and the DUC set-up are
    in force without resending; set-up kept from host B is discarded at A's session start; after A's session ends, a
    run bit alone from A needs a new General packet before an arm is accepted (B5.1a). B's set-up: a DUC-specific
    packet with EER (a refusal, STREAM_STATUS 12) and a General packet with PA enable 0."""
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm (TX unlocked)")
    with Host(ctx.net) as a, Host(ctx.net) as b:
        b.send(PORT_DISC, general(pa=False))
        b.send(PORT_DUC, duc_specific(eer=True))  # B's set-up, no run
        b.recv(0.1)
        a.send(PORT_DISC, general(pa=True))
        a.send(PORT_DUC, duc_specific())
        a.send(PORT_HP, high_priority(run=True))
        a.running = True
        a.recv(0.15)
        ctx.eq("A's PA enable in force without resending (TX_STATE bit 4 clear)", pa_disabled(a), 0)
        d = read(a, STREAM_STATUS)
        ctx.check("B's set-up discarded at A's session start: no EER refusal (DUC0 reason not 12)",
                  d is not None and d >> 8 & 0x7F != 12, f"STREAM_STATUS {d}")
        a.write([(0x0204, 1)])
        ctx.eq("A arms with its set-up", (arm_try(ctx, a) or (None,))[0], 1)
        a.write([(TX_ARM, 0)])
        a.send(PORT_HP, high_priority(run=False))
        a.recv(0.1)
        a.send(PORT_HP, high_priority(run=True))  # a run bit alone
        a.recv(0.15)
        a.write([(0x0204, 1)])
        ctx.eq("after A's session ended, a run bit alone: the arm needs a new General (WATCHDOG_DISABLED)",
               arm_try(ctx, a), (0, WATCHDOG_DISABLED))
        a.send(PORT_DISC, general(pa=True))
        a.recv(0.1)
        ctx.eq("with a new General packet the arm is accepted", (arm_try(ctx, a) or (None,))[0], 1)
        a.write([(TX_ARM, 0)])
        a.stop()


def restarted_bare(ctx, label: str, end):
    """A full session, its end by `end`, then a run bit alone from the same host: DDC0 reason 1, PA disabled, the DUC
    settings of Table A3-4 (no refusal); after General, DDC- and DUC-specific packets DDC0 streams and an arm is
    accepted (B5.4 item 3)."""
    from .p2 import wait_reachable
    with Host(ctx.net) as h:
        h.start(pa=True)
        h.recv(0.1)
        end(h)
    with Host(ctx.net) as h:
        h.send(PORT_HP, high_priority(run=True))  # a run bit alone
        h.running = True
        h.recv(0.15)
        ctx.eq(f"{label}: a run bit alone: DDC0 reason 1 (not enabled)", ddc0_reason(h), DDC0_NOT_ENABLED)
        ctx.eq(f"{label}: PA disabled (TX_STATE bit 4)", pa_disabled(h), 1)
        d = read(h, STREAM_STATUS)
        ctx.check(f"{label}: the DUC settings of Table A3-4 (no DUC-specific refusal: DUC0 reason not 3, 4 or 12)",
                  d is not None and d >> 8 & 0x7F not in (3, 4, 12), f"STREAM_STATUS {d}")
        h.send(PORT_DISC, general(pa=True))
        h.send(PORT_DDC, ddc_specific())
        h.send(PORT_DUC, duc_specific())
        h.recv(0.1)
        if ddc0_here(ctx):
            ctx.check(f"{label}: after General, DDC- and DUC-specific packets DDC0 streams",
                      len(h.recv_alive(0.3, PORT_DDC0)) > 10, "few DDC0 packets")
        else:  # openg7250, 15 Dec (ek36): the emu-keys image offers no DDC0
            from .p2 import EMU_DDC0
            ctx.part(f"{label}: after General, DDC- and DUC-specific packets DDC0 streams: " + EMU_DDC0)
        h.write([(0x0204, 1)])
        ctx.eq(f"{label}: and an arm is accepted", (arm_try(ctx, h) or (None,))[0], 1)
        h.write([(TX_ARM, 0)])
        h.stop()


@test("T-B5-16", whole=True)
def t_b5_16(ctx: Ctx):
    """After a session end by an address change, a level change and a reset, a run bit alone from the same host gives
    STREAM_STATUS reason 1 for DDC0, PA disabled and the DUC settings of Table A3-4; after it resends the General,
    DDC-specific and DUC-specific packets, DDC0 streams and an arm is accepted (B5.4 item 3). The level change is a
    part (level 2 is not in this firmware before G6: SWITCH_LEVEL 2 gets 56)."""
    from .p2 import wait_reachable
    from .t_details import Clock, net_back, other_address
    from .t_mgmt import secret_of
    from .t_store import get_config
    from .t_update import updating
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm (TX unlocked)")
    s = secret_of(ctx)

    def reset(h):
        with updating(ctx, s, restart_at_end=False) as u:
            u.req("RESTART")
        h.running = False
        time.sleep(0.3)
        wait_reachable(ctx, "RESTART", 40)
    restarted_bare(ctx, "after a reset (RESTART)", reset)
    if ctx.kind in ("refmodel", "emulator"):
        ip, mask = ctx.endpoint["radio"]["ip"], ctx.endpoint["radio"].get("netmask", "255.255.0.0")
        b4 = lambda a: bytes(int(x) for x in a.split("."))
        new = other_address(ctx.endpoint, ip, mask)
        old = []

        def addr(h):
            with updating(ctx, s, restart_at_end=False) as u:
                conf = get_config(u.c)
                old[:] = [(t, conf[t]) for t in (1, 2, 3, 4) if t in conf]
                u.req("SET_CONFIG", config_tlv((1, b"\x01"), (2, new), (3, b4(mask)), (4, b4(ip))))
            h.running = False
        try:
            restarted_bare(ctx, "after an address change", addr)
        finally:
            if old:
                net_back(ctx, s, old, Clock(ctx))
    else:
        ctx.part("the address change: only on the reference model or an emulator")
    ctx.part("after a level change: level 2 is not in this firmware before G6 (SWITCH_LEVEL 2 gets 56)")


def config_tlv(*items):
    from .mgmt import config_tlv as c
    return c(*items)


@test("T-B5-17", whole=True)
def t_b5_17(ctx: Ctx):
    """Host A streams DDC0 at 192 ksps on 7.1 MHz with PA enable and CW select set; its C&C is cut for 1.5 s (watchdog
    standby), after which it continues its High Priority keepalive with run = 1 unchanged: the first packet restarts the
    session without a run 0->1 edge, DDC0 resumes at 192 ksps on 7.1 MHz with sequence numbers continuing from before
    the standby, PA enable and CW select read cleared (Table A3-4), and an arm is rejected with WATCHDOG_DISABLED until
    A sends a General packet with byte 38 bit [0] set, then accepted (A2.3, B5.4, B2.7). The same after a link loss and
    return to 100 Mbit/s; after a stop and run the counters start at 0. The tuning to 7.1 MHz: the RX band relays
    (rf.log); CW select read cleared: no read-back register, a part."""
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm (TX unlocked)")
    from .t_m3_rfpath import NO_BAND, S7, rf_offers
    from .p2 import EMU_DDC0
    ddc0 = ddc0_here(ctx)
    if not ddc0:
        ctx.part("DDC0 resuming at 192 ksps on 7.1 MHz with its sequence numbers, and the counters at 0 after a stop "
                 "and run: " + EMU_DDC0)

    def case(label, cut):
        rf = "rf.log" in ctx.endpoint.get("fixtures", [])
        with Host(ctx.net) as a:
            a.send(PORT_DISC, general(pa=True))
            a.send(PORT_DDC, ddc_specific(192))
            a.send(PORT_DUC, duc_specific(cw=0x02))
            a.send(PORT_HP, high_priority(run=True, ddc0_hz=7.1e6))
            a.running = True
            a.hp_kw = dict(ddc0_hz=7.1e6)
            before = seqs(a.recv_alive(0.3, PORT_DDC0))
            cut(a)
            a.drain(0.05)  # the packets queued during the cut (before the standby) are not the restart's
            if rf:
                ctx.fixture("rf.log", action="start")
            a.keepalive(ddc0_hz=7.1e6)  # run = 1 unchanged: no 0->1 edge
            after = seqs(a.recv_alive(1.0, PORT_DDC0))
            if ddc0:
                ctx.check(f"{label}: the first keepalive restarts the session: DDC0 at 192 ksps (about 807 packets/s)",
                          700 <= len(after) <= 900, f"{len(after)} packets in 1 s")
                ctx.check(f"{label}: the sequence numbers continue from before", bool(before) and bool(after) and
                          after[0] > before[-1], f"before up to {before[-1:]}, after from {after[:1]}")
            if rf:
                ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
                rel = [e["value"] for e in ev if e["kind"] == "relay"]
                from .t_proposed import board_held
                if not (ctx.kind == "refmodel" and board_held(ctx, "P-RF-1")):
                    # spec 3354b2c4: the receive state follows DDC0 only once P-RF-1 maps the receive frequencies
                    ctx.part(f"{label}: on 7.1 MHz (the receive state, rf.log): waits for P-RF-1")
                elif rf_offers(ctx, "relay"):
                    ctx.eq(f"{label}: on 7.1 MHz (the RX band relays, rf.log)", rel[-1] if rel else None, S7)
                else:
                    ctx.part(f"{label}: on 7.1 MHz (the RX band relays): " + NO_BAND)
            ctx.eq(f"{label}: PA enable read cleared (TX_STATE bit 4)", pa_disabled(a), 1)
            a.write([(0x0204, 1)])
            ctx.eq(f"{label}: an arm rejected with WATCHDOG_DISABLED", arm_try(ctx, a), (0, WATCHDOG_DISABLED))
            a.send(PORT_DISC, general(wd=True, pa=True))
            a.recv(0.1)
            ctx.eq(f"{label}: after a General with byte 38 bit [0] set the arm is accepted",
                   (arm_try(ctx, a) or (None,))[0], 1)
            a.write([(TX_ARM, 0)])
            a.send(PORT_HP, high_priority(run=False))
            a.recv(0.1)
            a.send(PORT_HP, high_priority(run=True, ddc0_hz=7.1e6))
            a.hp_kw = dict(ddc0_hz=7.1e6)
            restart = seqs(a.recv_alive(0.2, PORT_DDC0))
            if ddc0:
                ctx.check(f"{label}: after a stop and run the counters start at 0", bool(restart) and restart[0] <= 1,
                          f"from {restart[:1]}")
            a.stop()

    case("after a watchdog standby", lambda a: radio_wait(ctx, 1.5))
    if "link.set" in ctx.endpoint.get("fixtures", []):
        def link_loss(a):
            link(ctx, 0)
            radio_wait(ctx, 0.3)
            link(ctx, 100)
        try:
            case("after a link loss and return", link_loss)
        finally:
            link(ctx, 100)
    else:
        ctx.part("after a link loss: needs link.set")
    ctx.part("CW select read cleared: no register reads it back (DUC-specific byte 5 bit [1])")


@test("T-B5-18")
def t_b5_18(ctx: Ctx):
    """After host A's session ends by a watchdog standby, a run bit alone from host B gives DDC0 STREAM_STATUS reason 1
    and counters starting at 0; A's RX settings are not used for B (B5.4 item 3, B2.7). Every check is on DDC0: a
    target that does not offer DDC0 (P-RX-2 not set) skips it."""
    with Host(ctx.net) as a:
        if not ddc0_offered(ctx, a):
            raise Skip(NO_DDC0)
        a.start()
        a.recv_alive(0.2, PORT_DDC0)
        radio_wait(ctx, 1.5)  # A's watchdog standby
        a.running = False
    with Host(ctx.net) as b:
        b.send(PORT_HP, high_priority(run=True))
        b.running = True
        b.recv(0.15)
        ctx.eq("B's run bit alone: DDC0 reason 1 (A's RX settings not used)", ddc0_reason(b), DDC0_NOT_ENABLED)
        b.send(PORT_DDC, ddc_specific())
        got = seqs(b.recv_alive(0.2, PORT_DDC0))
        ctx.check("B's counters start at 0", bool(got) and got[0] <= 1, f"from {got[:1]}")
        b.stop()


@test("T-B5-19")
def t_b5_19(ctx: Ctx):
    """Host A with General bytes 31-32 = 50000 stops (run = 0) and restarts with a High Priority packet with run = 1
    only: the unasked capability record arrives at port 50000 at the session start, unless an unasked record went there
    less than 1 s before (B4.4 item 2, B5.4). Port 50000 stands for a non-default port; the bench uses one of the
    endpoint's host ports (a port it can bind)."""
    lo, hi = (ctx.endpoint.get("hosts") or [{}])[0].get("ports", [0, 0])
    if not lo:
        raise Skip("the endpoint gives no host port range to bind the register destination")
    dest = lo + 50
    with Host(ctx.net, port=dest) as r, Host(ctx.net) as a:
        a.send(PORT_DISC, general(reg_dest=dest))
        a.send(PORT_DDC, ddc_specific())
        a.send(PORT_DUC, duc_specific())
        a.send(PORT_HP, high_priority(run=True))
        a.running = True
        first = [parse_regs(d) for _, d, _ in r.recv(0.3, PORT_REG)]
        ctx.check(f"the session start: the unasked record at port {dest}", any(pr and pr[0][0] == 0 for pr in first),
                  f"{len(first)} register packets")
        a.send(PORT_HP, high_priority(run=False))
        a.recv(0.05)
        a.send(PORT_HP, high_priority(run=True))  # within 1 s of the last unasked record
        soon = [parse_regs(d) for _, d, _ in collect_for(ctx, r, 0.3, PORT_REG, "the restart within 1 s")]
        ctx.check("a restart less than 1 s after it: no unasked record", not any(pr and pr[0][0] == 0 for pr in soon),
                  f"{len(soon)} register packets")
        a.send(PORT_HP, high_priority(run=False))
        radio_wait(ctx, 1.1)
        a.send(PORT_HP, high_priority(run=True))  # run = 1 only, more than 1 s later
        later = [parse_regs(d) for _, d, _ in r.recv(0.3, PORT_REG)]
        ctx.check(f"stop and restart with run = 1 only, 1 s later: the unasked record at port {dest}",
                  any(pr and pr[0][0] == 0 for pr in later), f"{len(later)} register packets")
        a.stop()


# ---- batch 4: the rest of B11 (T-B11-05, -07, -09, -12, -13) --------------------------------------------------------
@test("T-B11-05")
def t_b11_05(ctx: Ctx):
    """Under forced RX overrun only whole DDC0 packets are lost, the gap shows in the sequence numbers, and status byte
    30 bit [0] is set (B11.7). The overrun: rx.overrun {ms} (testlist format, emu/bench e272bf8e: the DDC0 socket's
    Sn_TX_FS at 0 for ms), on the emu-ddc0 build (0134) where DDC0 runs; the body judges whole packets, the sequence gap
    and byte 30 bit [0]."""
    if "rx.overrun" not in ctx.endpoint.get("fixtures", []):
        from .core import PartSkip
        raise PartSkip("a forced RX overrun: needs rx.overrun (emulator, the emu-ddc0 build) or the radio under load")
    from .p2 import need_ddc0, take_loss_flag
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)  # rx.overrun answers ok false with no DDC0 socket open
        h.start()
        got = h.recv(0.1)  # the listen starts before the forced overrun: on the emulator the fixture's reply came after
        ctx.fixture("rx.overrun", ms=50)  # the 50 ms had ended in radio time, and a listen begun then saw only from
        got += h.recv(0.5)  # sequence 130 on, the 41-number gap before it (emu's evidence run, 12 Dec)
        got += take_loss_flag(h, got)  # the flag taken in this session before the stop (fw-m4 F1)
        dd = [d for p, d, _ in got if p == PORT_DDC0]
        st = [d for p, d, _ in got if p == PORT_DDC]
        ctx.check("only whole DDC0 packets (1444 bytes)", all(len(d) == 1444 for d in dd), f"{len(dd)} packets")
        sq = [int.from_bytes(d[:4], "big") for d in dd]
        from .t_rx_loss import skipped
        ctx.check("the gap shows in the sequence numbers (from before the overrun on)", skipped(sq) > 0,
                  f"{len(sq)} packets, sequences {sq[:1]} to {sq[-1:]}, {skipped(sq)} skipped")
        ctx.check("status byte 30 bit [0] set", any(len(d) > 30 and d[30] & 1 for d in st), f"{len(st)} status packets")
        h.stop()


COUNTER_MOD = 1 << 24  # rx.signal counter: I = n mod 2^24, Q = 2^24 - 1 - I
# n counts at the fixed base rate of 384 ksps (proposed to emu, 8 Dec, after spec 4211d99), so the step per sample is
# the decimation: 8, 4, 2, 1 at 48, 96, 192, 384 ksps. All differences are taken mod 2^24 (the wrap, about 43.7 s).
STEPS = {8: 48, 4: 96, 2: 192, 1: 384}
SAMPLES = 238  # DDC0 samples per packet at 24 bits (bytes 12-15: 24, 238)


def iq_of(d: bytes) -> list[tuple[int, int]]:
    """The 238 (I, Q) words of a DDC0 packet, 24-bit big-endian from byte 16, unsigned."""
    return [(int.from_bytes(d[16 + 6 * k:19 + 6 * k], "big"), int.from_bytes(d[19 + 6 * k:22 + 6 * k], "big"))
            for k in range(SAMPLES)]


# The I/Q forms a correct radio may send the counter in (fw-m2's review F1: P-RX-2 may swap I and Q or invert the
# spectrum, Q negated): (name, the index n from the fields (a, b), the check of the other field). Fixed from the first
# packet that fits one of them.
IQ_FORMS = (
    ("as sent", lambda a, b: a, lambda a, b: b == COUNTER_MOD - 1 - a),
    ("I and Q swapped", lambda a, b: b, lambda a, b: a == COUNTER_MOD - 1 - b),
    ("Q inverted", lambda a, b: a, lambda a, b: b == (a + 1) % COUNTER_MOD),
    ("I and Q swapped, inverted", lambda a, b: b, lambda a, b: a == (b + 1) % COUNTER_MOD),
)


def steps_of(ns: list[int]) -> set[int]:
    """The steps between consecutive counter values of a packet, mod 2^24 (across the wrap)."""
    return {(y - x) % COUNTER_MOD for x, y in zip(ns, ns[1:])}


def iq_form(packets: list[bytes]):
    """The first form of IQ_FORMS that a packet fits whole (every sample checks, one step of STEPS), or None."""
    for d in packets:
        w = iq_of(d)
        for form in IQ_FORMS:
            _, n_of, ok = form
            st = steps_of([n_of(a, b) for a, b in w])
            if all(ok(a, b) for a, b in w) and len(st) == 1 and st <= set(STEPS):
                return form
    return None


def judge_b11_17(ctx, ddc: list[bytes], status: list[bytes], counter: bool) -> None:
    """B11.7 over commanded discards (T-B11-17): whole packets, rising sequence numbers, byte 30 bit [0] clear in every
    status packet; with the counter signal (n at the 384 ksps base rate, emu 8 Dec) also no packet holding samples
    from both sides of a gap or of two rates (one step per packet), and at every sequence step either contiguous
    samples with consecutive numbers (a rate change only on a packet boundary), or samples lost and the number skipped
    by at least one (spec 77683fe, 4211d99: the count of B11.7's loss rule is not required at a host's command;
    T-B11-05's forced overrun keeps it). Steps and gaps mod 2^24."""
    ctx.check("DDC0 packets throughout", len(ddc) > 100, f"{len(ddc)} packets")
    ctx.check("only whole DDC0 packets (1444 bytes)", all(len(d) == 1444 for d in ddc),
              f"{sorted({len(d) for d in ddc})}")
    sq = [int.from_bytes(d[:4], "big") for d in ddc]
    back = [(a, b) for a, b in zip(sq, sq[1:]) if b <= a]
    ctx.check("sequence numbers rise (no repeat, none back)", not back, f"{back[:3]}")
    bad = [i for i, d in enumerate(status) if len(d) <= 30 or d[30] & 1]
    ctx.check("byte 30 bit [0] clear in every status packet throughout", bool(status) and not bad,
              f"{len(status)} status packets, set or short in {len(bad)}")
    if not counter:
        ctx.part("no packet holding samples from both sides of a gap, and the skip by the discarded samples: needs a "
                 "test signal of known phase per sample (rx.signal counter, not offered here)")
        return
    whole = [d for d in ddc if len(d) == 1444]
    form = iq_form(whole)
    if not ctx.check("the counter signal found in the stream (as sent, I and Q swapped, or inverted)", form is not None,
                     f"{len(whole)} packets"):
        return
    name, n_of, fits = form
    ctx.notes.append(f"the counter's I/Q form: {name} (fixed from the first packet that fits)")
    mixed, wrong, kept, dropped, boundary = [], [], 0, 0, 0
    good = []  # (seq, first n, last n, step) of each packet at one rate without a gap
    for d in whole:
        w = iq_of(d)
        ns = [n_of(a, b) for a, b in w]
        st = steps_of(ns)
        seq = int.from_bytes(d[:4], "big")
        if all(fits(a, b) for a, b in w) and len(st) == 1 and st <= set(STEPS):
            good.append((seq, ns[0], ns[-1], st.pop()))
        else:
            mixed.append((seq, sorted(st)[:3]))
    for (sa, _, la, ta), (sb, fb, _, tb) in zip(good, good[1:]):
        skip, d = sb - sa - 1, (fb - la) % COUNTER_MOD
        if skip == 0 and d in (ta, tb):  # contiguous; with ta != tb a rate change on a packet boundary
            kept += 1
            boundary += ta != tb
        elif skip >= 1 and d > max(ta, tb):
            dropped += 1
        else:
            wrong.append((sa, sb, d, ta, tb))
    ctx.check("no packet holds samples from both sides of a gap, nor of two rates (one step per packet, of 8, 4, 2, 1)",
              not mixed, f"packets (seq, steps) {mixed[:5]}")
    ctx.check("each step contiguous with consecutive numbers (a rate change only on a packet boundary), or samples "
              "lost and the number skipped by at least one", not wrong,
              f"{kept} contiguous ({boundary} rate changes on a boundary), {dropped} skips; wrong (seq a, seq b, "
              f"difference, step a, step b): {wrong[:3]}")


@test("T-B11-17", whole=True)
def t_b11_17(ctx: Ctx):
    """B11.7 at a host's command (spec 4211d99): 100 DDC0 retunes and 10 changes between offered rates while DDC0
    runs, at 96 ksps and between 48 and 96 (spec 4c42f38d); judge_b11_17 on every DDC0 and status packet. The samples need the test signal of known phase per sample
    (rx.signal {kind: counter}); without it they are a part."""
    from .p2 import need_ddc0, need_record
    with Host(ctx.net) as h:
        need_ddc0(ctx, h, emu_build=True)
        mask = need_record(ctx, h).get(0x10, 0)
        offered = [r for r, b in ((48, 0), (96, 1), (192, 2), (384, 3)) if mask >> b & 1]
        # spec 4c42f38d (0149 (a1)): the retunes at 96 ksps and the rate changes between 48 and 96, the rates without
        # loss, judged as written (count of dedd9601: at 192 a lawful marked loss gave byte 30 bit 0 in 1 of 85); a
        # change to or from 192 would be judged by T-B6-09's marks, and this row makes none
        from .t_rx_loss import loss_free_rates
        rates = loss_free_rates(offered) if offered else [96]
        start = rates[-1]  # the top rate without loss, in force first; each change below is between offered rates
        rates = rates[rates.index(start):] + rates[:rates.index(start)]  # rates[0] is the rate in force
        counter = "rx.signal" in ctx.endpoint.get("fixtures", [])
        if counter:
            ctx.fixture("rx.signal", kind="counter")
        got = []
        try:
            h.start(start)
            h.recv(0.1)
            for i in range(100):
                h.keepalive(ddc0_hz=7.1e6 + (i % 2) * 50e3)
                got += h.recv(0.02)
            if len(rates) >= 2:
                for i in range(10):
                    h.send(PORT_DDC, ddc_specific(rates[(i + 1) % len(rates)]))
                    got += h.recv_alive(0.08)
            else:
                ctx.part(f"the 10 rate changes: fewer than two offered rates ({rates})")
        finally:
            if counter:
                ctx.fixture("rx.signal", kind="off")
            h.stop()
    judge_b11_17(ctx, [d for p, d, _ in got if p == PORT_DDC0], [d for p, d, _ in got if p == PORT_DDC], counter)


@test("T-B11-07")
def t_b11_07(ctx: Ctx):
    """A DDC0 frequency outside rx_range is tuned without refusal (B4.8 rx_range; the row of B5.x on tuning). 40 MHz
    lies outside both ranges (0.5-30 and 50-54 MHz): DDC0 runs (no STREAM_STATUS reason) and streams. On a target that
    does not offer DDC0 (P-RX-2 not set) the DDC0 checks are a part."""
    from .p2 import need_record
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
        rng = [(rec.get(0x14 + 2 * i, 0), rec.get(0x15 + 2 * i, 0)) for i in range(rec.get(0x13, 0))]
        f = 40e6
        ctx.check("40 MHz lies outside every rx_range of the record", not any(lo <= f <= hi for lo, hi in rng), f"{rng}")
        if not ddc0_offered(ctx, h):
            ctx.part(f"DDC0 at 40 MHz running without refusal and streaming: {NO_DDC0}")
            return
        h.send(PORT_DISC, general())
        h.send(PORT_DDC, ddc_specific())
        h.send(PORT_DUC, duc_specific())
        h.send(PORT_HP, high_priority(run=True, ddc0_hz=f))
        h.running = True
        h.hp_kw = dict(ddc0_hz=f)
        got = [d for p, d, _ in h.recv_alive(0.4, PORT_DDC0)]
        v = read(h, STREAM_STATUS)
        ctx.eq("DDC0 at 40 MHz: running, no refusal (STREAM_STATUS DDC0 bit 7, reason 0)",
               None if v is None else (v >> 7 & 1, v & 0x7F), (1, 0))
        ctx.check("and it streams", len(got) > 20, f"{len(got)} DDC0 packets in 0.4 s")
        h.stop()


@test("T-B11-09", whole=True)
def t_b11_09(ctx: Ctx):
    """With the hardware timer disabled and the owner gone, the session stays until a takeover; an ICMP port
    unreachable is logged and does not end it. The timer disabled: General byte 38 bit [0] clear (the watchdog, B5.6).
    The owner gone: its socket closed. The ICMP half (B11.10): where the target offers icmp.unreach, the CH394's report
    of an ICMP port unreachable for the owner's port (GINT UNREACH, UNIP, UNPORT; spec 7c8cb34's relabel: B), then
    icmp_unreach counted, a log line, and the session still there; elsewhere a part. What the real chip does with
    ICMP is T-B11-08's."""
    with Host(ctx.net) as a:
        a.start(wd=False)
        a.recv(0.1)
        port, ip = a.port, ctx.net.hosts[0]["ip"]
        a.running = False  # gone: no stop, the socket closes
    radio_wait(ctx, 1.5)
    if "icmp.unreach" in ctx.endpoint.get("fixtures", []):
        from .mgmt import Mgmt, read_log
        n0 = stats_now(ctx).get("icmp_unreach", 0)
        with Mgmt(ctx.net) as c:
            l0 = max([e[0] for e in read_log(c)], default=-1)
        ctx.fixture("icmp.unreach", port=port, **({"ip": ip} if ip not in ("0.0.0.0", "") else {}))
        radio_wait(ctx, 0.2)
        ctx.eq("an ICMP port unreachable for the owner's port: counted (GET_STATS icmp_unreach +1)",
               stats_now(ctx).get("icmp_unreach", 0) - n0, 1)
        with Mgmt(ctx.net) as c:
            lines = [e[2] for e in read_log(c, l0 + 1)]
        ctx.check("and logged (A1.7)", any("ICMP" in x or "unreachable" in x for x in lines), f"{lines[-3:]}")
        with Host(ctx.net) as b:
            d = b.discover()
            ctx.eq("the ICMP report did not end the session (discovery 0x03, busy)", d[0][4] if d else None, 0x03)
        icmp = True
    else:
        icmp = False
    with Host(ctx.net) as b:
        d = b.discover()
        ctx.eq(f"1.5 s after the owner went (port {port} closed): the session stays (discovery 0x03, busy)",
               d[0][4] if d else None, 0x03)
        n0 = stats_now(ctx).get("takeovers", 0)
        b.start()
        ctx.check("a takeover ends it: B is served (status packets)", status_count(b, 0.3) > 0, "no status packet")
        ctx.eq("GET_STATS takeovers +1", stats_now(ctx).get("takeovers", 0) - n0, 1)
        b.stop()
    if not icmp:
        ctx.part("an ICMP port unreachable logged and not ending the session: the target offers no icmp.unreach (the "
                 "CH394's UNREACH report, B11.10)")


@test("T-B11-12")
def t_b11_12(ctx: Ctx):
    """C&C, DUC I&Q and register packets from outside the radio's subnet start no session, take nothing over and get no
    answer; discovery from there is still answered (B11.15). The outside host: an endpoint host entry with in_subnet
    false (net.outside, format v1.11). B11.15's subnet is the address and netmask of C-1 (A1.6), so it is judged on a
    static address: a radio on a link-local address is first given the static 192.168.73.60/24 by SET_CONFIG (the
    radio followed by net.endpoint, as T-B3-32 does) and is put back into DHCP mode after (a power cycle). The
    link-local case is a part: whether B11.15 holds there is open (B11.15 names no exception; P-NET-3's placeholder
    takes Set IP from any source while link-local, B3.9)."""
    ctx.need("net.outside")
    from .t_linklocal import current_ip, is_link_local
    s = None
    if is_link_local(current_ip(ctx)):
        ctx.need("power.cycle")
        ctx.need("net.endpoint")
        from .t_mgmt import secret_of
        s = secret_of(ctx)
    try:
        if s is not None:
            from .t_setip import base
            if not base(ctx, s):
                return
        outside_case(ctx)
    finally:
        if s is not None:
            from .t_stored import dhcp_back
            dhcp_back(ctx, s)
        ctx.part(LINK_LOCAL_OPEN)


def outside_idx(ctx) -> int:
    hosts = ctx.endpoint.get("hosts") or []
    idx = next((i for i, x in enumerate(hosts) if x.get("in_subnet") is False), None)
    if idx is None:
        raise Skip("net.outside offered, but no host entry with in_subnet false")
    return idx


def mgmt_from(ctx, idx: int, cmd: str):
    """One management request from host entry idx: its reply or None (no retransmission: a dropped request is the
    point here)."""
    from .mgmt import Mgmt
    with Mgmt(ctx.net, idx=idx) as c:
        return c.req(cmd, timeout=0.6)


@test("T-A1-12")
def t_a1_12(ctx: Ctx):
    """Management requests from outside the subnet are not answered, except identification (IDENTIFY); while the radio
    uses a link-local address, requests from any source on the link are answered (A1.10; 0111). The outside host: an
    endpoint host entry with in_subnet false (net.outside). The link-local half where the radio is link-local now; the
    subnet half on a static address (192.168.73.60/24 by SET_CONFIG, as T-B11-12), then back to DHCP (a power cycle)."""
    ctx.need("net.outside")
    from .t_linklocal import current_ip, is_link_local
    idx = outside_idx(ctx)
    s = None
    if is_link_local(current_ip(ctx)):
        r = mgmt_from(ctx, idx, "GET_STATS")
        ctx.eq("link-local: GET_STATS from a source outside any subnet answered (0111)", r["status"] if r else None, 0)
        ctx.need("power.cycle")
        ctx.need("net.endpoint")
        from .t_mgmt import secret_of
        s = secret_of(ctx)
    else:
        ctx.part("requests from any source answered while link-local: the radio has a static or leased address here")
    try:
        if s is not None:
            from .t_setip import base
            if not base(ctx, s):
                return
        for cmd in ("GET_STATS", "GET_CHALLENGE", "READ_LOG"):
            ctx.eq(f"{cmd} from outside the subnet: no reply", mgmt_from(ctx, idx, cmd), None)
        r = mgmt_from(ctx, idx, "IDENTIFY")
        ctx.eq("IDENTIFY from outside the subnet: answered", r["status"] if r else None, 0)
        from .mgmt import Mgmt
        with Mgmt(ctx.net) as c:
            r = c.req("GET_STATS")
        ctx.eq("the same from inside: answered (liveness)", r["status"] if r else None, 0)
    finally:
        if s is not None:
            from .t_stored import dhcp_back
            dhcp_back(ctx, s)


LINK_LOCAL_OPEN = ("the same on a link-local address: open whether B11.15's subnet rule holds while link-local (P-NET-3's "
                   "placeholder: Set IP from any source there, B3.9); judged on a static address only")


def outside_case(ctx):
    hosts = ctx.endpoint.get("hosts") or []
    idx = next((i for i, x in enumerate(hosts) if x.get("in_subnet") is False), None)
    if idx is None:
        raise Skip("net.outside offered, but no host entry with in_subnet false")
    from .p2 import PORT_DUCIQ, regs
    n0 = stats_now(ctx).get("takeovers", 0)
    with Host(ctx.net) as owner, Host(ctx.net, idx=idx) as out:
        owner.start()
        owner.recv(0.1)
        out.send(PORT_DISC, general())
        out.send(PORT_DDC, ddc_specific())
        out.send(PORT_DUC, duc_specific())
        out.send(PORT_HP, high_priority(run=True))
        out.send(PORT_DUCIQ, bytes(1444))
        out.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
        none_for(ctx, out, "no answer to the outside host's C&C, DUC I&Q and register packets (0.4 s of radio time)",
                 0.4)
        owner.keepalive()
        ctx.check("the owner's session goes on (nothing taken over)", status_count(owner, 0.2) > 0, "no status packet")
        ctx.eq("GET_STATS takeovers unchanged", stats_now(ctx).get("takeovers", 0) - n0, 0)
        d = out.discover()
        ctx.check("discovery from outside the subnet is still answered", bool(d), "no reply")
        owner.stop()


VECTOR = [(20, 1), (25, 0), (28, 1), (30, 1), (40, 0), (42, 1), (45, 0), (50, 1), (55, 0), (60, 1)]  # B11.6a


B11_6A_IGNORE_US, B11_6A_ACCEPT_US = 9_000, 11_000  # B11.6a: ignored at 9 ms or less, accepted at 11 ms or more


def b11_13_from_keylog(ctx, hp: list[dict], ev: list[dict]) -> None:
    """T-B11-13 on the emulator (openg7250's go, 27 Dec; gate 451 F1): the vector's packets as they entered port 1027
    (key.log hp, b4 bit 1), judged in us on those arrivals. Each 0->1 edge's distance from the latest earlier packet
    with the bit at 1: at or below 9 ms the edge is ignored, at or above 11 ms accepted (B11.6a), between them free.
    The precondition: 20, 42 accepted and 28, 50 ignored by that rule on arrival (else a bench part, a delivery that
    bunched the vector). What the image shows: a key start (rf.log tr or key 1) after the 20 ms edge's arrival and
    before the 25 ms release's; none from that release to the 60 ms edge's arrival where the 20 ms key reached RF (rf 1)
    before the release; where it did not (its settle first, fw-m4 on 08e38ede), the 42 ms edge's key start within its
    press (42 to 45 ms) and no RF on (rf 1) from the 25 ms release to the 60 ms edge; and for the 60 ms edge, whose
    distance is the free 10 ms on paper, a key start judged only where its measured distance is 11 ms or more (else
    information with the distance in us). Whether 28, 42 and 50 were accepted leaves no trace (the next release
    cancels each before a key): a part."""
    pk = sorted((e.get("t_us", 0), bool(int(e.get("b4") or 0) & 0b10)) for e in hp if e.get("t_us") is not None)
    edges, rels, last1 = [], [], None
    prev = False
    for t, on in pk:
        if on and not prev:
            edges.append((t, None if last1 is None else t - last1))
        elif prev and not on:
            rels.append(t)
        if on:
            last1 = t
        prev = on
    if len(edges) < 5 or len(rels) < 4:
        ctx.part(f"the vector in key.log's hp entries: {len(edges)} edges and {len(rels)} releases (want 5 and 4; "
                 "no key.log answer kept, or a delivery that lost packets)")
        ctx.no_pass = True
        return
    (e20, _), (e28, d28), (e42, d42), (e50, d50), (e60, d60) = edges[:5]
    r25, r40, r45, r55 = rels[:4]
    ok_pre = d28 is not None and d28 <= B11_6A_IGNORE_US and d42 is not None and d42 >= B11_6A_ACCEPT_US \
        and d50 is not None and d50 <= B11_6A_IGNORE_US
    dist = f"28 at {d28} us, 42 at {d42} us, 50 at {d50} us, 60 at {d60} us after the last packet with the bit at 1"
    if not ok_pre:
        ctx.part(f"the vector as delivered into port 1027 does not give the stated edges ({dist}): a bench delivery, "
                 "not judged")
        ctx.no_pass = True
        return
    ctx.check("the vector as delivered into port 1027 (key.log hp): 28 and 50 at 9 ms or less after the last packet "
              "with the bit at 1, 42 at 11 ms or more (B11.6a's precondition on arrival)", True, dist)
    starts = sorted(e["t_us"] for e in ev if e.get("kind") in ("key", "tr") and e.get("value") == 1)
    ctx.check("the 20 ms edge starts its key: a key start (rf.log tr or key 1) after its arrival and before the 25 ms "
              "release's", any(e20 < x < r25 for x in starts), f"edge {e20}, release {r25}, starts {starts[:6]} us")
    rf_on = sorted(e["t_us"] for e in ev if e.get("kind") == "rf" and e.get("value") == 1)
    mid = [x for x in starts if r25 <= x < e60]
    if any(e20 < x < r25 for x in rf_on):
        ctx.check("nothing starts from the 25 ms release to the 60 ms edge (28 and 50 ignored, 42 waiting for RF gone "
                  "until the 45 ms release)", not mid, f"release {r25}, edge 60 at {e60}, starts {mid[:6]} us")
    else:
        # fw-m4 (08e38ede): the 20 ms key never reached RF (its settle first), so the 25 ms release unkeys at once with
        # no RF-gone wait; the 42 ms edge (accepted, B11.6a) keys at once (A3.1a) and the 45 ms release gives it up
        # before RF: its key start expected, and no RF on from the 25 ms release to the 60 ms edge
        ctx.check("the 20 ms key did not reach RF before the 25 ms release (rf.log no rf 1): the 42 ms edge keys at once "
                  "(A3.1a; no RF-gone wait), its key start after its arrival and before the 45 ms release, and no other "
                  "start from the 25 ms release to the 60 ms edge",
                  bool(mid) and all(e42 <= x <= r45 for x in mid),
                  f"release 25 at {r25}, edge 42 at {e42}, release 45 at {r45}, edge 60 at {e60}, starts {mid[:6]} us")
        ctx.check("no RF on from the 25 ms release to the 60 ms edge (rf.log rf 1; 28 and 50 ignored, the 42 ms key "
                  "given up by the 45 ms release before RF)", not any(r25 <= x < e60 for x in rf_on),
                  f"rf 1 at {[x for x in rf_on if r25 <= x < e60][:4]} us")
    keyed60 = any(x >= e60 for x in starts)
    if d60 is not None and d60 >= B11_6A_ACCEPT_US:
        ctx.check("the 60 ms edge keys (its measured distance at or above 11 ms: accepted)", keyed60,
                  f"distance {d60} us, starts after it {[x for x in starts if x >= e60][:3]}")
    elif d60 is not None and d60 <= B11_6A_IGNORE_US:
        ctx.check("the 60 ms edge does not key (its measured distance at or below 9 ms: ignored)", not keyed60,
                  f"distance {d60} us")
    else:
        ctx.check("information (not judged): the 60 ms edge, its measured distance in B11.6a's free band (above 9 "
                  "ms, below 11 ms)", True, f"distance {d60} us; keyed after it: {keyed60}")
    ctx.part("the verdicts on the 28, 42 and 50 ms edges: the next release cancels each before a key, so this runner "
             "shows none of them (the model's rf.log ptt_edge does)")


@test("T-B11-13", whole=True)
def t_b11_13(ctx: Ctx):
    """The test vector of B11.6a, sent unnumbered after an arm confirmed at 0 ms, gives exactly the stated results on
    the reference model; on the radio the 8 ms and 12 ms cases give the stated results (B11.6a). The ten PTT packets go
    in one net.inject call, so their differences are exact: each edge counts from the latest earlier packet with the bit
    at 1 (the first from the arm confirmation, more than 10 ms before). The verdict on each 0->1 edge is rf.log's
    ptt_edge event (the model's; 1 accepted, 0 ignored and not latched); whether an accepted edge then keys is A3.1a's
    and the RF path's (the wait for RF gone after the release before it), not B11.6a's, and is not judged here.
    Stated: edges at 20, 42 and 60 ms accepted (60 - 50 = 10 on the model); 28 and 50 ignored (8 ms); 30 no edge;
    the releases at 25 and 45 unkey."""
    ctx.need("net.inject")
    ctx.need("rf.log")
    from .t_m3_atu import CLASS_SSB, Owner
    with Host(ctx.net) as h:
        if not tx_unlocked(ctx, h):
            raise Skip("needs an arm (TX unlocked)")
        o = Owner(ctx, h)
        o.hp = dict(ddc0_hz=14.2e6, duc0_hz=14.25e6)
        o.setup(CLASS_SSB)  # armed; the confirmation is well over 10 ms before the vector
        o.idle(0.1)
        ctx.fixture("rf.log", action="start")
        from .t_m3_rfpath import rf_offers
        hp_log = not rf_offers(ctx, "ptt_edge") and "key.log" in ctx.endpoint.get("fixtures", [])
        if hp_log:  # the emulator: the vector's arrival on the radio's clock from key.log's hp entries
            ctx.fixture("key.log", action="start")
        base = 200_000  # us after the call
        pkts = [high_priority(run=True, ptt=bool(b), **o.hp) for _, b in VECTOR]
        r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP,
                        at_us=[base + t * 1000 for t, _ in VECTOR], payloads=[p.hex() for p in pkts]) or {}
        t_at = r.get("t_us") or []
        radio_wait(ctx, 0.35)
        h.keepalive(**o.hp)
        ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
        hp = []
        if hp_log:
            from .t_a3_81 import keylog_read
            hp = keylog_read(ctx).get("hp") or []
            ctx.fixture("key.log", action="stop")
        h.stop()
    if hp_log:
        return b11_13_from_keylog(ctx, hp, ev)
    if len(t_at) != len(VECTOR):
        ctx.check("net.inject placed the ten packets", False, f"{r}")
        return
    t0 = t_at[0] - 20_000
    rel = lambda t: round((t - t0) / 1000)
    edges = [(rel(e["t_us"]), e["value"]) for e in ev if e["kind"] == "ptt_edge"]
    if not edges:
        ctx.part("the verdict on each edge: this runner's rf.log has no ptt_edge events (the model's)")
        return
    ctx.eq("the 0->1 edges and their verdicts: 20 accepted, 28 ignored (8 ms), 42 accepted (12 ms), 50 ignored "
           "(8 ms), 60 accepted (10 ms, exact on the model); 30 makes no edge", edges,
           [(20, 1), (28, 0), (42, 1), (50, 0), (60, 1)])
    keys = [rel(e["t_us"]) for e in ev if e["kind"] == "key" and e["value"] == 1]
    offs = [rel(e["t_us"]) for e in ev if e["kind"] == "key" and e["value"] == 0]
    ctx.check("the 20 ms edge keys and the 25 ms release unkeys", keys[:1] == [20] and offs[:1] == [25],
              f"keys {keys}, unkeys {offs}")
    ctx.part("the radio's 8 ms and 12 ms cases: on the radio")
