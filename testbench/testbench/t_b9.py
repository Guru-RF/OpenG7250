"""B9 telemetry: the High Priority status packet's rate and zero bytes, event registers before the next status packet,
absent sensors (T-B9-01, -02, -04, -06; B9.2, B9.4, B9.5, Table B9-1). Times on the emulator from net.log (the radio's
send and arrival times in emulated time), on the model from the host's clock; elsewhere the timing is a part.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, Skip, is_model, test
from .p2 import (ARM_MAGIC, PORT_DDC, PORT_DISC, PORT_REG, TX_ARM, TX_ARM_STATE, TX_STATE, Host, general,
                 need_record, need_token, parse_regs, regs, value, write_status)

PORT_STATUS = PORT_DDC  # High Priority status, radio port 1025 (B9.2)
STATUS_FILL, STATUS_RATES, TELEMETRY = 0xB9, 0xBD, 0x1F

# Table B9-1: bytes 0 always (reserved, unused, no microphone, no speaker, a second ADC absent, user analogue and
# digital inputs) ...
ZERO_BYTES = tuple(range(8, 14)) + tuple(range(16, 22)) + tuple(range(24, 30)) + tuple(range(43, 49)) + \
    (33, 34, 37, 38, 41, 42) + tuple(range(51, 59)) + (59,)
# ... and the fields record status_fill (0xB9) says the firmware does not fill: (status_fill bit, [(byte, mask)])
FILL_FIELDS = ((0, [(4, 0x01)]), (1, [(4, 0x06)]), (2, [(4, 0x10)]), (3, [(5, 0x01)]), (4, [(6, 0xFF), (7, 0xFF)]))
ZERO_BITS = ((4, 0xE8), (5, 0xFE), (30, 0x0A))  # 4 [3], [5]-[7]; 5 bits 1-7 (one ADC); 30 [1], [3]
# record telemetry bit -> the register a present sensor has (Table B8-2 group 3)
SENSOR_REG = {2: 0x0300, 4: 0x0305, 5: 0x0304}
SENSOR_VALID = 0x0307


def sent_us(entries: list[dict], radio_port: int, host_port: int, packets: list[bytes]) -> list[int | None]:
    """net.log send times (us) of the packets the host received from radio_port, matched in order by their 4-byte
    sequence number (t_a2.sends_in_order)."""
    from .t_a2 import sends_in_order
    return sends_in_order(entries, radio_port, host_port, packets)


def keyed_gaps(ctx, label: str, h: Host, got, logged: bool) -> None:
    """B9.4's 1 ms while transmitting, over the status packets of a keyed window (got): on the emulator from every
    status packet net.log shows sent to the host's port between the first and last received one (sends_between), on
    the model from the host's receive times."""
    ts = status_times(ctx, label, h, got, logged)
    if ts is None or len(ts) < 2:
        return
    gaps = [b - a for a, b in zip(ts, ts[1:])]
    span = ts[-1] - ts[0]
    if logged and not is_model(ctx.endpoint):
        from .t_a2 import netlog_read
        sent = sends_between(netlog_read(ctx), h.port, ts[0], ts[-1])
        gaps = [b - a for a, b in zip(sent, sent[1:])] or gaps
        ctx.check(f"{label}: every gap at most 1 ms (every status packet net.log shows sent to the host's port in the "
                  "window, received or not)", max(gaps) <= 0.0011,
                  f"{len(sent)} sent ({len(ts)} received), largest gap {max(gaps) * 1000:.3f} ms")
    else:
        ctx.check(f"{label}: about one per ms (at least 900 per second)", (len(ts) - 1) / span >= 900,
                  f"{len(ts)} in {span:.3f} s (host clock)")


CWX_HOLD_S = 0.3  # under the CWX key-down cap of 1 s (B10.5a)


