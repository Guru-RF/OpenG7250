"""Decision 0142, DDC0 and DUC on one network bus (spec 750e4817, ad70470b): T-B5-25 (High Priority beside a DUC
stream), T-B10-55 (DDC0's keyed pause), T-B10-56 (unkeyed, DDC0 first), T-B10-57 (DUC discarded anyway); and 0143
(spec 8c97c592): T-B5-26 (the end of a DUC stream); and 0144 (spec 16a19412): T-B6-29 (a DDC0 set-up while armed waits
for the safe state); and 0145 (spec 96e2fd4a): T-B10-55's half at or below ddc0_keyed_max, T-B10-58 (the bounded DDC0
slot keyed, the DUC FIFO under 5 ms).

The keyed DDC0 parts (T-B10-55, T-B10-56's keyed half) need an image that keys and runs DDC0: on the emulator the
emulator keying and DDC0 build (Annex P, gate-reviewed); until it exists they are skipped as waiting, not failed. The
model keys and runs DDC0 (record ddc0_keyed_max 0).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import math
import threading
import time

from .core import Blocked, Ctx, RadioClock, RunnerFault, Skip, is_model, test
from .item4 import item4_after
from .p2 import (PORT_DDC, PORT_DDC0, PORT_HP, PORT_REG, STREAM_STATUS, Host, ddc_specific, high_priority, need_record,
                 parse_regs)

KEYED_MAX = 0xCF  # record ddc0_keyed_max (B4.8, 0142)
LOSS_FREE_MAX = 96  # 0149 (a1): 48 and 96 ksps without loss; 192 judged by the marks (t_radio_bodies)
REASON_PAUSE = 15  # STREAM_STATUS DDC0 reason: paused while keyed beside a DUC stream (Table B8-3, 0142)
FEED_AMP = 0.05  # the DUC I&Q amplitude (as T-A3-72 and the BUSLOAD rows)
KEYED_S = 2.0  # T-B10-55: keyed for 2 s of radio time (the handoff's example)
UNKEYED_S = 10.0  # T-B10-56, -57: at least 10 s of radio time
SETTLE_S = 0.1  # after the key is seen (TX_STATE bit 0) or the unkey sent, before a window is judged
HP_EVERY_S = 0.1  # the owner's keepalives, radio time
WALL_PER_RADIO = 15  # a run's wall cap: the emulation runs slower with the bus timed
WAIT_COMBINED = ("waits for the emulator keying and DDC0 build (Annex P, spec 750e4817; fw-m4, gate-reviewed): no image "
                 "has both keyed and run DDC0")


def period_s(rate: int) -> float:
    """A DDC0 packet's period: 238 samples at the rate (B6)."""
    return 238 / (rate * 1000)


COUNT_SHARE = 0.1  # the packet-count floor's tolerance: 10 % of the expected count ...
COUNT_SLACK_S = 0.1  # ... plus 100 ms of packets (the receive loop's 50 ms steps and the GET_STATS reads)


def count_floor(seconds: float, rate: int) -> int:
    """The fewest DDC0 packets that pass for `seconds` of radio time at `rate` (rate / 238 per second, less the
    tolerance; openg7250, 15 Dec: a check passed on a single packet)."""
    return max(1, int((seconds * (1 - COUNT_SHARE) - COUNT_SLACK_S) / period_s(rate)))


def run_ok(ctx, label: str, seqs: list[int], seconds: float, rate: int) -> bool:
    """DDC0 over a window of `seconds` of radio time: no skip and at least count_floor packets."""
    sk, lo = skips(seqs), count_floor(seconds, rate)
    return ctx.check(label, len(seqs) >= lo and not sk,
                     f"{len(seqs)} packets in {seconds:.3f} s (at least {lo}: {rate} ksps / 238 less "
                     f"{COUNT_SHARE:.0%} and {COUNT_SLACK_S * 1e3:.0f} ms); steps other than 1: {sk[:5]}")


class RadioKeepalive:
    """While the block runs, the owner's High Priority keepalive (run = 1 with h.hp_kw, the state it last set) every
    HP_EVERY_S of radio time, from a thread: a loop that waits on a slow emulator does not let the watchdog end the
    session (ek42), and a fast host does not flood port 1027 (one per 100 ms of radio time, not of host time)."""

    def __init__(self, ctx, h: Host, every: float = HP_EVERY_S):
        self.h, self.clock, self.stop_ev, self.every = h, RadioClock(ctx), threading.Event(), every
        self.lock = threading.Lock()  # held while a burst is counted (quiet): no keepalive in it
        self.t = threading.Thread(target=self.run, daemon=True)

    def run(self):
        last = None
        while not self.stop_ev.is_set():
            now = self.clock.now()
            if last is None or now - last >= self.every:
                with self.lock:
                    try:
                        self.h.send(PORT_HP, high_priority(run=True, **getattr(self.h, "hp_kw", {})))
                    except OSError:
                        return
                last = self.clock.now()
            self.stop_ev.wait(min(0.02, self.every / 2))

    def quiet(self):
        """No keepalive while the block runs (a burst counted by hp_rx)."""
        return self.lock

    def __enter__(self):
        self.t.start()
        return self

    def __exit__(self, *a):
        self.stop_ev.set()
        self.t.join(2)
        return False


class Watch:
    """DDC0 packets (radio time, sequence) and status packets (radio time, byte 30) as received; with each status
    packet of 37 bytes or more its DUC buffer depth (radio time, samples; bytes 35-36, B9.2)."""

    def __init__(self, ctx, h: Host, keep: bool = False, probe=None):
        self.h, self.clock, self.ddc0, self.status, self.start = h, RadioClock(ctx), [], [], None
        self.probe, self.probes = probe, []  # probe: a value sampled each receive step, (t, value) in probes
        self.regs = []  # every register pair received (the answers to reason())
        self.keep, self.data, self.pushes = keep, [], []  # keep: the DDC0 packets too; STREAM_STATUS pushes (t, value)
        self.depth = []  # (t, DUC buffer depth in samples) from status bytes 35-36
        self.status_heads = []  # each status packet's first 16 bytes, for net.log (gate 479 N1: session_tail)

    def run(self, seconds: float):
        t0, w0 = self.clock.now(), time.monotonic()
        if self.start is None:
            self.start = t0
        while self.clock.now() - t0 < seconds and time.monotonic() - w0 < seconds * WALL_PER_RADIO + 30:
            now = self._take(self.h.recv(0.05))
            if self.probe is not None:
                self.probes.append((now, self.probe()))

    def drain(self):
        """The datagrams already queued, taken at once (Host.recv_ready): a GET_STATS bracket's edge."""
        got = self.h.recv_ready()
        if got:
            self._take(got)

    def _take(self, got) -> float:
        now = self.clock.now()
        for p, d, _ in got:
            if p == PORT_DDC0 and len(d) >= 4:
                self.ddc0.append((now, int.from_bytes(d[:4], "big")))
                if self.keep:
                    self.data.append(d)
            elif p == PORT_REG:
                pairs = parse_regs(d)
                self.regs += pairs
                self.pushes += [(now, v) for a, v in pairs if a == STREAM_STATUS]
            elif p == PORT_DDC and len(d) > 30:
                self.status.append((now, d[30]))
                self.status_heads.append(d[:16])
                if len(d) > 36:
                    self.depth.append((now, int.from_bytes(d[35:37], "big")))
        return now

    def now(self) -> float:
        return self.clock.now()

    def read(self, addr: int) -> int | None:
        """A register read by a write (as t_atu.read, the keepalive first as Host.write sends it) while the watch goes
        on: Host.write keeps only the register port while it waits, and an idle step throws the rest away, so the DDC0
        and status packets of those times were lost to the bench (the model's run of 19 Dec: skips of 11 at 48 ksps at
        each read, none sent missing)."""
        from .p2 import regs as reg_pkt
        from .t_atu import known
        if getattr(self.h, "running", False):
            self.h.keepalive(**getattr(self.h, "hp_kw", {}))
        n = len(self.regs)
        self.h.send(PORT_REG, reg_pkt([(addr, 0)]))
        self.run(0.05)
        return known(self.regs[n:], addr)

    def reason(self) -> int | None:
        """STREAM_STATUS DDC0's reason (read)."""
        v = self.read(STREAM_STATUS)
        return None if v is None else v & 0x7F

    def keyed(self, wait_s: float = 1.0) -> bool:
        """TX_STATE bit 0 read until it is 1, up to wait_s of radio time, the watch going on (t_m3_caps.wait_keyed
        without its losses; the keepalives come from RadioKeepalive)."""
        from .p2 import TX_STATE
        t0 = self.now()
        while self.now() - t0 <= wait_s:
            if (self.read(TX_STATE) or 0) & 1:
                return True
            self.run(0.02)
        return False


def skips(seqs: list[int]) -> list[tuple[int, int]]:
    """(index, step) wherever consecutive DDC0 numbers do not step by 1 (mod 2^32)."""
    return [(i, (seqs[i] - seqs[i - 1]) & 0xFFFFFFFF) for i in range(1, len(seqs))
            if (seqs[i] - seqs[i - 1]) & 0xFFFFFFFF != 1]


def stats_now(ctx) -> dict | None:
    from .mgmt import stats
    from .t_emu_measure import mgmt_try
    return mgmt_try(ctx, stats)


def bracketed_stats(ctx, w) -> dict | None:
    """GET_STATS with its bracket in the DDC0 stream (fw-m4, 25 Dec): the packets queued taken first (i0: received
    before the request), the answer, the packets queued meanwhile taken (i1: received after the answer); the bracket
    (i0, i1) appended to w.brackets. A watch without drain (a fake) brackets at one index."""
    if hasattr(w, "drain"):
        w.drain()
    i0 = len(w.ddc0)
    s = stats_now(ctx)
    if hasattr(w, "drain"):
        w.drain()
    w.brackets = list(getattr(w, "brackets", [])) + [(i0, len(w.ddc0))]
    return s


def counted_skips(ddc0: list[tuple[float, int]], b0: tuple[int, int], b1: tuple[int, int],
                  exclude=()) -> tuple[list[tuple[float, int]], list[tuple[float, int]]]:
    """The skips of ddc0 (t of the packet after the gap, packets skipped) between two bracketed GET_STATS answers
    (bracketed_stats): (inside, edge). Inside: the packet before the gap received after b0's answer and the one after
    it before b1's request, so the image counted it between its two answers; edge: one of the two inside a bracket,
    counted on either side. `exclude`: indices of the packet after a gap left out (a planned pause)."""
    inside, edge = [], []
    for k in range(1, len(ddc0)):
        n = ((ddc0[k][1] - ddc0[k - 1][1]) & 0xFFFFFFFF) - 1
        if n == 0 or k in exclude:
            continue
        if k - 1 >= b0[1] and k < b1[0]:
            inside.append((ddc0[k][0], n))
        elif k >= b0[0] and k - 1 < b1[1]:
            edge.append((ddc0[k][0], n))
    return inside, edge


def delta(a: dict | None, b: dict | None, k: str):
    return None if a is None or b is None or a.get(k) is None or b.get(k) is None else b[k] - a[k]


def flat(ctx, label: str, a: dict | None, b: dict | None, *names: str):
    d = {k: delta(a, b, k) for k in names}
    ctx.check(label, all(v == 0 for v in d.values()),
              ", ".join(f"{k} {'+' + str(v) if v is not None else 'not read'}" for k, v in d.items()))


def bus_load_info(ctx, label: str):
    if "bus.load" in ctx.endpoint.get("fixtures", []):
        r = ctx.fixture("bus.load", action="read") or {}
        ctx.check(f"information (not judged): bus.load {label} (window_us, net_bus_busy_us, share)", True,
                  f"{r.get('window_us')}, {r.get('net_bus_busy_us')}, {r.get('share')}")


def bus_load_start(ctx):
    if "bus.load" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("bus.load", action="start")


def owner(ctx, h: Host, rate: int, arm: bool, wait: str = WAIT_COMBINED):
    """The owner's session: DDC0 at `rate`, SSB, armed where `arm` (Owner.setup; on the emulator a build that cannot
    key waits for `wait`: a skip, not a block). Unarmed: the session alone, with no arm route (a build with TX not
    calibrated runs it). The rate is set before the arm (0144, spec 16a19412: a rate set while armed waits for the
    safe state, reason 16; T-B10-55 changes no rate while armed)."""
    from .p2 import PORT_DISC, PORT_DUC, duc_specific, general
    from .t_m3_atu import CLASS_SSB, Owner
    o = Owner(ctx, h)
    if arm:
        try:
            o.setup(CLASS_SSB, arm=True, rate=rate)
        except (Blocked, Skip) as e:
            if ctx.kind == "emulator":
                raise Skip(f"{wait} ({e})")
            raise
    else:
        h.send(PORT_DISC, general(pa=True))
        h.send(PORT_DDC, ddc_specific(rate, True))
        h.send(PORT_DUC, duc_specific(speed=20, weight=50))
        h.send(PORT_HP, high_priority(run=True, **o.hp))
        h.running, h.hp_kw = True, dict(o.hp)
        h.recv(0.3)
    h.hp_kw = dict(o.hp)
    return o


