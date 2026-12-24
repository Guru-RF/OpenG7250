"""B2.3 "Socket budget" on the emulator, from the CH394 model's register-write log (sock.log with writes: true, emu
6918e639; fw's bench proposals B2.3-m and B2.3-l, 7 Dec 2026).

T-B2-L01 (B2.3-m): the buffer sizes of Table B2-2 are written at bring-up, before each socket's first OPEN and all of them
before the first OPEN of any socket (the first OPEN's own sizes confirm), hold the table's values per local port, are 0 or powers of two and sum to 16 KB each way, and none is written again later in the run.
T-B2-L02 (B2.3-l): once P2 is up exactly the eight sockets of Table B2-1 are open, in UDP mode, one per local port; the only
other openings are the management socket on port 68 during a DHCP borrow (at most 2 s) and socket 0 in MACRAW for a
link-local probe; a General packet with non-default ports moves no socket.

WRITE entries: {t_us, socket, action "WRITE", reg "mr"|"port"|"rxbuf"|"txbuf", value, boot}, rxbuf and txbuf in KB, mr the
raw byte, port the 16-bit value; OPEN and CLOSE entries {t_us, socket, action, port, mode, mr, boot}, an OPEN also rxbuf and
txbuf in KB. t_us is on hw.trace's clock and restarts at each power-on; `boot` counts power-ons, an image RESTART is no new
boot (emu, 7 Dec 2026). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

from .core import Ctx, test

# Table B2-2: local port -> (receive KB, transmit KB)
BUFFERS = {1024: (1, 1), 1025: (2, 1), 1026: (1, 0), 1027: (4, 2), 1029: (4, 0), 1035: (0, 8), 7250: (2, 2), 7251: (2, 2)}
SIZES = {0, 1, 2, 4, 8, 16}
PORTS = sorted(BUFFERS)  # Table B2-1: the eight local ports, none on 1028 or 1036 and up
SOCKET_BUF = [BUFFERS[p] for p in PORTS]  # Table B2-2 in socket order (sockets 0 to 7: RX 1,2,1,4,4,0,2,2, TX 1,1,0,2,0,8,2,2)
BORROW_S = 2.0  # A1.11 "Bound on a borrow"
# a General packet naming non-default ports: bytes 5, 9, 15, 17 and 29 (the DDC-specific, High Priority, DUC0 I&Q, DDC0 I&Q
# and register-map ports; [P2] General packet)
MOVED = {5: 2000, 9: 2002, 15: 2004, 17: 2005, 29: 2006}


def last_boot(entries: list[dict]) -> list[dict]:
    """The entries of the last boot (the test's power cycle starts it), in time order."""
    if any("boot" in e for e in entries):
        last = max(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == last]
    return sorted(entries, key=lambda e: e.get("t_us", 0))


def proto(e: dict) -> str | None:
    """The socket's protocol from the raw Sn_MR byte (low nibble 1 TCP, 2 UDP, 4 MACRAW), else from the name in `mode`."""
    mr = e.get("mr")
    if isinstance(mr, int) and not isinstance(mr, bool):
        return {1: "TCP", 2: "UDP", 4: "MACRAW"}.get(mr & 0x0F)
    mode = str(e.get("mode", "")).upper()
    return next((p for p in ("MACRAW", "UDP", "TCP") if p in mode), None)


def is_udp(e: dict) -> bool:
    return proto(e) == "UDP"


def is_macraw(e: dict) -> bool:
    return proto(e) == "MACRAW"


def first_opens(entries: list[dict]) -> dict[int, dict]:
    """socket -> its first OPEN entry."""
    out: dict[int, dict] = {}
    for e in entries:
        if str(e.get("action", "")).upper() == "OPEN" and e.get("socket") not in out:
            out[e["socket"]] = e
    return out


def table_opens(entries: list[dict]) -> dict[int, dict]:
    """socket -> its first OPEN in UDP mode on a local port of Table B2-1. Socket 0 first serves the link-local probe in MACRAW
    and socket 7 the DHCP client on port 68, before the table's ports open: Table B2-2 holds for the ports of Table B2-1, not for
    those two earlier uses (emu's count of 7 Dec: sockets 0 and 7 at 1 KB and 2 KB then)."""
    out: dict[int, dict] = {}
    for e in entries:
        if str(e.get("action", "")).upper() == "OPEN" and is_udp(e) and e.get("port") in BUFFERS and e.get("socket") not in out:
            out[e["socket"]] = e
    return out


def writes_of(entries: list[dict], reg: str) -> dict[int, list[dict]]:
    """socket -> its WRITE entries of `reg`, in time order."""
    out: dict[int, list[dict]] = {}
    for e in entries:
        if str(e.get("action", "")).upper() == "WRITE" and e.get("reg") == reg:
            out.setdefault(e["socket"], []).append(e)
    return out


def judge_buffers(entries: list[dict]) -> list[tuple[str, bool, str]]:
    """The four conditions of B2.3-m on the entries of one boot: (name, ok, detail) each."""
    entries = last_boot(entries)
    opens = first_opens(entries)
    rx, tx = writes_of(entries, "rxbuf"), writes_of(entries, "txbuf")
    res: list[tuple[str, bool, str]] = []
    # (a) both sizes written before the socket's first OPEN
    late = [s for s, o in sorted(opens.items())
            if not (any(w["t_us"] <= o["t_us"] for w in rx.get(s, [])) and any(w["t_us"] <= o["t_us"] for w in tx.get(s, [])))]
    res.append(("each socket's receive and transmit sizes are written before its first OPEN", bool(opens) and not late,
                f"sockets {sorted(opens)} opened; without both sizes before the OPEN: {late}"))
    # (b) the sizes in force at the first OPEN on each local port of Table B2-1 are Table B2-2's, and all eight ports opened
    tops = table_opens(entries)
    force = {}
    for sk, o in tops.items():
        before = lambda ws: [w["value"] for w in ws.get(sk, []) if w["t_us"] <= o["t_us"]]
        r, t = before(rx), before(tx)
        force[sk] = (o.get("port"), r[-1] if r else None, t[-1] if t else None)
    wrong = {sk: v for sk, v in sorted(force.items()) if BUFFERS.get(v[0]) != (v[1], v[2])}
    unopened = sorted(set(BUFFERS) - {v[0] for v in force.values()})
    res.append(("the sizes per local port are those of Table B2-2", bool(force) and not wrong and not unopened,
                f"(socket: port, rx KB, tx KB) {dict(sorted(force.items()))}; differing {wrong}; ports never opened {unopened}"))
    if any(o.get("rxbuf") is not None for o in tops.values()):  # the OPEN's own sizes agree with the writes
        diff = {sk: (o.get("rxbuf"), o.get("txbuf")) for sk, o in sorted(tops.items())
                if (o.get("rxbuf"), o.get("txbuf")) != (force[sk][1], force[sk][2])}
        res.append(("each OPEN reports the sizes written", not diff, f"OPEN rxbuf, txbuf differing from the writes: {diff}"))
    # (c) every size 0 or a power of two up to 16; each direction sums to 16 over the eight sockets
    sizes = [w["value"] for ws in list(rx.values()) + list(tx.values()) for w in ws]
    lastv = lambda ws: {s: w[-1]["value"] for s, w in ws.items()}
    srx, stx = sum(lastv(rx).values()), sum(lastv(tx).values())
    res.append(("every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB",
                bool(sizes) and set(sizes) <= SIZES and srx == 16 and stx == 16,
                f"sizes {sorted(set(sizes))}; receive total {srx}, transmit total {stx} KB (sockets {sorted(lastv(rx))})"))
    # (e) bring-up order (B2.3: set at bring-up, before any socket opens; openg7250 12 Dec): Table B2-2 in socket order,
    # every socket's sizes written before the first OPEN of any socket, and that first OPEN's own sizes confirm them
    first = min((o for o in opens.values()), key=lambda o: o.get("t_us", 0), default=None)
    if first is not None:
        t1 = first["t_us"]
        early = {sk: (next((w["value"] for w in rx.get(sk, []) if w["t_us"] < t1), None),
                      next((w["value"] for w in tx.get(sk, []) if w["t_us"] < t1), None)) for sk in range(len(SOCKET_BUF))}
        off = {sk: v for sk, v in early.items() if v != SOCKET_BUF[sk]}
        res.append(("Table B2-2's sizes of all eight sockets written before the first OPEN of any socket (bring-up order)",
                    not off, f"first OPEN socket {first.get('socket')} at {t1} us; (rx, tx) KB written before it, where "
                             f"not the table's (socket: got): {off}"))
        own = (first.get("rxbuf"), first.get("txbuf"))
        sk1 = first.get("socket")
        if own != (None, None) and isinstance(sk1, int) and 0 <= sk1 < len(SOCKET_BUF):
            res.append(("the first OPEN's own sizes are Table B2-2's for its socket", own == SOCKET_BUF[sk1],
                        f"socket {sk1}: OPEN rxbuf, txbuf {own}, table {SOCKET_BUF[sk1]}"))
    # (d) no size is written again later in the run
    again = {(s, reg): [(w["t_us"], w["value"]) for w in ws[s]] for reg, ws in (("rxbuf", rx), ("txbuf", tx)) for s in ws
             if len(ws[s]) > 1}
    res.append(("no size is written again later in the run", not again,
                f"sockets and registers written more than once, with (t_us, KB): {again}"))
    return res


def open_sockets(entries: list[dict]) -> tuple[dict[int, dict], list[str]]:
    """Replay the OPEN and CLOSE entries of one boot: (socket -> its OPEN entry while open at the end, the problems met: a
    second socket on a port, more than eight sockets open at once)."""
    state: dict[int, dict] = {}
    problems: list[str] = []
    for e in last_boot(entries):
        act, s = str(e.get("action", "")).upper(), e.get("socket")
        if act == "OPEN":
            state[s] = e
            ports = [o.get("port") for o in state.values() if is_udp(o)]
            if e.get("port") is not None and is_udp(e) and ports.count(e["port"]) > 1:
                problems.append(f"{e['t_us']}: a second socket on port {e['port']}")
            if len(state) > 8:
                problems.append(f"{e['t_us']}: {len(state)} sockets open")
        elif act == "CLOSE":
            state.pop(s, None)
    return state, problems


def other_openings(entries: list[dict]) -> list[dict]:
    """Every OPEN in the boot that is not one of Table B2-1's UDP ports."""
    return [e for e in last_boot(entries)
            if str(e.get("action", "")).upper() == "OPEN" and not (is_udp(e) and e.get("port") in BUFFERS)]


def judge_budget(entries: list[dict]) -> list[tuple[str, bool, str]]:
    from .t_mgmt import mgmt_borrows
    entries = last_boot(entries)
    state, problems = open_sockets(entries)
    ports = sorted(o.get("port") for o in state.values())
    res: list[tuple[str, bool, str]] = []
    res.append(("with P2 up exactly 8 sockets are open, in UDP mode, one per local port of Table B2-1 (none on 1028 or 1036 and up)",
                len(state) == 8 and all(is_udp(o) for o in state.values()) and ports == PORTS,
                f"open at the end: {dict(sorted((s, (o.get('port'), o.get('mode'), o.get('mr'))) for s, o in state.items()))}"))
    mgmt = {o["socket"] for o in entries if str(o.get("action", "")).upper() == "OPEN" and o.get("port") == 7251}
    extra = other_openings(entries)
    bad = [(e["t_us"], e["socket"], e.get("port"), e.get("mode")) for e in extra
           if not ((e.get("port") == 68 and e["socket"] in mgmt and is_udp(e)) or (e["socket"] == 0 and is_macraw(e)))]
    res.append(("only two other openings: the management socket on port 68 and socket 0 in MACRAW", not bad,
                f"{len(extra)} other openings; not one of the two (t_us, socket, port, mode): {bad}"))
    _, borrows = mgmt_borrows(entries)
    long = [round((b - a) / 1e6, 3) for a, b in borrows if b - a > BORROW_S * 1e6]
    res.append((f"a borrow of the management socket lasts at most {BORROW_S:g} s", not long,
                f"borrows longer (s): {long}; {len(borrows)} borrows"))
    res.append(("no ninth socket and no second socket on any port", not problems, f"{problems}"))
    return res


def moved_after(entries: list[dict], t_us: int) -> list[dict]:
    """After t_us: a write of a socket's port register or an OPEN on a port that is not one of Table B2-1's or the borrow's 68
    (a General packet's non-default ports must move no socket; a borrow writes 68 and 7251 and is no move)."""
    allowed = set(BUFFERS) | {68}
    out = []
    for e in last_boot(entries):
        if e.get("t_us", 0) <= t_us:
            continue
        act = str(e.get("action", "")).upper()
        if (act == "WRITE" and e.get("reg") == "port" and e.get("value") not in allowed) or \
                (act == "OPEN" and e.get("port") not in allowed):
            out.append(e)
    return out


def need_log(ctx: Ctx):
    for f in ("sock.log", "power.cycle"):
        ctx.need(f)


@test("T-B2-L01")
def t_b2_l01(ctx: Ctx):
    """B2.3 "Socket budget" (0053; fw's proposal B2.3-m): from the register-write log of a cold start, every socket's buffer
    sizes are written before its first OPEN, equal Table B2-2 per local port, are 0 or powers of two summing to 16 KB each
    way, and none is written again through a session start and stop and a management request."""
    from .mgmt import Mgmt, stats
    from .p2 import Host, wait_reachable
    from .t_mgmt import sock_log_read
    need_log(ctx)
    ctx.fixture("sock.log", action="start", writes=True)  # from before the power cycle: the bring-up writes
    try:
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "power-on (B2.3-m)")
        with Host(ctx.net) as h:
            h.start()
            h.drain(0.3)
            h.stop()
        with Mgmt(ctx.net) as c:
            ctx.got(stats(c), "GET_STATS")
        entries = sock_log_read(ctx)
    finally:
        ctx.fixture("sock.log", action="stop")
    ctx.check("sock.log holds WRITE entries of the last boot", any(e.get("action") == "WRITE" for e in last_boot(entries)),
              f"{len(entries)} entries, actions {sorted({str(e.get('action')) for e in entries})}")
    for name, ok, detail in judge_buffers(entries):
        ctx.check(name, ok, detail)
    ctx.part("a Set IP and a DHCP renewal after the bring-up are not run here (no size is written again through them: "
             "judged only through the session and the management request); Set IP is T-B3-25's, a renewal T-A1-98's")


