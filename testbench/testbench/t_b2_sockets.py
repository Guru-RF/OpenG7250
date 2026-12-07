"""B2.3 "Socket budget" on the emulator, from the CH394 model's register-write log (sock.log with writes: true, emu
6918e639; fw's bench proposal B2.3-m, 7 Dec 2026).

T-B2-L01 (B2.3-m): the buffer sizes of Table B2-2 are written at bring-up, before each socket's first OPEN, hold the
table's values per local port, are 0 or powers of two and sum to 16 KB each way, and none is written again later in the run.

WRITE entries: {t_us, socket, action "WRITE", reg "mr"|"port"|"rxbuf"|"txbuf", value, boot}, rxbuf and txbuf in KB, mr the
raw byte, port the 16-bit value; OPEN and CLOSE entries {t_us, socket, action, port, mode, mr, boot}, an OPEN also rxbuf and
txbuf in KB. t_us is on hw.trace's clock and restarts at each power-on; `boot` counts power-ons, an image RESTART is no new
boot (emu, 7 Dec 2026). GPL-3.0-or-later, (c) 2026 ON8ST."""
from __future__ import annotations

from .core import Ctx, test

# Table B2-2: local port -> (receive KB, transmit KB)
BUFFERS = {1024: (1, 1), 1025: (2, 1), 1026: (1, 0), 1027: (4, 2), 1029: (4, 0), 1035: (0, 8), 7250: (2, 2), 7251: (2, 2)}
SIZES = {0, 1, 2, 4, 8, 16}


def last_boot(entries: list[dict]) -> list[dict]:
    """The entries of the last boot (the test's power cycle starts it), in time order."""
    if any("boot" in e for e in entries):
        last = max(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == last]
    return sorted(entries, key=lambda e: e.get("t_us", 0))


def first_opens(entries: list[dict]) -> dict[int, dict]:
    """socket -> its first OPEN entry."""
    out: dict[int, dict] = {}
    for e in entries:
        if str(e.get("action", "")).upper() == "OPEN" and e.get("socket") not in out:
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
    # (b) the sizes in force at the first OPEN per local port are Table B2-2's
    force = {}
    for s, o in opens.items():
        before = lambda ws: [w["value"] for w in ws.get(s, []) if w["t_us"] <= o["t_us"]]
        r, t = before(rx), before(tx)
        force[s] = (o.get("port"), r[-1] if r else None, t[-1] if t else None)
    wrong = {s: v for s, v in sorted(force.items()) if BUFFERS.get(v[0]) != (v[1], v[2])}
    unknown = sorted(v[0] for v in force.values() if v[0] not in BUFFERS)
    res.append(("the sizes per local port are those of Table B2-2", bool(force) and not wrong and not unknown,
                f"(socket: port, rx KB, tx KB) {dict(sorted(force.items()))}; differing {wrong}"))
    if any(o.get("rxbuf") is not None for o in opens.values()):  # the OPEN's own sizes agree with the writes
        diff = {s: (o.get("rxbuf"), o.get("txbuf")) for s, o in sorted(opens.items())
                if (o.get("rxbuf"), o.get("txbuf")) != (force[s][1], force[s][2])}
        res.append(("each OPEN reports the sizes written", not diff, f"OPEN rxbuf, txbuf differing from the writes: {diff}"))
    # (c) every size 0 or a power of two up to 16; each direction sums to 16 over the eight sockets
    sizes = [w["value"] for ws in list(rx.values()) + list(tx.values()) for w in ws]
    lastv = lambda ws: {s: w[-1]["value"] for s, w in ws.items()}
    srx, stx = sum(lastv(rx).values()), sum(lastv(tx).values())
    res.append(("every size is 0, 1, 2, 4, 8 or 16 KB and each direction sums to 16 KB",
                bool(sizes) and set(sizes) <= SIZES and srx == 16 and stx == 16,
                f"sizes {sorted(set(sizes))}; receive total {srx}, transmit total {stx} KB (sockets {sorted(lastv(rx))})"))
    # (d) no size is written again later in the run
    again = {(s, reg): [(w["t_us"], w["value"]) for w in ws[s]] for reg, ws in (("rxbuf", rx), ("txbuf", tx)) for s in ws
             if len(ws[s]) > 1}
    res.append(("no size is written again later in the run", not again,
                f"sockets and registers written more than once, with (t_us, KB): {again}"))
    return res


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