def key(o, h: Host, on: bool):
    o.hp = dict(o.hp, ptt=on)
    h.hp_kw = dict(o.hp)
    h.keepalive(**o.hp)


LEAD_TOPUP = 8  # packets duc.feed adds at the key (10 ms at 192 ksps): the DUC at least 5 ms ahead keyed (0148)


def lead_topup(ctx, tag: str) -> None:
    """At the key, beside DDC0 at or below ddc0_keyed_max on the emulator: duc.feed {ahead} adds LEAD_TOPUP packets
    TOPUP_SPACING_US apart, a net 10 ms ahead (fw-m4 and emu, 28 Dec: the DUC FIFO stood 1.75 to 8.75 ms ahead, the
    feed's packets dropped 'buffer full' at the socket while unkeyed, so DDC0 paused with reason 17, DUC_MARGIN_WAIT,
    0148 (c)). Named; where duc.feed has no ahead, a note."""
    from .core import is_model
    if is_model(ctx.endpoint) or "duc.feed" not in ctx.endpoint.get("fixtures", []):
        return
    try:
        r = ctx.fixture("duc.feed", ahead=LEAD_TOPUP, spacing_us=TOPUP_SPACING_US) or {}
        ctx.check(f"information (not judged): the DUC fed {LEAD_TOPUP} packets ahead at the key {tag} (duc.feed ahead; "
                  "0148: at least 5 ms)", True, f"{r}")
    except Skip as e:
        ctx.notes.append(f"{tag}: duc.feed ahead not offered ({e}): the DUC ahead only as far as the feed stood")


def reason17_info(ctx, w, t0: float, t1: float, tag: str) -> None:
    """The keyed spans in which DDC0 showed reason 17 (DUC_MARGIN_WAIT, 0148 (c): the DUC FIFO under the 5 ms margin):
    the STREAM_STATUS pushes from the key to the unkey with DDC0's reason 17, named as information."""
    pushes = [(t, v) for t, v in getattr(w, "pushes", []) if t0 <= t <= t1]
    r17 = [round(t - t0, 3) for t, v in pushes if v & 0x7F == 17]
    ctx.check(f"information (not judged): DDC0 reason 17 (DUC_MARGIN_WAIT) while keyed {tag}", True,
              f"{len(r17)} of {len(pushes)} STREAM_STATUS pushes from the key, at {r17[:6]} s after it")


def ddc0_reason(h: Host):
    from .t_atu import read
    v = read(h, STREAM_STATUS)
    return None if v is None else v & 0x7F


def keyed_record(ctx) -> tuple[int, int]:
    """(streams bit 0, ddc0_keyed_max) of the record."""
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
    return rec.get(0x0C, 0) & 1, rec.get(KEYED_MAX, 0) or 0


THIRD_AFTER_US = 2_000  # B2.3 firmware note: each packet read out of port 1027 within 2 ms of its arrival


def third_after_2ms(ctx, o, h: Host, ka: RadioKeepalive, tag: str) -> None:
    """Port 1027's 2 ms (B2.3 "High Priority bursts", the firmware note; 0142: item 1 holds beside a DUC stream): two
    High Priority packets back to back and a third 2 ms after the second's arrival. The first is out of port 1027 by
    then, so the third fits: hp_rx rises by 3. No keepalive in the burst. Judged where the packets are placed in radio
    time (net.inject with time.wait) or where host time is radio time (not an emulator); elsewhere reported."""
    fx = ctx.endpoint.get("fixtures", [])
    inject = "net.inject" in fx and "time.wait" in fx
    name = (f"port 1027 read within 2 ms: a pair back to back and a third {THIRD_AFTER_US // 1000} ms later, "
            f"hp_rx +3 {tag}")
    if not inject and ctx.kind == "emulator":
        ctx.check(f"information (not judged): {name}", True,
                  "not placed: no net.inject with time.wait on this endpoint, and host pacing is not radio time")
        return
    offsets = [0, WIRE_US, WIRE_US + THIRD_AFTER_US]
    pkt = high_priority(run=True, **o.hp)
    with ka.quiet():
        time.sleep(0.005)
        a = stats_now(ctx)
        if inject:
            ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=offsets,
                        payloads=[pkt.hex()] * len(offsets))
            ctx.fixture("time.wait", _timeout=60, us=max(offsets) + 5_000)
        else:
            t0 = time.perf_counter()
            for off in offsets:
                while time.perf_counter() - t0 < off / 1e6:
                    pass
                h.s.sendto(pkt, ctx.net.dest(PORT_HP))
            time.sleep(0.01)
        z = stats_now(ctx)
    d = delta(a, z, "hp_rx")
    ctx.check(name, d == 3, f"hp_rx {'not read' if d is None else '+' + str(d)}"
              f" ({'net.inject' if inject else 'host-paced'})")


def keyed_case(ctx, rate: int, paused: bool, tag: str | None = None):
    """DDC0 at `rate` and the owner's DUC I&Q at 192 ksps; 0.5 s unkeyed, KEYED_S keyed, 0.5 s after the unkey.
    `paused`: the rate is above ddc0_keyed_max, so DDC0 pauses while keyed (item 1); else it runs on."""
    from .t_m3_caps import KEYED_WAIT_S, iq_feed, wait_keyed
    tag = tag or f"[DDC0 {rate} ksps]"
    lead = None
    with Host(ctx.net) as h:
        fifo_start(ctx)  # emu: the FIFO model, empty before the arm and the feed
        o = owner(ctx, h, rate, arm=True)
        has_fifo = "duc.fifo" in ctx.endpoint.get("fixtures", [])
        w = Watch(ctx, h, probe=(lambda: fifo_ms(ctx)) if has_fifo and not paused else None)
        with iq_feed(ctx, h, FEED_AMP) as feed, RadioKeepalive(ctx, h) as ka:
            bus_load_start(ctx)
            t_s0 = w.now()
            s0 = bracketed_stats(ctx, w)  # before the pre-key run, so its losses fall inside a window (fw-m4, 25 Dec)
            w.run(0.5)
            lead = fifo_ms(ctx)  # the host's I&Q ahead at the key (0145: at least 10 ms), where the bench can read it
            key(o, h, True)
            if not ctx.check(f"keyed (TX_STATE bit 0) {tag}", w.keyed(KEYED_WAIT_S), "not keyed"):
                key(o, h, False)
                fifo_stop(ctx)
                return
            t_key = w.now()
            if not paused:
                lead_topup(ctx, tag)  # fw-m4 (73a8d45a kd): the DUC FIFO under 5 ms ahead gave reason-17 pauses
            sk0 = stats_now(ctx)
            w.run(SETTLE_S)
            reason = w.reason()
            third_after_2ms(ctx, o, h, ka, tag)
            w.run(max(0.0, KEYED_S - (w.now() - t_key)))
            sk1 = stats_now(ctx)
            ddc_low = w.reason()
            t_unkey = w.now()
            if not paused:
                reason17_info(ctx, w, t_key, t_unkey, tag)
            key(o, h, False)
            w.run(0.5)
            t_end = w.now()
            s1 = bracketed_stats(ctx, w)
            t_s1 = w.now()
            bus_load_info(ctx, f"over the run {tag}")
        ctx.check(f"information (not judged): the DUC feed {tag}", True, f"{getattr(feed, 'result', None)}")
        h.stop()
    fifo_stop(ctx)
    seqs = [s for _, s in w.ddc0]
    inside = [t for t, _ in w.ddc0 if t_key + SETTLE_S <= t <= t_unkey]
    sk = skips(seqs)
    if paused:
        ctx.eq(f"while keyed, STREAM_STATUS DDC0 reads reason 15 {tag}", reason, REASON_PAUSE)
        ctx.check(f"while keyed, DDC0 sends no packet (paused) {tag}", not inside,
                  f"{len(inside)} DDC0 packets from {SETTLE_S:g} s after the key to the unkey")
        big = [(i, s) for i, s in sk if s > 1]
        marks = rate > LOSS_FREE_MAX  # 0149 (a1; spec 3a50cb83): 192 judged by the marks before the key and after
        if marks:  # the resume skip: the step from the last packet before the pause to the first after the unkey
            r = next((i for i, (t, _) in enumerate(w.ddc0) if t >= t_unkey), None)
            ctx.check(f"at the unkey DDC0 resumes with its sequence numbers skipped {tag}",
                      r is not None and r > 0 and ((seqs[r] - seqs[r - 1]) & 0xFFFFFFFF) > 1,
                      f"{'no packet after the unkey' if r is None else f'step {seqs[r] - seqs[r - 1]}' if r else 'no packet before'}")
        else:
            ctx.check(f"at the unkey DDC0 resumes with its sequence numbers skipped, and nowhere else {tag}",
                      len(sk) == 1 and len(big) == 1 and w.ddc0[big[0][0]][0] >= t_unkey,
                      f"steps other than 1: {sk[:5]} (index, step) of {len(seqs)} packets")
            # loss over the whole session outside the planned pause (openg7250, 15 Dec: numbers lost before any key
            # were not judged): before the key and after the resume, each without a skip and at the rate
            r = next((i for i, st in big if w.ddc0[i][0] >= t_unkey), None)
        pre = seqs[:r] if r is not None else [s for t, s in w.ddc0 if t < t_unkey]
        post = seqs[r:] if r is not None else []
        t_resume = w.ddc0[r][0] if r is not None else t_end
        ctx.check(f"DDC0 resumes after the unkey {tag}", r is not None, "no packet after the unkey" if r is None else
                  f"the first after it at {t_resume - t_unkey:.3f} s, number {w.ddc0[r][1]}")
        if marks:
            pause_marks(ctx, w, r, t_s0, t_s1, t_key, t_resume, s0, s1, tag)
        else:
            run_ok(ctx, f"before the key, DDC0 without loss (no skip, at the rate) {tag}", pre, t_key - w.start, rate)
            if r is not None:
                run_ok(ctx, f"after the resume, DDC0 without loss (no skip, at the rate) {tag}", post,
                       t_end - t_resume, rate)
        if big:
            i, step = big[0]
            gap_s = w.ddc0[i][0] - w.ddc0[i - 1][0]
            ctx.check(f"information (not judged): the skip against the pause {tag}", True,
                      f"{step - 1} numbers skipped; the pause {gap_s:.3f} s of radio time (by receive) / the packet "
                      f"period {period_s(rate) * 1e3:.3f} ms = {gap_s / period_s(rate):.0f}; keyed "
                      f"{t_unkey - t_key:.3f} s / period = {(t_unkey - t_key) / period_s(rate):.0f}")
        ctx.check(f"information (not judged): STREAM_STATUS DDC0 reason late in the keyed interval {tag}", True,
                  f"{ddc_low}")
    else:
        # 0145: at or below ddc0_keyed_max, the bounded slot: DDC0 running (no reason), the host's I&Q ahead
        ctx.eq(f"while keyed, STREAM_STATUS DDC0 running, no reason (0145) {tag}", reason, 0)
        ctx.check(f"information (not judged): the DUC FIFO at the key (duc.fifo; 0145 wants at least 10 ms) {tag}", True,
                  "not read (no duc.fifo)" if lead is None else f"{lead:.1f} ms")
        lead_ok(ctx, w, t_key + SETTLE_S, t_unkey, tag)
        kf = [(t, v) for t, v in w.probes if t_key <= t <= t_unkey and v is not None]
        if kf:
            low = [round(t - t_key, 3) for t, v in kf if v < SLOT_FIFO_MS]
            ctx.check(f"information (not judged): the DUC FIFO while keyed (duc.fifo) {tag}", True,
                      f"{min(v for _, v in kf):.2f} to {max(v for _, v in kf):.2f} ms over {len(kf)} reads; under "
                      f"5 ms at {low[:8]} s after the key; DDC0 skips at "
                      f"{[round(w.ddc0[i][0] - t_key, 3) for i, _ in skips(seqs)][:8]} s")
        lo = count_floor(t_unkey - t_key - SETTLE_S, rate)
        ctx.check(f"while keyed, DDC0 runs at the rate (not paused: rate {rate} up to ddc0_keyed_max) {tag}",
                  len(inside) >= lo, f"{len(inside)} packets in {t_unkey - t_key - SETTLE_S:.3f} s (at least {lo})")
        run_ok(ctx, f"DDC0 without loss over the session (no skip, at the rate) {tag}", seqs, t_end - w.start, rate)
    if not (paused and rate > LOSS_FREE_MAX):  # 192 with the pause: pause_marks judges bit 0 and the counters
        ctx.check(f"status byte 30 bit 0 clear throughout {tag}", not any(b & 1 for _, b in w.status),
                  f"{sum(b & 1 for _, b in w.status)} of {len(w.status)} status packets")
    keyed_status = [b for t, b in w.status if t_key + SETTLE_S <= t <= t_unkey]
    ctx.check(f"while keyed, no DUC0 underflow (status byte 30 bit 2 clear) {tag}",
              bool(keyed_status) and not any(b & 4 for b in keyed_status),
              f"{sum(1 for b in keyed_status if b & 4)} of {len(keyed_status)} status packets while keyed")
    if not (paused and rate > LOSS_FREE_MAX):
        flat(ctx, f"rx_lost and rx_late unchanged over the run (GET_STATS) {tag}", s0, s1, "rx_lost", "rx_late")
    flat(ctx, f"while keyed, gap_1029 does not rise (GET_STATS) {tag}", sk0, sk1, "gap_1029")