@test("T-B2-L02")
def t_b2_l02(ctx: Ctx):
    """B2.3 "Socket budget" (0008, 0017; fw's proposal B2.3-l): once P2 is up exactly the eight sockets of Table B2-1 are
    open, in UDP mode, one per local port; the only other openings are the management socket on port 68 during a borrow of
    at most 2 s and socket 0 in MACRAW for a link-local probe; a General packet with non-default ports (B2.3, T-B7-03) moves
    no socket: no write to a socket's port register and no OPEN after it."""
    from .mgmt import Mgmt, stats
    from .p2 import PORT_DISC, Host, general, wait_reachable
    from .t_mgmt import sock_log_read
    need_log(ctx)
    ctx.fixture("sock.log", action="start", writes=True)
    try:
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "power-on (B2.3-l)")
        with Host(ctx.net) as h:
            h.start()
            h.drain(0.3)
            with Mgmt(ctx.net) as c:
                ctx.got(stats(c), "GET_STATS")
            t_mark = int((ctx.fixture("hw.observe") or {}).get("t_us", 0)) if "hw.observe" in ctx.endpoint.get("fixtures", []) else None
            h.send(PORT_DISC, general(ports=MOVED))
            h.keepalive()
            h.drain(0.4)
            h.stop()
        entries = sock_log_read(ctx)
    finally:
        ctx.fixture("sock.log", action="stop")
    for name, ok, detail in judge_budget(entries):
        ctx.check(name, ok, detail)
    if t_mark is None:
        ctx.part("a General packet with non-default ports moves no socket: not judged, no hw.observe clock for the moment it was sent")
    else:
        ctx.eq("a General packet with non-default ports (bytes 5, 9, 15, 17, 29): no socket's port written, none opened on them",
               moved_after(entries, t_mark), [])
    ctx.part("the link-local probe's MACRAW and a borrow appear only where the radio held no lease at the bring-up (the lane's DHCP "
             "server answers or not); the check on them holds for what the log shows")
