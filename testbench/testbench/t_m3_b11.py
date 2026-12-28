"""M3 safety tests of B11 that the catalogue puts on the radio: stale High Priority packets (B11.6a; T-B11-10, -11,
-14, -15, -16), a truncated PTT packet (T-B11-02) and closed ports (T-B11-08). Checked first on the reference model
with TX unlocked (the 10 ms rule exactly there; the radio ignores 9 ms or less and accepts 11 ms or more).

Each test is a series of phases. Within a phase the owner's High Priority packets go out at their planned offsets
(ms); between phases the bench reads TX_STATE and the GET_STATS counters hp_stale, hp_resync and hp_release
(Table M-6). Planned gaps keep 3 ms or more from the 10 ms boundary, so host jitter cannot flip an edge.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import socket
import time

from .core import Ctx, Skip, is_model, radio_wait, test
from .mgmt import Mgmt, stats
from .p2 import scale  # time_scale, read on p2.Host itself
from .p2 import PORT_HP, Host, high_priority
from .t_atu import F_TX, tx_state
from .t_m3_atu import CLASS_SSB, Owner

COUNTERS = ("hp_stale", "hp_resync", "hp_release")


INJECT_BASE_US = 50_000  # the first planned packet this long after the net.inject call (radio time)


def injected(ctx) -> bool:
    """The emulator places each phase's packets by net.inject on the radio's clock (exact offsets); the model and the
    radio keep the host's busy wait (planned gaps 3 ms or more from the 10 ms boundary)."""
    return getattr(ctx, "kind", None) == "emulator" and not is_model(ctx.endpoint) \
        and "net.inject" in ctx.endpoint.get("fixtures", [])


def play(o: Owner, plan: list[tuple[float, int, int]]):
    """Send (t_ms, ptt, seq) High Priority packets of the owner at t_ms after the start: on the emulator by one
    net.inject call (the offsets exact on the radio's clock), then a radio-time wait past the last; elsewhere by the
    host's busy wait."""
    if injected(o.ctx):
        ctx = o.ctx
        at = [INJECT_BASE_US + round(t_ms * 1000) for t_ms, _, _ in plan]
        pkts = [high_priority(run=True, ptt=bool(ptt), duc0_hz=F_TX, seq=seq) for _, ptt, seq in plan]
        r = ctx.fixture("net.inject", host=0, from_port=o.h.port, to_port=PORT_HP, at_us=at,
                        payloads=[p.hex() for p in pkts]) or {}
        placed = r.get("t_us") or []
        if len(placed) != len(plan):
            ctx.check("net.inject placed the phase's packets", False, f"{len(placed)} of {len(plan)}: {r}")
        radio_wait(ctx, (at[-1] + 10_000) / 1e6)
        o.hp = dict(o.hp, ptt=bool(plan[-1][1]))
        o.h.hp_kw = dict(o.hp)
        return
    t0 = time.perf_counter()
    k = scale()  # the plan in radio ms on a faster emulator (time_scale; 1 elsewhere)
    for t_ms, ptt, seq in plan:
        while (time.perf_counter() - t0) * k * 1000 < t_ms:
            pass
        o.h.send(PORT_HP, high_priority(run=True, ptt=bool(ptt), duc0_hz=F_TX, seq=seq))
    o.hp = dict(o.hp, ptt=bool(plan[-1][1]))
    o.h.hp_kw = dict(o.hp)


ARM_REFUSAL = {2: "NOT_RUNNING", 3: "WATCHDOG_DISABLED", 4: "IN_FAULT", 5: "INHIBITED", 6: "PTT_ACTIVE",
               9: "NO_MODE_CLASS", 10: "BAD_TOKEN"}  # TX_ARM_STATE [15:8] (Table B8-3 arm reject reasons)
DROP = {1: "HOST_DISARM", 2: "RUN_CLEARED", 3: "WATCHDOG", 4: "TAKEOVER", 5: "RESET", 6: "FAULT", 9: "SESSION_CHANGED",
        11: "MAINTENANCE", 12: "REDISCOVERY"}  # TX_ARM_STATE [23:16] (Table A3-1)