@test("T-B10-55")
@item4_after("T-B10-55")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_55(ctx: Ctx):
    """0142 item 1 (B10.7 "DDC0 beside a DUC stream"; B11.7): with ddc0_keyed_max 0 (or below the host's rate), DDC0 at
    192 ksps and the owner's DUC stream at 192 ksps: keyed for 2 s, DDC0 pauses (STREAM_STATUS reason 15) and resumes
    at the unkey with its numbers skipped by the packets not sent, byte 30 bit 0 clear, rx_lost and rx_late unchanged;
    DUC0 no underflow and gap_1029 flat while keyed. DDC0 without loss outside the pause: before the key and after
    the resume no skip and at least rate / 238 packets per second less a tolerance (count_floor). Keyed, port 1027's
    2 ms (third_after_2ms). The skip against the keyed time is reported. Where the image
    carries ddc0_keyed_max 48 (the combined emulator build, Annex P), the case DDC0 at 48 ksps: no pause, no skip,
    rx_lost flat (the run that sets the field); 0145's second half: there DDC0 runs keyed in the DUC's slack (the
    bounded slot), STREAM_STATUS DDC0 running, the host's I&Q ahead (about 25 ms after 0.5 s of feed; the FIFO level
    reported where duc.fifo is offered). Each rate is set while disarmed, before the arm, and none while armed,
    so only reason 15 is judged here (reason 16: T-B6-29; 0144, spec 16a19412)."""
    offered, kmax = keyed_record(ctx)
    if not offered:
        raise Skip(f"{WAIT_COMBINED} (DDC0 not offered: record streams bit 0 clear)")
    if kmax >= 192:
        raise Skip(f"ddc0_keyed_max {kmax}: the row needs it below the host's rate (192)")
    keyed_case(ctx, 192, paused=True)
    if kmax >= 48:
        keyed_case(ctx, 48, paused=False)
    else:
        ctx.part(f"the case DDC0 at 48 ksps (no pause): ddc0_keyed_max {kmax} on this image; only the combined emulator "
                 "build carries 48 (Annex P, spec ad70470b)")
    from .t_rx_loss import drdy_late_info
    drdy_late_info(ctx, "T-B10-55: the late sample-ready services over the row")  # with the console overlap


def unkeyed_run(ctx, h: Host, seconds: float):
    """The owner's DUC feed at 192 ksps beside DDC0, unkeyed, for `seconds` of radio time: (watch, stats before,
    stats after, packets the feed sent or None)."""
    from .t_m3_caps import iq_feed
    w = Watch(ctx, h)
    with iq_feed(ctx, h, FEED_AMP) as feed, RadioKeepalive(ctx, h):
        bus_load_start(ctx)
        w.run(0.3)
        w.t_s0 = w.now()
        s0 = bracketed_stats(ctx, w)  # bracketed in the DDC0 stream (fw-m4, 25 Dec)
        w.run(seconds)
        w.end = w.now()
        s1 = bracketed_stats(ctx, w)
        bus_load_info(ctx, "over the unkeyed run")
    res = getattr(feed, "result", None) or {}
    sent = res.get("count") if isinstance(res, dict) and "count" in res else getattr(feed, "n", None)
    return w, s0, s1, sent


def unkeyed_judged(ctx, w: Watch, s0, s1, tag: str, t_end: float, rate: int = 192):
    """Unkeyed beside a DUC stream (T-B10-56, -57): at 48 and 96 ksps without loss; at 192 judged by the marks of
    T-B6-09 with its share (0149 (a1); spec 3a50cb83), over the packets from the first GET_STATS on."""
    if rate <= LOSS_FREE_MAX:
        run_ok(ctx, f"DDC0 runs without loss (no skip, at the rate) {tag}", [s for _, s in w.ddc0], t_end - w.start,
               rate)
        flat(ctx, f"rx_lost unchanged (GET_STATS) {tag}", s0, s1, "rx_lost")
        return
    from .t_radio_bodies import emit_marks, loss_share, marked_loss, session_tail
    t0 = getattr(w, "t_s0", w.start)
    ddc = [(t, q) for t, q in w.ddc0 if t >= t0]
    want = rate * 1000 / 238 * (t_end - t0)
    br = getattr(w, "brackets", None)
    if br and len(br) >= 2:  # the brackets as indices into ddc, which starts at s0's bracket
        i = len(w.ddc0) - len(ddc)
        br = [(max(0, a - i), max(0, b - i)) for a, b in br]
    emit_marks(ctx, f"DDC0 at {rate} ksps judged by the marks of T-B6-09 (0149 (a1)): ",
               marked_loss(ddc, w.status, s0, s1, want, loss_share(ctx), br,
                           session_tail(ctx, getattr(getattr(w, 'h', None), 'port', None), getattr(w, 'status_heads', []))),
               f" {tag}")


def share_info(ctx, skips, received: int, share, tag: str) -> None:
    """The DDC0 share lost, recorded, not judged (spec 654ad96f: T-B6-09's share is for DDC0 with no DUC stream; beside
    an armed DUC stream every loss is counted and marked, D36), with T-B6-09's share named for comparison."""
    lost = sum(n for _, n in skips)
    n = received + lost
    ctx.check(f"information (not judged): DDC0 at 192 ksps, the share lost beside the armed DUC stream {tag}", True,
              f"{lost} of {n} lost ({lost / n if n else 0:.1%}); T-B6-09's {share if share is None else f'{share:.0%}'} "
              "is for DDC0 with no DUC stream (spec 654ad96f)")


def pause_marks(ctx, w: Watch, r: int | None, t_s0: float, t_s1: float, t_key: float, t_resume: float, s0, s1,
                tag: str) -> None:
    """T-B10-55 at 192 ksps (0149 (a1); spec 3a50cb83): before the key and after the resume judged by the marks of
    T-B6-09 (its share included), the pause's own skip left out: every skip of the two parts (from the first GET_STATS
    to the last) with byte 30 bit 0 near it; every rise of rx_lost or rx_late matched by those skips, never by the pause's: rx_lost by
    at least their packets and by no more than those plus one each (the packer's rounding up), rx_late not judged
    (spec 617728e1: only a late service raises it); and byte 30 bit 0 clear during the pause (no DDC0 there, no loss to mark)."""
    from .t_radio_bodies import emit_marks, judge_marks, loss_share, seq_skips, session_tail
    pre = [(t, q) for k, (t, q) in enumerate(w.ddc0) if r is None or k < r]
    post = [(t, q) for k, (t, q) in enumerate(w.ddc0) if r is not None and k >= r]
    sk = seq_skips(pre) + seq_skips(post)  # the whole session outside the pause (openg7250, 15 Dec): bit and share
    br = getattr(w, "brackets", None)
    if br and len(br) >= 2:  # the counters see the skips between the two answers, in the DDC0 stream (fw-m4, 25 Dec)
        win, edge = counted_skips(w.ddc0, br[0], br[-1], exclude=() if r is None else (r,))
        widths = [b - a for a, b in (br[0], br[-1])]  # gate 295 N1
    else:
        win, edge, widths = [(t, n) for t, n in sk if t_s0 <= t <= t_s1], [], None
    t_end = w.ddc0[-1][0] if w.ddc0 else t_resume
    want = 192 * 1000 / 238 * (max(0.0, t_key - w.start) + max(0.0, t_end - t_resume))
    # spec 654ad96f: the marks alone; T-B6-09's share (18 %) is for DDC0 with no DUC stream, from the sample-ready
    # service's budget, not here, where port 1029 is read whole while armed beside DDC0 (B10.7 item 3): information
    emit_marks(ctx, "before the key and after the resume, DDC0 at 192 ksps judged by the marks of T-B6-09: ",
               judge_marks(sk, len(pre) + len(post), w.status, s0, s1, want, None, win, edge, widths,
                           session_end=session_tail(ctx, getattr(getattr(w, 'h', None), 'port', None),
                                                    getattr(w, 'status_heads', []))),
               f" {tag}")
    share_info(ctx, sk, len(pre) + len(post), loss_share(ctx), f"before the key and after the resume {tag}")
    near = win + edge  # the upper bound over every skip that may lie between the answers
    lost = sum(n for _, n in near)
    dl = delta(s0, s1, "rx_lost")
    ctx.check(f"the pause's skip not counted: rx_lost risen by no more than the marked skips' packets plus one each "
              f"{tag}", dl is not None and dl <= lost + len(near),
              f"rx_lost +{dl}, {lost} packets in {len(near)} marked skips between the two GET_STATS answers"
              + (f" ({len(edge)} at their edges)" if edge else "")
              + (f"; the pause skipped {w.ddc0[r][1] - w.ddc0[r - 1][1] - 1}" if r else ""))
    during = [b for t, b in w.status if t_key + SETTLE_S <= t <= t_resume - SETTLE_S]
    ctx.check(f"byte 30 bit 0 clear during the pause {tag}", bool(during) and not any(b & 1 for b in during),
              f"{sum(b & 1 for b in during)} of {len(during)} status packets")


def unkeyed_info(ctx, s0, s1, sent, tag: str):
    names = ("gap_1029", "duc_not_tx", "drop_1029", "duc_fifo_drop")
    ctx.check(f"information (not judged): GET_STATS differences {tag}", True,
              ", ".join(f"{k} {delta(s0, s1, k)}" for k in names) + f"; busy_pass_max_us "
              f"{(s0 or {}).get('busy_pass_max_us')} -> {(s1 or {}).get('busy_pass_max_us')}; DUC packets sent {sent}")
    d_ntx = delta(s0, s1, "duc_not_tx")
    if d_ntx is not None and sent:
        path = ("port 1029 read and discarded (duc_not_tx near the packets sent)" if d_ntx >= 0.9 * sent else
                "port 1029 left unread in part or whole (item 3: duc_not_tx well below the packets sent)")
        ctx.check(f"information (not judged): the path the image takes {tag}", True, f"duc_not_tx +{d_ntx} of {sent}: {path}")


# ---- the emu-ddc0 diagnostic builds' 'TEST dl1:' console line (openg7250, 30 Dec): information beside the loss -----
DL1_TAG = "TEST dl1:"
DL1_NAMES = ("shed_budget", "shed_cap", "shed_both", "late", "ring_dropped", "entries", "entry_us", "svc_us",
             "busy_peak_us", "over_cap_ms", "carry_ms", "carry_peak_us", "entry_max_us", "svc_peak_us", "by_line_n",
             "by_line_us")
DL1_SUM = ("shed_budget", "shed_cap", "shed_both", "late", "ring_dropped")  # against rx_lost
DL1_BY_LINE = ("neither", "line 10 alone", "line 13 alone", "both")  # by_line_n's and by_line_us's order


def _num(v: str):
    try:
        return int(v)
    except ValueError:
        try:
            return float(v)
        except ValueError:
            return v


def parse_dl1(line: str) -> dict | None:
    """One 'TEST dl1:' line: its fields by name ('k=v' tokens by their name, bare tokens by DL1_NAMES' order; by_line_n
    and by_line_us as four values a/b/c/d); None where the line is not one."""
    i = line.find(DL1_TAG)
    if i < 0:
        return None
    out, pos = {}, 0
    for tok in line[i + len(DL1_TAG):].split():
        if "=" in tok:
            k, v = tok.split("=", 1)
        else:
            while pos < len(DL1_NAMES) and DL1_NAMES[pos] in out:
                pos += 1
            if pos >= len(DL1_NAMES):
                continue
            k, v = DL1_NAMES[pos], tok
        out[k] = [_num(x) for x in v.split("/")] if k.startswith("by_line") else _num(v)
    return out