def cwx_window(ctx, logged: bool) -> None:
    """T-B9-01's second keyed window: class CW keyed by CWX (High Priority byte 5 bits [0] and [1], iambic clear,
    break-in: a straight key held, B10.5a), with no DUC I&Q at all: B10.5's underrun rule applies only while the TX
    source is PTT, so the bench sends nothing to radio port 1029 and the status packets' pace is the radio's alone
    (emu's 736638d5 run: in the PTT window the image dropped half the feed 'buffer full' and 18 of the 43 gaps over
    2 ms ended in such a pile-up). The key held CWX_HOLD_S of radio time, under the 1 s cap; then released."""
    from .t_cw import BREAK_IN, CWX, DOT
    from .t_m3_atu import CLASS_CW, SRC_CWX, Owner, keyed_by
    from .t_atu import tx_state
    label = "keyed (CWX, class CW, no DUC I&Q)"
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        try:
            o.setup(CLASS_CW, cw_opts=BREAK_IN)
        except Skip as e:
            ctx.part(f"{label}: not armed ({e})")
            h.stop()
            return
        try:
            o.set(cwx=CWX | DOT)
            o.idle(0.05)
            if ctx.eq(f"{label}: keyed, source CWX (TX_STATE bit 0, [11:8])", keyed_by(tx_state(h)), (1, SRC_CWX)):
                keyed_gaps(ctx, label, h, h.recv_alive(CWX_HOLD_S, PORT_STATUS), logged)
        finally:
            o.set(cwx=0)
            o.idle(0.06)
            h.stop()


def sends_between(entries: list[dict], host_port: int, t0: float, t1: float) -> list[float]:
    """The send times (s) of every High Priority status packet net.log shows sent to host_port from t0 to t1 (s), the
    ones the host did not receive included: a gap between received packets can be a packet the host's socket dropped
    (1000 per second keyed), not one the radio did not send (emu's 736638d5 run: 'largest gap 3.264 ms')."""
    lo, hi = round(t0 * 1e6), round(t1 * 1e6)
    return sorted(e["t_us"] / 1e6 for e in entries if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_STATUS
                  and str(e.get("peer", "")).endswith(f":{host_port}") and lo <= e["t_us"] <= hi)


def clock(ctx):
    """(net.log on, the host's clock is the radio's): one of them is needed for any timing here."""
    from .t_a2 import netlog_start, same_clock
    return netlog_start(ctx), same_clock(ctx)


def status_times(ctx, label, h: Host, got, logged) -> list[float] | None:
    """The send times (s) of the status packets in got (recv tuples): net.log on the emulator, the receive times on the
    model; None with a part where neither is the radio's."""
    from .t_a2 import netlog_read, same_clock
    pk = [(t, d) for p, d, t in got if p == PORT_STATUS]
    if logged:
        us = sent_us(netlog_read(ctx), PORT_STATUS, h.port, [d for _, d in pk])
        if None in us:
            ctx.part(f"{label}: {us.count(None)} of {len(us)} status packets not in net.log")
            ctx.no_pass = True
            return None
        return [u / 1e6 for u in us]
    if same_clock(ctx):
        return [t for t, _ in pk]
    ctx.part(f"{label}: no net.log and the host clock is not the radio's")
    ctx.no_pass = True
    return None


STAMP_US = 1  # net.log stamps are whole us
STAMP_TICKS = 2  # a gap between two stamps: off by up to one tick at each end (count of fw 866f0f1d: 51.002 ms)


def unkeyed_limit_us(logged: bool, model: bool) -> int:
    """T-B9-01's unkeyed bound: 50 ms + 1 ms on the radio's clock (net.log) plus two stamp ticks, one at each end of
    a gap (counts of 3f4508ed and 866f0f1d: 51.001 and 51.002 ms); 50 ms + 10 ms on the host's (a scheduler)."""
    return 50_000 + (1_000 + STAMP_TICKS * STAMP_US if logged and not model else 10_000)


def gaps_us(ts: list[float]) -> list[int]:
    """The gaps between send times (s) in whole microseconds, so a bound in us compares exactly."""
    return [round((b - a) * 1e6) for a, b in zip(ts, ts[1:])]


