"""Takeover and its notice to the old owner: A2.4 step 1, "Repeated notice", "Notice
destination", "Notice to every old owner" (0022 §29, §48, §58, §77 item 2, §79, §87 item 2).
T-A2-10, -11, -13, -15, -16, -17.

Hosts: two sockets of hosts[0] are two hosts, since a host is its source IP address and UDP
port (A2.2). A register destination (General bytes 31-32) is a third socket of the same host
entry, so that a runner maps it; the spec's example ports (50000, 6000) stand for any non-zero
port. The tests run with TX locked: the old owner is not armed, which A2.4 step 1 covers in
full (drop reason 4 TAKEOVER, a new token, the three copies and the repeated notice).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import select
import struct
import time

from .p2 import radio_s  # host intervals in radio time (time_scale)
from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import is_model, radio_wait, Ctx, test
from .p2 import (collect_for, PORT_DDC, PORT_DISC, PORT_DUCIQ, PORT_REG, TX_ARM_STATE, TX_ARM_TOKEN, Host, general,
                 need_token, parse_regs, value, write_status)

DROP_TAKEOVER = 4  # TX_ARM_STATE [23:16] (Table B8-3)
NOTICE_S = 5.0  # the repeated notice lasts 5 s
NOTICE_MIN_S = 0.1  # at most one notice per 100 ms
COPY_GAP_MS = (5, 25)  # "about 10 ms apart", where the host clock is the radio's clock
COPY_GAP_LOOSE_MS = (1, 50)  # on a host clock that is not the radio's (an emulator before v1.6)


def same_clock(ctx) -> bool:
    """The host's wall clock is the radio's clock: the reference model (its endpoint has a
    "model" entry). On an emulator emulated time can run slower than wall time, so 10 ms gaps
    measured on the host are not the radio's gaps (until v1.6 stamps sends in emulated time)."""
    return is_model(ctx.endpoint)


def netlog_start(ctx) -> bool:
    """net.log (format v1.6): the radio's sends and arrivals stamped in emulated time."""
    if "net.log" not in ctx.endpoint.get("fixtures", []):
        return False
    ctx.fixture("net.log", action="start")
    ctx.__dict__["_netlog"] = True
    return True


def netlog_read(ctx) -> list[dict]:
    out: list = []
    for _ in range(1000):
        r = ctx.fixture("net.log", action="read", **{"from": len(out)}) or {}
        out += r.get("entries", [])
        if len(out) >= r.get("count", 0):
            ctx.check("net.log: no entries dropped", not r.get("dropped", 0), f"dropped {r.get('dropped', 0)}")
            return out
    return out


def netlog_copies(ctx, port: int) -> list[float] | None:
    """Emulated send times of the TX_ARM_STATE packets from radio port 7250 to a host port."""
    if not ctx.__dict__.get("_netlog"):
        return None
    t = []
    for e in netlog_read(ctx):
        head = bytes.fromhex(e.get("head", ""))
        if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_REG and str(e.get("peer", "")).endswith(f":{port}") \
                and len(head) >= 6 and struct.unpack_from(">H", head, 4)[0] == TX_ARM_STATE:
            t.append(e["t_us"])
    return t


def sends_in_order(entries: list[dict], radio_port: int, host_port: int, packets: list[bytes]) -> list[int | None]:
    """net.log send times (us) of packets the host received from radio_port, in the order received: each takes the next
    unused entry whose head (the first 16 bytes: the sequence number and what follows) is the packet's start. A port's
    counter restarts with each session, so a sequence number alone comes back (a record and a token push both 0);
    None for one not in the log."""
    cand = [(e["t_us"], bytes.fromhex(e.get("head", ""))) for e in entries
            if e.get("dir") == "from_radio" and e.get("radio_port") == radio_port
            and str(e.get("peer", "")).endswith(f":{host_port}")]
    out, k = [], 0
    for d in packets:
        j = next((j for j in range(k, len(cand)) if cand[j][1] and d[:len(cand[j][1])] == cand[j][1]), None)
        out.append(None if j is None else cand[j][0])
        if j is not None:
            k = j + 1
    return out


def reg_send_us(entries: list[dict], host_port: int, seqs: list[bytes]) -> list[int | None]:
    """The emulated send times (us, net.log) of register packets from radio port 7250 to host port `host_port`,
    matched in order by their 4-byte sequence number (sends_in_order); None for one not in the log."""
    return sends_in_order(entries, PORT_REG, host_port, seqs)


def send_times(ctx, label: str, answers: list[tuple[float, bytes]], host_port: int, logged: bool):
    """The radio's send times (s) of register answers the host received ((receive time s, packet)) and their basis:
    on the emulator net.log's send times in emulated time (the host's receive times carry delivery jitter: cdded4f
    count, T-A1-23 gaps 86 and 89 ms on the host for 109 and 104 ms sent); on the model the receive times; else None,
    with a part and no pass."""
    if logged:
        us = reg_send_us(netlog_read(ctx), host_port, [d for _, d in answers])
        if None in us:
            ctx.part(f"{label}: not judged, {us.count(None)} of {len(us)} answers not found in net.log")
            ctx.no_pass = True
            return None
        if is_model(ctx.endpoint):  # the model's net.log: its own clock, but a host's scheduler behind it
            return [u / 1e6 for u in us], "net.log send times, the model's clock"
        return [u / 1e6 for u in us], "net.log send times, emulated clock"
    if same_clock(ctx):
        return [t for t, _ in answers], "host receive times = radio clock"
    ctx.part(f"{label}: not judged, no net.log and the host clock is not the radio's")
    ctx.no_pass = True
    return None


def floor_of(basis: str, period_s: float) -> float:
    """The smallest gap that still meets 'at most once per period': 1 ms under it on the radio's send clock (a limiter
    tick), 10 % under it on the host's receive clock (delivery)."""
    return period_s - 0.001 if basis.startswith("net.log") and "model" not in basis else period_s * 0.9


def judge_spacing(ctx, label: str, answers: list[tuple[float, bytes]], host_port: int, logged: bool,
                  period_s: float = 0.1) -> None:
    """'At most once per period' (default 100 ms) for register answers to one host port (send_times)."""
    got = send_times(ctx, label, answers, host_port, logged)
    if got is None:
        return
    ts, basis = got
    floor = floor_of(basis, period_s)
    gaps = [b - a for a, b in zip(ts, ts[1:])]
    ctx.check(label, all(g >= floor for g in gaps), f"gaps {[round(g * 1000) for g in gaps]} ms ({basis})")