def dl1_lines(ctx) -> list[dict] | None:
    """Every 'TEST dl1:' line of the console (this boot), parsed; None where console.log is not offered."""
    if "console.log" not in ctx.endpoint.get("fixtures", []):
        return None
    from .t_a3_emu import console_lines
    try:
        lines = console_lines(ctx)
    except (Skip, Blocked):
        return None
    return [d for d in (parse_dl1(str(e.get("line", ""))) for e in lines) if d is not None]


def dl1_detail(before: list[dict] | None, after: list[dict] | None, s0, s1) -> str:
    """The run's last dl1 line beside the loss: shed_budget + shed_cap + shed_both + late + ring_dropped against
    rx_lost, the difference named. With a dl1 line before the run as well, both sides over the run (differences);
    else the line's sum against rx_lost at the run's end. by_line in DL1_BY_LINE's order."""
    if after is None:
        return "not given (no console.log)"
    new = after[len(before or []):] if before is not None else after
    if not new:
        return "not given (no 'TEST dl1:' line: not an emu-ddc0 diagnostic build)"
    last, base = new[-1], (before[-1] if before else None)

    def total(d):
        return None if any(not isinstance(d.get(k), (int, float)) for k in DL1_SUM) else sum(d[k] for k in DL1_SUM)
    t1 = total(last)
    if base is not None and t1 is not None and total(base) is not None:
        ssum, lost, how = t1 - total(base), delta(s0, s1, "rx_lost"), "over the run (line differences, rx_lost risen)"
    else:
        ssum, lost, how = t1, (s1 or {}).get("rx_lost"), "the line's totals against rx_lost at the run's end"
    diff = None if None in (ssum, lost) else lost - ssum
    by = "; ".join(f"{k} " + ", ".join(f"{n} {v}" for n, v in zip(DL1_BY_LINE, last[k]))
                   for k in ("by_line_n", "by_line_us") if isinstance(last.get(k), list))
    fields = ", ".join(f"{k} {last[k]}" for k in DL1_NAMES if k in last and not k.startswith("by_line"))
    return (f"{' + '.join(DL1_SUM)} = {ssum} against rx_lost {lost}, difference (rx_lost less the sum) {diff} ({how}); "
            f"{fields}" + (f"; {by}" if by else "") + f"; {len(new)} dl1 line(s) in the run")


def dl1_info(ctx, before, s0, s1, tag: str) -> None:
    ctx.check(f"information (not judged): the emu-ddc0 diagnostic line (TEST dl1) beside the loss {tag}", True,
              dl1_detail(before, dl1_lines(ctx), s0, s1))


@test("T-B10-56")
@item4_after("T-B10-56")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_56(ctx: Ctx):
    """T-B10-56 in its console window (openg7250, 30 Dec; t_rx_loss.ConsoleWindow); the row itself in b10_56_body."""
    from .t_rx_loss import ConsoleWindow
    with ConsoleWindow(ctx, "T-B10-56"):
        b10_56_body(ctx)


def b10_56_body(ctx: Ctx):
    """0142 item 2 (B10.7 "DDC0 beside a DUC stream"): unkeyed, DDC0 at 192 ksps and the owner's DUC stream at 192 ksps
    for 10 s of radio time: DDC0 without a skip, rx_lost unchanged; gap_1029 (allowed to rise), duc_not_tx, bus.load
    and busy_pass_max_us reported, and which path (item 3) the counters show. Keyed half: at the key the reads of port
    1029 come first: no DUC0 underflow while keyed (an image that keys and runs DDC0; on the emulator the combined
    build). Read under 0145: "the reads of port 1029 come first" except the bounded DDC0 slot (only while the DUC FIFO
    holds at least 5 ms, within the 2 ms read bound); the check itself is unchanged."""
    from .p2 import EMU_DDC0
    offered, kmax = keyed_record(ctx)
    if not offered:
        raise Skip(EMU_DDC0)
    tag = "[unkeyed]"
    dl0 = dl1_lines(ctx)
    with Host(ctx.net) as h:
        owner(ctx, h, 192, arm=False)
        w, s0, s1, sent = unkeyed_run(ctx, h, UNKEYED_S)
        h.stop()
    from .t_rx_loss import never_delivered
    never_delivered(ctx, f"DDC0 at 192 ksps {tag}", len(w.ddc0), s0, s1)
    unkeyed_judged(ctx, w, s0, s1, tag, w.end)
    unkeyed_info(ctx, s0, s1, sent, tag)
    dl1_info(ctx, dl0, s0, s1, tag)
    keyed_half(ctx, kmax)


def keyed_half(ctx, kmax: int):
    """T-B10-56's keyed half: DDC0 at 192 ksps, keyed beside the DUC stream: no DUC0 underflow while keyed."""
    from .t_m3_caps import KEYED_WAIT_S, iq_feed, wait_keyed
    tag = "[keyed]"
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, 192, arm=True)
            w = Watch(ctx, h)
            with iq_feed(ctx, h, FEED_AMP), RadioKeepalive(ctx, h):
                w.run(0.3)
                key(o, h, True)
                if not ctx.check(f"keyed (TX_STATE bit 0) {tag}", w.keyed(KEYED_WAIT_S), "not keyed"):
                    key(o, h, False)
                    return
                t_key = w.now()
                w.run(KEYED_S)
                t_unkey = w.now()
                key(o, h, False)
                w.run(0.3)
            h.stop()
    except (Skip, Blocked) as e:
        ctx.part(f"the keyed half: {e}")
        return
    keyed_status = [b for t, b in w.status if t_key + SETTLE_S <= t <= t_unkey]
    ctx.check(f"while keyed, no DUC0 underflow (status byte 30 bit 2 clear) {tag}",
              bool(keyed_status) and not any(b & 4 for b in keyed_status),
              f"{sum(1 for b in keyed_status if b & 4)} of {len(keyed_status)} status packets while keyed")


@test("T-B10-57")
@item4_after("T-B10-57")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_57(ctx: Ctx):
    """T-B10-57 in its console window (openg7250, 30 Dec; t_rx_loss.ConsoleWindow); the row itself in b10_57_body."""
    from .t_rx_loss import ConsoleWindow
    with ConsoleWindow(ctx, "T-B10-57"):
        b10_57_body(ctx)


def b10_57_body(ctx: Ctx):
    """0142 item 3 (B10.7 "DDC0 beside a DUC stream"): with record tx bit 4 = 0 and the owner's DUC stream at 192
    ksps, DDC0 at 192 ksps unkeyed for 10 s of radio time runs without a skip, rx_lost unchanged; duc_not_tx rises by
    no more than the packets sent (the firmware may leave port 1029 unread); bus.load and gap_1029 reported."""
    from .p2 import EMU_DDC0
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
    if not rec.get(0x0C, 0) & 1:
        raise Skip(EMU_DDC0)
    if (rec.get(0x20, 0) >> 4) & 1:
        raise Skip("needs record tx bit 4 = 0 (TX not calibrated): this build has it set (the model unlocked); "
                   "the model locked or the emu-ddc0 build runs the row")
    tag = "[tx bit 4 = 0]"
    dl0 = dl1_lines(ctx)
    with Host(ctx.net) as h:
        owner(ctx, h, 192, arm=False)
        w, s0, s1, sent = unkeyed_run(ctx, h, UNKEYED_S)
        h.stop()
    from .t_rx_loss import never_delivered
    never_delivered(ctx, f"DDC0 at 192 ksps {tag}", len(w.ddc0), s0, s1)
    unkeyed_judged(ctx, w, s0, s1, tag, w.end)
    d = delta(s0, s1, "duc_not_tx")
    ctx.check(f"duc_not_tx rises by no more than the DUC packets sent {tag}",
              d is not None and sent is not None and 0 <= d <= sent, f"duc_not_tx +{d}, sent {sent}")
    unkeyed_info(ctx, s0, s1, sent, tag)
    dl1_info(ctx, dl0, s0, s1, tag)


# ---- T-B5-25: High Priority beside a DUC stream ------------------------------------------------------------------
WIRE_US = 121  # a 1444-byte High Priority packet on 100 Mbit/s with its framing (as T-B5-20)
SPACED_US = 10_000  # 0142: beside a DUC stream, item 2 holds for packets at least 10 ms apart


def hp_bursts(ctx, o, h: Host, tag: str) -> None:
    """The pair back to back (no third within 2 ms) and 20 packets 10 ms apart, each judged by hp_rx; placed in radio
    time with net.inject where offered, else paced by the host. The packets carry the owner's state (o.hp)."""
    fx = ctx.endpoint.get("fixtures", [])
    inject = "net.inject" in fx and "time.wait" in fx

    def hp_rx():
        st = stats_now(ctx)
        return None if st is None else st.get("hp_rx")

    def burst(name: str, offsets: list[int], n_want: int):
        o.idle(0.05)  # a keepalive, then none for 2 ms before the burst
        time.sleep(0.005)
        a = hp_rx()
        pkts = [high_priority(run=True, **o.hp)] * len(offsets)
        if inject:
            ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=offsets,
                        payloads=[x.hex() for x in pkts])
            ctx.fixture("time.wait", _timeout=60, us=max(offsets) + 5_000)
        else:
            t0 = time.perf_counter()
            for pkt, off in zip(pkts, offsets):
                while time.perf_counter() - t0 < off / 1e6:
                    pass
                h.s.sendto(pkt, ctx.net.dest(PORT_HP))
            time.sleep(0.01)
        z = hp_rx()
        got = None if a is None or z is None else z - a
        ctx.check(f"{name}: none lost, hp_rx +{n_want} {tag}", got == n_want, f"hp_rx {a} -> {z}")

    burst("two High Priority packets back to back, no third within 2 ms", [0, WIRE_US], 2)
    burst("20 High Priority packets 10 ms apart", [k * SPACED_US for k in range(20)], 20)
    ctx.notes.append(f"{tag} bursts placed in emulated time (net.inject, time.wait)" if inject else
                     f"{tag} bursts paced by the host")


@test("T-B5-25")
def t_b5_25(ctx: Ctx):
    """B2.3 "High Priority bursts", "Beside a DUC stream" (0142): while the owner streams DUC I&Q to port 1029 at 192
    ksps, two High Priority packets back to back with no third within 2 ms, and 20 packets 10 ms apart: none lost,
    hp_rx rises by exactly the number sent; keyed, gap_1029 does not rise. Unkeyed gap_1029 (DUC drops are allowed
    unkeyed, item 2), bus.load and busy_pass_max_us reported. The keyed half needs an image that keys (emu-keys with
    0142; DDC0 is not needed)."""
    from .t_m3_caps import KEYED_WAIT_S, iq_feed, wait_keyed
    with Host(ctx.net) as h:
        o = owner(ctx, h, 192, arm=False)
        with iq_feed(ctx, h, FEED_AMP):
            bus_load_start(ctx)
            o.idle(0.3)
            s0 = stats_now(ctx)
            hp_bursts(ctx, o, h, "[unkeyed]")
            s1 = stats_now(ctx)
            bus_load_info(ctx, "over the unkeyed bursts")
        ctx.check("information (not judged): unkeyed GET_STATS (gap_1029 may rise unkeyed, 0142 item 2)", True,
                  f"gap_1029 {delta(s0, s1, 'gap_1029')}, duc_not_tx {delta(s0, s1, 'duc_not_tx')}, busy_pass_max_us "
                  f"{(s0 or {}).get('busy_pass_max_us')} -> {(s1 or {}).get('busy_pass_max_us')}")
        h.stop()
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, 192, arm=True, wait="waits for an emu-keys image with 0142 (T-B5-25's keyed half)")
            with iq_feed(ctx, h, FEED_AMP):
                o.idle(0.2)
                key(o, h, True)
                if not ctx.check("keyed (TX_STATE bit 0) [keyed]", wait_keyed(ctx, o, h), "not keyed"):
                    key(o, h, False)
                    return
                k0 = stats_now(ctx)
                hp_bursts(ctx, o, h, "[keyed]")
                k1 = stats_now(ctx)
                key(o, h, False)
                o.idle(0.1)
            h.stop()
        flat(ctx, "keyed, gap_1029 does not rise (GET_STATS) [keyed]", k0, k1, "gap_1029")
    except (Skip, Blocked) as e:
        ctx.part(f"the keyed half: {e}")