def zero_faults(pk: bytes, fill: int) -> list[str]:
    """The Table B9-1 bytes and bits of one status packet that must be 0 and are not; bytes 39-40 above 32767."""
    bad = [f"byte {i} = {pk[i]:#04x}" for i in ZERO_BYTES if pk[i]]
    bad += [f"byte {i} & {m:#04x} = {pk[i] & m:#04x}" for i, m in ZERO_BITS if pk[i] & m]
    for bit, fields in FILL_FIELDS:
        if not fill >> bit & 1:
            bad += [f"byte {i} & {m:#04x} = {pk[i] & m:#04x} (status_fill bit {bit} = 0)" for i, m in fields if pk[i] & m]
    if int.from_bytes(pk[39:41], "big") > 32767:
        bad.append(f"bytes 39-40 = {int.from_bytes(pk[39:41], 'big')} > 32767")
    return bad


@test("T-B9-01", whole=True)
def t_b9_01(ctx: Ctx):
    """High Priority status arrives every 50 ms, every 1 ms while transmitting, and immediately (at most one per ms)
    on an input change (B9.4; record status_rates). Unkeyed: 1 s of status packets, every gap at most 50 ms (+1 ms on
    the radio's clock and two 1 us stamp ticks, +10 ms on the host's) and about 20 per second. Keyed (TX unlocked): 0.3 s at most 1 ms apart
    (+0.1 ms on the radio's clock; on the host's the count). An input change: none in v1.0 (bytes 4 [0]-[2] are 0,
    byte 5 is not read): a part."""
    from .t_emu_a3 import arm, up
    logged, model = clock(ctx)
    if not logged and not model:
        raise Skip("needs net.log (the radio's send times) or the model (the host's clock is its own)")
    from .t_emu_a3 import tx_path
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)  # before the session: on the emulator tb's simulated set written first
        pairs = up(h, mode_class=1)
        rec = need_record(ctx, h)
        rates = rec.get(STATUS_RATES, 0)
        ctx.eq("record status_rates: 50 ms unkeyed, 1 ms keyed", (rates >> 16, rates & 0xFFFF), (50, 1))
        got = h.recv_alive(1.0, PORT_STATUS)
        ts = status_times(ctx, "unkeyed", h, got, logged)
        if ts is not None:
            # in whole microseconds: "at most 51 ms" includes 51.000 ms exactly (seconds as floats put 0.051 a hair over
            # 0.051; count of fw 9b9011f: 'largest gap 51.00 ms')
            gaps = gaps_us(ts)
            limit = unkeyed_limit_us(logged, is_model(ctx.endpoint))
            ctx.check(f"unkeyed: every gap at most {limit / 1000:g} ms (50 ms + {(limit - 50_000) / 1000:g})",
                      bool(gaps) and max(gaps) <= limit,
                      f"{len(ts)} packets, largest gap {max(gaps, default=0) / 1000:.3f} ms")
            span = ts[-1] - ts[0] if len(ts) > 1 else 0
            ctx.check("unkeyed: about one per 50 ms (16 to 22 per second)", span > 0.5 and 16 <= (len(ts) - 1) / span <= 22,
                      f"{len(ts)} in {span:.3f} s")
        if unlocked:
            st = arm(ctx, h, pairs)
            if ctx.check("armed (TX unlocked)", st is not None and st[0] == 1, f"{st}"):
                h.keepalive(**dict(h.hp_kw, ptt=True))
                h.recv(0.05)
                keyed = value(h.write([(TX_STATE, 0)]), TX_STATE)
                if ctx.check("keyed by PTT", keyed is not None and keyed & 1 == 1, f"TX_STATE {keyed}"):
                    keyed_gaps(ctx, "keyed (PTT, the bench's DUC I&Q feed on radio port 1029)", h,
                               h.recv_alive(0.3, PORT_STATUS), logged)
                h.keepalive(**dict(h.hp_kw, ptt=False))
                h.recv(0.05)
        else:
            ctx.part("every 1 ms while transmitting: needs a key, TX locked here (record tx bit 4 = 0)")
        h.stop()
    if unlocked:
        cwx_window(ctx, logged)
    input_change_case(ctx, rec.get(STATUS_FILL, 0))