def emu_now(ctx) -> float | None:
    """The radio's time in seconds, from hw.observe t_us (emulated on an emulator)."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    o = ctx.fixture("hw.observe") or {}
    return o["t_us"] / 1e6 if "t_us" in o else None


def wait_radio_time(ctx, h_keep, t0: float | None, wall0: float, at: float):
    """Wait until `at` seconds after t0 on the radio's clock (emulated where offered, else the
    wall clock from wall0), keeping host h_keep's session alive."""
    while True:
        now = emu_now(ctx) if t0 is not None else None
        el = (now - t0) if now is not None else time.monotonic() - wall0
        if el >= at:
            return el
        h_keep.keepalive()
        time.sleep(min(0.2, max(0.01, (at - el) / 2)))


def seq_of(data: bytes) -> int:
    return struct.unpack_from(">I", data, 0)[0]


def notices(pkts):
    """(t, seq, pairs) of every register packet carrying TX_ARM_STATE."""
    out = []
    for p, d, t in pkts:
        if p != PORT_REG:
            continue
        pairs = parse_regs(d)
        if value(pairs, TX_ARM_STATE) is not None:
            out.append((t, seq_of(d), pairs))
    return out


def recv_multi(hosts: dict, timeout: float, tick=None, every: float = 0.0, ctx=None) -> dict:
    """Datagrams of several hosts at once, each stamped when it arrives (one select over all
    sockets, so reading one host never delays the stamps of another): {name: [(port, data, t)]}.
    `tick()` is called every `every` seconds (to send while receiving). With `ctx`, `timeout` is radio
    time (hw.observe on an emulator, scaled by the emulated-to-wall ratio; checked every 0.1 s of host
    time), and a window the bench's wall cap ends early is a part, and no pass."""
    from .core import WALL_CAP, RadioClock
    out = {k: [] for k in hosts}
    by_sock = {h.s: k for k, h in hosts.items()}
    w0 = time.monotonic()
    end = w0 + (timeout if ctx is None else WALL_CAP[0] * timeout + WALL_CAP[1])
    clock = RadioClock(ctx) if ctx is not None else None
    r0, next_clock = (clock.now() if clock else 0.0), w0 + 0.1
    next_tick = time.monotonic()
    while (now := time.monotonic()) < end:
        if clock and now >= next_clock:
            if clock.now() - r0 >= timeout:
                return out
            next_clock = now + 0.1
        if tick and now >= next_tick:
            tick()
            next_tick = now + every
        lim = min(end, next_clock) if clock else end
        wait = min(lim, next_tick) - now if tick else lim - now
        r, _, _ = select.select(list(by_sock), [], [], max(0.0, wait))
        t = time.monotonic()
        for sk in r:
            data, src = sk.recvfrom(4096)
            h = hosts[by_sock[sk]]
            out[by_sock[sk]].append((h.net.radio_port(src), data, t))
    if clock:
        ctx.part(f"a receive window of {timeout:g} s of radio time: the bench's wall cap ended it after "
                 f"{clock.now() - r0:.2f} s")
        ctx.no_pass = True
    return out


def duc_iq() -> bytes:
    return bytes(1444)


def begin(h: Host, reg_dest: int = 0):
    """A session of host h; its packets of the first 0.3 s."""
    h.start(reg_dest=reg_dest)
    got = []
    for _ in range(3):
        h.keepalive()
        got += h.recv(0.1)
    return got


def keep(h: Host, s: float, every: float = 0.2):
    """The owner keeps its session alive for s seconds; what it received."""
    got, e = [], Elapsed(s)  # host and radio time (the host-clock audit, 2 Dec)
    while e.more():
        h.keepalive()
        got += h.recv(min(every, e.left()))
    return got


def check_copies(ctx, label: str, got, last_seq: int | None, port: int | None = None):
    """The three copies of the final TX_ARM_STATE (A2.4 step 1)."""
    n = notices(got)
    ctx.eq(f"{label}: TX_ARM_STATE copies", len(n), 3)
    if not n:
        return n
    st = value(n[0][2], TX_ARM_STATE)
    ctx.eq(f"{label}: disarmed, drop reason 4 TAKEOVER", (st & 0xF, (st >> 16) & 0xFF), (0, DROP_TAKEOVER))
    ctx.check(f"{label}: identical register pairs", all(x[2] == n[0][2] for x in n), str([x[2] for x in n]))
    seqs = [x[1] for x in n]
    ctx.check(f"{label}: consecutive sequence numbers of port 7250", all(seqs[i + 1] == seqs[i] + 1 for i in range(len(seqs) - 1)), str(seqs))
    if last_seq is not None:
        ctx.eq(f"{label}: the first copy continues the old session's port 7250 counter (B2.7)", seqs[0], last_seq + 1)
    gaps = [round(radio_s(n[i + 1][0] - n[i][0]) * 1000, 1) for i in range(len(n) - 1)]
    lo, hi = COPY_GAP_MS if same_clock(ctx) else COPY_GAP_LOOSE_MS
    where = "host clock = radio clock" if same_clock(ctx) else "host wall clock, loose: not the emulated clock"
    sent = netlog_copies(ctx, port) if port else None
    if sent and len(sent) >= 3:
        gaps = [round((sent[i + 1] - sent[i]) / 1000, 1) for i in range(2)]
        lo, hi, where = COPY_GAP_MS[0], COPY_GAP_MS[1], "net.log send times, emulated clock"
    ctx.check(f"{label}: about 10 ms apart ({lo}-{hi} ms, {where})", all(lo <= g <= hi for g in gaps), f"{gaps} ms")
    return n


def last_reg_seq(got) -> int | None:
    s = [seq_of(d) for p, d, _ in got if p == PORT_REG]
    return s[-1] if s else None


@test("T-A2-10")
def t_a2_10(ctx):
    with Host(ctx.net) as a, Host(ctx.net) as b:
        netlog_start(ctx)
        before = begin(a)
        last = last_reg_seq(before)
        b.keepalive()  # the takeover: B's first C&C packet
        # A sends nothing now: any C&C from A would take the radio back. 1 s of radio time (scaled on an emulator)
        got = collect_for(ctx, a, 1.0, what="A's window after the takeover")
        keep(b, 0.0)
        n = check_copies(ctx, "old owner A", got, last, a.port)
        # a stream packet the radio sent before it handled the takeover can still arrive after
        # the first copy (P2 orders nothing between ports); one arriving after the second copy,
        # about 10 ms later, was sent after the takeover
        after = n[1][0] if len(n) >= 2 else 0.0
        other = [(p, len(d)) for p, d, t in got if t > after
                 and not (p == PORT_REG and value(parse_regs(d), TX_ARM_STATE) is not None)]
        ctx.eq("no other stream packet or register push to A after the takeover (from the second copy on)", other, [])
        d = a.discover(0.5)
        ctx.check("a discovery from A is still answered (B3.1)", bool(d), f"{len(d)} replies" if d else "no discovery reply")
        b.stop()