def arm_text(st, ts) -> str:
    """TX_STATE bits 3-5 and TX_ARM_STATE's state, last arm refusal [15:8] and last drop reason [23:16], named."""
    t = (f"TX_STATE {ts:#010x}: bit 3 {ts >> 3 & 1} (out of range or 0 W), bit 4 {ts >> 4 & 1} (PA disabled), bit 5 "
         f"{ts >> 5 & 1} (inhibit)" if ts is not None else "no TX_STATE")
    if st is None:
        return t + "; no TX_ARM_STATE"
    r, d = st >> 8 & 0xFF, st >> 16 & 0xFF
    return (t + f"; TX_ARM_STATE state {st & 0xF}, last arm refusal {r} {ARM_REFUSAL.get(r, '')}".rstrip()
            + f", last drop reason {d} {DROP.get(d, '')}".rstrip())


class Phases:
    """An armed owner (PTT class) and the counters before each phase."""

    def __init__(self, ctx: Ctx, h: Host, c: Mgmt):
        self.ctx, self.h, self.c = ctx, h, c
        self.o = Owner(ctx, h)
        self.o.setup(CLASS_SSB)
        # the set-up's arm reading while the session still runs (each Host.write sends a keepalive first): taken after
        # the keepalives stop, its two register reads (0.3 s each) let the model's 1 s watchdog end T-B11-02's session
        self.arm_info("after the set-up")
        self.o.idle(0.03)  # 30 ms after the arm confirmation: a first edge passes the 10 ms rule
        # from here only the planned packets: no keepalive before a register read (Host.write), since an unnumbered
        # packet between phases would take part in the numbering. A test's phases end well inside the 1 s watchdog.
        h.running = False
        self.last_seq = 0  # the newest sequence number played (numbered mode: the stop must be newer)
        self.numbered = False  # a numbered packet played: from here no keepalive (it would take part in the numbering)
        self.ka_ptt1 = None  # host time of the last keepalive that carried PTT 1 (gate 500 N1: it can move t_ref)
        self.n = self.kept(self.counts)  # emu (73a8d45a): this first read left a 1.6 s gap, the watchdog ended the session

    def kept(self, fn):
        """fn with the session kept alive on the emulator (KeptAlive: a High Priority keepalive every 100 ms carrying
        the state last sent) while no numbered packet has been played; in numbered mode a keepalive would be counted
        stale, so the phases' gaps must stay under the 1 s watchdog unaided (a limit named in emu_limit)."""
        if self.numbered:
            return fn()
        from .t_b10_more import EmuKept
        ka = EmuKept(self.ctx, self.h).start()
        k = ka.k
        try:
            return fn()
        finally:
            ka.stop()
            if k is not None and k.sent and (getattr(self.h, "hp_kw", None) or {}).get("ptt"):
                self.ka_ptt1 = k.last  # its keepalives carried PTT 1: a later t_ref for the next edge (B11.6a)

    def arm_info(self, when: str) -> None:
        """Information: TX_ARM_STATE (state, last arm refusal [15:8], last drop reason [23:16]) and TX_STATE (fw-m4,
        73a8d45a: each session needs its own General, mode class, fresh token and arm)."""
        from .p2 import TX_ARM_STATE
        from .t_atu import read
        st, ts = read(self.h, TX_ARM_STATE), tx_state(self.h)
        self.ctx.check(f"information (not judged): the session {when}", True, arm_text(st, ts))

    def counts(self) -> dict:
        s = stats(self.c) or {}
        return {k: s.get(k) for k in COUNTERS}

    def phase(self, label: str, plan, keyed: int, **deltas):
        """Play the plan, then: keyed or not, and each counter's increase as given (others unchanged)."""
        ka_note = ""
        if self.ka_ptt1 is not None:  # gate 500 N1: B11.6a counts an edge from the latest earlier packet with PTT 1
            ka_note = (f"; a keepalive with PTT 1 was sent {time.monotonic() - self.ka_ptt1:.3f} s of host time before "
                       "this phase's plan began, so the first edge's t_ref may be that keepalive, not the plan's last 1")
            self.ka_ptt1 = None
        play(self.o, plan)
        nums = [q for _, _, q in plan if q]
        if nums:
            self.last_seq = nums[-1]
            self.numbered = True
        ts = self.kept(lambda: tx_state(self.h))
        got = None if ts is None else ts & 1
        why = ""
        if got != keyed:  # fw-m4 (73a8d45a): TX_STATE bits 3-5 and TX_ARM_STATE show why a PTT did not key
            from .p2 import TX_ARM_STATE
            from .t_atu import read
            why = "; " + arm_text(read(self.h, TX_ARM_STATE), ts)
        self.ctx.check(f"{label}: keyed = {keyed}", got == keyed, f"got {got}, want {keyed}{why}{ka_note}")
        n = self.kept(self.counts)
        want = {k: deltas.get(k, 0) for k in COUNTERS}
        got = {k: (None if n[k] is None or self.n[k] is None else n[k] - self.n[k]) for k in COUNTERS}
        self.ctx.eq(f"{label}: GET_STATS increases {want}", got, want)
        self.n = n
        return ts