# ---- T-B5-26: the end of a DUC stream (0143) -----------------------------------------------------------------------
STREAM_END_US = 25_000  # B2.3 "Beside a DUC stream" item 2: ended 25 ms after the last DUC packet (0143)
AFTER_END_US = STREAM_END_US + 5_000  # the burst's first packet 30 ms after the last DUC packet
AFTER_DISARM_US = 1_000  # "from the disarm on": the burst's first packet 1 ms after the disarm's answer
STREAM_S = 0.5  # the stream before its end, radio time
HP_STREAM_S = 0.01  # High Priority 10 ms apart while the stream runs (B2.3 host SHOULD)
SPACED_1MS_US = 1_000
KEEPALIVE_SETTLE_S = 0.03  # after the stream's keepalives stop, before hp_rx is read


def radio_idle(ctx, h: Host, seconds: float):
    """`seconds` of radio time, the host's socket drained."""
    clock = RadioClock(ctx)
    t0, w0 = clock.now(), time.monotonic()
    while clock.now() - t0 < seconds and time.monotonic() - w0 < seconds * WALL_PER_RADIO + 30:
        h.recv(0.05)


def radio_us(ctx) -> int:
    """The radio's absolute time in us: hw.observe t_us where offered (the emulator and the model; the clock that
    net.inject's placed times and an injected feed's next_us are in), else the host's monotonic clock. Not a fresh
    RadioClock: that counts from its own start, so set against hw.observe times it put the burst a whole uptime late
    (the model's run of 16 Dec: time.wait timed out once the model had run for more than 60 s)."""
    if "hw.observe" in ctx.endpoint.get("fixtures", []):
        t = (ctx.fixture("hw.observe") or {}).get("t_us")
        if t is not None:
            return int(t)
    return int(time.monotonic() * 1e6)


def last_duc_us(ctx, feed) -> int:
    """The radio time of the stream's last DUC packet, read once the feed is stopped: an injected feed's last placed
    packet (it runs ahead of the clock), else the time now (duc.feed and the host's feed send no more once stopped)."""
    from .t_m3_caps import IQ_PERIOD_US
    now = radio_us(ctx)
    nxt = getattr(feed, "next_us", None)
    return max(now, nxt - IQ_PERIOD_US) if isinstance(nxt, int) else now


def placed_burst(ctx, h: Host, pkt: bytes, offsets: list[int], first_at_us: int) -> str:
    """The burst's packets to port 1027, the first at radio time first_at_us (or as soon after as can be): net.inject
    with time.wait where offered, else paced by the host (radio time on a non-emulator). How it was placed."""
    fx = ctx.endpoint.get("fixtures", [])
    if "net.inject" in fx and "time.wait" in fx:
        lead = max(first_at_us - radio_us(ctx), 1_000)
        at = [lead + off for off in offsets]
        ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=at, payloads=[pkt.hex()] * len(at))
        ctx.fixture("time.wait", _timeout=60, us=max(at) + 5_000)
        return "net.inject"
    wait = (first_at_us - radio_us(ctx)) / 1e6
    if wait > 0:
        time.sleep(wait)
    t0 = time.perf_counter()
    for off in offsets:
        while time.perf_counter() - t0 < off / 1e6:
            pass
        h.s.sendto(pkt, ctx.net.dest(PORT_HP))
    time.sleep(0.01)
    return "host-paced"


def end_cycle(ctx, h: Host, o, name: str, offsets: list[int], disarm: bool, tag: str) -> None:
    """One stream and its end: the owner's DUC I&Q at 192 ksps for STREAM_S with High Priority packets 10 ms apart,
    then (disarm False) the stream stopped and the burst from AFTER_END_US after its last DUC packet, or (disarm True)
    the stream kept up, the owner's disarm and the burst from AFTER_DISARM_US after it; hp_rx +len(offsets)."""
    from .p2 import TX_ARM, TX_ARM_STATE, value
    from .t_m3_caps import iq_feed
    pkt = high_priority(run=True, **o.hp)
    with iq_feed(ctx, h, FEED_AMP) as feed:
        with RadioKeepalive(ctx, h, every=HP_STREAM_S):
            radio_idle(ctx, h, STREAM_S)
        # the last keepalive (up to 10 ms before) may still be on its way: read hp_rx only once it is counted (the
        # model's baseline run on 800c90ef, 16 Dec: the pair counted +3)
        radio_idle(ctx, h, KEEPALIVE_SETTLE_S)
        if disarm:
            # the write's own keepalive goes first (Host.write), so hp_rx is read after it; the feed runs on, so only
            # the disarm can have ended the stream
            st = value(h.write([(TX_ARM, 0)], 0.2), TX_ARM_STATE)
            if not ctx.check(f"disarmed by the owner (TX_ARM_STATE [3:0] = 0) {tag}", st is not None and st & 0xF == 0,
                             f"TX_ARM_STATE {st}"):
                return
        a = stats_now(ctx)  # no High Priority packet from here to the burst
        if disarm:
            how = placed_burst(ctx, h, pkt, offsets, radio_us(ctx) + AFTER_DISARM_US)
    if not disarm:
        how = placed_burst(ctx, h, pkt, offsets, last_duc_us(ctx, feed) + AFTER_END_US)
    z = stats_now(ctx)
    d = delta(a, z, "hp_rx")
    ctx.check(f"{name}: none lost, hp_rx +{len(offsets)} {tag}", d == len(offsets),
              f"hp_rx {'not read' if d is None else '+' + str(d)} ({how})")
    o.idle(0.05)


def end_case(ctx, disarm: bool, tag: str) -> None:
    """The pair and the 20 packets 1 ms apart, each after a stream of its own (a fresh session each, armed where the
    image arms: armed, the owner's DUC I&Q feeds the DUC; B10.7 "DDC0 beside a DUC stream")."""
    for name, offsets in (("two High Priority packets back to back, no third within 2 ms", [0, WIRE_US]),
                          ("20 High Priority packets 1 ms apart", [k * SPACED_1MS_US for k in range(20)])):
        with Host(ctx.net) as h:
            try:
                o = owner(ctx, h, 192, arm=True, wait="waits for an image that arms (T-B5-26)")
                armed = True
            except (Skip, Blocked) as e:
                if disarm:
                    raise
                ctx.notes.append(f"{tag} not armed ({e}): the DUC I&Q never fed the DUC, so no stream ran; the case "
                                 "shows only that the 1 ms figure holds")
                o, armed = owner(ctx, h, 192, arm=False), False
            end_cycle(ctx, h, o, name, offsets, disarm, tag + ("" if armed else " [not armed]"))
            if not disarm and armed:
                from .p2 import TX_ARM
                h.write([(TX_ARM, 0)], 0.1)
            h.stop()


@test("T-B5-26")
def t_b5_26(ctx: Ctx):
    """B2.3 "Beside a DUC stream" items 1 to 3 (0143): the owner streams DUC I&Q to port 1029 at 192 ksps, unkeyed,
    with High Priority packets 10 ms apart, then stops the stream; from 25 ms after its last DUC packet (here 30 ms,
    placed in radio time with net.inject where offered) two High Priority packets back to back with no third within
    2 ms, and 20 packets 1 ms apart: none lost, hp_rx rises by exactly the number sent. The same with the stream kept
    up and the owner's disarm (B10.7 "DDC0 beside a DUC stream" item 3: the DUC I&Q no longer feeds the DUC), from the
    disarm on (1 ms after hp_rx is read once the disarm is answered). Armed where the image arms; an image that cannot arm runs the stop case unarmed (no
    stream ran: a note) and gives the disarm case as a part."""
    end_case(ctx, disarm=False, tag="[stream stopped]")
    try:
        end_case(ctx, disarm=True, tag="[disarmed]")
    except (Skip, Blocked) as e:
        ctx.part(f"the disarm case: {e}")


# ---- T-B6-29: a DDC0 set-up while armed waits for the safe state (0144) -----------------------------------------------
REASON_SETUP_WAIT = 16  # STREAM_STATUS DDC0: set-up waits for the safe state (Table B8-3, 0144)
F_START, F_NEW, F_NEWEST = 7.1e6, 7.15e6, 7.2e6
RATE_BITS = {48: 0, 96: 1, 192: 2, 384: 3}  # record ddc rates mask (0x10)
HOLD_S = 0.5  # armed with the change held, radio time
RESUME_S = 1.0  # after the disarm


def count_ceiling(seconds: float, rate: int) -> int:
    """The most DDC0 packets for `seconds` of radio time at `rate` (rate / 238 per second, plus the tolerance)."""
    return int((seconds * (1 + COUNT_SHARE) + COUNT_SLACK_S) / period_s(rate)) + 1


def first_steps(ctx, w: Watch, i: int) -> set | None:
    """The counter's steps per sample in DDC0 packet i (rx.signal counter; the form found on the stream's packets)."""
    from .t_b5_more import iq_form, iq_of, steps_of
    form = iq_form([d for d in w.data if len(d) == 1444])
    if form is None or i >= len(w.data):
        return None
    _, n_of, _ = form
    return steps_of([n_of(a, b) for a, b in iq_of(w.data[i])])


def held_case(ctx, kind: str, first, second, end_rate: int, end_note: str):
    """DDC0 at 48 ksps, armed and not keyed, no DUC stream: `first` then `second` (each a function of (o, h) that
    sends the change) while armed; then the disarm. Judged: reason 16 and its push, no DDC0 packet while held, the
    resume after the disarm at end_rate with at least one number skipped, byte 30 bit 0 clear, rx_lost and rx_late
    unchanged; with the counter signal the first packet after the resume holds samples of the new set-up only."""
    from .p2 import TX_ARM, TX_ARM_STATE, value
    tag = f"[{kind}]"
    counter = "rx.signal" in ctx.endpoint.get("fixtures", [])
    with Host(ctx.net) as h:
        h.feed_iq = h.ask_iq = False  # no DUC stream (the bench's own quiet feed off)
        o = owner(ctx, h, 48, arm=True, wait="waits for the emulator keying and DDC0 build (Annex P; T-B6-29)")
        w = Watch(ctx, h, keep=counter)
        if counter:
            ctx.fixture("rx.signal", kind="counter")
        try:
            with RadioKeepalive(ctx, h):
                w.run(0.5)
                s0 = stats_now(ctx)
                t_change = w.now()
                first(o, h)
                w.run(SETTLE_S)
                r1 = w.reason()
                w.run(HOLD_S / 2)
                second(o, h)
                w.run(HOLD_S / 2)
                r2 = w.reason()
                st = value(h.write([(TX_ARM, 0)], 0.2), TX_ARM_STATE)
                t_disarm = w.now()
                w.run(RESUME_S)
                t_end = w.now()
                r3 = w.reason()
                s1 = stats_now(ctx)
        finally:
            if counter:
                ctx.fixture("rx.signal", kind="off")
        h.stop()
    ctx.eq(f"while armed after the change, STREAM_STATUS DDC0 reads reason 16, not running {tag}",
           None if r1 is None else r1, REASON_SETUP_WAIT)
    ctx.check(f"and it is pushed on change (B8.2) {tag}",
              any(t >= t_change and v & 0x7F == REASON_SETUP_WAIT and not v >> 7 & 1 for t, v in w.pushes),
              f"STREAM_STATUS pushes after the change: {[hex(v) for t, v in w.pushes if t >= t_change][:4]}")
    ctx.eq(f"after the second change, still reason 16 {tag}", r2, REASON_SETUP_WAIT)
    ctx.check(f"disarmed (TX_ARM_STATE [3:0] = 0) {tag}", st is not None and st & 0xF == 0, f"TX_ARM_STATE {st}")
    held = [s for t, s in w.ddc0 if t_change + SETTLE_S <= t <= t_disarm]
    ctx.check(f"no DDC0 packet while the set-up waits {tag}", not held,
              f"{len(held)} DDC0 packets from {SETTLE_S:g} s after the change to the disarm")
    pre = [(i, s) for i, (t, s) in enumerate(w.ddc0) if t < t_change]
    post = [(i, t, s) for i, (t, s) in enumerate(w.ddc0) if t > t_disarm]
    ctx.check(f"after the disarm DDC0 resumes {tag}", bool(post) and bool(pre), f"{len(pre)} before, {len(post)} after")
    ctx.eq(f"after the disarm, STREAM_STATUS DDC0 running, reason 0 {tag}", r3, 0)
    if pre and post:
        last, first_ = pre[-1][1], post[0][2]
        step = (first_ - last) & 0xFFFFFFFF
        ctx.check(f"its first number skips at least one past the last one sent {tag}", 2 <= step < 1 << 31,
                  f"last before {last}, first after {first_}")
        span = t_end - post[0][1]
        n = len(post)
        lo, hi = count_floor(span, end_rate), count_ceiling(span, end_rate)
        ctx.check(f"it resumes at {end_rate} ksps ({end_note}) {tag}", lo <= n <= hi and not skips([s for _, _, s in post]),
                  f"{n} packets in {span:.3f} s (from {lo} to {hi}); steps other than 1: {skips([s for _, _, s in post])[:3]}")
        if counter:
            st_ = first_steps(ctx, w, post[0][0])
            want = {next(k for k, v in STEPS_OF.items() if v == end_rate)}
            ctx.check(f"the first packet after the resume holds samples of the new set-up only (counter step) {tag}",
                      st_ == want, f"steps {st_}, want {want}")
    ctx.check(f"status byte 30 bit 0 clear throughout {tag}", bool(w.status) and not any(b & 1 for _, b in w.status),
              f"{sum(b & 1 for _, b in w.status)} of {len(w.status)} status packets")
    flat(ctx, f"rx_lost and rx_late unchanged (GET_STATS) {tag}", s0, s1, "rx_lost", "rx_late")