def input_change_case(ctx, fill: int):
    """T-B9-01's input-change case (spec 41144da8): the input bits are bytes 4 and 5 (B9.4); in v1.0 byte 4 [0]-[2]
    stay 0 (judged in T-A3-58), so the case runs on byte 4 [4] (PLL locked) and byte 5 [0] (ADC0 overload) where record
    status_fill bits 2 and 3 say the build fills them. With neither filled it does not apply (a note: the row is judged
    on the rates alone); with one filled, a change of it needs a fixture none offers yet (a part naming the bits)."""
    filled = [name for bit, name in ((2, "byte 4 [4] (PLL locked)"), (3, "byte 5 [0] (ADC0 overload)")) if fill >> bit & 1]
    if not filled:
        ctx.notes.append("immediately on an input change: does not apply here (record status_fill bits 2 and 3 clear: "
                         "byte 4 [4] and byte 5 [0] not filled; byte 4 [0]-[2] stay 0 in v1.0, T-A3-58; spec 41144da8)")
        return
    ctx.part("immediately on an input change of " + " and ".join(filled) + " (filled: record status_fill): no fixture "
             "changes it yet")


@test("T-B9-02")
def t_b9_02(ctx: Ctx):
    """Bytes listed as 0 in Table B9-1 are zero, as are the fields record status_fill says are not filled; bytes
    39-40 never exceed 32767 (B9.2). Over 1 s of status packets."""
    with Host(ctx.net) as h:
        h.start()
        fill = need_record(ctx, h).get(STATUS_FILL, 0)
        got = [d for p, d, _ in h.recv_alive(1.0, PORT_STATUS) if p == PORT_STATUS]
        ctx.check("status packets (60 bytes)", len(got) >= 10 and all(len(d) >= 60 for d in got),
                  f"{len(got)} packets, lengths {sorted({len(d) for d in got})}")
        bad = [(int.from_bytes(d[:4], "big"), f) for d in got if len(d) >= 60 for f in zero_faults(d, fill)]
        ctx.check(f"every byte Table B9-1 lists as 0 is 0 (status_fill {fill:#x}); bytes 39-40 at most 32767",
                  not bad, f"{len(bad)} faults, first (seq, what): {bad[:4]}")
        h.stop()