def session(ctx: Ctx, body):
    if getattr(ctx, "kind", None) == "emulator" and not is_model(ctx.endpoint):
        if not injected(ctx):
            raise Skip("on the emulator the phases need net.inject: the host's own timing does not keep a planned gap on "
                       "its side of B11.6a's 9 and 11 ms there")
        if not ctx.__dict__.get("_b11_limit"):
            ctx.__dict__["_b11_limit"] = True
            from .t_b10_more import emu_limit
            emu_limit(ctx, "each phase's High Priority packets placed by net.inject on the radio's clock (exact "
                           "offsets, the same planned gaps as on the model), not sent by the host; the counters read "
                           "by GET_STATS between phases; the session kept alive (KeptAlive) through the set-up's read "
                           "and between phases until a numbered packet is played, after which a keepalive would be "
                           "counted stale, so the numbered phases rely on gaps under the 1 s watchdog; the owner's "
                           "DUC I&Q from duc.feed throughout (port 1029, outside port 1027's numbering), so a key "
                           "does not end by the underrun")
    with Host(ctx.net) as h, Mgmt(ctx.net) as c:
        p = None
        feed = None
        try:
            p = Phases(ctx, h, c)
            if injected(ctx) and "duc.feed" in ctx.endpoint.get("fixtures", []):
                # emu (73a8d45a, dbad425d): T-B11-16's injected PTT keyed, then unkeyed by the underrun (reason 3)
                # before the next phases, with no DUC I&Q; duc.feed on port 1029 takes no part in port 1027's numbering
                from .t_m3_caps import DucFeed
                feed = DucFeed(ctx, h, 0.01)
                feed.__enter__()
            body(p)
        finally:
            if feed is not None:
                feed.__exit__(None, None, None)
            if p is not None and p.last_seq:
                # numbered mode discards an unnumbered packet, so the stop is numbered, newer than the last (emu,
                # 73a8d45a: T-B11-10, -16's session ran on, and the calibration restore got 57)
                h.send(PORT_HP, high_priority(run=False, duc0_hz=F_TX, seq=p.last_seq % 0xFFFFFFFF + 1))
                h.running = False
                h.recv(0.05)
            h.stop()


def engage(first: int) -> list:
    """Three consecutive newer non-zero numbers, PTT 0, 2 ms apart: numbered mode from the third (B11.6a)."""
    return [(2 * i, 0, (first + i - 1) % 2**32 + (1 if (first + i - 1) % 2**32 == 0 else 0)) for i in range(3)]


@test("T-B11-11")
def t_b11_11(ctx: Ctx):
    """Unnumbered: PTT 1, 0, 1 within 5 ms keys once only; a 1 10 ms or more after the latest 1 keys again."""
    def body(p: Phases):
        log = "key.log" in ctx.endpoint.get("fixtures", [])
        if log:
            ctx.fixture("key.log", action="start")
        p.phase("1, 0, 1 at 0, 2, 4 ms", [(0, 1, 0), (2, 0, 0), (4, 1, 0)], keyed=0)
        p.phase("0, then 1 at 16 ms after the latest 1 (>= 10 ms)", [(0, 0, 0), (16, 1, 0)], keyed=1)
        if log:
            # "keys" is an accepted edge (B11.6a); its RF follows the key sequence of A3.9a item 4, so the first 1,
            # released 2 ms later, may never reach RF. Judged on RF key-ons by the packets' arrival times: none from
            # the ignored 1 (third packet) until the late one (fifth), and the late one keys.
            from .t_cw import read_all
            rep = read_all(ctx)
            hp = [e["t_us"] for e in rep["hp"]]
            ons = [e["t_us"] for e in rep["key"] if e.get("on")]
            if ctx.check("key.log: the five High Priority packets", len(hp) >= 5, f"{len(hp)} packets"):
                ctx.eq("no key-on from the ignored 1 (between the third and the fifth packet)",
                       [t for t in ons if hp[2] <= t < hp[4]], [])
                ctx.check("the late 1 keys (a key-on after the fifth packet)", any(t >= hp[4] for t in ons), f"{ons}")
        else:
            ctx.part("'keys once only' counted by key.log: not offered here; judged by TX_STATE at the phase ends")
    session(ctx, body)