STEPS_OF = {8: 48, 4: 96, 2: 192, 1: 384}  # the counter's step per sample: the rate (t_b5_more.STEPS)


@test("T-B6-29")
def t_b6_29(ctx: Ctx):
    """0144 (B6.1, B6.5, B6.8; B11.7; Table B8-3): DDC0 at 48 ksps, TX armed and not keyed, no DUC stream. Rate: a
    DDC-specific packet with rate 96, then a second change, 192 where offered (else a retune): STREAM_STATUS DDC0
    reason 16, pushed on change, no DDC0
    packet until the disarm; after the disarm DDC0 resumes at the newest set-up, its first number skipping at least
    one, byte 30 bit 0 clear, rx_lost and rx_late unchanged. Retune: a High Priority packet with a new DDC0 frequency,
    then a newer one: the same; that DDC0 is tuned to the newest frequency the bench cannot see (a note). With the
    counter signal (rx.signal) the first packet after the resume holds samples of the new rate only. On the emulator
    the keying and DDC0 build (Annex P)."""
    offered, _ = keyed_record(ctx)
    if not offered:
        raise Skip(f"{WAIT_COMBINED} (DDC0 not offered: record streams bit 0 clear)")
    with Host(ctx.net) as h:
        mask = need_record(ctx, h).get(0x10, 0)
    rates = [r for r, b in RATE_BITS.items() if mask >> b & 1]
    if 48 not in rates or 96 not in rates:
        raise Skip(f"needs 48 and 96 ksps offered (record ddc rates {rates})")
    newest = 192 if 192 in rates else 96

    def to(rate):
        return lambda o, h: h.send(PORT_DDC, ddc_specific(rate, True))

    def retune(o, h, f):
        o.hp = dict(o.hp, ddc0_hz=f)
        h.hp_kw = dict(o.hp)
        h.keepalive(**o.hp)

    second = to(newest) if newest != 96 else (lambda o, h: retune(o, h, F_NEW))
    held_case(ctx, "rate", to(96), second, newest,
              "the newest of 96 and 192" if newest != 96 else "96, with a retune as the second change")

    held_case(ctx, "retune", lambda o, h: retune(o, h, F_NEW), lambda o, h: retune(o, h, F_NEWEST), 48,
              "the rate unchanged")
    ctx.notes.append(f"[retune] DDC0 tuned to the newest frequency ({F_NEWEST / 1e6:g} MHz) after the disarm: not "
                     "visible to the bench (no tone at a known frequency); reason 16, the pause and the resume judged")


# ---- T-B10-58: the bounded DDC0 slot keyed, the DUC FIFO under 5 ms (0145) ---------------------------------------
SLOT_FIFO_MS = 5.0  # B10.7 "DDC0 beside a DUC stream" item 1 (0145): a DDC0 slot only with at least 5 ms in the FIFO
LOW_LEAD_MS = 3.0  # T-B10-58: the FIFO held at about this, under 5 ms and above 0
LOW_S = 1.0  # keyed with the FIFO low, radio time
SAMPLES_PER_MS = 192  # DUC I&Q at 192 ksps


EMU_DUC_FIFO_USED = False  # openg7250, 20 Dec: emu's duc.fifo is no evidence (no build writes TX I/Q to the FPGA, so
# it reads 0 by design); the image's own depth in the status packet is (status_depth). The code stays for later.


def fifo_emu(ctx) -> bool:
    """emu's duc.fifo (emu/bench c950dd1e) in use: a FIFO model the bench starts empty (action start), reads, pages
    the log of and stops; the reference model's duc.fifo {} answers at once with its own FIFO (fill in samples). Off
    while EMU_DUC_FIFO_USED is false."""
    return EMU_DUC_FIFO_USED and "duc.fifo" in ctx.endpoint.get("fixtures", []) and not is_model(ctx.endpoint)


def fifo_read(ctx) -> dict | None:
    """duc.fifo's state; None where not offered, or where emu refuses it (not started)."""
    if "duc.fifo" not in ctx.endpoint.get("fixtures", []):
        return None
    if not is_model(ctx.endpoint) and not fifo_emu(ctx):
        return None  # emu's FIFO model, not used (EMU_DUC_FIFO_USED)
    try:
        return (ctx.fixture("duc.fifo", action="read") if fifo_emu(ctx) else ctx.fixture("duc.fifo")) or {}
    except Skip:
        return None


def fifo_ms(ctx) -> float | None:
    """The DUC FIFO's level in ms of samples at 192 ksps: emu's queued_us, the model's fill in samples; None where not
    read."""
    r = fifo_read(ctx)
    if r is None:
        return None
    if r.get("queued_us") is not None:
        return r["queued_us"] / 1000
    f = r.get("fill")
    return None if f is None else f / SAMPLES_PER_MS


def fifo_start(ctx) -> None:
    """emu: the FIFO model started empty at 192 ksps, before the arm, the key and the feed (it counts the samples the
    image passes on from then on); one left running by an earlier run stopped first. Nothing on the model."""
    if fifo_emu(ctx):
        fifo_stop(ctx)
        ctx.fixture("duc.fifo", action="start", rate_ksps=SAMPLES_PER_MS)


def fifo_stop(ctx) -> dict | None:
    """emu: stop the FIFO model (its last state, running false); None on the model or if it was not running."""
    if not fifo_emu(ctx):
        return None
    try:
        return ctx.fixture("duc.fifo", action="stop")
    except Skip:
        return None


def fifo_log(ctx) -> tuple[list, int]:
    """emu: the FIFO model's change log, every page ({action: log, from: N}, on from next), and the entries it dropped
    (it keeps 20000)."""
    entries, n, dropped = [], 0, 0
    for _ in range(10):
        r = ctx.fixture("duc.fifo", **{"action": "log", "from": n}) or {}
        page = r.get("entries") or []
        entries += page
        dropped = r.get("dropped", dropped) or 0
        nxt = r.get("next")
        if not page or nxt is None or nxt <= n:
            break
        n = nxt
    return entries, dropped


def fifo_log_info(ctx, t0_us, t1_us, tag: str) -> None:
    """Information (not judged): emu's FIFO-model events from t0_us to t1_us (radio time): counts by event and the
    level's range (the model's assumptions, not hardware facts)."""
    if not fifo_emu(ctx) or t0_us is None or t1_us is None:
        return
    try:
        entries, dropped = fifo_log(ctx)
    except Skip as e:
        ctx.check(f"information (not judged): the FIFO model's log (duc.fifo) {tag}", True, f"not read: {e}")
        return
    inside = [e for e in entries if t0_us <= e.get("t_us", -1) <= t1_us]
    counts = {}
    for e in inside:
        counts[e.get("event")] = counts.get(e.get("event"), 0) + 1
    q = [e["queued"] for e in inside if e.get("queued") is not None]
    ctx.check(f"information (not judged): the FIFO model's log while held low (duc.fifo) {tag}", True,
              f"{counts}; queued {min(q, default=None)} to {max(q, default=None)} samples; {dropped} entries dropped")


SLOT_DEPTH = 960  # 5 ms at 192 ksps: under it no DDC0 slot (0145)
LEAD_DEPTH = 1920  # 10 ms at 192 ksps: the host's I&Q at least this far ahead (0145's host note)
STATUS_FILL = 0xB9  # record status_fill; bit 8: bytes 31-36 filled
DEPTH_FILL_BIT = 8


def status_depth(ctx) -> bool:
    """The record says status bytes 31-36 are filled (status_fill bit 8): the image's DUC buffer depth in samples in
    bytes 35-36 of every status packet (B9.2, 0004; fw-m4, 20 Dec: DucFifo::len_samples when the packet is built)."""
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
    return bool(rec.get(STATUS_FILL, 0) >> DEPTH_FILL_BIT & 1)


def depths(w: Watch, t0: float, t1: float) -> list[int]:
    """The status packets' DUC depths (samples) received from t0 to t1 (radio time)."""
    return [d for t, d in w.depth if t0 <= t <= t1]


def last_depth_ms(w: Watch) -> float | None:
    """The latest status packet's DUC depth in ms (a status packet every 1 ms keyed)."""
    return w.depth[-1][1] / SAMPLES_PER_MS if w.depth else None


def lead_ok(ctx, w: Watch, t0: float, t1: float, tag: str) -> None:
    """0145's host note, the precondition of the keyed runs at or below ddc0_keyed_max: the host's I&Q at least 10 ms
    ahead, judged as the image's DUC depth at or above 1920 samples in every status packet from t0 to t1 (bytes
    35-36); where the image reports no depth, information."""
    ds = depths(w, t0, t1)
    if not w.depth:
        ctx.check(f"information (not judged): the DUC depth while keyed (status bytes 35-36) {tag}", True,
                  "not reported (status packets of 36 bytes or fewer)")
        return
    ctx.check(f"the host's I&Q at least 10 ms ahead while keyed: the DUC depth at or above {LEAD_DEPTH} samples in "
              f"every status packet (bytes 35-36) {tag}", bool(ds) and min(ds) >= LEAD_DEPTH,
              f"{len(ds)} packets, {min(ds, default=None)} to {max(ds, default=None)} samples")


class DucGapFeed:
    """emu: the owner's DUC I&Q by duc.feed on the radio clock, with a gap: duc.feed runs until stopped, so a gap is a
    stop, a wait and a start again with seq_start = last_seq + 1, the numbers contiguous (openg7250, 20 Dec)."""

    def __new__(cls, ctx, h: Host, amp: float):
        from .t_m3_caps import DucFeed

        class _Feed(DucFeed):
            running, gaps = False, []
            native = None  # duc.feed pause_us and ahead (emu, 26 Dec): None until probed, then True or False

            def _native(self, **args) -> dict | None:
                """duc.feed's pause_us or ahead, probed once: the first call that errs other than 'not running' or
                'busy', or answers without the new reply's fields, marks them not offered (None, the stop and start
                path then); 'not running' and 'busy' are the bench's own order and raised."""
                if self.native is False:
                    return None
                try:
                    r = self.ctx.fixture("duc.feed", **args) or {}
                except Skip as e:
                    if self.native is None and not any(k in str(e) for k in ("not running", "busy")):
                        self.native = False
                        return None
                    raise
                if r.get("resume_us" if "pause_us" in args else "last_us") is None:
                    self.native = False
                    return None
                self.native = True
                return r

            def pause_for(self, us: int) -> dict | None:
                """duc.feed {pause_us}: no packet for us of radio time from the call's own radio time, then the next
                number at t0 + us; one call, so the gap is us whatever the host's speed (emu's untimed bus, 26 Dec:
                each stop and start about 65 to 81 ms of radio time). None where not offered."""
                r = self._native(pause_us=max(1, min(10_000_000, int(us))))
                if r is not None:
                    self.gaps.append(r["resume_us"] - r["t_us"])
                return r

            def ahead(self, n: int) -> dict | None:
                """duc.feed {ahead, spacing_us}: n packets more, TOPUP_SPACING_US apart from the call's radio time, the
                regular ticks on their grid, so a net gain of n with no stop. None where not offered."""
                n = max(1, min(64, n))
                r = self._native(ahead=n, spacing_us=TOPUP_SPACING_US)
                if r is not None:
                    self.top_ups.append(n)
                    self.sent.append(n)
                return r

            def start(self):
                r = super().start()
                self.running = True
                return r

            def pause(self) -> dict:
                r = self.ctx.fixture("duc.feed", stop=True) or {}
                self.running, self.stopped = False, r
                self.seq_start = int(r.get("last_seq", self.seq_start - 1)) + 1
                return r

            def resume(self) -> dict:
                r = self.start()
                t0, t1 = (self.stopped or {}).get("t_us"), (r or {}).get("t_us")
                self.gaps.append(None if t0 is None or t1 is None else t1 - t0)
                return r

            def top_up(self, n: int) -> None:
                """n packets more ahead: the feed stopped, the packets on the numbers that follow, the feed started
                again after them (duc.feed has no burst). With net.inject they are placed TOPUP_SPACING_US apart in
                radio time (topup_count of them, so the net gain is n packets), then time.wait to past the last, so
                the feed's next packet comes after them; elsewhere sent by the host at once. The count of dedd9601
                (openg7250's go, 25 Dec): sent at once, the top-up's burst left gap_1029 +2 and the depth at 1392
                samples, short of 10 ms."""
                from .t_m3_caps import PORT_DUCIQ, packet
                if self.ahead(n) is not None:
                    return
                self.pause()
                paced = "net.inject" in self.ctx.endpoint.get("fixtures", [])
                m = topup_count(n) if paced else n
                pk = [packet(self.seq_start + i, lambda k: self.amp, 240 * (self.seq_start + i - 1)) for i in range(m)]
                if paced:
                    at = [TOPUP_LEAD_US + k * TOPUP_SPACING_US for k in range(m)]
                    r = self.ctx.fixture("net.inject", host=0, from_port=self.h.port, to_port=PORT_DUCIQ, at_us=at,
                                         payloads=[b.hex() for b in pk]) or {}
                    if len(r.get("t_us") or []) != m:
                        raise RuntimeError(f"net.inject placed {len(r.get('t_us') or [])} of {m} DUC I&Q packets")
                    self.ctx.fixture("time.wait", us=at[-1] + TOPUP_SPACING_US)
                else:
                    for b in pk:
                        self.h.send(PORT_DUCIQ, b)
                self.seq_start += m
                self.top_ups.append(n)
                self.sent.append(m)
                self.resume()

            def __exit__(self, *exc):
                if self.running:
                    return super().__exit__(*exc)
                self.result = getattr(self, "stopped", None)
                return False
        f = _Feed(ctx, h, amp)
        f.gaps, f.top_ups, f.sent = [], [], []
        return f