NOTICE_WINDOW_S = 1.0  # radio s of DUC I&Q from A (within the 5 s of the repeated notice)


def notice_times(entries: list[dict], port: int, after_us: int) -> list[int]:
    """Emulated send times (us) of the TX_ARM_STATE packets from radio port 7250 to host port `port` from
    after_us on (net.log)."""
    t = []
    for e in entries:
        head = bytes.fromhex(e.get("head", ""))
        if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_REG and str(e.get("peer", "")).endswith(f":{port}") \
                and len(head) >= 6 and struct.unpack_from(">H", head, 4)[0] == TX_ARM_STATE and e["t_us"] >= after_us:
            t.append(e["t_us"])
    return t


def first_from(entries: list[dict], port: int, radio_port: int) -> int | None:
    """The emulated arrival (us) of the first datagram from host port `port` to `radio_port` (net.log)."""
    t = [e["t_us"] for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") == radio_port
         and str(e.get("peer", "")).endswith(f":{port}")]
    return min(t) if t else None


@test("T-A2-11")
def t_a2_11(ctx):
    """The repeated TAKEOVER notice (B8.4): judged in radio time, its times from net.log where offered (the host's
    receive times bunch under load), else on the host clock where it is the radio's."""
    with Host(ctx.net) as a, Host(ctx.net) as b:
        logged = netlog_start(ctx)
        begin(a)
        b.keepalive()
        a.recv(0.1)  # the three copies
        # A sends DUC I&Q every 30 ms for NOTICE_WINDOW_S of radio time; B keeps its session
        t0, wall0 = emu_now(ctx), time.monotonic()
        got, last_b, last_clock, el = [], 0.0, 0.0, 0.0
        while el < NOTICE_WINDOW_S and time.monotonic() - wall0 < 12 * NOTICE_S + 60:
            a.send(PORT_DUCIQ, duc_iq())
            if radio_s(time.monotonic() - last_b) > 0.2:  # keepalives every 0.2 s of radio time
                b.keepalive()
                last_b = time.monotonic()
            got += a.recv(0.03)
            if time.monotonic() - last_clock > 0.1:
                now = emu_now(ctx) if t0 is not None else None
                el = (now - t0) if now is not None else time.monotonic() - wall0
                last_clock = time.monotonic()
        if logged:
            entries = netlog_read(ctx)
            start = first_from(entries, a.port, PORT_DUCIQ)
            ts = [x / 1e6 for x in notice_times(entries, a.port, start)] if start is not None else []
            basis = "net.log send times"
        else:
            ts, basis = [radio_s(t) for t, _, _ in notices(got)], "host receive times"
        gaps = [ts[i + 1] - ts[i] for i in range(len(ts) - 1)]
        ctx.check("DUC I&Q from A within 5 s: the TAKEOVER notice repeated", len(ts) >= 5,
                  f"{len(ts)} notices in {el:.2f} s of radio time ({basis})")
        if logged or same_clock(ctx):
            ctx.check("at most one notice per 100 ms", all(g >= NOTICE_MIN_S - 0.01 for g in gaps),
                      f"smallest gap {min(gaps) * 1000:.0f} ms ({basis})" if gaps else "fewer than 2 notices")
        else:
            ctx.part("'at most one notice per 100 ms': not judged, no net.log and the host clock is not the radio's")
            ctx.no_pass = True
        n = notices(got)
        if n:
            st = value(n[0][2], TX_ARM_STATE)
            ctx.eq("the notice is the final TX_ARM_STATE (TAKEOVER)", (st >> 16) & 0xFF, DROP_TAKEOVER)
        # a register packet from A also gets the notice (and its NOT_OWNER answer); first let
        # 100 ms of radio time pass since the last notice
        t1, wall1 = emu_now(ctx), time.monotonic()
        wait_radio_time(ctx, b, t1, wall1, 0.15)
        a.send(PORT_REG, b"\0\0\0\0" + struct.pack(">HI", TX_ARM_TOKEN, 0))
        got, t2, wall2 = [], emu_now(ctx), time.monotonic()
        while True:
            got += a.recv(0.05)
            now = emu_now(ctx) if t2 is not None else None
            el = (now - t2) if now is not None else time.monotonic() - wall2
            if el >= 0.3 or time.monotonic() - wall2 > 12 * 0.3 + 60:
                break
            b.keepalive()
        ctx.check("a register packet from A within 5 s: a notice", bool(notices(got)), f"{len(got)} packets")
        # a C&C packet from A takes the radio back: B gets three notices that continue B's
        # session counter; the NOT_OWNER answers to A while B was owner did not advance it (0051)
        before_b = keep(b, 0.3)
        b.send(PORT_REG, b"\0\0\0\0" + struct.pack(">HI", TX_ARM_TOKEN, 0))  # B's own read
        before_b += b.recv(0.2)
        last_b_seq = last_reg_seq(before_b)
        a.keepalive()
        got_b = b.recv(0.3)
        b_seqs = [seq_of(d) for p, d, _ in before_b + got_b if p == PORT_REG]
        ctx.check("B's port 7250 stream has no gap while A got answers (0051)",
                  bool(b_seqs) and all(b_seqs[i + 1] == b_seqs[i] + 1 for i in range(len(b_seqs) - 1)), str(b_seqs))
        got_a = a.recv(0.3)
        a.keepalive()
        got_a += a.recv(0.2)
        check_copies(ctx, "C&C from A: B displaced", got_b, last_b_seq, b.port)
        hp = [seq_of(d) for p, d, _ in got_a if p == 1025]
        ctx.check("streams to A restart at sequence 0 (B2.7)", bool(hp) and hp[0] == 0, f"port 1025 sequence numbers {hp[:5]}")
        a.stop()