@test("T-B11-10")
def t_b11_10(ctx: Ctx):
    """Numbered: a duplicate or older packet is discarded and counted and does not key; 0xFFFFFFFF -> 1 is newer; 0
    after 0xFFFFFFFF is discarded."""
    def body(p: Phases):
        p.phase("engage with 1, 2, 3", engage(1), keyed=0)
        p.phase("4 with PTT 1 keys", [(0, 1, 4)], keyed=1)
        p.phase("5 with PTT 0 unkeys", [(0, 0, 5)], keyed=0)
        p.phase("an older 4 with PTT 1 (after the newer PTT 0): discarded, no key", [(15, 1, 4)], keyed=0,
                hp_stale=1)
        p.phase("a duplicate 5: discarded", [(0, 0, 5)], keyed=0, hp_stale=1)
    session(ctx, body)

    def wrap(p: Phases):
        p.phase("engage with 0xFFFFFFFD, 0xFFFFFFFE, 0xFFFFFFFF", engage(0xFFFFFFFD), keyed=0)
        p.phase("0 directly after 0xFFFFFFFF (PTT 1): discarded, no key", [(0, 1, 0)], keyed=0, hp_stale=1)
        p.phase("then 1, newer than 0xFFFFFFFF across the wrap: its PTT 1 keys", [(0, 0, 1), (16, 1, 2)], keyed=1)
    session(ctx, wrap)


@test("T-B11-14")
def t_b11_14(ctx: Ctx):
    """1, 2: the unnumbered rule still applies; after 3 numbered: a duplicate of 2 and a single 0 are discarded."""
    def body(p: Phases):
        # in one phase: the 5 ms are counted from the packet with PTT 1, so no register read between them
        p.phase("1 PTT 1, 2 PTT 0, 3 PTT 1 at 0, 2, 5 ms: 3's edge, 5 ms after the latest 1, ignored (the unnumbered "
                "rule still applies to the three)", [(0, 1, 1), (2, 0, 2), (5, 1, 3)], keyed=0)
        p.phase("numbered from 3: a duplicate of 2 discarded", [(0, 0, 2)], keyed=0, hp_stale=1)
        p.phase("a single 0 after 3: discarded", [(0, 0, 0)], keyed=0, hp_stale=1)
    session(ctx, body)


@test("T-B11-15")
def t_b11_15(ctx: Ctx):
    """Restart at 1 after 1000: 1 to 4 discarded, 5 resynchronises without keying, a later edge keys; older by more
    than 2^16 resynchronises at once; a 0->1 in a discarded packet never keys."""
    from .mgmt import read_log
    # the log's last sequence number before the session: reading a long log (late in a full run) between phases took
    # long enough for the 1 s watchdog, with no keepalive between phases (full model runs, 8 Dec); inside the session
    # only the entries from here on are read
    with Mgmt(ctx.net) as c:
        s0 = max([e[0] for e in read_log(c, complete=True)], default=-1)

    def body(p: Phases):
        p.phase("engage with 998, 999, 1000", engage(998), keyed=0)
        p.phase("1 to 4 with PTT 1: discarded, none keys", [(2 * i, 1, i + 1) for i in range(4)], keyed=0,
                hp_stale=4)
        n0 = max([e[0] for e in read_log(p.c, s0 + 1, complete=True)], default=s0)
        p.phase("5 with PTT 1: resynchronised, its 0->1 does not key", [(0, 1, 5)], keyed=0, hp_resync=1)
        new = read_log(p.c, n0 + 1, complete=True)
        ctx.check("the resynchronisation logged (Table M-6 hp_resync: 'each also logged'; the text is not fixed)",
                  len(new) >= 1, f"{[e[2] for e in new]}")
        p.phase("then 0 and 1 >= 10 ms after the latest 1: keys", [(0, 0, 6), (16, 1, 7)], keyed=1)
        p.phase("released", [(0, 0, 8)], keyed=0)
    session(ctx, body)

    def far(p: Phases):
        p.phase("engage with 100000, 100001, 100002", engage(100000), keyed=0)
        p.phase("1 (older by more than 2^16) with PTT 1: resynchronised at once, no key", [(0, 1, 1)], keyed=0,
                hp_resync=1)
    session(ctx, far)