TOPUP_SPACING_US = 500  # T-B10-58: a top-up's packets this far apart (2.5 times the nominal rate), not at once
TOPUP_LEAD_US = 1000  # the first top-up packet this long after net.inject's receipt


def topup_count(n: int) -> int:
    """The packets to place TOPUP_SPACING_US apart for a net gain of n packets: the feed is stopped from the lead to
    one spacing after the last, so each placed packet gains PACKET_MS less the spacing, the lead lost once."""
    per = PACKET_MS - TOPUP_SPACING_US / 1000
    return max(1, math.ceil((n * PACKET_MS + TOPUP_LEAD_US / 1000) / per))


DRAIN_MARGIN_MS = 60.0  # emu: drained by the watch to this above the target, then by time.wait to it
LOW_HIGH_MS = 4.5  # emu: hold_low drains again where the mean is above this
DRAIN_MIN_MS = SLOT_DEPTH / SAMPLES_PER_MS  # emu: drained only from 5 ms on: under it the FIFO is already held (0145)


PAST_STEP_S = 0.01  # watch_past: watched in steps this long until the radio time is past the pause's end
PAST_TRIES = 1000  # and at most this many steps


def watch_past(ctx, w: Watch, until_us: int | None, seconds: float) -> None:
    """Watch until the radio time (hw.observe) is past until_us, the native pause's resume_us (gate 355 N1: the pause
    runs on radio time, the watch need not); without hw.observe or until_us, a watch of `seconds`."""
    if until_us is None or "hw.observe" not in ctx.endpoint.get("fixtures", []):
        w.run(seconds)
        return
    for _ in range(PAST_TRIES):
        if radio_us(ctx) >= until_us:
            return
        w.run(PAST_STEP_S)


def drain_emu(ctx, w: Watch, feed, tries: int = 3, level=None) -> float | None:
    """emu: drain the FIFO to about LOW_LEAD_MS with the feed stopped, only where the level is at or above
    DRAIN_MIN_MS (5 ms, the precondition's own bound). The restart is timed from the stop's own radio time (duc.feed
    stop's t_us): the depth falls 1 ms a ms with the feed stopped, so the feed starts again at t_stop + (level -
    LOW_LEAD_MS), less the start call's radio time as last measured (before the first, as long as the calls since
    the stop took); time.wait covers only what is left of that at
    the radio time read after the stop (hw.observe), none where nothing is. Without hw.observe the wait is the drain
    less the chain's radio time as last measured (the gap less the wait). A long drain runs by the watch first (the
    keepalive and the stream go on), then the level read fresh. A gap longer than the level at the stop ran the FIFO
    dry: a bench pacing note (the count's first try at 660a2a4e: drained from 4.00 ms, the stop, a level read, the
    time.wait and the start took about 0.9 s of host time, 54.95 ms of radio time, and 50 status packets read
    underflow). `level`: the level in ms now (the latest status depth after a short watch; fifo_ms where not
    given). Where duc.feed offers pause_us (feed.pause_for), the drain is one such pause of (level - LOW_LEAD_MS),
    watched through; the stop and start path only where not."""
    level = level or (lambda: fifo_ms(ctx))
    clock = "hw.observe" in ctx.endpoint.get("fixtures", [])
    f = level()
    for _ in range(tries):
        if f is None or f < DRAIN_MIN_MS:
            break
        r = feed.pause_for(int((f - LOW_LEAD_MS) * 1000)) if getattr(feed, "pause_for", None) else None
        if r is not None:
            watch_past(ctx, w, r.get("resume_us"), (f - LOW_LEAD_MS) / 1000)  # the pause runs out on the radio clock
            w.run(0.05)
            f = level()
            continue
        f_stop = f
        t_stop = (feed.pause() or {}).get("t_us")
        coarse = f - LOW_LEAD_MS - DRAIN_MARGIN_MS
        t_ref, stop_cost = t_stop, None
        if coarse > 0:
            if clock and t_stop is not None:  # gate 353 N1: the stop's own radio time, the first start estimate
                stop_cost = max(0, radio_us(ctx) - t_stop)
            w.run(coarse / 1000)
            t_ref = radio_us(ctx) if clock else None
            f = level() or 0.0  # gate 353 N2: read after t_ref, so a little lower than at t_ref: lands a bit high
            # (the safe side: hold_low drains again above LOW_HIGH_MS)
        drain_us = max(0.0, f - LOW_LEAD_MS) * 1000
        now = radio_us(ctx) if clock and t_ref is not None else None
        if now is not None:
            start = getattr(feed, "start_cost_us", None)
            if start is None:  # not measured yet: as long as the calls since the stop took (after a long drain the
                # stop's own cost, gate 353 N1), never more drain
                start = now - t_ref if t_ref == t_stop else (stop_cost or 0)
            left = int(t_ref + drain_us - start - now)
        else:
            left = int(drain_us - getattr(feed, "chain_cost_us", 0))
        left = max(0, left)
        if left:
            ctx.fixture("time.wait", us=left)
        t_go = (feed.resume() or {}).get("t_us")
        if t_go is not None and now is not None:
            feed.start_cost_us = max(0, t_go - (now + left))
        if t_go is not None and t_stop is not None:
            gap = t_go - t_stop
            if coarse <= 0:
                feed.chain_cost_us = max(0, gap - left)
            if gap > f_stop * 1000:
                ctx.notes.append(f"T-B10-58: the bench's drain ran the DUC FIFO dry: the feed stopped {gap / 1000:.2f} "
                                 f"ms of radio time with {f_stop:.2f} ms in it (the fixture calls' own radio time), a "
                                 "bench pacing fault, not the image's")
        w.run(0.05)
        f = level()
    return f


LOW_MIN_MS = 1.5  # emu: a mean depth below this after the drain is topped up
HOLD_CHECK_S = 0.05  # emu: watched after each step; its last HOLD_WINDOW_S judged
HOLD_WINDOW_S = 0.04
PACKET_MS = 1.25  # one DUC packet, 240 samples at 192 ksps


def hold_low(ctx, w: Watch, feed, level, tries: int = 4) -> list[str]:
    """emu: after drain_emu, the depth checked over the last HOLD_WINDOW_S of a short watch and corrected until no
    status packet reads 0, the mean is at least LOW_MIN_MS and every depth is under SLOT_DEPTH. Too low: topped up by
    the packets missing to LOW_LEAD_MS (DucGapFeed.top_up); too high: drained again. emu's job 3683aa56 (tb 48b18d20):
    the drain overshot, the low interval read 0 to 576 samples and 333 of the key's 1038 status packets read 0 (the
    feed's restart and its first packet's way through the bus come after the time.wait), so the underflow was the
    bench's. The steps taken are returned for the information line."""
    steps = []
    for _ in range(tries):
        w.run(HOLD_CHECK_S)
        ds = depths(w, w.now() - HOLD_WINDOW_S, w.now())
        if not ds:
            steps.append("no depth read")
            return steps
        lo, hi, mean = min(ds), max(ds), sum(ds) / len(ds) / SAMPLES_PER_MS
        if lo > 0 and mean >= LOW_MIN_MS and hi < SLOT_DEPTH:
            steps.append(f"held {lo} to {hi} samples")
            return steps
        if hi >= SLOT_DEPTH or mean > LOW_HIGH_MS:
            steps.append(f"{lo} to {hi} samples: drained again")
            drain_emu(ctx, w, feed, level=level)
            continue
        n = max(1, math.ceil((LOW_LEAD_MS - mean) / PACKET_MS))
        steps.append(f"{lo} to {hi} samples: topped up by {n} packets")
        feed.top_up(n)
    steps.append("not settled")
    return steps


class GapFeed:
    """The owner's DUC I&Q at 192 ksps paced by the host (t_m3_caps.Load, the host's clock being the radio's: the
    model), with a gap in time (gap) that drains the FIFO by that much, the numbers contiguous. Injected chunks do not
    hold the level: their placement jitters by the call's latency, and the level wandered to 0 (the model's run of 19
    Dec); the host's pacing keeps the nominal rate exactly."""

    def __new__(cls, ctx, h: Host, amp: float):
        from .t_m3_caps import Load, scale

        class _Feed(Load):
            shift_s, catching = 0.0, False

            def run(self):
                t0 = time.perf_counter()
                period, least = 0.00125 / scale(), TOPUP_SPACING_US / 1e6 / scale()
                last = -1.0
                while not self.stop_ev.is_set():
                    now = time.perf_counter() - t0
                    due = now >= self.n * period + self.shift_s
                    if not due:
                        self.catching = False  # the move ahead caught up: the schedule as before
                    if due and (not self.catching or now - last >= least):
                        from .t_m3_caps import PORT_DUCIQ, packet
                        self.h.send(PORT_DUCIQ, packet(self.n + 1, lambda k: self.amp, 240 * self.n))
                        self.n += 1
                        last = now
                    else:
                        time.sleep(0.0002)

            def __enter__(self):
                self.h._own_iq = True  # the host's own quiet feed stays off: this one is the test's
                self.h._stop_feed()
                return super().__enter__()

            def gap(self, us: int):
                self.shift_s += us / 1e6

            def ahead(self, us: int):
                """us of samples sent ahead of the nominal rate (0148's further run), the catch-up no closer than
                TOPUP_SPACING_US a packet (not at once: the count of dedd9601, openg7250's go 25 Dec); only this catch-up,
                the rest of the schedule as before (a host stall's catch-up unchanged)."""
                self.catching = True
                self.shift_s -= us / 1e6
        return _Feed(h, amp)


class NotHeld(Exception):
    """T-B10-58: the bench did not hold the DUC FIFO under 5 ms (its precondition); low_run retries once."""


def low_run(ctx, tag: str, **kw) -> None:
    """low_lead_run with its precondition (the FIFO held under 5 ms) retried once, then a runner fault: a miss is the
    bench's pacing, not the image's (openg7250, 22 Dec: the model's run under load on m5cmini, 852 to 2163 samples)."""
    try:
        return low_lead_run(ctx, tag, **kw)
    except NotHeld as e:
        ctx.notes.append(f"T-B10-58: run again, {e}")
    try:
        return low_lead_run(ctx, f"{tag} (again)", **kw)
    except NotHeld as e:
        raise RunnerFault(f"pacing: {e}, twice") from None


REASON_SHORT = 17  # STREAM_STATUS DDC0: I&Q not far enough ahead, the planned pause below the DUC margin (0148)
RESUME_LOW_S = 0.5  # T-B10-58's resume run: keyed with the FIFO low, then the I&Q moved ahead
RESUMED_S = 0.5  # and watched this long after the move
UP_MS = 12.0  # the I&Q moved this far ahead (0148's further run: at least 10 ms)
UP_TRIES = 2  # moved again once if the depth after the move is short of 10 ms
UP_CHECK_S = 0.05  # the depth read this long after each move
ABOVE_RATE = 192  # T-B10-58's run above ddc0_keyed_max (48): reason 15, not 17