def limited_floor(w_us: list, limit_us: int = 100_000) -> int:
    """The least a correct radio sends in answer to writes at these times (us) under a limit of one
    per 100 ms. 100 ms is a lower bound on the spacing, so at most floor(S / 100 ms) - 1 can be
    asked over a span S; and an answer needs a write to come after the limit has passed, so no more
    than a 110 ms limiter would let through from these arrivals, less one for the edges."""
    if not w_us:
        return 1
    w = sorted(w_us)
    n, last = 0, None
    for t in w:
        if last is None or t - last >= limit_us + 10_000:
            n, last = n + 1, t
    return max(1, min((w[-1] - w[0]) // limit_us - 1, n - 1))


@test("T-A2-13")
def t_a2_13(ctx):
    with Host(ctx.net) as a, Host(ctx.net) as b, Host(ctx.net) as dest:
        netlog_start(ctx)
        begin(a, reg_dest=dest.port)
        dest.recv(0.05)
        b.keepalive()
        got_dest = collect_for(ctx, dest, 0.5, what="the copies at General bytes 31-32")  # radio time
        got_a = a.recv(0.05)
        check_copies(ctx, f"General bytes 31-32 = {dest.port}: copies at that port", got_dest, None, dest.port)
        ctx.eq("no copy at A's source port", len(notices(got_a)), 0)
        # writes from A every 30 ms for 0.6 s: NOT_OWNER at its source port, notices at dest
        n_tick = [0]

        def tick():
            a.send(PORT_REG, b"\0\0\0\0" + struct.pack(">HI", TX_ARM_TOKEN, 0))
            n_tick[0] += 1
            if n_tick[0] % 7 == 0:
                b.keepalive()
        # 1.5 s of radio time (scaled on an emulator): room for three answers and three notices at one per 100 ms,
        # and the window over which "no notice at A's source port" is judged
        got = recv_multi({"a": a, "dest": dest, "b": b}, 1.5, tick, 0.03, ctx=ctx)
        at_src, at_dest = got["a"], got["dest"]
        no_owner = [d for p, d, _ in at_src
                    if p == PORT_REG and any(r == "NOT_OWNER" for _, _, r in write_status(parse_regs(d)))]
        nd = notices(at_dest)
        log = netlog_read(ctx) if ctx.__dict__.get("_netlog") else None
        if log:
            # in radio time: the span of A's writes as the radio received them, and how many
            # answers and notices that span allows at one per 100 ms each (both at their limit:
            # neither consumes the other)
            mine = lambda e, port: str(e.get("peer", "")).endswith(f":{port}")
            w = [e["t_us"] for e in log if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_REG and mine(e, a.port)]
            span = (max(w) - min(w)) / 1e6 if len(w) > 1 else 0.0
            want = limited_floor(w)
            first = min(w) if w else 0  # the three takeover copies came before A's first write
            sent = lambda port: [e["t_us"] for e in log if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_REG
                                 and mine(e, port) and e["t_us"] >= first]
            notice = {e["t_us"] for e in log if e.get("head", "")[8:12] == f"{TX_ARM_STATE:04x}"}
            ans, nts = sent(a.port), [t for t in sent(dest.port) if t in notice]
            ctx.check("register writes from A: NOT_OWNER answers at A's source port, one per 100 ms of radio time (B8.5; net.log)",
                      len(ans) >= want, f"{len(ans)} answers over {span:.3f} s of writes, want >= {want}")
            ctx.check("and notices at the register destination, one per 100 ms of radio time (net.log)", len(nts) >= want,
                      f"{len(nts)} notices over {span:.3f} s of writes, want >= {want}")
        else:
            ctx.check("register writes from A: NOT_OWNER answers at A's source port (B8.5)", len(no_owner) >= 3,
                      f"{len(no_owner)} answers at the source port in 1.5 s of radio time")
            ctx.check("and notices at the register destination", len(nd) >= 3, f"{len(nd)} notices in 1.5 s of radio time")
        if log:  # on the radio's clock: an emulator faster than real time shortens host gaps
            gaps = [(nts[i + 1] - nts[i]) / 1e6 for i in range(len(nts) - 1)]
        else:
            gaps = [radio_s(nd[i + 1][0] - nd[i][0]) for i in range(len(nd) - 1)]
        ctx.check("at most one notice per 100 ms" + (" (net.log)" if log else ""), all(g >= NOTICE_MIN_S - 0.01 for g in gaps),
                  f"smallest gap {min(gaps) * 1000:.0f} ms" if gaps else "fewer than 2")
        ctx.eq("no notice at A's source port", len(notices(at_src)), 0)
        b.stop()
    # bytes 31-32 = 0: the copies at A's source port
    with Host(ctx.net) as a, Host(ctx.net) as b:
        netlog_start(ctx)
        begin(a)
        b.keepalive()
        ctx.eq("General bytes 31-32 = 0: the copies at A's source port", len(notices(a.recv(0.5))), 3)
        b.stop()


@test("T-A2-15")
def t_a2_15(ctx):
    with Host(ctx.net) as a, Host(ctx.net) as b:
        netlog_start(ctx)
        begin(a)
        # the takeover packet is B's General: its effect, the unasked capability record (B4.4),
        # must not wait for the second and third copy to A
        b.send(PORT_DISC, general())
        t_sent = time.monotonic()
        got = recv_multi({"a": a, "b": b}, 0.2)
        got_a, got_b = got["a"], got["b"]
        n = notices(got_a)
        rec = [t for p, d, t in got_b if p == PORT_REG and any(x[0] < 0x0100 for x in parse_regs(d))]
        if ctx.check("B receives the unasked capability record at its first General", bool(rec), f"{len(got_b)} packets to B"):
            if len(n) >= 2:
                ctx.check("the record to B comes before the second copy to A (steps 2-5 do not wait)",
                          rec[0] < n[1][0], f"record +{(rec[0] - t_sent) * 1000:.1f} ms, copy 2 +{(n[1][0] - t_sent) * 1000:.1f} ms")
            else:
                ctx.check("A receives the copies", False, f"{len(n)} copies")
        b.keepalive()
        b.stop()


def token_now(ctx, h: Host) -> int:
    return need_token(ctx, h, [])


@test("T-A2-16")
def t_a2_16(ctx):
    with Host(ctx.net) as a, Host(ctx.net) as b:
        netlog_start(ctx)
        tok_a = need_token(ctx, a, sum((parse_regs(d) for p, d, _ in begin(a) if p == PORT_REG), []))
        b.keepalive()
        t_take = time.monotonic()
        t_take_radio = emu_now(ctx)  # the radio's clock at the takeover (just after it)
        n = check_copies(ctx, "A not armed", collect_for(ctx, a, 0.5, what="the copies to A"), None, a.port)
        b.keepalive()
        tok_b = token_now(ctx, b)
        ctx.check("the token in force after the takeover differs from the one before (A3.2)", tok_b != tok_a,
                  f"before {tok_a:#010x}, after {tok_b:#010x}")
        # repeated notice: DUC I&Q from A at 1.5 s and 4.5 s after the takeover answered, at 5.6 s not
        res = {}
        clock = "emulated (hw.observe t_us)" if t_take_radio is not None else "wall"
        for at in (1.5, 4.5, 5.6):
            wait_radio_time(ctx, b, t_take_radio, t_take, at)
            a.recv(0.01)
            a.send(PORT_DUCIQ, duc_iq())
            res[at] = len(notices(collect_for(ctx, a, 0.2, what=f"the notice at {at} s")))  # radio time
        log = netlog_read(ctx) if ctx.__dict__.get("_netlog") else None
        if log:
            # emulated arrival of B's takeover packet, of A's DUC I&Q, and the notices sent to A
            take = [e["t_us"] for e in log if e.get("dir") == "to_radio" and str(e.get("peer", "")).endswith(f":{b.port}")]
            iq = [e["t_us"] for e in log if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_DUCIQ
                  and str(e.get("peer", "")).endswith(f":{a.port}")]
            sent = [e["t_us"] for e in log if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_REG
                    and str(e.get("peer", "")).endswith(f":{a.port}")]
            if take and iq:
                t0 = take[0]
                rows = []
                for t in iq:
                    answered = any(t <= s_ < t + 200_000 for s_ in sent)
                    rows.append((round((t - t0) / 1e6, 2), answered, (t - t0) < NOTICE_S * 1e6))
                ctx.check("repeated notice: every DUC I&Q from A within 5 s of the takeover answered, none after "
                          "(net.log, emulated clock)", all(a_ == w for _, a_, w in rows), str(rows))
                return b.stop()
        ctx.eq(f"repeated notice for DUC I&Q at 1.5 s and 4.5 s, none at 5.6 s after the takeover ({clock} clock)",
               (res[1.5] >= 1, res[4.5] >= 1, res[5.6]), (True, True, 0))
        b.stop()


@test("T-A2-17")
def t_a2_17(ctx):
    with Host(ctx.net) as a, Host(ctx.net) as b:
        netlog_start(ctx)
        # A: no memory-mapped packet, bytes 31-32 = 0, unarmed
        got = begin(a)
        tok = value(sum((parse_regs(d) for p, d, _ in got if p == PORT_REG), []), TX_ARM_TOKEN)
        b.keepalive()
        check_copies(ctx, "A without register use", a.recv(0.5), None, a.port)
        t0, got, last_b = time.monotonic(), [], 0.0
        while time.monotonic() - t0 < 0.8:
            a.send(PORT_DUCIQ, duc_iq())
            if radio_s(time.monotonic() - last_b) > 0.2:  # keepalives every 0.2 s of radio time
                b.keepalive()
                last_b = time.monotonic()
            got += a.recv(0.03)
        n = notices(got)
        gaps = [radio_s(n[i + 1][0] - n[i][0]) for i in range(len(n) - 1)]
        ctx.check("its DUC I&Q within 5 s: repeated notices, at most one per 100 ms",
                  len(n) >= 4 and all(g >= NOTICE_MIN_S - 0.01 for g in gaps), f"{len(n)} notices, gaps {[round(g * 1000) for g in gaps]} ms")
        b.keepalive()
        st = value(b.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)
        ctx.eq("TX_ARM_STATE read by B: drop reason 4 TAKEOVER", None if st is None else (st >> 16) & 0xFF, DROP_TAKEOVER)
        tok_b = token_now(ctx, b)
        ctx.check("and a new token", tok is not None and tok_b != tok, f"before {tok}, after {tok_b}")
        b.stop()
    # a session carried over at a restart by the run bit (B5.4 item 1), bytes 31-32 = dest
    with Host(ctx.net) as a, Host(ctx.net) as b, Host(ctx.net) as dest:
        begin(a, reg_dest=dest.port)
        a.stop()
        a.keepalive()  # restart with the run bit only: the General (bytes 31-32) carried over
        a.recv(0.1)
        dest.recv(0.2)
        b.keepalive()
        got = dest.recv(0.5)
        ctx.eq(f"carried session with bytes 31-32 = {dest.port}: the copies at that port", len(notices(got)), 3)
        b.stop()


def regs_from(h: Host, timeout: float = 0.2):
    return [(seq_of(d), parse_regs(d)) for p, d, _ in h.recv(timeout) if p == PORT_REG]


@test("T-B8-21")
def t_b8_21(ctx):
    """B2.7, 0051: answers to a non-owner on port 7250 are numbered by their own counter, which
    only a reset of the radio resets; the owner's register stream shows no gap."""
    from .p2 import CAP_REQUEST, wait_reachable
    fresh = "power.cycle" in ctx.endpoint.get("fixtures", [])
    if fresh:
        ctx.fixture("power.cycle")
        wait_reachable(ctx)
    with Host(ctx.net) as a, Host(ctx.net) as c, Host(ctx.net) as b:
        got = begin(a)
        a_seqs = [seq_of(d) for p, d, _ in got if p == PORT_REG]
        c_seqs = []
        read = b"\0\0\0\0" + struct.pack(">HI", TX_ARM_TOKEN, 0)
        for i in range(4):
            c.send(PORT_REG, read)  # NOT_OWNER answer
            if i == 1:
                c.send(PORT_REG, b"\0\0\0\0" + struct.pack(">HI", CAP_REQUEST, 1))
            c_seqs += [q for q, _ in regs_from(c, 0.15)]
            a.keepalive()
            a.send(PORT_REG, read)  # the owner's own read
            a_seqs += [q for q, _ in regs_from(a, 0.1)]
        if fresh:
            ctx.check("after a reset the non-owner counter starts at 0", bool(c_seqs) and c_seqs[0] == 0, str(c_seqs))
        ctx.check("answers to C: consecutive numbers of the non-owner counter",
                  len(c_seqs) >= 4 and all(c_seqs[i + 1] == c_seqs[i] + 1 for i in range(len(c_seqs) - 1)), str(c_seqs))
        ctx.check("A's register stream: no gap from the answers to C",
                  len(a_seqs) >= 4 and all(a_seqs[i + 1] == a_seqs[i] + 1 for i in range(len(a_seqs) - 1)), str(a_seqs))
        # not reset by a session end ...
        a.stop()
        radio_pause(0.15)  # host and radio time (the host-clock audit, 2 Dec)
        c.send(PORT_REG, read)
        after_end = [q for q, _ in regs_from(c, 0.2)]
        ctx.check("A's session end does not reset it", bool(after_end) and bool(c_seqs) and after_end[0] == c_seqs[-1] + 1,
                  f"last {c_seqs[-1] if c_seqs else None}, then {after_end}")
        # ... nor by a takeover (B takes over from A)
        begin(a)
        b.keepalive()
        a.recv(0.1)
        radio_pause(0.15)  # host and radio time (the host-clock audit, 2 Dec)
        c.send(PORT_REG, read)
        after_take = [q for q, _ in regs_from(c, 0.2)]
        last = (after_end or c_seqs or [None])[-1]
        ctx.check("a takeover does not reset it", bool(after_take) and last is not None and after_take[0] == last + 1,
                  f"last {last}, then {after_take}")
        b.stop()


def split_window(a: Host, b: Host, secs: float, step: float = 0.02):
    """What A and B receive over secs, read in turns of `step` so neither socket overflows; (A's, B's)."""
    got_a, got_b, e = [], [], Elapsed(secs)
    while e.more():
        got_a += a.recv(min(step, e.left()))
        got_b += b.recv(min(step, e.left()))
    return got_a, got_b


def fresh_rate(h: Host, port: int, secs: float = 0.5) -> float:
    """Packets per second from radio port `port` over a fresh window: the socket drained first, so packets queued
    while the test did something else (register reads) are not counted (model run of e9f7de0: 492/s at 96 ksps)."""
    h.recv(0.05)
    got = [t for p, _, t in h.recv_alive(secs, port) if p == port]
    return len(got) / secs


def seqs_from(got, port: int) -> list[int]:
    return [seq_of(d) for p, d, _ in got if p == port and len(d) >= 4]


TAKEOVER_US = 150_000  # B's first status within 150 ms of its General packet (T-A2-07)


def takeover_us(entries: list[dict], b_port: int) -> int | None:
    """net.log (radio time): from the arrival of B's General packet (to_radio, port 1024) to the radio's first
    status packet to B (from_radio, port 1025) after it; None where either is missing."""
    mine = lambda e: str(e.get("peer", "")).endswith(f":{b_port}")  # noqa: E731
    g = next((e["t_us"] for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_DISC
              and mine(e)), None)
    if g is None:
        return None
    st = next((e["t_us"] for e in entries if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_DDC
               and mine(e) and e["t_us"] >= g), None)
    return None if st is None else st - g


def owner_at_once(ctx, got_b: list, t0: float, b_port: int) -> None:
    """"B is owner at once": on the radio's clock (count of dedd9601: the host clock is the radio's only on the model;
    on an emulator slower than real time 150 ms of host time is less of the radio's, stricter than the spec). net.log
    where it runs; the host's receive times on the model; elsewhere a part."""
    name = "B is owner at once: its first status within 150 ms of the General packet"
    if ctx.__dict__.get("_netlog"):
        us = takeover_us(netlog_read(ctx), b_port)
        ctx.check(f"{name} (net.log, radio time)", us is not None and 0 <= us <= TAKEOVER_US,
                  "General packet or first status not in net.log" if us is None else f"first status after {us / 1000:.1f} ms")
        return
    if not same_clock(ctx):
        ctx.part(f"{name}: no net.log, and the host clock is not the radio's")
        return
    st_b = [t for p, _, t in got_b if p == PORT_DDC]
    ctx.check(name, bool(st_b) and st_b[0] - t0 <= TAKEOVER_US / 1e6,
              f"first status after {(st_b[0] - t0) * 1000:.0f} ms" if st_b else "no status to B")


@test("T-A2-07")
def t_a2_07(ctx):
    """Takeover by a General packet while host A runs (A2.4, B2.4): B is owner at once (its status within 150 ms),
    the streams go to B from the next packet with sequence 0 (status; DDC0 where offered), nothing but the three
    TX_ARM_STATE copies goes to A after the takeover, the record goes to B once unasked, and B's watchdog runs from
    the General packet (B silent: its session ends, no status after 1.5 s)."""
    from .p2 import PORT_DDC, PORT_DDC0, ddc0_offered
    from .t_b5_more import status_count
    from .t_p2 import is_record
    netlog_start(ctx)  # the copies' gaps from the radio's send times where net.log is offered: host receive times
    # here come from a window that reads A and B in turn, so a copy can wait while B's packets are read (1 in 5 runs
    # on the model showed a 30 ms gap that the sends did not have)
    with Host(ctx.net) as a, Host(ctx.net) as b:
        offered = ddc0_offered(ctx, a)
        before = begin(a)
        last = last_reg_seq(before)
        t0 = time.monotonic()
        b.send(PORT_DISC, general())  # the takeover: B's first C&C packet is a General packet; B sends nothing more
        got_a, got_b = split_window(a, b, 0.6)
        owner_at_once(ctx, got_b, t0, b.port)
        s = seqs_from(got_b, PORT_DDC)
        ctx.check("status to B from sequence 0 (B2.7)", bool(s) and s[0] == 0, f"port 1025 sequence {s[:5]}")
        if offered:
            s = seqs_from(got_b, PORT_DDC0)
            ctx.check("DDC0 continues to B from sequence 0", bool(s) and s[0] == 0, f"port 1035 sequence {s[:5]}")
        else:
            ctx.part("DDC0 to B from sequence 0: DDC0 not offered here (record streams bit 0 = 0, P-RX-2)")
        n = check_copies(ctx, "old owner A", got_a, last, a.port)
        after = n[-1][0] if n else 0.0
        other = [(p, len(d)) for p, d, t in got_a if t > after
                 and not (p == PORT_REG and value(parse_regs(d), TX_ARM_STATE) is not None)]
        ctx.eq("no stream packet or register push to A after its last TX_ARM_STATE", other, [])
        recs = [d for p, d, _ in got_b if p == PORT_REG and is_record(d)]
        ctx.eq("the record sent to B once, unasked", len(recs), 1)
        radio_wait(ctx, 1.0)  # 1.6 s of radio time since B's General packet, no C&C from B
        b.recv(0.05)  # what queued meanwhile (status sent before the standby) is not judged
        ctx.eq("B's watchdog runs from its General packet: no status to B after 1.6 s without C&C",
               status_count(b, 0.3), 0)


@test("T-A2-08")
def t_a2_08(ctx):
    """After a takeover (A2.4 step 1 and 4): TX_MODE_CLASS 0, KEYED_TIMEOUT 500 ms, the session limits back at the
    persistent values; A's RX settings (here its DDC0 rate) kept until B writes its own. A sets class 1, a keyed
    timeout of 200 ms, tighter LIMIT_FWD_POWER and LIMIT_TX_TIME and 96 ksps; B takes over with a General packet only
    (no RX settings) and reads; then B writes 192 ksps."""
    from .p2 import (KEYED_TIMEOUT, LIMIT_FWD_POWER, LIMIT_TX_TIME, PORT_DDC, PORT_DDC0, TX_MODE_CLASS, ddc0_offered,
                     ddc_specific, need_record)
    from .t_atu import read
    lims = (LIMIT_FWD_POWER, LIMIT_TX_TIME)
    with Host(ctx.net) as a, Host(ctx.net) as b:
        offered = ddc0_offered(ctx, a)
        if offered and not need_record(ctx, a)[0x10] >> 1 & 1:  # ddc_rates bit 1: 96 ksps
            offered = False
            ctx.part("A's RX rate kept: 96 ksps not offered here (ddc_rates bit 1)")
        a.start(rate=96)
        a.recv_alive(0.2)
        persistent = {r: read(a, r) for r in lims}
        tight = {r: max(1, (v or 2) // 2) for r, v in persistent.items()}
        a.write([(TX_MODE_CLASS, 1), (KEYED_TIMEOUT, 200)] + list(tight.items()))
        a.recv_alive(0.1)
        set_a = {r: read(a, r) for r in (TX_MODE_CLASS, KEYED_TIMEOUT) + lims}
        ctx.eq("A's session values set (class 1, keyed timeout 200 ms, the tighter limits)", set_a,
               {TX_MODE_CLASS: 1, KEYED_TIMEOUT: 200, **tight})
        rate_a = fresh_rate(a, PORT_DDC0) if offered else 0
        b.send(PORT_DISC, general())  # the takeover, with no RX setting
        b.recv(0.05)
        got = {r: read(b, r) for r in (TX_MODE_CLASS, KEYED_TIMEOUT) + lims}
        ctx.eq("after the takeover: TX_MODE_CLASS 0, KEYED_TIMEOUT 500, the limits at the persistent values", got,
               {TX_MODE_CLASS: 0, KEYED_TIMEOUT: 500, **persistent})
        if offered:
            b.keepalive()
            kept = fresh_rate(b, PORT_DDC0)
            ctx.check("A's DDC0 rate kept for B until it writes its own (packets per second as A's, 10 %)",
                      rate_a > 0 and abs(kept - rate_a) <= 0.1 * rate_a, f"A {rate_a:.0f}/s, B {kept:.0f}/s")
            b.send(PORT_DDC, ddc_specific(192))
            b.recv_alive(0.1)
            mine = fresh_rate(b, PORT_DDC0)
            ctx.check("B's own 192 ksps then applies (about twice A's packets per second)",
                      rate_a > 0 and abs(mine - 2 * rate_a) <= 0.2 * rate_a, f"A {rate_a:.0f}/s, B {mine:.0f}/s")
        elif "96 ksps" not in " ".join(ctx.parts):
            ctx.part("A's RX settings kept until B writes its own: DDC0 not offered here (record streams bit 0 = 0, "
                     "P-RX-2)")
        b.stop()


# ---- T-A2-09: ping-pong (A2.4) ----
PING_PONG_TURNS = 40  # 2 s of turns 50 ms apart
TURN_S = 0.05
DROP_TAKEOVER = 4  # TX_ARM_STATE drop reason [23:16] (Table B8-3)


def takeover_notices(got) -> list[int]:
    """The TX_ARM_STATE words with drop reason TAKEOVER among received register packets."""
    from .p2 import parse_regs
    return [v for p, d, _ in got if p == PORT_REG for a, v in parse_regs(d)
            if a == TX_ARM_STATE and v & 0xF == 0 and v >> 16 & 0xFF == DROP_TAKEOVER]


def pp_turn(ctx, h: Host) -> tuple[list, int | None]:
    """One turn of a host: General (PA enable) and High Priority with run, which take the radio from the other host;
    TX_MODE_CLASS 1 and an arm with the new session's token. (the datagrams received meanwhile, the arm's state)."""
    from .p2 import ARM_MAGIC, PORT_HP, TX_ARM, high_priority, parse_regs, value
    from .t_atu import F_TX
    TX_MODE_CLASS = 0x0204
    h.send(PORT_DISC, general(pa=True))
    h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))
    h.running, h.hp_kw = True, dict(duc0_hz=F_TX)
    got = h.recv(0.01)
    pairs = sum((parse_regs(d) for p, d, _ in got if p == PORT_REG), [])
    h.write([(TX_MODE_CLASS, 1)], timeout=0.01)
    tok = value(pairs, TX_ARM_TOKEN)
    if tok is None:
        tok = value(h.write([(TX_ARM_TOKEN, 0)], timeout=0.02), TX_ARM_TOKEN)
    ans = h.write([(TX_ARM, (tok or 0) ^ ARM_MAGIC)], timeout=0.02)
    st = value(ans, TX_ARM_STATE)
    return got, None if st is None else st & 0xF


class KeptAlive:
    """While the block runs, a High Priority keepalive from h every 100 ms (in radio time, at least), carrying the state
    h last sent (hp_kw), from a thread: h's session is not ended by the watchdog while the test waits on something else
    (T-A2-09's GET_STATS baseline: on the emulator, late in a count, the mgmt reads took long enough for A's watchdog
    to end its session, so B's first turn was a session start, not a takeover: 40 counted for 41)."""

    def __init__(self, h, every: float = 0.1):
        import threading
        self.h, self.every, self.stop_ev, self.sent = h, every / max(Host.time_scale or 1, 1), threading.Event(), 0
        self.th = threading.Thread(target=self.run, daemon=True)
        self.last, self.max_gap = None, 0.0  # host s: the longest time between two keepalives so far

    def gap_now(self) -> float:
        """The longest host time without a keepalive so far, the time since the last one included."""
        import time
        return max(self.max_gap, 0.0 if self.last is None else time.monotonic() - self.last)

    def run(self):
        import time
        from .p2 import PORT_HP, high_priority
        while not self.stop_ev.is_set():
            try:
                self.h.send(PORT_HP, high_priority(run=True, **getattr(self.h, "hp_kw", {})))
            except OSError:  # the host's socket closed under it (a test that ended early): nothing more to keep
                return
            now = time.monotonic()
            if self.last is not None:
                self.max_gap = max(self.max_gap, now - self.last)
            self.last = now
            self.sent += 1
            self.stop_ev.wait(self.every)

    def __enter__(self):
        self.th.start()
        return self

    def __exit__(self, *exc):
        self.stop_ev.set()
        self.th.join()
        return False


def ping_pong_judgement(arms: list, dropped: list) -> list[int]:
    """The turns whose arm was accepted and not dropped with TAKEOVER by the next turn of the other host."""
    return [i for i, (a, d) in enumerate(zip(arms, dropped)) if a == 1 and not d]


def log_floor(unlocked: bool) -> int:
    """The fewest takeover log entries T-A2-09 accepts: one where arms were taken over (TX unlocked); none where TX is
    locked (443dcf0c: a locked image accepts no arm, so no takeover of an armed owner is logged)."""
    return 1 if unlocked else 0


LOG_EVERY_TURNS = 4  # T-A2-09: the log read every 4 turns (4 arm drops, about 32 step lines on emu-keys: inside 64)


def read_into(c, seen: dict, n0: int):
    """The log entries after the baseline n0 and after the last one seen, added to seen by sequence."""
    from .mgmt import read_log
    for e in read_log(c, max([n0, *seen]) + 1):
        seen[e[0]] = e


def takeover_lines(by_seq: list, whole: list, up0: float | None, up1: float | None) -> tuple[list[str], str]:
    """The takeover entries of the run: those READ_LOG gave from the baseline sequence on, together with those of the
    whole log whose uptime lies in the run (up0 to up1, s of uptime, from IDENTIFY), each entry once (by sequence).
    emu's ek32: the radio logged 7 takeover entries for the pair while the read from the baseline sequence gave none;
    the uptime window does not depend on that sequence (a log that wrapped, or numbering that moved on). (texts,
    what the two reads gave where they differ, else "")."""
    def take(es):
        return {e[0]: e for e in es if "takeover" in e[2].lower()}
    a = take(by_seq)
    b = {} if up0 is None or up1 is None else {k: e for k, e in take(whole).items()
                                               if up0 * 1000 - 1 <= e[1] <= up1 * 1000 + 1}
    both = {**a, **b}
    how = "" if set(a) == set(b) or up0 is None else (
        f"from the baseline sequence {len(a)} takeover entries ({len(by_seq)} entries in all), in the run's uptime "
        f"window {up0:.3f} to {up1:.3f} s {len(b)}: counted {len(both)}")
    return [both[k][2] for k in sorted(both)], how


@test("T-A2-09", whole=True)
def t_a2_09(ctx):
    """Two hosts alternating C&C every 50 ms (PING_PONG_TURNS turns): neither can stay armed (each arms at its turn,
    and every accepted arm is dropped with TAKEOVER by the other host's next turn, A2.4: the new owner starts
    unarmed), every takeover is counted (GET_STATS takeovers + turns - 1), and the log has at most one takeover entry
    per second for the pair (READ_LOG). Where TX is locked the arms are refused: 'neither stays armed' is then lock
    evidence, a part."""
    from .mgmt import Mgmt, read_log, stats
    from .core import RadioClock
    from .t_emu_a3 import tx_path
    from .t_mgmt import last_seq
    from .t_store import uptime
    clock = RadioClock(ctx)
    with Host(ctx.net) as a, Host(ctx.net) as b:
        unlocked = tx_path(ctx, a)
        with Mgmt(ctx.net) as c:  # the log baseline before A's first turn: no session to keep meanwhile
            n0 = last_seq(c)
        pp_turn(ctx, a)  # A the owner first: the turns from here on are takeovers
        a.recv(0.05)
        with KeptAlive(a), Mgmt(ctx.net) as c:  # A's session held across the read, so B's first turn is a takeover
            t0 = (stats(c) or {}).get("takeovers")
            up0 = uptime(c)
        hosts, arms, dropped = (b, a), [], []
        seen = {}  # the log read during the turns, by sequence (fw-m3, 15 Dec: on emu-keys 8 step lines per unkey
        # share a 64-entry READ_LOG window, so the takeover entries are read soon after they are made)
        with Mgmt(ctx.net) as lc:
            r0 = clock.now()
            for i in range(PING_PONG_TURNS):
                h, other = hosts[i % 2], hosts[(i + 1) % 2]
                w = time.monotonic()
                got, st = pp_turn(ctx, h)
                if i:  # the turn before was the other host's: its arm dropped by this takeover?
                    dropped.append(bool(takeover_notices(other.recv(0.01))))
                arms.append(st)
                if i % LOG_EVERY_TURNS == LOG_EVERY_TURNS - 1:
                    read_into(lc, seen, n0)
                time.sleep(max(0.0, TURN_S - (time.monotonic() - w)))
            last = hosts[(PING_PONG_TURNS - 1) % 2]
            final, _ = pp_turn(ctx, hosts[PING_PONG_TURNS % 2])  # one more turn drops the last arm
            dropped.append(bool(takeover_notices(last.recv(0.05))))
            took = clock.now() - r0
            read_into(lc, seen, n0)
        for h in hosts:
            h.stop(settle=0)
    with Mgmt(ctx.net) as c:
        t1 = (stats(c) or {}).get("takeovers")
        by_seq = read_log(c, n0 + 1, complete=True)
        stall = getattr(c, "log_stall", "")
        up1 = uptime(c)
        whole = read_log(c, 0) if up0 is not None and up1 is not None else []
    lines, how = takeover_lines(by_seq + list(seen.values()), whole, up0, up1)
    if how:
        ctx.notes.append(f"T-A2-09's log read: {how}" + (f"; {stall}" if stall else ""))
    turns = PING_PONG_TURNS + 1
    ctx.eq(f"every takeover counted (GET_STATS takeovers + {turns})", None if None in (t0, t1) else t1 - t0, turns)
    most = int(took) + 2  # one entry per started second of the run, its first included
    least = log_floor(unlocked)
    ctx.check(f"at most one takeover log entry per second for the pair ({took:.2f} s of radio time: at most {most}"
              + ("" if least else "; 0 allowed where TX is locked: no arm accepted, nothing armed taken over") + ")",
              least <= len(lines) <= most, f"{len(lines)} entries: {lines[:3]}")
    accepted = sum(1 for x in arms if x == 1)
    if unlocked:
        ctx.check("the arms were accepted at the turns (else nothing to drop)", accepted >= PING_PONG_TURNS // 2,
                  f"{accepted} of {len(arms)}")
        ctx.eq("neither stays armed: every accepted arm dropped with TAKEOVER at the other host's next turn",
               ping_pong_judgement(arms, dropped), [])
    else:
        ctx.part(f"neither can stay armed: TX locked here, the arms refused ({accepted} accepted): lock evidence only")
        ctx.no_pass = True