@test("T-B9-04", whole=True)
def t_b9_04(ctx: Ctx):
    """Event registers arrive before or with the next status packet after a change (B9.5, B9.4). Where a plain packet
    changes one: TX_STATE (PA enable set, bit 4; Table B8-2 "on every change (event)") and TX_ARM_STATE (an arm
    without a mode class). On the emulator from net.log (the push sent no later than the first status packet sent
    after the cause's arrival); on the model from the order the host received them. The fault, limit and sensor event
    registers need a fault or a sensor fixture: a part."""
    from .t_a2 import netlog_read
    logged, model = clock(ctx)
    if not logged and not model:
        raise Skip("needs net.log (the radio's times) or the model (the host's clock is its own)")

    def case(h, label, cause_port, send, reg, pred):
        t_send = time.monotonic()
        send()
        got = h.recv(0.2)
        push = next((d for p, d, _ in got if p == PORT_REG and (v := value(parse_regs(d), reg)) is not None and pred(v)),
                    None)
        if not ctx.check(f"{label}: pushed", push is not None, f"{len(got)} packets"):
            return
        if logged:
            ent = netlog_read(ctx)
            p_us = sent_us(ent, PORT_REG, h.port, [push])[0]
            arr = [e["t_us"] for e in ent if e.get("dir") == "to_radio" and e.get("radio_port") == cause_port
                   and str(e.get("peer", "")).endswith(f":{h.port}") and p_us is not None and e["t_us"] <= p_us]
            nxt = [e["t_us"] for e in ent if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_STATUS
                   and str(e.get("peer", "")).endswith(f":{h.port}") and arr and e["t_us"] >= max(arr)]
            ctx.check(f"{label}: sent no later than the next status packet (net.log)",
                      p_us is not None and bool(nxt) and p_us <= min(nxt),
                      f"push {p_us}, next status {min(nxt) if nxt else None} us")
        else:
            # a status packet the radio sent before the change can still arrive after the host's send: the ones
            # received within 2 ms of it are taken as sent before (loopback); none later may come before the push
            t_push = next(t for p, d, t in got if d is push)
            early = [round((t - t_send) * 1000, 2) for p, d, t in got if p == PORT_STATUS and t < t_push]
            ctx.check(f"{label}: received no later than the next status packet (host clock: none received more than "
                      f"2 ms after the send came before it)", all(ms <= 2 for ms in early),
                      f"status packets before the push at {early} ms after the send")

    with Host(ctx.net) as h:
        h.start()
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        case(h, "TX_STATE (PA enable set)", PORT_DISC, lambda: h.send(PORT_DISC, general(pa=True)), TX_STATE,
             lambda v: v >> 4 & 1 == 0)
        case(h, "TX_ARM_STATE (an arm without a mode class)", PORT_REG,
             lambda: h.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)])), TX_ARM_STATE, lambda v: v >> 8 & 0xFF == 9)
        h.stop()
    ctx.part("SAFETY_STATE, FAULT_*, TRIP_COUNT, LIMIT_*, SENSOR_VALID, FRONTEND_STATE, ATU_STATE, ANT_STATE: a fault, "
             "limit, sensor or ATU change needs a fixture")


@test("T-B9-06")
def t_b9_06(ctx: Ctx):
    """An absent sensor is flagged absent in the record and has no register (B9.5, Table B8-2 group 3): for each
    record telemetry bit 0 with a register of its own (bit 4 supply current, 0x0305; bit 5 PA current, 0x0304; bit 2
    PA temperature, 0x0300), a write to it gets UNKNOWN_ADDRESS, not READ_ONLY; SENSOR_VALID's bit stays 0; and a
    present one's register answers READ_ONLY. Where every such sensor is present, the absent half is a part."""
    with Host(ctx.net) as h:
        h.start()
        tel = need_record(ctx, h).get(TELEMETRY, 0)
        absent = [b for b in SENSOR_REG if not tel >> b & 1]
        present = [b for b in SENSOR_REG if tel >> b & 1]
        for b in absent:
            ws = [r for a, _, r in write_status(h.write([(SENSOR_REG[b], 0)])) if a == SENSOR_REG[b]]
            ctx.eq(f"telemetry bit {b} = 0: register {SENSOR_REG[b]:#06x} absent (UNKNOWN_ADDRESS)", ws, ["UNKNOWN_ADDRESS"])
        for b in present:
            ws = [r for a, _, r in write_status(h.write([(SENSOR_REG[b], 0)])) if a == SENSOR_REG[b]]
            ctx.eq(f"telemetry bit {b} = 1: register {SENSOR_REG[b]:#06x} present (READ_ONLY)", ws, ["READ_ONLY"])
        if absent:
            sv = value(h.write([(SENSOR_VALID, 0)]), SENSOR_VALID)
            ctx.check("SENSOR_VALID: no absent sensor's bit set", sv is not None and all(not sv >> b & 1 for b in absent),
                      f"SENSOR_VALID {sv}, absent bits {absent}")
            snap = [a for _, d, _ in h.recv_alive(1.2, PORT_REG) for a, _ in parse_regs(d)]
            ctx.check("no absent sensor's register in 1.2 s of pushes and snapshots",
                      not any(SENSOR_REG[b] in snap for b in absent), f"{len(snap)} pairs")
        else:
            ctx.part(f"an absent sensor: every sensor with a register is present here (telemetry {tel:#x})")
        h.stop()