def judge_b10_58(ctx, w: Watch, t_low: float, t_end: float, held: list, reasons: list, s0, s1, tag: str,
                 t_up: float | None = None, after: list | None = None) -> None:
    """T-B10-58 under 0148 (spec 06f58d88), from t_low (the FIFO under 5 ms) to t_end (the unkey; in the resume run
    the move ahead at t_up): the FIFO held between 0 and 5 ms (the precondition); no DDC0 packet (no slot ahead of
    port 1029); the reason 17 pause as a planned pause: STREAM_STATUS DDC0 reason 17 (not 15), byte 30 bit 0 clear,
    rx_lost and rx_late unchanged, the pause's end a skip of at least one packet; no DUC0 underflow (byte 30 bit 2)
    and gap_1029 flat. `held`: the image's DUC depths (samples, status bytes 35-36) in the low interval. The resume
    run (t_up given): the depth at or above 1920 samples after the move (the precondition), reason 17 cleared to
    running (`after`: the reasons read after the move), the packets after the resume contiguous."""
    detail = f"{len(held)} packets, {min(held, default=None)} to {max(held, default=None)} samples"
    if not (held and max(held) < SLOT_DEPTH):  # the bench's precondition, not the image's: retried, then a fault
        raise NotHeld(f"the DUC FIFO not held under 5 ms while keyed {tag}: {detail}")
    ups = depths(w, t_up, t_up + 0.2) if t_up is not None else []
    if t_up is not None and not (ups and max(ups) >= LEAD_DEPTH):  # the resume run's precondition (openg7250 25 Dec)
        raise NotHeld(f"the host's I&Q not moved to 10 ms ahead {tag}: {len(ups)} packets, up to "
                      f"{max(ups, default=None)} samples")
    ctx.check(f"the DUC FIFO held under 5 ms while keyed: depth below {SLOT_DEPTH} samples in every status packet "
              f"(bytes 35-36) {tag}", True, detail)
    inside = [s for t, s in w.ddc0 if t_low + SETTLE_S <= t <= t_end]
    ctx.check(f"no DDC0 slot ahead of port 1029: no DDC0 packet while the FIFO is under 5 ms {tag}", not inside,
              f"{len(inside)} DDC0 packets")
    seen = [r for r in reasons if r is not None]
    ctx.check(f"a planned pause: STREAM_STATUS DDC0 reads reason 17 (I&Q not far enough ahead), not 15, while the "
              f"FIFO is under 5 ms {tag}", bool(seen) and all(r == REASON_SHORT for r in seen), f"reasons read {seen}")
    flat(ctx, f"rx_lost and rx_late unchanged (GET_STATS) {tag}", s0, s1, "rx_lost", "rx_late")
    run_st = [b for t, b in w.status if t >= t_low]
    ctx.check(f"status byte 30 bit 0 clear (no loss without intent) {tag}", bool(run_st) and not any(b & 1 for b in run_st),
              f"{sum(b & 1 for b in run_st)} of {len(run_st)} status packets")
    before = [s for t, s in w.ddc0 if t < t_low]
    post = [s for t, s in w.ddc0 if t > t_end]
    end = "at the move ahead" if t_up is not None else "at the unkey"
    ctx.check(f"{end} the pause ends with a skip of at least one packet {tag}",
              bool(before) and bool(post) and ((post[0] - before[-1]) & 0xFFFFFFFF) > 1,
              f"last before {before[-1:]}, first after {post[:1]}")
    low = [b for t, b in w.status if t_low + SETTLE_S <= t <= t_end]
    ctx.check(f"no DUC0 underflow while keyed (byte 30 bit 2 clear) {tag}", bool(low) and not any(b & 4 for b in low),
              f"{sum(1 for b in low if b & 4)} of {len(low)} status packets")
    flat(ctx, f"gap_1029 does not rise while keyed (GET_STATS) {tag}", s0, s1, "gap_1029")
    if t_up is None:
        return
    ctx.check(f"the host's I&Q moved to at least 10 ms ahead: a DUC depth at or above {LEAD_DEPTH} samples after the "
              f"move (bytes 35-36) {tag}", True,
              f"{len(ups)} packets, up to {max(ups, default=None)} samples")
    last = [r for r in (after or []) if r is not None]
    ctx.check(f"reason 17 clears to running once the DUC FIFO holds 5 ms again {tag}", bool(last) and last[-1] == 0,
              f"reasons read after the move {last}")
    sk = skips(post)
    ctx.check(f"the packets after the resume contiguous (no skip within the resumed run) {tag}",
              len(post) > 1 and not sk, f"{len(post)} packets, steps other than 1: {sk[:5]}")


def judge_above(ctx, w: Watch, t_low: float, t_end: float, reasons: list, tag: str) -> None:
    """T-B10-58's run above ddc0_keyed_max with the FIFO low: reason 15, not 17 (Table B8-3's order); no DDC0
    packet while keyed."""
    seen = [r for r in reasons if r is not None]
    ctx.check(f"above ddc0_keyed_max: STREAM_STATUS DDC0 reads reason 15, not 17 (Table B8-3's order) {tag}",
              bool(seen) and all(r == REASON_PAUSE for r in seen), f"reasons read {seen}")
    inside = [s for t, s in w.ddc0 if t_low + SETTLE_S <= t <= t_end]
    ctx.check(f"above ddc0_keyed_max: no DDC0 packet while keyed {tag}", not inside, f"{len(inside)} DDC0 packets")


def low_lead_run(ctx, tag: str, rate: int = 48, mode: str = "low") -> None:
    """T-B10-58's runs with the FIFO low. mode "low": held low to the unkey (judge_b10_58); "resume": held low
    RESUME_LOW_S, then the I&Q moved UP_MS ahead (the emulator: DucGapFeed.top_up; the model: GapFeed.ahead) and
    watched RESUMED_S (judge_b10_58 with t_up); "above": at `rate` above ddc0_keyed_max (judge_above). The first run: DDC0 at 48 ksps, the owner's DUC I&Q at 192 ksps. The level is the image's own DUC depth
    from the status packets (bytes 35-36, every 1 ms keyed; openg7250 and fw-m4, 20 Dec). The drain starts at RF on,
    after t_settle (fw-m4): the gap is placed from the depth read once RF is on, not from the key. It drains the FIFO
    to about 3 ms; then the feed goes on at the nominal rate. The model: host-paced (GapFeed). The emulator: duc.feed
    stopped and started again (DucGapFeed, drain_emu), then checked and topped up or drained again until no status
    packet reads 0 (hold_low); without duc.feed or time.wait there, a part."""
    from .t_m3_caps import KEYED_WAIT_S
    fx = ctx.endpoint.get("fixtures", [])
    emu = not is_model(ctx.endpoint)
    if emu and not ("duc.feed" in fx and "time.wait" in fx):
        ctx.part("the run with the host's I&Q under 5 ms ahead: on the emulator it needs duc.feed and time.wait to "
                 "leave the gap on the radio clock")
        return
    with Host(ctx.net) as h:
        o = owner(ctx, h, rate, arm=True)
        w = Watch(ctx, h)
        reasons, after, t_up = [], [], None

        def level():
            w.run(0.01)  # a fresh status packet (one each 1 ms keyed)
            return last_depth_ms(w)
        feed = DucGapFeed(ctx, h, FEED_AMP) if emu else GapFeed(ctx, h, FEED_AMP)
        with feed, RadioKeepalive(ctx, h):
            w.run(0.3)
            key(o, h, True)
            if not ctx.check(f"keyed (TX_STATE bit 0) {tag}", w.keyed(KEYED_WAIT_S), "not keyed"):
                key(o, h, False)
                return
            w.run(0.1)  # the key sequence and t_settle over: RF on, the drain running (fw-m4: from RF on)
            f0 = level()
            if f0 is None:
                key(o, h, False)
                ctx.part("the run with the host's I&Q under 5 ms ahead: no DUC depth in the status packets (bytes "
                         "35-36)")
                return
            if emu:
                f1 = drain_emu(ctx, w, feed, level=level)
                held = hold_low(ctx, w, feed, level)
                f1 = last_depth_ms(w)
                gaps = f"{len(feed.gaps)} gaps of {feed.gaps} us; then {'; '.join(held)}"
            else:
                feed.gap(int(max(0.0, f0 - LOW_LEAD_MS) * 1000))
                w.run(0.1 + max(0.0, f0 - LOW_LEAD_MS) / 1000)  # the gap placed and drained
                f1, gaps = level(), f"a gap of {max(0.0, f0 - LOW_LEAD_MS):.1f} ms"
            ctx.check(f"information (not judged): the DUC depth drained (status bytes 35-36) {tag}", True,
                      f"{f0:.2f} ms once RF was on, {f1} ms after {gaps}")
            t_low = w.now()
            s0 = stats_now(ctx)
            n = 0
            while w.now() - t_low < (LOW_S if mode == "low" else RESUME_LOW_S):
                w.run(0.05)
                n += 1
                if n % 5 == 0:
                    reasons.append(w.reason())
            if mode == "resume":  # 0148: the I&Q moved to at least 10 ms ahead during the transmission
                f = last_depth_ms(w) or LOW_LEAD_MS
                t_up = w.now()
                for _ in range(UP_TRIES):  # the depth checked before the judging: short of 10 ms, moved again
                    if emu:
                        feed.top_up(max(1, math.ceil((UP_MS - f) / PACKET_MS)))
                    else:
                        feed.ahead(int((UP_MS - f) * 1000))
                    w.run(UP_CHECK_S)
                    ups = depths(w, t_up, w.now())
                    if ups and max(ups) >= LEAD_DEPTH:
                        break
                    f = last_depth_ms(w) or f
                n = 0
                while w.now() - t_up < RESUMED_S:
                    w.run(0.05)
                    n += 1
                    if n % 2 == 0:
                        after.append(w.reason())
            s1 = stats_now(ctx)
            t_unkey = w.now()
            key(o, h, False)
            w.run(0.3)
        h.stop()
    if mode == "above":
        judge_above(ctx, w, t_low, t_unkey, reasons, tag)
        return
    t_end = t_up if t_up is not None else t_unkey
    judge_b10_58(ctx, w, t_low, t_end, depths(w, t_low + SETTLE_S, t_end), reasons, s0, s1, tag, t_up, after)


@test("T-B10-58")
@item4_after("T-B10-58")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_58(ctx: Ctx):
    """0145 (B10.7 "DDC0 beside a DUC stream" item 1; B11.7): keyed beside the owner's DUC stream at 192 ksps, DDC0 at
    48 ksps and ddc0_keyed_max 48. First run, the host's I&Q under 5 ms ahead (the FIFO drained to about 3 ms once
    keyed, then fed at the nominal rate by the host; held so by reading duc.fifo): no DDC0 slot ahead of port 1029, no DUC0
    underflow, gap_1029 flat; 0148 (spec 06f58d88): after one packet period the reason 17 pause, a planned pause (reason 17
    not 15, byte 30 bit 0 clear, rx_lost and rx_late flat, a skip of at least one at its end; judge_b10_58). A further
    run moves the I&Q 12 ms ahead mid-transmission: DDC0 resumes, reason 17 clears, contiguous after it. A run at
    192 ksps, above ddc0_keyed_max: reason 15, not 17 (judge_above). Second run, the host's I&Q at least 10 ms ahead: DDC0 keyed without loss
    (keyed_case). Needs ddc0_keyed_max 48: the combined emulator build (Annex P), the model with --ddc0-keyed-max 48.
    The FIFO's level in both runs is the image's own DUC depth in the status packets (bytes 35-36; record
    status_fill bit 8): under 5 ms is a depth below 960 samples, at least 10 ms one at or above 1920 (lead_ok). The
    first run needs that depth, and on the emulator duc.feed and time.wait for the gap: elsewhere a part."""
    offered, kmax = keyed_record(ctx)
    if not offered:
        raise Skip(f"{WAIT_COMBINED} (DDC0 not offered: record streams bit 0 clear)")
    if kmax < 48:
        raise Skip(f"needs ddc0_keyed_max 48 (here {kmax}): the combined emulator build (Annex P), the model with "
                   "--ddc0-keyed-max 48")
    if status_depth(ctx):
        low_run(ctx, "[I&Q under 5 ms ahead]")
        low_run(ctx, "[I&Q moved ahead mid-transmission]", mode="resume")
        low_run(ctx, f"[DDC0 {ABOVE_RATE} ksps, above ddc0_keyed_max]", rate=ABOVE_RATE, mode="above")
    else:
        ctx.part("the run with the host's I&Q under 5 ms ahead: holding the DUC FIFO under 5 ms needs the image's "
                 "DUC depth (status bytes 35-36; record status_fill bit 8 clear here)")
    keyed_case(ctx, 48, paused=False, tag="[I&Q at least 10 ms ahead]")