@test("T-B11-16")
def t_b11_16(ctx: Ctx):
    """Numbered, keyed by PTT: an older packet with PTT 0 is discarded but unkeys (reason 1, arm kept); later accepted
    1s do not key; an accepted 0 then 1 keys."""
    def body(p: Phases):
        p.phase("engage with 1, 2, 3", engage(1), keyed=0)
        p.phase("4 with PTT 1 keys", [(0, 1, 4)], keyed=1)
        ts = p.phase("an older 3 with PTT 0: discarded, unkeys", [(0, 0, 3)], keyed=0, hp_stale=1, hp_release=1)
        ctx.eq("unkey reason 1 (TX_STATE [23:16])", None if ts is None else (ts >> 16) & 0xFF, 1)
        from .p2 import TX_ARM_STATE
        from .t_atu import read
        st = read(p.h, TX_ARM_STATE)
        ctx.eq("the arm kept (TX_ARM_STATE [3:0] = 1)", None if st is None else st & 0xF, 1)
        p.phase("accepted 5, 6 with PTT 1: no key (the bit counts as 1)", [(0, 1, 5), (16, 1, 6)], keyed=0)
        p.phase("accepted 7 with PTT 0, then 8 with PTT 1 >= 10 ms after the latest 1: keys", [(0, 0, 7), (16, 1, 8)],
                keyed=1)
        p.phase("released", [(0, 0, 9)], keyed=0)
    session(ctx, body)


@test("T-B11-02")
def t_b11_02(ctx: Ctx):
    """A truncated High Priority packet with PTT set does not key (B11.1: a packet not acted on has no effect)."""
    def body(p: Phases):
        from .core import radio_wait
        full = high_priority(run=True, ptt=True, duc0_hz=F_TX)
        log = "key.log" in ctx.endpoint.get("fixtures", [])
        if log:
            ctx.fixture("key.log", action="start")
        before = tx_state(p.h)
        for n in (5, 60, 1443):
            p.h.send(PORT_HP, full[:n])
            radio_wait(ctx, 0.05)  # no keepalive: a PTT 0 packet would hide a key (B11.3, Table B11-1)
            ts = tx_state(p.h)
            ctx.eq(f"{n} of 1444 bytes with PTT set: not acted on (TX_STATE bit 0 and the last unkey reason "
                   "[23:16] unchanged)", None if ts is None or before is None else (ts & 1, ts >> 16 & 0xFF),
                   None if before is None else (0, before >> 16 & 0xFF))
        if log:
            from .t_cw import read_all
            ons = [e for e in read_all(ctx)["key"] if e.get("on")]
            ctx.eq("key.log: no key-on from the truncated packets", len(ons), 0)
        p.o.set(ptt=True)
        p.o.idle(0.05)
        ts = tx_state(p.h)
        ctx.eq("the whole packet with PTT set keys (the session works)", None if ts is None else ts & 1, 1)
        p.o.set(ptt=False)
    session(ctx, body)


CLOSED = (1028, 1030, 1036, 1100, 7249, 7252)  # not in Table B2-1


def connected_wait(ctx, s: socket.socket, radio_s: float) -> str:
    """What a connected UDP socket gets within radio_s of radio time (group N: radio time, not host time):
    "a datagram", "ICMP port unreachable" (a refused connection) or "nothing"."""
    from .core import RadioClock
    clock = RadioClock(ctx)
    t0 = clock.now()
    while clock.now() - t0 < radio_s:
        try:
            s.settimeout(0.05)
            s.recv(2048)
            return "a datagram"
        except ConnectionRefusedError:
            return "ICMP port unreachable"
        except (socket.timeout, OSError):
            continue
    return "nothing"


@test("T-B11-08")
def t_b11_08(ctx: Ctx):
    """Datagrams to port 1028 and other closed ports get no reply from the firmware; whether the CH394Q sends ICMP is
    recorded (a connected UDP socket sees an ICMP port unreachable as a refused connection)."""
    from .p2 import none_for
    ports = [p for p in CLOSED if not ctx.net.connect or p in ctx.net.connect]
    if not ports:
        from .core import Skip
        raise Skip("radio.connect maps no closed port")
    icmp = {}
    with Host(ctx.net) as h:
        for p in ports:
            h.send(p, b"\0" * 64)
            dest = ctx.net.dest(p)
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            try:
                s.connect(dest)
                s.send(b"\0" * 64)
                icmp[p] = connected_wait(ctx, s, 0.3)
            finally:
                s.close()
        none_for(ctx, h, f"no datagram from closed ports {ports} (0.5 s of radio time)", 0.5)
    ctx.check("no datagram reply on a connected socket either", all(v != "a datagram" for v in icmp.values()),
              f"{icmp}")
    ctx.notes.append(f"ICMP recorded per closed port: {icmp}")
