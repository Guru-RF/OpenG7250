"""B9 telemetry: the High Priority status packet's rate and zero bytes, event registers before the next status packet,
absent sensors (T-B9-01, -02, -04, -06; B9.2, B9.4, B9.5, Table B9-1). Times on the emulator from net.log (the radio's
send and arrival times in emulated time), on the model from the host's clock; elsewhere the timing is a part.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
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


# B9.4's tolerance (0139, accepted; spec f510a8d3), on the wire at the radio's port: (period us, gaps per mean window,
# mean tolerance, cap per gap us)
KEYED = (1_000, 100, 0.01, 2_000)
UNKEYED = (50_000, 20, 0.02, 55_000)
FIRST_AFTER_KEY_US = 2_000  # the first status packet after the key within 2 ms of it
KEYED_DUC = (2_000, 100, 0.01, 3_000)  # 0152 (b1): keyed beside a DUC stream, every 2 ms; 100 gaps 200 ms +- 1 %, each <= 3 ms
FIRST_AFTER_KEY_DUC_US = 3_000  # and the first status packet after the key within 3 ms of it
HOST_SLACK_US = 10_000  # the model's host clock: a scheduler's delay at each receive (no net.log there)


def judge_periodic(gaps: list[int], rule: tuple, slack_us: int = 0,
                   excused=()) -> tuple[bool, str, bool | None, str]:
    """0139 (1) and (2), and 0140's items 1 to 3, over consecutive periodic gaps (us): (every gap at most the cap,
    detail, every window of n consecutive gaps summing to n periods within the tolerance (None: fewer than n gaps),
    detail). slack_us: the clock's own uncertainty, added to the cap and to each window's bound (net.log's whole-us
    stamps, two ticks; the model's host clock, HOST_SLACK_US). excused: indices of gaps that span a counted loss
    (0140 item 4: a drop under B11.7, or a packet the host's socket lost that net.log shows sent): not judged
    against the cap, and no window holding one judged for the mean."""
    period, n, tol, cap = rule
    ex = set(excused)
    judged = [g for i, g in enumerate(gaps) if i not in ex]
    big = max(judged, default=0)
    cap_ok = bool(judged) and big <= cap + slack_us
    over = sum(g > period for g in judged)
    cap_d = f"{len(gaps)} gaps, largest {big / 1000:.3f} ms, {over} over the {period / 1000:g} ms period" \
        + (f"; {len(ex)} spanning a counted loss, not judged" if ex else "")
    if len(gaps) < n:
        return cap_ok, cap_d, None, f"{len(gaps)} gaps, fewer than {n}"
    sums = [sum(gaps[i:i + n]) for i in range(len(gaps) - n + 1) if not ex & set(range(i, i + n))]
    if not sums:
        return cap_ok, cap_d, None, f"no window of {n} gaps without a counted loss ({len(gaps)} gaps, {len(ex)} losses)"
    lo, hi = min(sums), max(sums)
    bound = round(n * period * tol) + slack_us
    mean_ok = n * period - bound <= lo and hi <= n * period + bound
    return cap_ok, cap_d, mean_ok, (f"{len(sums)} windows of {n} gaps: sums {lo / 1000:.3f} to {hi / 1000:.3f} ms "
                                    f"(want {n * period / 1000:g} ms +- {bound / 1000:g})")


def judge_rates(ctx, label: str, gaps: list[int], rule: tuple, slack_us: int, excused=(),
                cite: tuple[str, str] = ("B9.4, 0139 (2)", "B9.4, 0139 (1)"), short_ok: bool = False) -> None:
    """cite: where the cap and the mean come from, for the labels. short_ok: a window too short by its nature for n
    gaps (a stream change's window, bounded by the underrun unkey: spec 347b464f) notes the mean unjudged, no part."""
    period, n, tol, cap = rule
    cap_ok, cap_d, mean_ok, mean_d = judge_periodic(gaps, rule, slack_us, excused)
    ctx.check(f"{label}: every gap at most {cap / 1000:g} ms ({cite[0]}"
              + (f"; + {slack_us / 1000:g} ms for the host clock" if slack_us >= 1000 else "") + ")", cap_ok, cap_d)
    if mean_ok is None and short_ok:
        ctx.notes.append(f"{label}: the mean over {n} gaps does not apply ({mean_d}; the window is bounded by the "
                         "change and the unkey); every gap judged")
    elif mean_ok is None:
        ctx.part(f"{label}: the mean over {n} consecutive gaps ({cite[1]}) not judged: {mean_d}")
        ctx.no_pass = True
    else:
        ctx.check(f"{label}: any {n} consecutive gaps sum to {n * period / 1000:g} ms +- {tol * 100:g} % ({cite[1]})",
                  mean_ok, mean_d)


class KeyMark:
    """The key's time for 0139 (3) and 0140 item 1, from rf.log started before the key (the emulator and the model;
    hw.trace's clock, as net.log's, on the emulator): the key event itself (value 1, the image's latch of the key), as
    0139 and 0140 say "of the key"; never a later RF enable (emu: rf 1 only while RF is commanded, about 20 ms after
    the key; openg7250, 14 Dec). On the model the
    receive times are on the radio clock already (Host.radio_clock, hw.observe); only without one is the host's
    clock mapped to the model's by one hw.observe reading. None where rf.log is not offered."""

    def __init__(self, ctx):
        import time
        self.ctx, self.on, self.off_s = ctx, "rf.log" in ctx.endpoint.get("fixtures", []), None
        if not self.on:
            return
        ctx.fixture("rf.log", action="start")
        if is_model(ctx.endpoint) and "hw.observe" in ctx.endpoint.get("fixtures", []):
            t_h = time.monotonic()
            t_m = int((ctx.fixture("hw.observe") or {}).get("t_us", 0))
            self.off_s = t_h - t_m / 1e6

    def key_us(self) -> int | None:
        if not self.on:
            return None
        ev = (self.ctx.fixture("rf.log", action="read") or {}).get("events") or []
        return next((e["t_us"] for e in ev if e.get("kind") == "key" and e.get("value") == 1), None)

    def key_s(self, logged: bool) -> float | None:
        """The key on the clock of the status times: net.log's (s) on the emulator, the host's on the model."""
        k = self.key_us()
        if k is None:
            return None
        if (logged and not is_model(self.ctx.endpoint)) or Host.radio_clock:
            return k / 1e6
        return None if self.off_s is None else k / 1e6 + self.off_s


def keyed_gaps(ctx, label: str, h: Host, got, logged: bool, mark: KeyMark | None = None, early=(),
               beside: bool = False) -> None:
    """B9.4 while transmitting, with 0139's tolerance, over a keyed window (got; early: the status packets received
    from the key's request to the window's start): the first status packet after the key within 2 ms of it (mark),
    then every gap at most 2 ms and any 100 consecutive gaps summing to 100 ms +- 1 %. On the emulator every status
    packet net.log shows sent to the host's port from the key to the window's end, received or not (sends_between);
    on the model the receive times of the window alone (HOST_SLACK_US added): between early and got the bench's
    TX_STATE read takes the status packets that arrive meanwhile, a hole in the host's list that is not the radio's.
    beside (0152 (b1)): keyed beside a DUC stream (the owner's DUC I&Q feeding the DUC), the 2 ms rules: the first
    packet within 3 ms of the key, every gap at most 3 ms, any 100 gaps 200 ms +- 1 % (KEYED_DUC)."""
    rule, first_us = (KEYED_DUC, FIRST_AFTER_KEY_DUC_US) if beside else (KEYED, FIRST_AFTER_KEY_US)
    early = [g for g in early if g[0] == PORT_STATUS]
    ts = status_times(ctx, label, h, early + list(got), logged)
    if ts is None or len(ts) < 2:
        return
    emu = logged and not is_model(ctx.endpoint)
    key = mark.key_s(logged) if mark is not None else None
    slack = STAMP_TICKS * STAMP_US if emu else HOST_SLACK_US
    if emu:
        from .t_a2 import netlog_read
        ts = sends_between(netlog_read(ctx), h.port, key if key is not None else ts[0], ts[-1]) or ts
    if key is None:
        ctx.part(f"{label}: the first status packet within 2 ms of the key (0139 (3)) not judged: no rf.log key time")
        ctx.no_pass = True
        first = None
    else:
        first = next((t for t in ts if t >= key), None)
        d = None if first is None else round((first - key) * 1e6)
        ctx.check(f"{label}: the first status packet after the key within {first_us / 1000:g} ms of it "
                  f"(B9.4, 0139 (3){', 0152 (b1)' if beside else ''}; the key: rf.log's key event)",
                  d is not None and d <= first_us + slack,
                  ("none after the key" if d is None else f"{d / 1000:.3f} ms")
                  + f"; key at {key:.6f} s, status times {ts[0]:.6f} to {ts[-1]:.6f} s ({len(ts)})")
    if emu:
        win = [t for t in ts if first is None or t >= first]
    else:
        win = ts[len(early):]
        win = [t for t in win if first is None or t >= first]
    judge_rates(ctx, label, gaps_us(win), rule, slack)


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
            mark = KeyMark(ctx)
            o.set(cwx=CWX | DOT)
            first = h.recv(0.05, PORT_STATUS)
            if ctx.eq(f"{label}: keyed, source CWX (TX_STATE bit 0, [11:8])", keyed_by(tx_state(h)), (1, SRC_CWX)):
                keyed_gaps(ctx, label, h, h.recv_alive(CWX_HOLD_S, PORT_STATUS), logged, mark, first)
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


UNKEYED_S = 1.2  # 21 packets and more at 50 ms: one window of 20 gaps at least (0139 (1))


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
    on an input change (B9.4; record status_rates), judged by B9.4's tolerance (0139, spec f510a8d3) on the radio's
    clock (net.log; two 1 us stamp ticks) or the model's host clock (+ HOST_SLACK_US): unkeyed UNKEYED_S of status
    packets, every gap at most 55 ms and any 20 consecutive gaps summing to 1 s +- 2 %; keyed (TX unlocked; by PTT,
    then by CWX without DUC I&Q) the first packet after the key within 2 ms of it (rf.log's key time), then every gap
    at most 2 ms and any 100 consecutive gaps summing to 100 ms +- 1 %; keyed by PTT beside a DUC stream (the bench's
    DUC I&Q feed) the 2 ms rules of 0152 (b1): the first within 3 ms, every gap at most 3 ms, 100 gaps 200 ms +- 1 %.
    No window spans a key or an unkey. The DUC stream ended and started while keyed by PTT inside B10.5's underrun bound (spec 347b464f): stream_end_case, stream_start_case. An
    input change: input_change_case (status_fill)."""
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
        got = h.recv_alive(UNKEYED_S, PORT_STATUS)
        ts = status_times(ctx, "unkeyed", h, got, logged)
        if ts is not None:
            emu = logged and not is_model(ctx.endpoint)
            if emu and len(ts) > 1:
                from .t_a2 import netlog_read
                ts = sends_between(netlog_read(ctx), h.port, ts[0], ts[-1]) or ts
            # whole microseconds, so a bound compares exactly (count of fw 9b9011f: 'largest gap 51.00 ms')
            judge_rates(ctx, "unkeyed", gaps_us(ts), UNKEYED, STAMP_TICKS * STAMP_US if emu else HOST_SLACK_US)
        if unlocked:
            st = arm(ctx, h, pairs)
            if ctx.check("armed (TX unlocked)", st is not None and st[0] == 1, f"{st}"):
                mark = KeyMark(ctx)
                h.keepalive(**dict(h.hp_kw, ptt=True))
                first = h.recv(0.05, PORT_STATUS)
                keyed = value(h.write([(TX_STATE, 0)]), TX_STATE)
                if ctx.check("keyed by PTT", keyed is not None and keyed & 1 == 1, f"TX_STATE {keyed}"):
                    keyed_gaps(ctx, "keyed (PTT) beside a DUC stream (the bench's DUC I&Q feed on radio port 1029): "
                               "every 2 ms (0152 (b1))", h, h.recv_alive(0.3, PORT_STATUS), logged, mark, first,
                               beside=True)
                    stream_end_case(ctx, h, logged)
                h.keepalive(**dict(h.hp_kw, ptt=False))
                h.recv(0.05)
                stream_start_case(ctx, h, logged)
        else:
            ctx.part("every 1 ms while transmitting: needs a key, TX locked here (record tx bit 4 = 0)")
        h.stop()
    if unlocked:
        cwx_window(ctx, logged)
    input_change_case(ctx, rec.get(STATUS_FILL, 0))


STREAM_END_US = 25_000  # B2.3 "Beside a DUC stream" item 2: the stream ends 25 ms after the last DUC packet's arrival
CHANGE_CAP_US = 3_000  # 0152 (b1): the status gap across a stream's start or end while keyed at most 3 ms
AFTER_END_US = 4_000  # the 1 ms rules judged from 4 ms after the end (spec 347b464f: until the unkey)
START_AFTER_KEY_S = 0.010  # the stream started this long (host time) after rf.log shows the key: inside the
#                            underrun time (at least t_rf_off + t_settle + t_step + 1.25 ms, B10.5; about 52 ms)


def duc_arrivals(ctx, h, t0: float, t1: float) -> list[float]:
    """The DUC I&Q packets' arrival times (s) from the host at the radio's port 1029 (net.log), t0 to t1."""
    from .t_a2 import netlog_read
    lo, hi = round(t0 * 1e6), round(t1 * 1e6)
    return sorted(e["t_us"] / 1e6 for e in netlog_read(ctx) if e.get("dir") == "to_radio" and e.get("radio_port") == 1029
                  and str(e.get("peer", "")).endswith(f":{h.port}") and lo <= e["t_us"] <= hi)


def rf_unkey_after(ctx, t_s: float) -> float | None:
    """rf.log's first unkey (key 0) at or after t_s (s), on the clock of the status times."""
    ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
    return next((e["t_us"] / 1e6 for e in ev if e.get("kind") == "key" and e.get("value") == 0
                 and e["t_us"] / 1e6 >= t_s), None)


def gap_across(ts: list[float], t: float) -> int | None:
    """The status gap (us) that spans t: from the last packet at or before t to the first after it."""
    before = [x for x in ts if x <= t]
    after = [x for x in ts if x > t]
    return None if not before or not after else round((after[0] - before[-1]) * 1e6)


def change_times_ok(ctx, label: str, h, logged: bool) -> tuple[bool, int, bool]:
    """(the stream case runs here, the slack, emu): needs rf.log for the unkey and net.log or the model's clock."""
    emu = logged and not is_model(ctx.endpoint)
    if "rf.log" not in ctx.endpoint.get("fixtures", []) or "hw.observe" not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: needs rf.log (the key and unkey) and hw.observe (the radio's clock)")
        ctx.no_pass = True
        return False, 0, emu
    return True, STAMP_TICKS * STAMP_US if emu else HOST_SLACK_US, emu


def stream_end_case(ctx, h, logged: bool) -> None:
    """T-B9-01, the DUC stream ended while keyed by PTT (0152 (b1); spec 347b464f): the host's feed stops with PTT
    held. The end: 25 ms after the last DUC packet's arrival (net.log on the emulator; the model's clock at the host's
    stop). Judged: the status gap across the end at most 3 ms; from 4 ms after the end until the unkey (rf.log key 0:
    B10.5's underrun unkey, no earlier than the underrun time after the DUC FIFO runs empty) the 1 ms rules (every gap
    at most 2 ms; the mean over 100 gaps where 100 fit). No unkey within the read: judged to the read's end."""
    from .t_0142 import radio_us
    label = "keyed (PTT), the DUC stream ended"
    run, slack, emu = change_times_ok(ctx, label, h, logged)
    if not run:
        return
    t_mark = radio_us(ctx) / 1e6
    got = list(h.recv_alive(0.02, PORT_STATUS))
    t_stop = radio_us(ctx) / 1e6
    feed_was = h.feed_iq
    h.mute()  # the feed stops; the keepalives keep PTT
    got += h.recv_alive(0.3, PORT_STATUS)
    h.feed_iq = feed_was
    ts = status_times(ctx, label, h, got, logged)
    if ts is None or len(ts) < 3:
        return
    if emu:
        from .t_a2 import netlog_read
        duc = duc_arrivals(ctx, h, t_mark, ts[-1])
        ts = sends_between(netlog_read(ctx), h.port, ts[0], ts[-1]) or ts
        if not duc:
            ctx.part(f"{label}: no DUC packet in net.log before the stop")
            ctx.no_pass = True
            return
        last = duc[-1]
    else:
        last = t_stop
    end = last + STREAM_END_US / 1e6
    unkey = rf_unkey_after(ctx, last)
    g = gap_across(ts, end)
    ctx.check(f"{label}: the status gap across the end (25 ms after the last DUC packet, B2.3 item 2) at most "
              f"{CHANGE_CAP_US / 1000:g} ms (0152 (b1))", g is not None and g <= CHANGE_CAP_US + slack,
              f"{'none' if g is None else f'{g / 1000:.3f} ms'}; last DUC packet {last:.6f} s, end {end:.6f} s, "
              f"unkey {'none in the read' if unkey is None else f'{unkey:.6f} s'}")
    stop = unkey if unkey is not None else ts[-1]
    w0 = end + AFTER_END_US / 1e6
    length_ms = (stop - w0) * 1000
    win = [x for x in ts if w0 <= x <= stop]
    # gate 474 N1: 'still keyed after the end' rests on the underrun time in force; the window must have a length
    if length_ms <= 0 or len(win) < 2:
        ctx.part(f"{label}: the window from 4 ms after the end to the unkey is empty ({length_ms:.1f} ms, {len(win)} "
                 f"status packets; unkey {'none' if unkey is None else f'{(unkey - end) * 1000:.1f} ms after the end'}): "
                 "the underrun time in force unkeyed before it (small t_rf_off + t_settle); not judged")
        ctx.no_pass = True
        return
    judge_rates(ctx, f"{label}: the window from 4 ms after the end to the "
                f"{'unkey' if unkey is not None else 'read end (no unkey seen)'}, {length_ms:.1f} ms long, no DUC "
                "stream: every 1 ms (spec 347b464f)", gaps_us(win), KEYED, slack, short_ok=True)


def stream_start_case(ctx, h, logged: bool) -> None:
    """T-B9-01, the DUC stream started while keyed by PTT (0152 (b1); spec 347b464f): PTT keyed with the host's feed
    off (no stream), the feed started START_AFTER_KEY_S after rf.log shows the key, inside the underrun time. The start: the first DUC
    packet's arrival (net.log on the emulator; the model's clock at the host's start). Judged: the first status within
    2 ms of the key and the 1 ms rules from it to the start (no stream yet), and the gap across the start at most 3 ms.
    A start after the unkey (a slow host) is a part, not judged."""
    import time as _t
    from .t_0142 import radio_us
    label = "keyed (PTT), the DUC stream started"
    run, slack, emu = change_times_ok(ctx, label, h, logged)
    if not run:
        return
    mark = KeyMark(ctx)
    feed_was, ask_was = h.feed_iq, h.ask_iq
    h.feed_iq = h.ask_iq = False  # PTT keyed with no stream
    t0 = radio_us(ctx) / 1e6
    h.keepalive(**dict(h.hp_kw, ptt=True))
    w0 = _t.monotonic()
    while mark.key_us() is None and _t.monotonic() - w0 < 0.5:  # the stream starts after the key, not before it
        _t.sleep(0.002)
    _t.sleep(START_AFTER_KEY_S)
    t_start = radio_us(ctx) / 1e6
    h.feed_iq, h.ask_iq = feed_was, ask_was
    h._start_feed()
    got = list(h.recv_alive(0.15, PORT_STATUS))
    h.keepalive(**dict(h.hp_kw, ptt=False))
    h.recv(0.05)
    key = mark.key_s(logged)
    ts = status_times(ctx, label, h, got, logged)
    if ts is None or len(ts) < 3 or key is None:
        if key is None:
            ctx.part(f"{label}: no rf.log key")
            ctx.no_pass = True
        return
    if emu:
        from .t_a2 import netlog_read
        ts = sends_between(netlog_read(ctx), h.port, key, ts[-1]) or ts
        duc = duc_arrivals(ctx, h, t0, ts[-1])
        if not duc:
            ctx.part(f"{label}: no DUC packet in net.log after the key")
            ctx.no_pass = True
            return
        start = duc[0]
    else:
        start = t_start
    unkey = rf_unkey_after(ctx, key)
    if start <= key:
        ctx.part(f"{label}: the stream started before the key ({(key - start) * 1000:.1f} ms): not judged")
        ctx.no_pass = True
        return
    if unkey is not None and unkey <= start:
        ctx.part(f"{label}: the stream started {(start - key) * 1000:.1f} ms after the key, after the underrun unkey "
                 f"({(unkey - key) * 1000:.1f} ms): a slow run, not judged")
        ctx.no_pass = True
        return
    first = next((x for x in ts if x >= key), None)
    d = None if first is None else round((first - key) * 1e6)
    ctx.check(f"{label}: the first status packet after the key (no stream yet) within {FIRST_AFTER_KEY_US / 1000:g} ms "
              "(B9.4, 0139 (3))", d is not None and d <= FIRST_AFTER_KEY_US + slack,
              "none after the key" if d is None else f"{d / 1000:.3f} ms")
    win = [x for x in ts if first is not None and first <= x <= start]
    if len(win) >= 2:
        judge_rates(ctx, f"{label}: from the key to the start ({(start - key) * 1000:.1f} ms), no stream: every 1 ms",
                    gaps_us(win), KEYED, slack, short_ok=True)
    g = gap_across(ts, start)
    ctx.check(f"{label}: the status gap across the start (the first DUC packet) at most {CHANGE_CAP_US / 1000:g} ms "
              "(0152 (b1))", g is not None and g <= CHANGE_CAP_US + slack,
              f"{'none' if g is None else f'{g / 1000:.3f} ms'}; key {key:.6f} s, start {start:.6f} s")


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

    unlocked = False
    if "sensor.set" in ctx.endpoint.get("fixtures", []):
        from .t_emu_a3 import tx_path
        with Host(ctx.net) as h:  # before the session (as T-B8-01): on the emulator tb's simulated set written first
            unlocked = bool(tx_path(ctx, h))
    with Host(ctx.net) as h:
        h.start()
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        case(h, "TX_STATE (PA enable set)", PORT_DISC, lambda: h.send(PORT_DISC, general(pa=True)), TX_STATE,
             lambda v: v >> 4 & 1 == 0)
        case(h, "TX_ARM_STATE (an arm without a mode class)", PORT_REG,
             lambda: h.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)])), TX_ARM_STATE, lambda v: v >> 8 & 0xFF == 9)
        sensed = "sensor.set" in ctx.endpoint.get("fixtures", []) and unlocked  # the limits act with TX open
        if sensed:  # openg7250's go, 27 Dec: LIMIT_INHIBIT by sensor.set (the supply below the lower UNKEY value)
            inhibit_before_status(ctx, h, logged)
        h.stop()
    ctx.part("SAFETY_STATE, FAULT_*, TRIP_COUNT, " + ("LIMIT_STATUS" if sensed else "LIMIT_*") + ", SENSOR_VALID, "
             "FRONTEND_STATE, ATU_STATE, ANT_STATE: a fault, limit, sensor or ATU change needs a fixture"
             + ("" if not sensed else " (LIMIT_INHIBIT judged by sensor.set)"))


def inhibit_before_status(ctx, h, logged: bool) -> None:
    """T-B9-04's LIMIT_INHIBIT case (t_p2.supply_inhibit_push): pushed no later than the first status packet sent after
    the change. The change's own time is the firmware's (within the supply row's 10 ms of the sample), so the bench
    takes the earliest it can be, the injection, and asks the push to come before the first status packet sent more
    than 10 ms after it (net.log); on the model the order the host received them, as the other cases."""
    from .t_a2 import netlog_read
    from .t_p2 import SENSOR_DETECT_US, supply_inhibit_push
    label = "LIMIT_INHIBIT (supply below the lower UNKEY value while unkeyed: bit 5, sensor.set)"
    t_inj, push, got = supply_inhibit_push(ctx, h)
    if not ctx.check(f"{label}: pushed", push is not None, f"{len(got)} packets"):
        return
    if logged and t_inj is not None:
        ent = netlog_read(ctx)
        p_us = sent_us(ent, PORT_REG, h.port, [push])[0]
        nxt = [e["t_us"] for e in ent if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_STATUS
               and str(e.get("peer", "")).endswith(f":{h.port}") and e["t_us"] >= t_inj + SENSOR_DETECT_US]
        ctx.check(f"{label}: sent no later than the next status packet after the change (net.log; the change within "
                  "10 ms of the sample)", p_us is not None and bool(nxt) and p_us <= min(nxt),
                  f"push {p_us}, first status from 10 ms after the sample {min(nxt) if nxt else None} us")
    else:
        t_push = next(t for p, d, t in got if d is push)
        late = [p for p, d, t in got if p == PORT_STATUS and t < t_push]
        ctx.check(f"{label}: received before or with the next status packet (host clock: at most one status packet "
                  "before it, the one already on its way)", len(late) <= 1, f"{len(late)} status packets before the push")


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


# T-B9-05 (B9.4 with 0140, spec 86825544): (period us, gaps per mean window, mean tolerance, cap per gap us)
FAST = (10_000, 100, 0.02, 15_000)  # item 1: fast registers while transmitting
SNAPSHOT = (1_000_000, 10, 0.02, 1_005_000)  # item 2: the snapshot of all telemetry registers
FIRST_FAST_US = 15_000  # item 1: the first fast-register packet after the key within 15 ms of it
CITE_FAST = ("B9.4 (1), 0140 item 1", "B9.4 (1), 0140 item 1")
CITE_SNAP = ("B9.4 (2), 0140 item 2", "B9.4 (2), 0140 item 2")
SNAP_S = 11.2  # 11 snapshots and more at 1 s: one window of 10 gaps at least
FAST_S = 1.25  # 101 fast packets and more at 10 ms: one window of 100 gaps at least
TLM_SWR, TLM_PA_CURRENT, TLM_SUPPLY_CURRENT, TLM_PA_TEMP0 = 0x0306, 0x0304, 0x0305, 0x0300


def tlm_sets(tel: int) -> tuple[set, set]:
    """(the fast registers present, the registers every snapshot holds) from record telemetry (Table B8-2 group 3;
    an absent sensor has no register, T-B9-06): fast TLM_SWR always, TLM_PA_CURRENT with bit 5, TLM_SUPPLY_CURRENT
    with bit 4; the snapshot those, SENSOR_VALID and TLM_PA_TEMP sensor 0 with bit 2. A packet that carries every
    present fast register is a fast-register packet (a snapshot one too); one that carries the snapshot set is a
    snapshot: event pushes (TX_STATE, SENSOR_VALID alone) and on-change pushes of one register are neither, so are
    not counted (0140 item 2)."""
    fast = {TLM_SWR} | ({TLM_PA_CURRENT} if tel >> 5 & 1 else set()) | ({TLM_SUPPLY_CURRENT} if tel >> 4 & 1 else set())
    return fast, fast | {SENSOR_VALID} | ({TLM_PA_TEMP0} if tel >> 2 & 1 else set())


def reg_times(ctx, label: str, h: Host, got, logged: bool) -> tuple[list[tuple[float, set]], list[float]] | None:
    """The register packets in got (recv tuples) as (time s, their addresses), and the send times (s) of register
    packets net.log shows sent to the host in that span that the host did not receive (content unknown: a gap that
    spans one is excused). Where net.log is offered (the emulator, the model) its send times (sends_in_order: the
    head, 16 bytes, matched in order); elsewhere the receive times (the radio's host clock). None with a part where a
    received packet is not in net.log."""
    pk = [(t, d) for p, d, t in got if p == PORT_REG]
    addrs = [{a for a, _ in parse_regs(d)} for _, d in pk]
    if not logged:
        return [(t, a) for (t, _), a in zip(pk, addrs)], []
    from .t_a2 import netlog_read
    ent = netlog_read(ctx)
    us = sent_us(ent, PORT_REG, h.port, [d for _, d in pk])
    if None in us:
        ctx.part(f"{label}: {us.count(None)} of {len(us)} register packets not in net.log")
        ctx.no_pass = True
        return None
    if not us:
        return [], []
    lo, hi, mine = min(us), max(us), set(us)
    lost = [e["t_us"] / 1e6 for e in ent if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_REG
            and str(e.get("peer", "")).endswith(f":{h.port}") and lo < e["t_us"] < hi and e["t_us"] not in mine]
    return [(u / 1e6, a) for u, a in zip(us, addrs)], lost


def picked(times: list[tuple[float, set]], want: set, lost: list[float]) -> tuple[list[float], list[int], set]:
    """(the times of the packets that carry every register of want, their gaps in us, the indices of the gaps that
    span a lost packet)."""
    ts = [t for t, a in times if want <= a]
    ex = {i for i in range(len(ts) - 1) if any(ts[i] < x < ts[i + 1] for x in lost)}
    return ts, gaps_us(ts), ex


def first_after(ctx, label: str, key: float | None, ts: list[float], bound_us: int, slack_us: int, cite: str):
    """The first of ts at or after the key within bound_us of it; a part without a key time. Returns that first time
    (None: not judged or none)."""
    if key is None:
        ctx.part(f"{label}: the first within {bound_us / 1000:g} ms of the key ({cite}) not judged: no rf.log key time")
        ctx.no_pass = True
        return None
    first = next((t for t in ts if t >= key), None)
    d = None if first is None else round((first - key) * 1e6)
    ctx.check(f"{label}: the first after the key within {bound_us / 1000:g} ms of it ({cite}; the key: rf.log's key "
              "event)", d is not None and d <= bound_us + slack_us,
              ("none after the key" if d is None else f"{d / 1000:.3f} ms") + f"; key at {key:.6f} s, {len(ts)} packets")
    return first


@test("T-B9-05", whole=True)
def t_b9_05(ctx: Ctx):
    """Fast registers arrive every 10 ms during TX; a snapshot of all telemetry registers arrives every 1 s (B9.4,
    B9.5; record tlm_rates 1000, 10, 1), judged by B9.4's tolerance (0140, spec 86825544) on the radio's clock
    (net.log wherever offered, two 1 us stamp ticks on the emulator, + HOST_SLACK_US on the model; register packets
    the host did not receive but net.log shows sent are counted losses) or the radio's receive times (+ HOST_SLACK_US;
    the first fast packet a part there, no rf.log): unkeyed SNAP_S
    of register pushes, the snapshots (tlm_sets) every gap at most 1.005 s and any 10 consecutive gaps summing to
    10 s +- 2 %; keyed by PTT (TX unlocked; no drive, the bench's quiet DUC I&Q), the first fast-register packet
    within 15 ms of the key (rf.log's key event), then every gap at most 15 ms and any 100 consecutive gaps summing to
    1 s +- 2 %, the window from that first packet to before the bench's unkey. Event and on-change pushes are not
    counted."""
    from .t_emu_a3 import arm, tx_path, up
    logged, model = clock(ctx)
    if not logged and ctx.kind == "emulator":
        raise Skip("needs net.log on the emulator (the radio's send times)")
    # net.log wherever offered (the model too, as T-B9-01): rf.log's key is on its clock, not the host's
    slack = STAMP_TICKS * STAMP_US if logged and not model else HOST_SLACK_US
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)
        pairs = up(h, mode_class=1)
        rec = need_record(ctx, h)
        rates = rec.get(0xBC, 0)
        ctx.eq("record tlm_rates: snapshot 1000 ms, fast 10 ms", (rates >> 16, rates >> 8 & 0xFF), (1000, 10))
        fast, snap = tlm_sets(rec.get(TELEMETRY, 0))
        got = h.recv_alive(SNAP_S, PORT_REG)
        r = reg_times(ctx, "unkeyed snapshots", h, got, logged)
        if r is not None:
            ts, gaps, ex = picked(r[0], snap, r[1])
            ctx.check(f"unkeyed: snapshots (registers {sorted(hex(a) for a in snap)}) in {SNAP_S:g} s", len(ts) >= 2,
                      f"{len(ts)} of {len(r[0])} register packets")
            judge_rates(ctx, "unkeyed snapshot", gaps, SNAPSHOT, slack, ex, CITE_SNAP)
        if unlocked:
            st = arm(ctx, h, pairs)
            if ctx.check("armed (TX unlocked)", st is not None and st[0] == 1, f"{st}"):
                mark = KeyMark(ctx)
                h.keepalive(**dict(h.hp_kw, ptt=True))
                got = h.recv_alive(FAST_S, PORT_REG)  # one window: no read in between takes register packets
                keyed = value(h.write([(TX_STATE, 0)]), TX_STATE)
                h.keepalive(**dict(h.hp_kw, ptt=False))
                h.recv(0.05)
                if ctx.check("keyed by PTT through the window", keyed is not None and keyed & 1 == 1,
                             f"TX_STATE {keyed}"):
                    keyed_fast(ctx, h, got, logged, mark.key_s(logged) if logged else None, fast, slack)
        else:
            ctx.part("fast registers every 10 ms while transmitting: needs a key, TX locked here (record tx bit 4 = 0)")
        h.stop()


def keyed_fast(ctx, h: Host, got, logged: bool, key: float | None, fast: set, slack: int) -> None:
    label = f"keyed (PTT): fast registers ({sorted(hex(a) for a in fast)})"
    r = reg_times(ctx, label, h, got, logged)
    if r is None:
        return
    ts, _, _ = picked(r[0], fast, r[1])
    first = first_after(ctx, label, key, ts, FIRST_FAST_US, slack, "B9.4 (1), 0140 item 1")
    win = [(t, a) for t, a in r[0] if first is None or t >= first]
    _, gaps, ex = picked(win, fast, r[1])
    judge_rates(ctx, label, gaps, FAST, slack, ex, CITE_FAST)
