"""Tests of the management channel (A1) and level selection (A2). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import os
import struct
import time

from .p2 import radio_s  # host intervals in radio time (time_scale)
from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .core import Ctx, RadioClock, RunnerFault, Skip, is_model, test
from .mgmt import CMD, FLASH_WINDOW_S, Mgmt, build, identify, req_retransmit, tlv


def m(ctx: Ctx) -> Mgmt:
    c = Mgmt(ctx.net)
    c.clock = RadioClock(ctx)  # the waits of 0069 in radio time
    return c


@test("T-A1-13", "T-A1-19")
def t_a1_13(ctx):
    with m(ctx) as c:
        ctx.eq("wrong magic: dropped", c.raw(b"XXXX" + build(1)[4:]), [])
        r = c.raw(build(1)[:15])
        ctx.eq("15 bytes: status 17", r[0].get("status") if r else None, 17)
        ctx.eq("11 bytes: no reply", c.raw(build(1)[:11]), [])
        r = c.raw(build(1, b"ab", declared_n=5))
        ctx.eq("length mismatch: 17", r[0]["status"] if r else None, 17)
        r = c.raw(build(1, major=2))
        ctx.eq("major 2: 18", r[0]["status"] if r else None, 18)
        ctx.eq("own version in bytes 4-5", (r[0]["major"], r[0]["minor"]) if r else None, (1, 0))
        r = c.raw(build(0x7777))
        ctx.eq("unknown command: 16", r[0]["status"] if r else None, 16)


@test("T-A1-47")
def t_a1_47(ctx):
    with m(ctx) as c:
        r = c.raw(build(1, b"", declared_n=990))
        ctx.eq("declared 18+990 > 1000: 19", r[0]["status"] if r else None, 19)
        r = c.raw(build(1, bytes(1100), declared_n=10))
        ctx.eq("long datagram, small N: 17", r[0]["status"] if r else None, 17)


@test("T-A1-43")
def t_a1_43(ctx):
    with m(ctx) as c:
        ctx.eq("type 2 (reply): no answer", c.raw(build(1, typ=2)), [])
        ctx.eq("type 2, 14 bytes: no answer", c.raw(build(1, typ=2)[:14]), [])
        r = c.req("IDENTIFY")  # liveness: the same port answers a request
        ctx.check("a type 1 request is answered", r is not None, "no reply on port 7251 within 0.5 s" if r is None else f"status {r['status']}")


@test("T-A1-01")
def t_a1_01(ctx):
    with m(ctx) as c:
        r = c.req("IDENTIFY")
        if not ctx.check("identification answered", r is not None and r["status"] == 0,
                         "no reply on port 7251 within 0.5 s" if r is None else f"status {r['status']}"):
            return
        t = tlv(r["payload"])
        ctx.eq("model", t.get(1), b"G7250")
        ctx.check("MAC present (6 bytes)", len(t.get(2, b"")) == 6, f"tag 2: {t.get(2)!r}")


@test("T-A1-53")
def t_a1_53(ctx):
    s = secret_of(ctx)
    with m(ctx) as c:
        for cmd in ("RETURN_TO_STOCK", "ENTER_VENDOR_RECOVERY"):
            r = c.authed(cmd, s)
            ctx.eq(f"{cmd}: 56", r["status"] if r else None, 56)
        t = identify(ctx, c)
        ctx.eq("flags: no stock image, no vendor recovery", t.get(8), b"\x00")
        c.authed("END_WRITE_SESSION", s)


@test("T-A1-03", "T-A1-20", "T-A1-22")
def t_a1_secret(ctx):
    """Claims the first-secret window, so it runs only where the window is open (fresh model)."""
    with m(ctx) as c, m(ctx) as c2:
        t = identify(ctx, c)
        if t.get(11) != b"\x00" or not t.get(12, b"\0")[0]:
            raise Skip("first-secret window not open (secret set or window used)")
        s = os.urandom(32)
        r = c.req("SET_FIRST_SECRET", s)
        ctx.eq("first secret set", r["status"] if r else None, 0)
        r = c2.req("SET_FIRST_SECRET", os.urandom(32))
        ctx.eq("second claim: 36", r["status"] if r else None, 36)
        t = identify(ctx, c)
        ctx.eq("identify: secret set", t.get(11), b"\x01")
        ctx.eq("identify: window closed", t.get(12, b"\1")[0], 0)
        # T-A1-03: without valid HMAC refused
        r = c.raw(build(CMD["END_WRITE_SESSION"]))
        ctx.eq("write without auth flag: 32", r[0]["status"] if r else None, 32)
        r = c.authed("END_WRITE_SESSION", s, mangle=True)
        ctx.eq("wrong HMAC: 33", r["status"] if r else None, 33)
        r = c.authed("END_WRITE_SESSION", s)
        ctx.eq("valid HMAC: 0", r["status"] if r else None, 0)
        # T-A1-20: challenge per host, used once
        ch1 = ctx.got(c.challenge(), "GET_CHALLENGE (host 1)", "no challenge on port 7251 within 0.5 s")
        ch2 = ctx.got(c2.challenge(), "GET_CHALLENGE (host 2)", "no challenge on port 7251 within 0.5 s")
        r = c.authed("END_WRITE_SESSION", s, challenge=ch2)
        ctx.eq("other host's challenge: 33", r["status"] if r else None, 33)
        r = c2.authed("END_WRITE_SESSION", s, challenge=ch2)
        ctx.eq("own challenge: 0", r["status"] if r else None, 0)
        r = c2.authed("END_WRITE_SESSION", s, challenge=ch2)
        ctx.eq("challenge reused: 33", r["status"] if r else None, 33)
        # T-A1-22: CHANGE_SECRET masked
        import hashlib, hmac
        new = os.urandom(32)
        ch = ctx.got(c.challenge(), "GET_CHALLENGE", "no challenge on port 7251 within 0.5 s")
        mask = hmac.new(s, b"G7NS" + ch, hashlib.sha256).digest()
        masked = bytes(a ^ b for a, b in zip(new, mask))
        r = c.authed("CHANGE_SECRET", s, masked, challenge=ch)
        ctx.eq("CHANGE_SECRET: 0", r["status"] if r else None, 0)
        ctx.check("new secret not in the datagram", new not in masked, "masked payload contains the secret" if new in masked else "absent")
        r = c.authed("END_WRITE_SESSION", new)
        ctx.eq("new secret works", r["status"] if r else None, 0)
        ctx.endpoint.setdefault("_learned", {})["secret"] = new.hex()


@test("T-A1-14")
def t_a1_14(ctx):
    with m(ctx) as c:
        rid = c.next_id()
        r1 = c.raw(build(CMD["GET_CHALLENGE"], b"", rid))
        r2 = c.raw(build(CMD["GET_CHALLENGE"], b"", rid))
        ctx.check("repeat answered from the stored reply (same challenge)",
                  r1 and r2 and r1[0]["payload"] == r2[0]["payload"],
                  f"replies: first {'none' if not r1 else 'one'}, repeat {'none' if not r2 else 'one'}"
                  + ("" if not (r1 and r2) else ", challenges equal" if r1[0]["payload"] == r2[0]["payload"] else ", challenges differ"))
        r3 = c.raw(build(CMD["IDENTIFY"], b"", rid))
        ctx.eq("same id, other command: executed", r3[0]["cmd"] if r3 else None, CMD["IDENTIFY"])


TRACKED = 16  # A1.10 (0133): the per-source limit tracked for at least 16 sources
TRACKED_EVERY_S = 0.2  # 5 requests per second each: 80 per second in all, under the total cap of 100 (A1.10)


@test("T-A1-26", whole=True)
def t_a1_26(ctx):
    """A1.10 S4: at most 20 replies per second per source; the excess counted in GET_STATS
    (mg_rate_drop, Table M-6). 45 requests are under the 2 KB of Table B2-2. 0133: the limit is tracked for at least
    16 sources, so 16 sources each under 20 per second (5 per second, 80 in all, under the total cap of 100) lose no
    reply and mg_rate_drop does not rise (the sources not tracked would share one window of 20)."""
    burst(ctx, 45)
    tracked_sources(ctx)


def tracked_sources(ctx) -> None:
    from .mgmt import stats
    socks = open_sources(ctx, 0, TRACKED)
    try:
        if len(socks) < TRACKED:
            ctx.part(f"{TRACKED} sources each under 20 per second answered (0133): the port range binds {len(socks)}")
            return
        radio_pause(1.1)  # the burst's window over
        with m(ctx) as c:
            d0 = (stats(c) or {}).get("mg_rate_drop")
        # gate (0cec9687): a round placed outside a DHCP renewal's borrow of port 7251 (A1.11, at most 2 s; 0041):
        # after a reply to one request (port_open, as burst_per). Gate 475 F1: a short round is run once more only
        # where the radio's record shows a borrow overlapping it (sock.log: the management socket opened on DHCP's
        # port 68 inside the round), named in the detail; otherwise, and where no record is offered (the model), the
        # first round is judged. The first round's figures stay in the detail.
        logged = "sock.log" in ctx.endpoint.get("fixtures", [])
        borrow_d = ""
        for k in (1, 2):
            if not port_open(socks[0]):
                ctx.notes.append(f"T-A1-26: no reply to IDENTIFY before round {k} ({getattr(socks[0], 'why', '')})")
            if logged:
                ctx.fixture("sock.log", action="start")
            t0 = round_clock_us(ctx)
            rounds: list = []
            counts = flood_per(socks, "GET_STATS", 1.0, TRACKED_EVERY_S, rounds)
            sent = rounds[0] if rounds else round(1.0 / TRACKED_EVERY_S)
            late = drain_per(ctx, socks, counts, sent)
            t1 = round_clock_us(ctx)
            short = [(i, n) for i, n in enumerate(counts) if n < sent]
            met = borrows_in(sock_log_read(ctx, judge=False), t0, t1) if logged else []  # emu: read after each round
            if logged:
                ctx.fixture("sock.log", action="stop")
                ctx.notes.append(f"T-A1-26: round {k}: sock.log shows {len(met)} borrow(s) of port 7251 in it {met[:2]}")
            if not short or k == 2:
                break
            if not met:
                break  # gate 475 F1: no borrow on record, the first round judged
            borrow_d = (f"round 1 met a borrow of port 7251 (sock.log: port 68 from {met[0][0]} to "
                        f"{met[0][1] if met[0][1] is not None else 'past the round'} us, round {t0} to {t1} us; A1.11, "
                        f"0041): {sent} requests a source, short {short[:4]}; run once more after a reply")
            ctx.notes.append("T-A1-26: " + borrow_d)
            radio_pause(DRAIN_QUIET_S)
        with m(ctx) as c:
            d1 = (stats(c) or {}).get("mg_rate_drop")
        which = "round 2 (round 1 met a borrow)" if borrow_d else "round 1"
        ctx.check(f"{TRACKED} sources at {sent} per second each: every request answered (A1.10 tracks at least "
                  f"{TRACKED} sources; 0133)", not short,
                  f"{which}: (source, replies) short {short}" + (f"; {borrow_d}" if borrow_d else "")
                  + ("" if logged else "; no sock.log here: a short round is not run again (gate 475 F1)"))
        if late:
            ctx.notes.append(f"T-A1-26: {late} replies read after the sending's wall-time window, on the radio's clock")
        ctx.eq("and mg_rate_drop does not rise", None if d0 is None or d1 is None else d1 - d0, 0)
    finally:
        for c in socks:
            c.close()


def burst(ctx, sent: int):
    """`sent` requests at once from one source: the replies, and mg_rate_drop against the excess."""
    import select
    from .mgmt import stats
    from .t_a2 import netlog_read, same_clock
    netlog = "net.log" in ctx.endpoint.get("fixtures", [])
    with m(ctx) as c, m(ctx) as other:  # `other` is another source port, with a limit of its own
        before = ctx.got(stats(other), "GET_STATS")
        if netlog:
            ctx.fixture("net.log", action="start")
        for i in range(sent):
            c.s.sendto(build(CMD["GET_STATS"], b"", 1000 + i), ctx.net.dest(7251))
        n, total, w0, t0 = 0, 0, time.monotonic(), c.clock.now()
        while time.monotonic() - w0 < 60:  # until the radio is done with them: 2 s of its time and silence
            r, _, _ = select.select([c.s], [], [], 0.2)
            if r:
                c.s.recvfrom(4096)
                total += 1
                n += c.clock.now() - t0 < 0.8  # 0.8 s of radio time, read on the radio's clock (emu's re-audit, 5 Dec)
            elif c.clock.now() - t0 > 2.0:
                break
        ctx.check(f"{sent} requests at once: at most 20 replies per second per source", 1 <= n <= 20,
                  f"{n} replies in the first 0.8 s of radio time")
        if netlog:
            mine = [e for e in netlog_read(ctx) if e.get("radio_port") == 7251 and str(e.get("peer", "")).endswith(f":{c.port}")]
            taken, replies = (sum(e.get("dir") == d for e in mine) for d in ("to_radio", "from_radio"))
        elif same_clock(ctx):  # the reference model: no datagram is lost on the way
            taken, replies = sent, total
        else:
            ctx.part("'the excess is counted' not judged: no net.log, so what the radio took of the requests is not known")
            return
        after = ctx.got(stats(other), "GET_STATS")
        excess = taken - replies
        if excess <= 0:
            ctx.part(f"'the excess is counted' not shown: {taken} requests taken, {replies} replies")
            return
        rise = after.get("mg_rate_drop", 0) - before.get("mg_rate_drop", 0)
        ctx.check("the excess is counted in GET_STATS: mg_rate_drop rises by it", "mg_rate_drop" in after and rise == excess,
                  f"{taken} requests taken, {replies} replies, mg_rate_drop {before.get('mg_rate_drop')} -> {after.get('mg_rate_drop')}")


@test("T-A2-01")
def t_a2_01(ctx):
    from .p2 import Host
    with m(ctx) as c, Host(ctx.net) as h:
        h.start()
        h.drain(0.1)
        t = identify(ctx, c)
        ctx.eq("active level 1", t.get(13), b"\x01")
        owner = t.get(14, b"")
        ctx.eq("owner port", struct.unpack(">H", owner[4:6])[0] if len(owner) == 6 else None, h.port)
        rec = need_record(ctx, h)
        ctx.eq("record level: active level 1", (rec.get(0x0B, 0) >> 4) & 0xF, 1)
        h.stop()


@test("T-A2-05")
def t_a2_05(ctx):
    s = secret_of(ctx)
    with m(ctx) as c:
        r = c.authed("SWITCH_LEVEL", s, b"\x01")
        ctx.eq("to the active level: 0", r["status"] if r else None, 0)
        r = c.authed("SWITCH_LEVEL", s, b"\x02")
        ctx.eq("to level 2 before G6: 56", r["status"] if r else None, 56)
        c.authed("END_WRITE_SESSION", s)


# ---------------- calibration (A1.12, Annex M, Annex P) ----------------
from .mgmt import FREEZE_SET, SavedCalibration, calibration_payload, config_tlv, parse_calibration  # noqa: E402
from .p2 import (ARM_MAGIC, LIMIT_SWR, LIMIT_PA_TEMP, PORT_REG, TX_ARM, TX_ARM_STATE,  # noqa: E402
                 TX_ARM_TOKEN, TX_MODE_CLASS, TX_STATE, Host, need_record, need_token, parse_regs, value,
                 write_status)


def secret_of(ctx) -> bytes:
    """The management secret: params.secret, else one the bench set earlier in this process,
    else, with the first-secret window open (factory state, A1.10; IDENTIFY tag 12), a random
    secret the bench sets now with SET_FIRST_SECRET and keeps for the following tests."""
    s = ctx.params.get("secret") or ctx.endpoint.get("_learned", {}).get("secret")
    if s:
        return bytes.fromhex(s)
    with Mgmt(ctx.net) as c:
        r = req_retransmit(c, "IDENTIFY")
        win = tlv(r["payload"]).get(12, b"") if r and r.get("status") == 0 else b""
        if win[:1] == b"\x01":
            new = os.urandom(32)
            c.clock = RadioClock(ctx)
            r = req_retransmit(c, "SET_FIRST_SECRET", new)  # flash work: 16 s (0069)
            if r and r.get("status") == 0:
                ctx.endpoint.setdefault("_learned", {})["secret"] = new.hex()
                ctx.notes.append("secret set by the bench in the open first-secret window (A1.10)")
                return new
    raise Skip("needs params.secret (the radio's management secret), and the first-secret window is not open")


def tx_bit4(h: Host) -> int | None:
    pr = h.cap_request()
    rec = {a: v for a, v in (pr or [])[1:]}
    return None if 0x20 not in rec else (rec[0x20] >> 4) & 1


def simulated_prx2() -> bytes:
    """A P-RX-2 value in the encoding Table P-1 fixes (0060): flags 0 (no swap, no inversion), tuning-word offset 1,
    the other tuning word and the word at offset 19 zero, then one entry for each rate 0-3 (384, 192, 96, 48 ksps as
    [HIS] HIS 80 reads them; each offered rate needs exactly one, spec d62e87bf, so every rate a build may offer has
    its entry), each with byte 23 the same number, byte 0 zero and bytes 9-18 zero but for the rate in
    byte 18 bits 7:6 (spec 9b27f505: an entry's rate is there, byte 23 written as captured; until then the rates
    were in byte 23 only, and every entry's byte 18 named rate 0). Simulated, not the unit's factory values: it only
    decodes (A1.12 item 1)."""
    v = bytes([0, 1]) + bytes(8)
    for r in range(4):
        v += bytes([r, 0]) + bytes(9) + bytes([r << 6])
    return v


UNIT_IDS = ("P-RX-2", "P-SEN-1", "P-SEN-5", "P-PWR-1", "P-PWR-5", "P-SEN-3", "P-RF-2",
            "P-SEN-6")  # 0094 items 2, 6; P-SEN-6 "unit or board" (spec 7de364e); P-ATU-1 a board value (0122)


SIM_NOTE = ("P-ATU-1 is a board value (0122, accepted 6 Dec 2026), never data of a set: the reference model's build holds "
            "it as a simulated build value, as P-ANT-1 and P-RF-4. A firmware build holds it once HIS-08 is confirmed on "
            "the radio; until then tx bit 4 stays 0 there (0122 point 4). This step rests on the model's simulated build "
            "value, not a firmware result")


def set_completes(ctx) -> bool:
    """Whether a set of the encoded unit values can complete the freeze rule here: where the build holds the board
    values, P-ATU-1 among them since 0122 (the model's build_patu1; an emulator's emulator.board_values; False where
    not known)."""
    from .t_proposed import board_held
    return board_held(ctx, "P-ATU-1") is True


RF2_PARAM, RF2_ENV = "p_rf2_recommand", "G7250_P_RF2_RECOMMAND"


def rf2_recommand(ctx) -> int:
    """P-RF-2's re-command byte for the set written to the emulator (openg7250, 28 Dec): params p_rf2_recommand, else
    G7250_P_RF2_RECOMMAND, else 1 (tb's simulated set: a relay may be commanded again before it has settled); 0 makes
    a variant set in which it may not (HIS-07)."""
    import os
    v = ((getattr(ctx, "params", None) or {}) if ctx is not None else {}).get(RF2_PARAM, os.environ.get(RF2_ENV))
    try:
        return 0 if v not in (None, "") and int(v) == 0 else 1
    except (TypeError, ValueError):
        return 1


def simulated_set(ctx=None) -> bytes:
    """The simulated calibration set: the unit ids of the freeze rule (0094 (b), accepted 5 Dec 2026: a set holds unit
    values only, point 6), each in its Annex P encoding (spec d65c131, point 7). P-ATU-1 is a board value since 0122,
    never data of a set."""
    # P-RX-2 in the encoding of Table P-1 (0060); P-SEN-1, P-PWR-2 and the Table P-4 values (P-SEN-6 among them) in
    # theirs (testbench/encodings.py, the same values as the reference model's own set)
    from .encodings import simulated
    ids = [p for p in FREEZE_SET if p in UNIT_IDS]
    vals = {p: (simulated_prx2() if p == "P-RX-2" else simulated(p)) for p in ids}
    if ctx is not None and "P-RF-2" in vals and vals["P-RF-2"] is not None and rf2_recommand(ctx) == 0:
        vals["P-RF-2"] = vals["P-RF-2"][:4] + b"\x00"  # the variant: re-command before settled not allowed
    return calibration_payload(vals, date=1_763_683_200)


def arm_once(ctx, h: Host) -> int | None:
    h.start(pa=True)
    pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
    tok = need_token(ctx, h, pairs)
    h.write([(TX_MODE_CLASS, 1)])
    return value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)


def burst_replies(c: Mgmt, cmd: str, n: int, wait: float = 1.0) -> int:
    """n requests sent at once (unpaced, straight to the socket), then the replies counted for `wait` seconds."""
    import select
    for _ in range(n):
        c.s.sendto(build(CMD[cmd], b"", c.next_id()), c.net.dest(7251))
    got, t0 = 0, time.monotonic()
    while time.monotonic() - t0 < wait:
        r, _, _ = select.select([c.s], [], [], 0.05)
        if r:
            c.s.recvfrom(4096)
            got += 1
    return got


def challenge_of(ctx, c: Mgmt) -> bytes:
    """GET_CHALLENGE with A1.4's retransmission (a DHCP borrow of up to 2 s takes the first, A1.11)."""
    r = req_retransmit(c, "GET_CHALLENGE")
    return ctx.got(r["payload"] if r and r["status"] == 0 else None, "GET_CHALLENGE", c.why or "no challenge")


def signed_once(c: Mgmt, cmd: str, secret: bytes, payload: bytes, ch: bytes, rid: int) -> bytes:
    """The datagram of an authenticated request with a given challenge and id: sent again byte for byte it is the same
    request (A1.4)."""
    import hashlib
    import hmac
    msg = build(CMD[cmd], payload, rid, flags=1)
    return msg + hmac.new(secret, ch + msg, hashlib.sha256).digest()


def sent_as_host(c: Mgmt, data: bytes, what: str, window: float | None = None):
    """(reply, retransmitted): the datagram sent as A1.4's host sends it (every 500 ms, up to 5 times; `window` s for
    flash work) and whether a retransmission was needed (the first unanswered: a DHCP borrow, A1.11, 0041)."""
    from .mgmt import RETRANSMIT_S, send_retransmit
    t = time.monotonic()
    r = send_retransmit(c, data, window, what)
    return r, time.monotonic() - t > RETRANSMIT_S


@test("T-A1-21")
def t_a1_21(ctx):
    """A repeated request id within 5 s gets the stored reply; after 5 s a replayed authenticated request fails with
    status 33 (A1.4). The request: an authenticated END_WRITE_SESSION sent byte for byte again. Its challenge is spent
    at the first execution, so a repeat answered 0 was not executed again (it would get 33). Every datagram sent as
    A1.4's host does, retransmitted: a DHCP borrow (A1.11, at most 2 s) takes a request, not the test; a repeat
    retransmitted for 3 s is still within 5 s of the first execution, which came before its reply."""
    s = secret_of(ctx)
    with m(ctx) as c:
        ch = challenge_of(ctx, c)
        data = signed_once(c, "END_WRITE_SESSION", s, b"", ch, c.next_id())
        r1, _ = sent_as_host(c, data, "END_WRITE_SESSION")
        if not ctx.eq("the first request: 0", r1["status"] if r1 else None, 0):
            return
        r2, _ = sent_as_host(c, data, "the repeat")
        ctx.eq("the same request again within 5 s: the stored reply (status 0, same id and payload; executed again it "
               "would get 33, its challenge spent)", (r2 or {}).get("status"), 0)
        ctx.eq("the stored reply's id and payload", ((r2 or {}).get("id"), (r2 or {}).get("payload")),
               (r1.get("id"), r1.get("payload")))
        radio_pause(5.3)
        r3, _ = sent_as_host(c, data, "the replay after 5 s")
        ctx.eq("the same request after 5 s: 33 (the stored reply expired, the challenge spent)",
               r3["status"] if r3 else None, 33)


@test("T-A1-44")
def t_a1_44(ctx):
    """After 5 failed authentications from one address within 10 s, its authenticated requests and GET_CHALLENGE get
    status 34 until 10 s without a failure; requests above the 20 per second reply limit get no reply at all (A1.10)."""
    s = secret_of(ctx)
    radio_pause(10.5)  # 10 s without a failure first: an earlier test's 33 (T-A1-21's replay) counts in the window
    with m(ctx) as c:
        c.pace = 0
        bad = [c.authed("END_WRITE_SESSION", s, b"", mangle=True) for _ in range(5)]
        ctx.eq("5 requests with a wrong HMAC: 33 each", [b["status"] if b else None for b in bad], [33] * 5)
        r = c.req("GET_CHALLENGE")
        ctx.eq("then GET_CHALLENGE: 34", r["status"] if r else None, 34)
        r = c.authed("END_WRITE_SESSION", s, b"", challenge=bytes(32))
        ctx.eq("and an authenticated request: 34", r["status"] if r else None, 34)
        radio_pause(10.5)
        r = c.req("GET_CHALLENGE")
        ctx.eq("10 s without a failure: GET_CHALLENGE answered 0 again", r["status"] if r else None, 0)
        radio_pause(1.1)
        n = burst_replies(c, "GET_STATS", 40)
        ctx.check("40 requests at once from one source: at most 20 replies (the rest get none)", 0 < n <= 20,
                  f"{n} replies")
        radio_pause(1.1)  # the second's replies used: the next test's requests are answered again


@test("T-A1-17")
def t_a1_17(ctx):
    """A region change (C-6, SET_CONFIG tag 6) is refused with status 57 while a P2 session runs; the region is 0,
    the factory default (no test changes it), and the record's tx_band entries are the ranges of Table A3-0 (0039)."""
    from .p2 import TX_RANGES_HZ, Host, need_record
    from .t_dhcpmode import set_config
    from .t_store import get_config
    s = secret_of(ctx)
    with m(ctx) as c:
        ctx.eq("the region (GET_CONFIG tag 6): 0", (get_config(c).get(6) or b"\x00")[:1], b"\x00")
    with Host(ctx.net) as h:
        h.start()
        h.recv(0.2)
        ctx.eq("a region change (tag 6 = 1) while a P2 session runs: 57", set_config(ctx, s, (6, b"\x01")), 57)
        rec = need_record(ctx, h)
        bands = [(rec[0x22 + 3 * i], rec[0x23 + 3 * i]) for i in range(rec[0x21])]
        ctx.eq("the record's tx_band ranges: Table A3-0 (region 0)", bands, TX_RANGES_HZ)
        h.stop()
    with m(ctx) as c:
        ctx.eq("the region unchanged: 0", (get_config(c).get(6) or b"\x00")[:1], b"\x00")


@test("T-A1-32")
def t_a1_32(ctx):
    """A region change while a P2 session runs and TX is armed gets status 57 (A1.6 C-6; A3.2: refused while armed or
    keyed): the arm and the region stay. The level-2 half (status 50 while armed on level 2) comes after G6: a part,
    since this version has no level 2."""
    from .p2 import TX_ARM_STATE, Host
    from .t_atu import read
    from .t_b10_more import armed_owner
    from .t_dhcpmode import set_config
    from .t_store import get_config
    s = secret_of(ctx)
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        try:
            ctx.eq("a region change (tag 6 = 1) while a P2 session runs and TX is armed: 57",
                   set_config(ctx, s, (6, b"\x01")), 57)
            h.keepalive(**o.hp)
            st = read(h, TX_ARM_STATE)
            ctx.eq("still armed (TX_ARM_STATE [3:0] = 1)", None if st is None else st & 0xF, 1)
        finally:
            h.stop()
    with m(ctx) as c:
        ctx.eq("the region unchanged: 0", (get_config(c).get(6) or b"\x00")[:1], b"\x00")
    ctx.part("on level 2 while armed: status 50: after G6 (this version has no level 2)")
    ctx.no_pass = True


REGION_0 = config_tlv((6, b"\x00"))  # a SET_CONFIG that changes nothing: the region at its value (C-6)


def last_seq(c: Mgmt) -> int:
    from .mgmt import read_log
    return max([e[0] for e in read_log(c, complete=True)], default=-1)


@test("T-A1-11")
def t_a1_11(ctx):
    """A General packet that moves a P2 port onto the management port leaves the management socket in place and logs
    the conflict (A1.3; B2.3: the port's default kept, LINK_STATUS bit 17). The port moved: DDC0 (General bytes 17-18)
    to 7251."""
    from .mgmt import read_log
    from .p2 import LINK_STATUS, PORT_DISC, Host, general, value
    with m(ctx) as c:
        n0 = last_seq(c)
    with Host(ctx.net) as h:
        h.start()
        h.send(PORT_DISC, general(ports={17: 7251}))
        h.recv(0.2)
        ls = value(h.write([(LINK_STATUS, 0)]), LINK_STATUS)
        ctx.check("the port move not honoured: LINK_STATUS bit 17 set", ls is not None and ls >> 17 & 1 == 1, f"{ls}")
        with m(ctx) as c:
            r = req_retransmit(c, "IDENTIFY")
            ctx.eq("the management socket stays: IDENTIFY answered on 7251", r["status"] if r else None, 0)
            new = [e[2] for e in read_log(c, n0 + 1, complete=True)]
        ctx.check("the conflict logged (a new line naming port 7251 or a conflict; the text is not fixed otherwise)",
                  any("7251" in x or "conflict" in x.lower() for x in new), f"{new[-3:]}")
        h.stop()


@test("T-A1-48")
def t_a1_48(ctx):
    """While host A holds the write session, a FACTORY_RESET and a SET_CONFIG from host B get 35; an authenticated
    RESTART from B whose HMAC verifies is accepted and resets the radio, and the write session is gone afterwards
    (B's SET_CONFIG then accepted) (A1.10). Hosts: two sockets (IP address and port)."""
    from .t_update import wait_reachable as _wait
    s = secret_of(ctx)
    with m(ctx) as a, m(ctx) as b:
        r = a.authed("SET_CONFIG", s, REGION_0)
        if not ctx.eq("A opens the write session (SET_CONFIG, nothing changed): 0", r["status"] if r else None, 0):
            return
        r = b.authed("SET_CONFIG", s, REGION_0)
        ctx.eq("B's SET_CONFIG while A holds it: 35", r["status"] if r else None, 35)
        r = b.authed("FACTORY_RESET", s)
        ctx.eq("B's FACTORY_RESET while A holds it: 35", r["status"] if r else None, 35)
        r = b.authed("RESTART", s)
        ctx.eq("B's RESTART: accepted (0)", r["status"] if r else None, 0)
    time.sleep(0.3)
    _wait(ctx, "B's RESTART", 40)
    with m(ctx) as b:
        r = b.authed("SET_CONFIG", s, REGION_0)
        ctx.eq("after the reset the write session is gone: B's SET_CONFIG accepted (0)", r["status"] if r else None, 0)
        b.authed("END_WRITE_SESSION", s)


def borrowed(fn):
    """(fn's result, whether it took longer than one 500 ms wait: a retransmission was needed, a DHCP borrow took a
    datagram, A1.11)."""
    from .mgmt import RETRANSMIT_S
    t = time.monotonic()
    r = fn()
    return r, time.monotonic() - t > RETRANSMIT_S


def repeat_borrowed(r2, late: bool, hi) -> bool:
    """T-A1-50's repeat may have reached the radio after t = 5 s (its stored reply expired, 33 then right): answered 33,
    and retransmitted (without the radio's clock) or answered 5 s or more after A's first send (with it)."""
    return (r2 or {}).get("status") == 33 and (late if hi is None else hi >= 5.0)


def borrow_part(ctx, label: str, why: str) -> None:
    ctx.part(f"{label}: retransmitted (a DHCP borrow, A1.11, took the first datagram), so it may have reached the radio "
             f"{why}: not judged")
    ctx.no_pass = True


IDLE_S = 60.0  # A1.10: the write session ends after 60 s idle, counted from the reply to the holder's last request


def radio_t(ctx) -> float | None:
    """The radio's clock now in s (hw.observe t_us), None where the endpoint has no hw.observe."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    t = (ctx.fixture("hw.observe") or {}).get("t_us")
    return None if t is None else t / 1e6


def wait_until(ctx, ref: float | None, at_s: float, fallback_s: float) -> None:
    """Pause until at_s s of radio time after ref on the radio's own clock (hw.observe), so the pauses do not add up
    the requests' and the borrows' time between them (emu 9 Dec, count of 866f0f1d: B's '58 s' write reached the radio
    62.19 s after A's reply); without hw.observe a pause of fallback_s as before."""
    now = radio_t(ctx)
    if ref is None or now is None:
        radio_pause(fallback_s)
        return
    if at_s - (now - ref) > 0:
        radio_pause(at_s - (now - ref))


CONVERGE_DONE_S = 0.02  # the repeat is sent once the radio's clock reads within 20 ms of its target
CONVERGE_READS = 400  # hw.observe reads at most in one converging wait


def converge_until(ctx, ref: float | None, at_s: float, fallback_s: float) -> float | None:
    """Wait until at_s s of radio time after ref and return the last reading (s from ref), taken right before the
    caller sends. Unlike wait_until (radio_pause, which stops on one hw.observe read and overshot by about 1 s of
    radio time on a loaded emulator: count of f7a89436, T-A1-50's repeat aimed at 4 s reached the radio after 5 s),
    the steps shrink as the target nears: a host sleep of half the time left (at the host's pace, time_scale), then a
    read, until the reading is within CONVERGE_DONE_S. A read that itself costs radio time is seen in the result.
    Without hw.observe (or ref) a pause of fallback_s as before, and None."""
    now = radio_t(ctx)
    if ref is None or now is None:
        radio_pause(fallback_s)
        return None
    from .p2 import Host
    k = max(Host.time_scale or 1.0, 1.0)
    for _ in range(CONVERGE_READS):
        left = at_s - (now - ref)
        if left <= CONVERGE_DONE_S:
            break
        time.sleep(max(left / 2, CONVERGE_DONE_S / 2) / k)
        t = radio_t(ctx)
        if t is not None:
            now = t
    return now - ref


BORROW_GAP_S = 16.0  # t = 0 after a borrow whose free gap before it was 16 s or more: the next gap is then 32 s or more
GAP_TOL_S = 1.0  # A1.11's free gaps are taken +-1 s (T-A1-66)
BORROW_WAIT_S = 70.0  # radio s to wait for such a borrow: the longest retry interval (64 s), a borrow (2 s) and margin


def borrows_of(entries: list[dict]) -> list[tuple[int, int]]:
    """The management socket borrows in sock.log's last boot, as (start, end) t_us: each from its OPEN on port 68
    (0041), from that socket's CLOSE before it to its next OPEN on 7251. Unlike mgmt_borrows this needs no OPEN on 7251
    logged first (sock.log started while the sockets were open)."""
    if any("boot" in e for e in entries):
        last = max(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == last]
    entries = sorted(entries, key=lambda e: e.get("t_us", 0))
    act = lambda e: str(e.get("action", "")).upper()  # noqa: E731
    out = []
    for i, e in enumerate(entries):
        if act(e) != "OPEN" or e.get("port") != 68:
            continue
        sk = e.get("socket")
        close = [x["t_us"] for x in entries[:i] if act(x) == "CLOSE" and x.get("socket") == sk]
        nxt = [x["t_us"] for x in entries[i + 1:] if act(x) == "OPEN" and x.get("socket") == sk
               and x.get("port") == 7251]
        if close and nxt:
            out.append((close[-1], nxt[0]))
    return out


def gap_borrow_end(entries: list[dict], t0_us) -> tuple[int, float] | None:
    """(end t_us, free gap before it in s) of the first management socket borrow that ends at or after t0_us (sock.log's
    start) and whose free gap since the previous borrow's end (the last OPEN on port 7251 before it; sock.log's start
    where none is logged) is BORROW_GAP_S less GAP_TOL_S or more. None if there is none yet."""
    if any("boot" in e for e in entries):
        last = max(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == last]
    opens = sorted(e["t_us"] for e in entries if str(e.get("action", "")).upper() == "OPEN" and e.get("port") == 7251)
    for start, end in borrows_of(entries):
        if t0_us is not None and end < t0_us:
            continue
        before = [o for o in opens if o < start]
        prev = before[-1] if before else t0_us
        if prev is None:
            continue
        gap = (start - prev) / 1e6
        if gap >= BORROW_GAP_S - GAP_TOL_S:
            return end, gap
    return None


def after_borrow_gap(ctx) -> None:
    """T-A1-50's t = 0 placed right after a DHCP borrow (A1.11) whose free gap before it was 16 s or more, so that the
    next one is 32 s or more away and the first send and the repeat at 4 s meet none (count of f7a89436 on a fresh
    boot with no lease: borrows 8, 16, 32 s apart; the first try's repeat fell into one). From sock.log; where the
    endpoint has none, or no such borrow comes within BORROW_WAIT_S of radio time (a lease held, no retries), the
    test starts at once and says so."""
    if "sock.log" not in ctx.endpoint.get("fixtures", []):
        ctx.notes.append("t = 0 not placed after a DHCP borrow gap: this endpoint offers no sock.log")
        return
    t0 = (ctx.fixture("sock.log", action="start") or {}).get("t_us")
    clock = RadioClock(ctx)
    c0 = clock.now()
    try:
        while True:
            entries = sock_log_read(ctx, judge=False)
            got = gap_borrow_end(entries, t0)
            if got is not None:
                end, gap = got
                ctx.notes.append(f"t = 0 placed after the DHCP borrow that ended at {end / 1e6:.3f} s (radio time), "
                                 f"{gap:.3f} s of free gap before it (sock.log)")
                return
            waited = clock.now() - c0
            if waited > BORROW_WAIT_S:
                n = len(mgmt_borrows(entries)[1])
                ctx.notes.append(f"t = 0 not placed after a DHCP borrow gap: none with a free gap of "
                                 f"{BORROW_GAP_S - GAP_TOL_S:g} s or more before it in {waited:.1f} s of radio time "
                                 f"({n} borrows logged)")
                return
            radio_pause(0.5)
    finally:
        ctx.fixture("sock.log", action="stop")


def b_write(ctx, b: Mgmt, s: bytes, t_a):
    """B's SET_CONFIG with the radio's clock read before it is sent and after its reply. t_a: (before A's first send,
    after A's reply), the bounds of the radio's reply to A (a reply lost in a borrow is answered again from the stored
    reply up to 2.5 s later, fw 9 Dec). (reply, (earliest, latest) s of B's arrival from A's reply, retransmitted);
    the bounds None without hw.observe."""
    t0 = radio_t(ctx)
    r, late = borrowed(lambda: b.authed("SET_CONFIG", s, REGION_0))
    t1 = radio_t(ctx)
    if None in (t0, t1) or t_a is None or None in t_a:
        return r, None, late
    return r, (t0 - t_a[1], t1 - t_a[0]), late


def judge_b(ctx, label: str, busy: bool, r, span, late) -> bool:
    """B's write against A's 60 s idle time on the radio's clock: busy (35) when it reached the radio before 60 s,
    accepted (0) after. span: (earliest, latest) s from the radio's reply to A to B's arrival. Where the span reaches
    the other side of 60 s, the answer that side allows is a part, not a fail; without hw.observe a retransmission
    near the bound decides (borrowed). Returns whether the test goes on."""
    st = r["status"] if r else None
    if span is not None:
        lo, hi = span
        ctx.notes.append(f"{label}: reached the radio {lo:.3f} to {hi:.3f} s of radio time after its reply to A")
        other = (st == 0 and hi >= IDLE_S) if busy else (st == 35 and lo < IDLE_S)
        if other:
            borrow_part(ctx, label, f"{'after' if busy else 'before'} t = {IDLE_S:g} s of the radio's clock "
                        f"({lo:.3f} to {hi:.3f} s after its reply to A; {st} is then right)")
            return False
    elif busy and late and st == 0:
        borrow_part(ctx, label, f"after t = {IDLE_S:g} s, when the write session was free (0 is then right)")
        return False
    ctx.eq(label, st, 35 if busy else 0)
    return True


@test("T-A1-50")
def t_a1_50(ctx):
    """Host A opens the write session with an authenticated SET_CONFIG at t = 0 and repeats the same request (same id,
    command and payload) at t = 4 s, answered from the stored reply; a write from host B gets 35 before t = 60 s (at
    30 s and 58 s) and is accepted after the 60 s idle time counted from t = 0 (at 61 s), not from the repeat (A1.4,
    A1.10). Times in radio time, from A's reply (the idle time runs from the reply, A1.10); with hw.observe each of
    B's writes is placed on the radio's clock and noted: its arrival from the radio's reply to A, which lies between
    A's first send and the reply the bench got (a reply lost in a DHCP borrow comes again from the stored reply). Every request
    retransmitted as A1.4's host does: a DHCP borrow (A1.11, at most 2 s) takes a datagram, not the test. Where the
    radio's clock (or, without it, a retransmission) shows a request may have reached the radio on the other side of a
    bound (the repeat past t = 5 s, B's write at 58 s past 60 s), the answer that side allows is a part, not a fail."""
    s = secret_of(ctx)
    with m(ctx) as a, m(ctx) as b:
        after_borrow_gap(ctx)  # t = 0 in a free gap of 30 s or more (sock.log): the repeat meets no borrow
        label = "the same request at t = 4 s: the stored reply (0, the same id)"
        for attempt in (1, 2):  # a DHCP borrow on the repeat: one new t = 0 (a new request), then a part
            ch = challenge_of(ctx, a)
            data = signed_once(a, "SET_CONFIG", s, REGION_0, ch, a.next_id())
            t_first = radio_t(ctx)
            r1, _ = sent_as_host(a, data, "A's SET_CONFIG", FLASH_WINDOW_S)
            t_a = (t_first, radio_t(ctx))  # the radio's reply to A lies between (fw 9 Dec: one lost in a borrow)
            if not ctx.eq("A's SET_CONFIG at t = 0: 0", r1["status"] if r1 else None, 0):
                return
            # from A's first send: the repeat never later than 4 s after the execution; the last read right before it
            sent = converge_until(ctx, t_a[0], 4.0, 4.0)
            r2, late = sent_as_host(a, data, "A's repeat", FLASH_WINDOW_S)
            t2 = radio_t(ctx)
            hi = None if t2 is None or t_first is None else t2 - t_first  # the latest arrival from the earliest execution
            if sent is not None:
                ctx.notes.append(f"{label}: radio time from A's first send: the reply by {t_a[1] - t_a[0]:.3f} s, the "
                                 f"repeat sent at {sent:.3f} s (target 4 s)")
            if hi is not None:
                ctx.notes.append(f"{label}: answered at most {hi:.3f} s of radio time after A's first send")
            if not repeat_borrowed(r2, late, hi):
                ctx.eq(label, ((r2 or {}).get("status"), (r2 or {}).get("id")), (0, r1.get("id")))
                break
            overshot = sent is not None and sent >= 5.0  # the bench's own wait, not a borrow
            if attempt == 1:
                ctx.notes.append(f"{label}: " + (f"sent at {sent:.3f} s by the radio's clock, past t = 5 s"
                                                 if overshot else "retransmitted past t = 5 s (a DHCP borrow, A1.11)")
                                 + ": a new t = 0, once")
                continue
            if overshot:
                ctx.part(f"{label}: sent at {sent:.3f} s after A's first send by the radio's clock (the bench's wait did "
                         "not reach t = 4 s), after its stored reply had expired (33 is then right): not judged")
                ctx.no_pass = True
            else:
                borrow_part(ctx, label, "after t = 5 s, when its stored reply had expired (33 is then right)")
        wait_until(ctx, t_a[0], 30.0, 26.0)  # B's busy writes timed from the earliest reply: never late
        judge_b(ctx, "B's write at t = 30 s: 35", True, *b_write(ctx, b, s, t_a))
        wait_until(ctx, t_a[0], 58.0, 28.0)
        if not judge_b(ctx, "B's write at t = 58 s: 35", True, *b_write(ctx, b, s, t_a)):
            b.authed("END_WRITE_SESSION", s)
            return
        wait_until(ctx, t_a[1], 61.0, 3.0)  # the accepted write timed from the latest reply: never early
        judge_b(ctx, "B's write at t = 61 s (60 s from t = 0, not from the repeat at 4 s): accepted (0)", False,
                *b_write(ctx, b, s, t_a))
        b.authed("END_WRITE_SESSION", s)


def open_sources(ctx, idx: int, most: int) -> list[Mgmt]:
    """Up to `most` management sockets of host entry idx (as many as its port range binds)."""
    out = []
    for _ in range(most):
        try:
            c = Mgmt(ctx.net, idx=idx)
        except (OSError, Skip):
            break
        c.pace = 0
        out.append(c)
    return out


def flood(socks: list[Mgmt], cmd: str, secs: float = 1.0, every: float = 0.1) -> int:
    """Each socket sends `cmd` every `every` s for `secs` (unpaced); the replies are drained and counted."""
    return sum(flood_per(socks, cmd, secs, every))


DRAIN_QUIET_S = 2.0  # radio time with no reply after which the radio is done with the requests (as burst)
DRAIN_WALL_S = 60.0  # wall-time bound of the drain


def drain_per(ctx, socks: list[Mgmt], counts: list[int], want: int) -> int:
    """After flood_per: the replies still on their way read on, counted per socket into `counts`, until every socket
    has `want` or the radio has sent none for DRAIN_QUIET_S of its own time (wall-time bound DRAIN_WALL_S). flood_per
    stops reading 0.3 s of wall time after its last send; on a loaded emulator host its 80 requests went out over 0.8 s
    of wall time and landed in 73 ms of radio time, and replies 3 to 5 of each source came after that (emu's count
    3683aa56: 2 replies per source counted, 5 sent by the radio, mg_rate_drop 0). Returns the replies read here."""
    import select
    from .core import RadioClock
    clock = RadioClock(ctx)
    idx = {id(c.s): i for i, c in enumerate(socks)}
    last, w0, n = clock.now(), time.monotonic(), 0
    while min(counts) < want and time.monotonic() - w0 < DRAIN_WALL_S:
        r, _, _ = select.select([c.s for c in socks], [], [], 0.2)
        for sk in r:
            sk.recvfrom(4096)
            counts[idx[id(sk)]] += 1
            n += 1
            last = clock.now()
        if not r and clock.now() - last > DRAIN_QUIET_S:
            break
    return n


def flood_per(socks: list[Mgmt], cmd: str, secs: float = 1.0, every: float = 0.1, sends: list | None = None) -> list[int]:
    """flood, the replies counted per socket (in the order of socks); sends (a list): the rounds sent appended (each
    socket sends one request a round), so a loaded host that sent fewer rounds is judged on what it sent."""
    import select
    t0, k = time.monotonic(), 0
    counts = {id(c.s): 0 for c in socks}
    while time.monotonic() - t0 < secs + 0.3:
        if time.monotonic() - t0 < secs and time.monotonic() - t0 >= k * every:
            for c in socks:
                c.s.sendto(build(CMD[cmd], b"", c.next_id()), c.net.dest(7251))
            k += 1
        r, _, _ = select.select([c.s for c in socks], [], [], 0.01)
        for sk in r:
            sk.recvfrom(4096)
            counts[id(sk)] += 1
    if sends is not None:
        sends.append(k)
    return [counts[id(c.s)] for c in socks]


def port_open(c: Mgmt) -> bool:
    """One IDENTIFY from this source answered (A1.4 retransmission, 500 ms apart up to 5 times): port 7251 open, not
    inside the image's DHCP socket borrow (A1.11, at most 2 s; 0041)."""
    return req_retransmit(c, "IDENTIFY") is not None


def burst_per(ctx, socks: list[Mgmt], cmd: str, now, label: str) -> tuple[int, list[int]]:
    """flood_per placed outside a borrow of port 7251: sent right after one request from the first source is
    answered (port_open); a burst that met no reply at all is sent once more the same way (count 13b6051b: 200
    datagrams from 10.99.0.20 all inside a 1.8 s borrow, each dropped 'no socket', the burst sent once). Returns
    (the radio time just before the burst sent last, the replies per source)."""
    for k in (1, 2):
        if not port_open(socks[0]):
            ctx.notes.append(f"{label}: no reply to IDENTIFY before the burst ({getattr(socks[0], 'why', '')})")
        t = now()
        per = flood_per(socks, cmd)
        if sum(per) or k == 2:
            return t, per
        ctx.notes.append(f"{label}: the burst met no reply (port 7251 borrowed, A1.11?): sent once more")
        radio_pause(1.1)


def reply_peak(ctx, label: str, logged: bool, since_us: int, cap: int, n: int):
    """The most management replies sent (net.log, radio port 7251) in any 1 s from since_us on, against cap."""
    from .t_a2 import netlog_read
    from .t_p2 import most_in_window
    if not logged:
        ctx.check(f"{label}: at most {cap} replies (host count over the 1 s burst)", n <= cap + 2, f"{n} replies")
        return
    ts = [e["t_us"] / 1e6 for e in netlog_read(ctx) if e.get("dir") == "from_radio" and e.get("radio_port") == 7251
          and e["t_us"] >= since_us]
    most = most_in_window(ts, 0.999 if not is_model(ctx.endpoint) else 0.9)
    ctx.check(f"{label}: at most {cap} replies in any second (net.log)", 0 < most <= cap, f"{most} in the busiest second, "
              f"{len(ts)} in all; the host saw {n}")


def arrivals(entries: list[dict], ip: str, since_us: int, port: int = 7251) -> int:
    """Datagrams net.log saw reach the radio's port from host ip (peer "ip:port") from since_us on."""
    return sum(1 for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") == port
               and str(e.get("peer", "")).rsplit(":", 1)[0] == ip and e.get("t_us", 0) >= since_us)


def outside_burst(ctx, logged: bool, now, cap: int, label: str) -> None:
    """IDENTIFY from up to 20 sources of the outside host entry at 10 per second each for 1 s, the replies judged
    against cap (reply_peak); first that they reached the radio (net.log, arrivals): none is a part, the outside route
    not judged as the firmware's."""
    from .t_a2 import netlog_read
    hosts = ctx.endpoint.get("hosts") or []
    idx = next((i for i, x in enumerate(hosts) if x.get("in_subnet") is False), None)
    outside = open_sources(ctx, idx, 20) if idx is not None else []
    try:
        if not outside:
            ctx.part(f"{label}: no outside host entry binds")
            return
        label = f"{label}: identification from {len(outside)} outside sources at 10 per second"
        t, per = burst_per(ctx, outside, "IDENTIFY", now, label)
        n = sum(per)
        ctx.notes.append(f"{label}: replies per source {per} (0133: at least 16 tracked, the rest share one window of "
                         "20 per second; the total cap decides which)")
        got = arrivals(netlog_read(ctx), hosts[idx].get("ip", ""), t) if logged else None
        if got == 0:  # net.outside promises they reach the radio: none did, so nothing of the firmware's to judge
            ctx.part(f"{label}: none of the requests from {hosts[idx].get('ip')} reached the radio (net.log, port 7251; "
                     f"the host saw {n} replies): the outside route, not judged")
            ctx.no_pass = True
        else:
            if got is not None:
                ctx.notes.append(f"{label}: {got} requests reached the radio (net.log)")
            reply_peak(ctx, label, logged, t, cap, n)
        radio_pause(1.1)
    finally:
        for c in outside:
            c.close()


def cap_drops(ctx) -> int:
    from .mgmt import stats
    with m(ctx) as c:
        return (stats(c) or {}).get("mg_cap_drop", 0)


@test("T-A1-42", whole=True)
def t_a1_42(ctx):
    """Identification requests from 200 sources inside the subnet at 10 per second each get at most 50 replies per
    second in total; from sources outside the subnet at most 10 per second; all management replies together at most
    100 per second; the excess is counted in mg_cap_drop (A1.10 "Total reply caps", B11.14). Each phase a 1 s burst
    of 10 requests per second per source, then 1.1 s of quiet. Fewer than 200 sources where the port range binds
    fewer (noted); the outside phase needs net.outside. While the radio is link-local every source counts as inside
    (0111 item 3): the outside sources are judged there against the 50 per second total; the 10 per second outside
    cap on a static address (192.168.73.60/24 by SET_CONFIG, as T-A1-12 and T-B11-12), then back to DHCP mode (a
    power cycle), its excess counted in mg_cap_drop too."""
    from .t_a2 import netlog_start
    from .t_linklocal import current_ip, is_link_local
    logged = netlog_start(ctx)
    now = lambda: int((ctx.fixture("hw.observe") or {}).get("t_us", 0)) if logged else 0
    radio_pause(1.1)
    d0 = cap_drops(ctx)
    inside = open_sources(ctx, 0, 200)
    try:
        if len(inside) < 200:
            ctx.notes.append(f"{len(inside)} inside sources (the port range binds no more), not 200")
        if len(inside) < 10:
            raise Skip(f"only {len(inside)} inside sources: the 50 per second cap cannot be reached")
        t, per = burst_per(ctx, inside, "IDENTIFY", now, "inside identification")
        n = sum(per)
        reply_peak(ctx, f"identification from {len(inside)} inside sources at 10 per second", logged, t, 50, n)
        radio_pause(1.1)
        t, per = burst_per(ctx, inside, "GET_STATS", now, "inside GET_STATS")
        n = sum(per)
        reply_peak(ctx, f"GET_STATS from {len(inside)} inside sources at 10 per second (all replies)", logged, t, 100, n)
        radio_pause(1.1)
    finally:
        for c in inside:
            c.close()
    outside = "net.outside" in ctx.endpoint.get("fixtures", [])
    link_local = is_link_local(current_ip(ctx))
    if outside and link_local:
        outside_burst(ctx, logged, now, 50, "link-local, every source inside (0111 item 3): at most 50 per second")
    d1 = cap_drops(ctx)
    ctx.check("the excess counted (GET_STATS mg_cap_drop rose)", d1 > d0, f"mg_cap_drop {d0} -> {d1}")
    if not outside:
        ctx.part("identification from outside the subnet at most 10 per second: needs net.outside")
        return
    if not link_local:
        d0 = cap_drops(ctx)
        outside_burst(ctx, logged, now, 10, "outside the subnet: at most 10 per second")
        d1 = cap_drops(ctx)
        ctx.check("outside the subnet: the excess counted (mg_cap_drop rose)", d1 > d0, f"mg_cap_drop {d0} -> {d1}")
        return
    if not all(f in ctx.endpoint.get("fixtures", []) for f in ("power.cycle", "net.endpoint")):
        ctx.part("outside the subnet at most 10 per second: the radio is link-local and a static address needs "
                 "power.cycle and net.endpoint")
        ctx.no_pass = True
        return
    from .t_setip import base
    from .t_stored import dhcp_back
    s = secret_of(ctx)
    try:
        if not base(ctx, s):
            return
        logged = netlog_start(ctx)  # the move to the static address: the log restarted on the radio's clock there
        d0 = cap_drops(ctx)
        outside_burst(ctx, logged, now, 10, "on a static address, outside the subnet: at most 10 per second")
        d1 = cap_drops(ctx)
        ctx.check("on a static address, outside the subnet: the excess counted (mg_cap_drop rose)", d1 > d0,
                  f"mg_cap_drop {d0} -> {d1}")
    finally:
        dhcp_back(ctx, s)


@test("T-A1-57", whole=True)
def t_a1_57(ctx):
    """With the controller disconnected (ctrl.set absent) and with a controller that does not respond (silent),
    discovery, RX on level 1 and the management channel work, and identification reports the controller state
    (IDENTIFY tag 19: 0 unknown in every state while HIS-17 is open, spec 2b56d15) (A1.5 I-6; 0023). RX:
    High Priority status packets, and DDC0 where offered (before P-RX-2 a part). The controller put back at the end
    (ctrl.set present)."""
    from .p2 import PORT_DDC, PORT_DDC0, Host, ddc0_offered
    ctx.need("ctrl.set")
    with m(ctx) as c:
        t = identify(ctx, c)
    ctx.eq("controller present (the boot's state): IDENTIFY tag 19 0 unknown (spec 2b56d15: HIS-17 open)",
           (t.get(19) or b"")[:1], b"\x00")
    try:
        for state in ("absent", "silent"):
            ctx.fixture("ctrl.set", state=state)
            radio_pause(1.0)
            with Host(ctx.net) as h:
                ctx.check(f"controller {state}: discovery answered", bool(h.discover()), "no reply")
                h.start()
                got = h.recv_alive(0.5)
                ctx.check(f"controller {state}: a level-1 session runs (High Priority status packets)",
                          sum(1 for p, _, _ in got if p == PORT_DDC) >= 5, f"{len(got)} packets")
                if ddc0_offered(ctx, h):
                    ctx.check(f"controller {state}: RX IQ (DDC0) streams", any(p == PORT_DDC0 for p, _, _ in got), "none")
                else:
                    ctx.part(f"controller {state}: RX IQ (DDC0) before P-RX-2 (not offered)")
                h.stop()
            with m(ctx) as c:
                t = identify(ctx, c)  # no reply fails the test
            st = (t or {}).get(19)
            ctx.check(f"controller {state}: the management channel answers IDENTIFY", t is not None, "no reply")
            ctx.eq(f"controller {state}: IDENTIFY tag 19 reports the controller state: 0 unknown (spec 2b56d15: HIS-17 open)",
                   None if st is None else st[:1], b"\x00")
    finally:
        ctx.fixture("ctrl.set", state="present")  # the put-back (emu 14b0f772 accepts present)


@test("T-A1-63")
def t_a1_63(ctx):
    s = secret_of(ctx)
    with m(ctx) as c, Host(ctx.net) as h:
        saved = SavedCalibration(ctx, c)
        try:
            s = _t_a1_63(ctx, c, h, s, saved)
        finally:
            saved.restore(bytes.fromhex(ctx.endpoint.get("_learned", {}).get("secret", s.hex())))
    ctx.notes.append("'while armed 50' and 'during an update 58' not reachable here: an arm needs "
                     "a session (57 comes first, Table A1-3), the update transfer is not modelled")


def _t_a1_63(ctx, c, h, s, saved):
    if True:
        h.start()
        h.drain(0.1)
        r = c.authed("SET_CALIBRATION", s, simulated_set(ctx))
        ctx.eq("while a P2 session runs: 57", r["status"] if r else None, 57)
        h.stop()
        r = c.authed("SET_CALIBRATION", s, calibration_payload({"P-XX-9": b"\x01"}))
        ctx.eq("unknown parameter id: 48", r["status"] if r else None, 48)
        g = c.req("GET_CALIBRATION")
        ctx.eq("after 48 nothing changed (set id as before)", g["payload"][:32] if g else None, saved.set_id)
        r = c.authed("SET_CALIBRATION", s, simulated_set(ctx))
        ctx.eq("the simulated set (every encoded unit value of the freeze rule): 0", r["status"] if r else None, 0)
        set_id = r["payload"][:32] if r else b""
        if set_completes(ctx):  # the build holds P-ATU-1 (0122; on the model a simulated build value)
            ctx.notes.append(SIM_NOTE)
            ctx.eq("reply: TX calibrated (the build holds P-ATU-1)", r["payload"][32:33] if r else None, b"\x01")
            ctx.eq("record tx bit 4 = 1 from the next session", tx_bit4(h), 1)
            t = identify(ctx, c)
            ctx.eq("IDENTIFY tag 20 (I-7)", t.get(20), b"\x01")
            ctx.eq("IDENTIFY tag 21 set id", t.get(21, b"")[:32], set_id)
            st = arm_once(ctx, h)
            ctx.eq("with bit 4 = 1 the arm is accepted (T-B10-41)", None if st is None else st & 0xF, 1)
        else:  # the freeze rule names P-ATU-1, a board value this build does not hold (0122 point 4)
            ctx.eq("reply: not TX calibrated (the build does not hold P-ATU-1: the freeze rule cannot be met)",
                   r["payload"][32:33] if r else None, b"\x00")
            ctx.eq("record tx bit 4 stays 0 (freeze rule)", tx_bit4(h), 0)
            t = identify(ctx, c)
            ctx.eq("IDENTIFY tag 21 set id", t.get(21, b"")[:32], set_id)
            ctx.part("with bit 4 = 1 the arm is accepted: no set completes the freeze rule while the build does not hold "
                     "P-ATU-1 (0122 point 4; a firmware build holds it once HIS-08 is confirmed)")
        h.stop()
        from .t_store import reset_done, state_before
        before = state_before(c)
        r = c.authed("FACTORY_RESET", s)
        ctx.eq("FACTORY_RESET: 0", r["status"] if r else None, 0)
        reset_done(ctx, "FACTORY_RESET", before)
        new = os.urandom(32)
        r = c.req("SET_FIRST_SECRET", new)
        if ctx.eq("factory reset opened the first-secret window", r["status"] if r else None, 0):
            ctx.endpoint.setdefault("_learned", {})["secret"] = new.hex()
            s = new
        g = c.req("GET_CALIBRATION")
        ctx.eq("FACTORY_RESET keeps the set", g["payload"][:32] if g else None, set_id)
        ctx.eq("tx bit 4 as before the reset (the set kept)", tx_bit4(h), 1 if set_completes(ctx) else 0)
        r = c.authed("CLEAR_CALIBRATION", s)
        ctx.eq("CLEAR_CALIBRATION: 0", r["status"] if r else None, 0)
        ctx.eq("tx bit 4 = 0 from the next session", tx_bit4(h), 0)
        g = c.req("GET_CALIBRATION")
        ctx.eq("after CLEAR_CALIBRATION nothing stored (set id zeros)", g["payload"][:32] if g else None, bytes(32))
    return s


@test("T-A1-64")
def t_a1_64(ctx):
    from .t_flash import need_build_pwr2
    # 0094 (b, proposed): P-PWR-2 is a board value held by the build, whatever the calibration set
    if need_build_pwr2(ctx):
        raise Skip("the build holds P-PWR-2 (0094): the test needs a build without it (--build-pwr2 off)")
    with Host(ctx.net) as h:
        h.start()
        h.drain(0.1)
        for reg_, name in ((LIMIT_SWR, "LIMIT_SWR"), (LIMIT_PA_TEMP, "LIMIT_PA_TEMP")):
            ws = write_status(h.write([(reg_, 1500)]))
            ctx.check(f"{name} before calibration: NOT_CALIBRATED", any(a == reg_ and r == "NOT_CALIBRATED" for a, _, r in ws), str(ws))
        h.stop()
    try:
        s = secret_of(ctx)
    except Skip:
        ctx.notes.append("SET_CONFIG part not run: no management secret known")
        return
    with m(ctx) as c:
        for tag in (9, 10):
            r = c.authed("SET_CONFIG", s, config_tlv((tag, struct.pack(">H", 200))))
            ctx.eq(f"SET_CONFIG tag {tag} before calibration: 62", r["status"] if r else None, 62)
        c.authed("END_WRITE_SESSION", s)


@test("T-A1-65")
def t_a1_65(ctx):
    s = secret_of(ctx)
    with m(ctx) as c0:
        saved = SavedCalibration(ctx, c0)
        try:
            _t_a1_65(ctx, s, c0)
        finally:
            saved.restore(s)


def _t_a1_65(ctx, s, c):
    ranges = [(1.8, 2.0), (3.5, 3.9), (7.0, 7.2), (10.1, 10.15), (14.0, 14.35), (18.068, 18.168),
              (21.0, 21.45), (24.89, 24.99), (28.0, 29.7), (50.0, 54.0)]  # Table A3-0
    with Host(ctx.net) as h:
        r = c.authed("SET_CONFIG", s, config_tlv((6, b"\x01")))
        ctx.eq("region 1: 48", r["status"] if r else None, 48)
        r = c.authed("SET_CONFIG", s, config_tlv((6, b"\x00")))
        ctx.eq("region 0: 0", r["status"] if r else None, 0)
        rec = need_record(ctx, h)
        bands = [(rec[0x22 + 3 * i], rec[0x23 + 3 * i]) for i in range(rec.get(0x21, 0))]
        ctx.eq("tx_band entries = Table A3-0", bands, [(round(a * 1e6), round(b * 1e6)) for a, b in ranges])
        r = c.authed("SET_CALIBRATION", s, simulated_set(ctx))
        if not ctx.eq("simulated calibration set accepted", r["status"] if r else None, 0):
            return
        if not set_completes(ctx):
            ctx.part("the ranges in force while armed: an arm needs a set that completes the freeze rule, which no set "
                     "does while the build does not hold P-ATU-1 (0122 point 4)")
            return
        ctx.notes.append(SIM_NOTE)
        # 0084 (accepted 5 Dec 2026): a band whose limit in force is 0 W is not a transmit range in force; GET_CONFIG tag 8 gives
        # the C-3 limit per band (0079: 50 MHz at 0 W)
        closed = set()
        from .t_store import get_config
        closed = {i for i, w in get_config(c)[8].items() if w == 0}
        st = arm_once(ctx, h)
        if not ctx.eq("armed", None if st is None else st & 0xF, 1):
            return
        for i, (lo, hi) in enumerate(ranges):
            shut = i in closed
            for f, inside in ((lo * 1e6, not shut), (hi * 1e6, not shut), (lo * 1e6 - 1, False), (hi * 1e6 + 1, False)):
                keyed = keyed_at(h, f)
                ctx.eq(f"{f:.0f} Hz {'inside' if inside else 'outside'}"
                       + (" (its band at 0 W is closed, 0084)" if shut and f in (lo * 1e6, hi * 1e6) else ""), keyed, inside)
        h.stop()


def keyed_at(h, f: float) -> bool:
    """A PTT with DUC0 at f: keyed or not, from the TX_STATE push in 40 ms, else (a late push under host load, run
    ca49d18's T-A1-65) read with the PTT still held; then the PTT released."""
    h.keepalive(ptt=True, duc0_hz=f)
    ts = None
    for _, d, _ in h.recv(0.04, PORT_REG):
        ts = value(parse_regs(d), TX_STATE) or ts
    if ts is None:
        from .t_atu import tx_state
        h.keepalive(ptt=True, duc0_hz=f)
        ts = tx_state(h)
    h.keepalive(ptt=False, duc0_hz=f)
    h.recv(0.03)
    return ts is not None and ts & 1 == 1


# ---------------- DHCP (A1.11, A1.11a; 0041) ----------------
from .p2 import reread_endpoint, wait_reachable  # noqa: E402


def dhcp_messages(ctx) -> list[dict]:
    """dhcp.log: the runner answers {"messages": [...]}; a bare list is read too."""
    r = ctx.fixture("dhcp.log")
    if isinstance(r, dict):
        r = r.get("messages", [])
    return [m for m in (r or []) if isinstance(m, dict)]


def sock_log_read(ctx, judge: bool = True) -> list[dict]:
    """sock.log (v1.7), paged to its end; dropped entries fail the test (where judged)."""
    out: list = []
    for _ in range(1000):
        r = ctx.fixture("sock.log", action="read", **{"from": len(out)}) or {}
        out += r.get("entries", [])
        if len(out) >= r.get("count", 0):
            if judge:
                ctx.check("sock.log: no entries dropped", not r.get("dropped", 0), f"dropped {r.get('dropped', 0)}")
            break
    return out


def round_clock_us(ctx) -> int | None:
    """The radio's time (hw.observe t_us) where offered, for a round's span against sock.log; else None."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    t = (ctx.fixture("hw.observe") or {}).get("t_us")
    return None if t is None else int(t)


def borrows_in(entries: list[dict], t0: int | None, t1: int | None) -> list[tuple[int, int | None]]:
    """Gate 475 F1: the borrows of the management socket (an OPEN on port 68, to the same socket's next OPEN on port
    7251; A1.11, 0041) that overlap the round t0..t1 (us; None: unbounded on that side). sock.log started at the round,
    so the socket is known from the OPEN on 68 itself, not from a start-up OPEN on 7251 (mgmt_borrows)."""
    es = sorted(entries, key=lambda e: e.get("t_us", 0))
    out, open68 = [], {}
    for e in es:
        act, sk, port = str(e.get("action", "")).upper(), e.get("socket"), e.get("port")
        if act == "OPEN" and port == 68:
            open68[sk] = e["t_us"]
        elif act == "OPEN" and port == 7251 and sk in open68:
            out.append((open68.pop(sk), e["t_us"]))
    out += [(a, None) for a in open68.values()]
    return [(a, b) for a, b in out if (t1 is None or a < t1) and (b is None or t0 is None or b > t0)]


def mgmt_borrows(entries: list[dict]):
    """(t_us of the last start-up OPEN on port 7251, [(borrow start, borrow end)]): a borrow runs
    from the CLOSE of the socket that has port 7251, through an OPEN of that socket on port 68,
    to its next OPEN on port 7251 (0041). A CLOSE without the OPEN on 68 (a reset) is no borrow.
    Entries carry "boot" (1, 2, ...) and t_us restarts at every power-on: only the last boot's
    entries are compared (the test's power cycle starts it)."""
    if any("boot" in e for e in entries):
        last = max(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == last]
    entries = sorted(entries, key=lambda e: e.get("t_us", 0))
    mgmt_sock, opened, start, on68, borrows = None, None, None, False, []
    for e in entries:
        act, sk, port = str(e.get("action", "")).upper(), e.get("socket"), e.get("port")
        if act == "OPEN" and port == 7251:
            if start is not None and on68 and sk == mgmt_sock:
                borrows.append((start, e["t_us"]))
            elif not borrows:
                opened = e["t_us"]  # a start-up OPEN (the last one before the first borrow)
            start, on68, mgmt_sock = None, False, sk
        elif act == "OPEN" and port == 68 and sk == mgmt_sock and start is not None:
            on68 = True
        elif act == "CLOSE" and sk == mgmt_sock and mgmt_sock is not None and start is None:
            start = e["t_us"]
    return opened, borrows


def retry_exchanges(log, linklocal: str) -> list[int]:
    """Start times (t_us) of the DHCP retry exchanges while link-local: the client's DISCOVERs
    from the link-local address (0052), those less than 2 s apart counted as one exchange (one
    borrow of at most 2 s, 0041)."""
    t = sorted(m["t_us"] for m in log if str(m.get("type", "")).upper().replace("DHCP", "") == "DISCOVER"
               and str(m.get("src", "")).split(":")[0] == linklocal and not m.get("t_us_approx"))
    # one exchange: every DISCOVER within 2.5 s of the exchange's first (a borrow lasts at most
    # 2 s, and may hold DISCOVERs 2 s apart); exchanges are at least 3 s apart (gap 4 s -1 s)
    starts: list[int] = []
    for x in t:
        if not starts or x - starts[-1] > 2_500_000:
            starts.append(x)
    return starts


def discovers(log):
    log = [m for m in log if not m.get("t_us_approx")]  # approximate stamps are not timed
    """t_us of the client's DHCPDISCOVER and DHCPREQUEST messages in a dhcp.log (only a client
    sends these two types, RFC 2131 Table 2)."""
    return [m["t_us"] for m in log if str(m.get("type", "")).upper().replace("DHCP", "") in ("DISCOVER", "REQUEST")]


@test("T-A1-66")
def t_a1_66(ctx):
    """No DHCP server: link-local address [RFC3927], retries from 4 s doubling to at most 64 s,
    each borrow of the management socket at most 2 s, so that a request repeated every 500 ms
    around a retry is answered (A1.2, A1.11; 0041)."""
    ctx.need("dhcp.server")
    ctx.need("power.cycle")
    from .t_linklocal import dhcp_mode_stored
    dhcp_mode_stored(ctx, "a power cycle with no DHCP server")
    ctx.fixture("dhcp.stop")
    socklog = "sock.log" in ctx.endpoint.get("fixtures", [])
    if socklog:
        ctx.fixture("sock.log", action="start")  # from before the power cycle: the start-up OPENs
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "power-on with no DHCP server")
    # radio time when the bench first saw the P2 and management sockets open (they opened at or
    # before it; the discovery poll lags by up to 0.5 s)
    t_open = (ctx.fixture("hw.observe") or {}).get("t_us") if "hw.observe" in ctx.endpoint.get("fixtures", []) else None
    reread_endpoint(ctx)
    ip = ctx.endpoint["radio"]["ip"]
    ctx.check("link-local address while no lease is held (169.254.0.0/16)", ip.startswith("169.254."), ip)
    with m(ctx) as c:
        t = identify(ctx, c)
        ctx.check("management answers on the link-local address", t.get(1) == b"G7250", repr(t.get(1)))
    # The retries while no lease is held (A1.11; 0041). The power-on exchange is not a retry: its
    # DISCOVERs come from 0.0.0.0, the retries from the link-local address (0052). Each retry is
    # one exchange inside a borrow of at most 2 s; the 4, 8, 16, 32, 64 s are the free gaps
    # between borrows. The first link-local exchange is borrow 1, 4 s after the sockets open;
    # from it on, exchange start to exchange start is gap 8, 16, 32, 64, 64 s + the borrow before
    # (<= 2 s), each gap randomised by -1 to +1 s (RFC 2131 4.1). The sixth exchange comes about
    # 198 s after the sockets open: 240 s leaves a margin.
    # the window is 240 s of radio time from the sockets opening (the sixth exchange comes about
    # 198 s after it); on an emulator slower than real time that is longer on the wall clock, so
    # the bench counts radio time (hw.observe t_us) and caps the wall time at 900 s
    wall_cap = time.monotonic() + 900
    starts = []
    while time.monotonic() < wall_cap:
        starts = retry_exchanges(dhcp_messages(ctx), ip)
        borrows_ok = True
        if socklog:
            borrows_ok = len(mgmt_borrows(sock_log_read(ctx, judge=False))[1]) >= 6
        if len(starts) >= 6 and borrows_ok:
            break
        now_emu = (ctx.fixture("hw.observe") or {}).get("t_us") if t_open is not None else None
        if now_emu is not None and now_emu - t_open > 240e6:
            break
        if now_emu is None and time.monotonic() > wall_cap - 660:  # no radio clock: 240 s wall
            break
        time.sleep(2.0)
    if socklog:
        # v1.7: the borrows themselves, in emulated time: the management socket closed and opened
        # on port 68 until it is opened on 7251 again
        entries = sock_log_read(ctx)
        opens, borrows = mgmt_borrows(entries)
        ctx.check("sock.log: at least six borrows of the management socket within 240 s", len(borrows) >= 6,
                  f"{len(borrows)} borrows")
        lens = [round((e - b) / 1e6, 3) for b, e in borrows]
        ctx.all_of("each borrow at most 2 s (0041; sock.log, emulated)", lens, lambda x: x <= 2.0)
        free = []
        if opens is not None and borrows:
            free.append((borrows[0][0] - opens) / 1e6)
        free += [(borrows[i + 1][0] - borrows[i][1]) / 1e6 for i in range(len(borrows) - 1)]
        want = [min(4 * 2 ** n, 64) for n in range(len(free))]
        if opens is None:  # no start-up OPEN seen: the first gap judged is between borrows 1 and 2
            want = [min(8 * 2 ** n, 64) for n in range(len(free))]
            ctx.notes.append("sock.log: the start-up OPEN of port 7251 not seen; the free gap before borrow 1 not judged")
        ctx.all_of("free gaps 4 s (from the sockets opening) doubling to 64 s, each +-1 s (A1.11, RFC 2131 4.1; "
                   "sock.log, emulated)", list(zip([round(f, 3) for f in free], want)), lambda x: abs(x[0] - x[1]) <= 1.0)
    times = starts
    gaps = [(b - a) / 1e6 for a, b in zip(starts, starts[1:])]
    want = [min(8 * 2 ** n, 64) for n in range(len(gaps))]
    if socklog:
        ctx.notes.append("DISCOVER timing (dhcp.log) judged as well; sock.log gives the borrows themselves")
    ctx.check("at least six DHCP retry exchanges while link-local within 240 s", len(starts) >= 6, f"{len(starts)} exchanges")
    if starts and t_open is not None:
        first = (starts[0] - t_open) / 1e6
        ctx.check("the first link-local exchange (borrow 1) 4 s +-1 s after the sockets open (radio clock; the bench "
                  "saw them open up to 0.5 s late)", 4.0 - 1.0 - 0.5 <= first <= 4.0 + 1.0, f"{first:.2f} s after the bench saw them open")
    elif starts:
        ctx.notes.append("first exchange against the socket opening not judged: no radio clock (hw.observe t_us)")
    ctx.all_of("retry spacing from the first link-local exchange on: free gap 8 s doubling to 64 s plus the borrow "
               "before it (at most 2 s), each gap +-1 s, exchange start to exchange start",
               list(zip([round(g, 2) for g in gaps], want)), lambda x: x[1] - 1.0 <= x[0] <= x[1] + 2.0 + 1.0)
    if len(times) < 2:
        return
    # the borrow: send IDENTIFY every 500 ms from 1.5 s before the next expected retry for 6 s
    # (the retry starts 64 s +-1 s after the end of the last borrow, which lasted up to 2 s)
    nxt = times[-1] / 1e6 + 64.0
    now_emu = (ctx.fixture("hw.observe") or {}).get("t_us", 0) / 1e6 if "hw.observe" in ctx.endpoint.get("fixtures", []) else None
    if now_emu is None:
        ctx.notes.append("borrow part not run: no emulated clock (hw.observe t_us)")
        return
    wait = nxt - 1.5 - now_emu
    if wait > 70:
        ctx.notes.append(f"borrow part not run: next retry {wait:.0f} s away")
        return
    radio_pause(max(0.0, wait))  # host and radio time (the host-clock audit, 2 Dec)
    answered = []
    with m(ctx) as c:
        rid = c.next_id()
        for i in range(12):
            r = c.raw(build(CMD["IDENTIFY"], b"", rid), timeout=0.45)  # one request id: retransmissions
            answered.append(bool(r))
            time.sleep(0.05)
    ctx.check("a request repeated every 500 ms for 6 s around a retry is answered", any(answered), str(answered))
    longest, run = 0, 0
    for a in answered:
        run = 0 if a else run + 1
        longest = max(longest, run)
    ctx.check("no gap longer than 2 s (4 unanswered tries) during the borrow", longest <= 4, f"longest run unanswered: {longest} x 500 ms")


# ---------------- start-up bound and DHCP while link-local (0048, 0052) ----------------
START_LEASE_S, START_LINKLOCAL_S = 5.0, 17.0  # A1.11 "Bound on start-up" (0048, 0057: 17 s without DHCP)


def link_up_t_us(ctx) -> int | None:
    """The radio's link-up time from a trace "link" event where the runner gives one (proposed
    for v1.6), else None."""
    if not ctx.trace_file:
        return None
    from .trace import load
    ups = [e for e in load(ctx.trace_file) if e.get("kind") == "link" and e.get("up", 1)]
    return ups[-1]["t_us"] if ups else None


REACH_GRACE_S = 5.0  # radio s waited past the bound before "not answered"


def reachable_both(ctx, limit_s: float) -> tuple[float | None, float, bool]:
    """(radio s until both IDENTIFY and P2 discovery are answered or None, radio s waited, capped by the wall
    clock), polled every 0.25 s for limit_s + REACH_GRACE_S of radio time (core.radio_poll): on an emulator slower
    than real time the wait is longer on the wall clock, never shorter in emulated time."""
    from .core import radio_poll
    from .p2 import Host, reread_endpoint

    def answered():
        if "net.endpoint" in ctx.endpoint.get("fixtures", []):
            reread_endpoint(ctx)
        try:
            with Host(ctx.net) as h, Mgmt(ctx.net) as c:
                return bool(h.discover(0.25) and c.req("IDENTIFY", timeout=0.25))
        except Skip:
            time.sleep(0.25)
            return False
    got, waited, capped = radio_poll(ctx, limit_s + REACH_GRACE_S, answered, every=0)
    return (waited if got else None), waited, capped


def startup(ctx, label: str, limit_s: float):
    from .t_linklocal import dhcp_mode_stored
    dhcp_mode_stored(ctx, label)
    ctx.fixture("power.cycle")
    emu0 = None
    took, waited, capped = reachable_both(ctx, limit_s)
    if took is None and capped:
        ctx.part(f"{label}: 'answered within {limit_s:.0f} s' not judged: the bench's wall cap ended the wait after "
                 f"{waited:.1f} s of radio time, before {limit_s + REACH_GRACE_S:.0f} s had passed (a slow host)")
        ctx.no_pass = True
        return
    if took is None:
        ctx.check(f"{label}: IDENTIFY and discovery answered", False,
                  f"nothing within {waited:.1f} s of radio time after the power cycle")
        return
    up = link_up_t_us(ctx)
    if up is not None and "hw.observe" in ctx.endpoint.get("fixtures", []):
        emu0 = (ctx.fixture("hw.observe") or {}).get("t_us")
    if up is not None and emu0 is not None:
        # the answer came by emu0 (emulated); from link up that is at most:
        since = (emu0 - up) / 1e6
        ctx.check(f"{label}: answered within {limit_s:.0f} s of link up (trace link event, emulated clock)",
                  since <= limit_s, f"answered by {since:.1f} s after link up (upper bound)")
    else:
        ctx.check(f"{label}: answered within {limit_s:.0f} s, counted from the power cycle (includes boot and "
                  "link negotiation, so stricter than the spec; no link-up event offered)", took <= limit_s, f"{took:.1f} s of radio time")


@test("T-A1-69")
def t_a1_69(ctx):
    ctx.need("dhcp.server")
    ctx.need("power.cycle")
    ctx.fixture("dhcp.start")
    try:
        startup(ctx, "DHCP server answering at once", START_LEASE_S)
    finally:
        ctx.fixture("dhcp.stop")
    startup(ctx, "no DHCP server (link-local)", START_LINKLOCAL_S)
    ctx.notes.append("'after both announcements' not checked yet: needs the ARP frames of eth.log (v1.6)")
    if "net.endpoint" in ctx.endpoint.get("fixtures", []):
        from .p2 import reread_endpoint
        reread_endpoint(ctx)  # the address now, not the one of the last poll (a give-up leaves the lease's)
    ip = ctx.endpoint["radio"]["ip"]
    ctx.check("with no DHCP server the answers come from the link-local address", ip.startswith("169.254."), ip)


def bflag(m: dict):
    """The BOOTP broadcast flag of a dhcp.log message: "broadcast" (bool) or "flags" bit 15."""
    if "broadcast" in m:
        return bool(m["broadcast"])
    if "flags" in m:
        return bool(int(m["flags"]) & 0x8000)
    return None


def mtype(m: dict) -> str:
    return str(m.get("type", "")).upper().replace("DHCP", "")


@test("T-A1-74")
def t_a1_74(ctx):
    """A1.11, 0052: DHCP source address at power-on and while link-local."""
    ctx.need("dhcp.server")
    ctx.need("power.cycle")
    from .p2 import wait_reachable
    from .t_linklocal import dhcp_mode_stored
    dhcp_mode_stored(ctx, "power-on with no DHCP server")
    ctx.fixture("dhcp.stop")
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "power-on with no DHCP server", START_LINKLOCAL_S + 5)
    ll = ctx.endpoint["radio"]["ip"]
    if not ctx.check("link-local address after the power-on exchange", ll.startswith("169.254."), ll):
        return
    first = [m for m in (dhcp_messages(ctx)) if mtype(m) == "DISCOVER"]
    ctx.check("power-on DHCPDISCOVER (before any address): IP source 0.0.0.0", bool(first) and str(first[0].get("src", "")).split(":")[0] == "0.0.0.0",
              str(first[0]) if first else "no DISCOVER in dhcp.log")
    # wait for a retry while link-local (from 4 s, doubling), then let a server answer
    from .core import radio_poll
    retry, waited, capped = radio_poll(ctx, 20, lambda: next(
        (m for m in dhcp_messages(ctx) if mtype(m) == "DISCOVER" and str(m.get("src", "")).split(":")[0] == ll), None))
    if retry is None and capped:
        ctx.part(f"'a DHCPDISCOVER retry while link-local' not judged: the wall cap ended the wait after {waited:.1f} s "
                 "of radio time, before 20 s (a slow host)")
        ctx.no_pass = True
        return
    if not ctx.check("a DHCPDISCOVER retry while link-local", retry is not None, f"none within {waited:.1f} s of radio time"):
        return
    ctx.eq("while link-local: DISCOVER source is the link-local address, ciaddr 0.0.0.0, BROADCAST flag set",
           (str(retry.get("src", "")).split(":")[0], retry.get("ciaddr"), bflag(retry)), (ll, "0.0.0.0", True))
    ctx.fixture("dhcp.start")
    try:
        req, waited, capped = radio_poll(ctx, 40, lambda: next((m for m in dhcp_messages(ctx) if mtype(m) == "REQUEST"), None))
        if req is None and capped:
            ctx.part(f"'a DHCPREQUEST after the server's OFFER' not judged: the wall cap ended the wait after {waited:.1f} s "
                     "of radio time, before 40 s (a slow host)")
            ctx.no_pass = True
        elif ctx.check("a DHCPREQUEST after the server's OFFER", req is not None, f"none within {waited:.1f} s of radio time"):
            ctx.eq("while link-local: REQUEST source is the link-local address, ciaddr 0.0.0.0, BROADCAST flag set",
                   (str(req.get("src", "")).split(":")[0], req.get("ciaddr"), bflag(req)), (ll, "0.0.0.0", True))
            took = wait_reachable(ctx, "the lease", 10)
            ip = ctx.endpoint["radio"]["ip"]
            ctx.check("the broadcast OFFER and ACK give the radio its lease (reachable at the leased address)",
                      not ip.startswith("169.254."), f"{ip} after {took:.1f} s")
    finally:
        ctx.fixture("dhcp.stop")


# ---------------- flash work and transmit (B2.3 "Flash work"; 0055) ----------------
TWO_SOCKETS_S = 0.001  # two sockets read by two threads: 0.04 ms at most measured on this bench


def push_before_reply(ctx, name: str, pushes: list, push_port: int, rid: int, t_reply: float, reply_port: int, netlog: bool):
    """A push (the first of `pushes`: datagram, arrival) leaves the radio before the management
    reply to request `rid` (A1.9): by the order of the radio's sends in net.log, exactly; without
    net.log by the arrivals at the two sockets. The result names which."""
    if not ctx.check(f"{name}: the push received", bool(pushes), f"{len(pushes)} pushes"):
        return
    if not netlog:
        dt = pushes[0][1] - t_reply
        ctx.check(name, dt <= TWO_SOCKETS_S, f"push {dt * 1000:+.2f} ms relative to the reply; from the arrivals at two sockets, "
                  f"tolerance {TWO_SOCKETS_S * 1000:.0f} ms (no net.log)")
        return
    from .t_a2 import netlog_read
    sent = [e for e in netlog_read(ctx) if e.get("dir") == "from_radio"]
    to = lambda e, radio, host: e.get("radio_port") == radio and str(e.get("peer", "")).endswith(f":{host}")
    # head is the first 16 bytes: the P2 sequence number of a push; magic to command of a reply
    seqs = {d[:4] for d, _ in pushes}
    i = [k for k, e in enumerate(sent) if to(e, PORT_REG, push_port) and bytes.fromhex(e.get("head", ""))[:4] in seqs]
    j = [k for k, e in enumerate(sent) if to(e, 7251, reply_port) and bytes.fromhex(e.get("head", ""))[8:12] == struct.pack(">I", rid)]
    if not i or not j:
        mine = [e for e in sent if to(e, PORT_REG, push_port)]
        raise RunnerFault(f"net.log: no send entry of the {'push' if not i else 'reply'} the bench received ({name}): "
                          f"{len(sent)} sends logged, {len(mine)} from 7250 to port {push_port} (heads "
                          f"{[e.get('head', '')[:8] for e in mine[-4:]]}), pushes {[d[:4].hex() for d, _ in pushes[:4]]}")
    ctx.check(name, i[0] < j[0], f"push sent at {sent[i[0]].get('t_us')} us, the reply at {sent[j[0]].get('t_us')} us; from the order of "
              "the sends in net.log")


@test("T-B5-21")
def t_b5_21(ctx):
    """B2.3 "Flash work" (0055) in the order of Table A1-3 (36, 35, 58, 57, 50): while armed,
    CHANGE_SECRET gets 50, SET_CALIBRATION 57 (a P2 session runs), and neither changes anything;
    FACTORY_RESET disarms before its reply; armed with the first-secret window open (after the
    factory reset), SET_FIRST_SECRET gets 50; unarmed, a SET_CONFIG reply comes after its flash
    write."""
    import hashlib
    import hmac
    import threading
    from .core import Blocked
    from .p2 import wait_reachable
    from .t_cw import pending_reason
    s = secret_of(ctx)
    from .t_store import reset_done, state_before
    from .t_emu_a3 import tx_path
    with Host(ctx.net) as h:  # before the management socket: on the emulator tb's simulated set written first
        if not tx_path(ctx, h):
            raise Blocked(pending_reason(ctx))
    with m(ctx) as c, Host(ctx.net) as h:
        # read before the arm: it reads the whole log, which late in a full run takes long enough for the 1 s
        # watchdog to drop the arm (full model runs, 8 Dec: the 'disarm' taken was that earlier drop)
        before = state_before(c)
        radio_pause(1.1)  # its READ_LOG pages used the second's management allowance (A1.10: 20 per second per source)
        st = arm_once(ctx, h)
        if not ctx.eq("armed", None if st is None else st & 0xF, 1):
            return
        h.keepalive()
        cfg0, cal0 = c.req("GET_CONFIG"), c.req("GET_CALIBRATION")
        ch = ctx.got(c.challenge(), "GET_CHALLENGE", "no challenge")
        mask = hmac.new(s, b"G7NS" + ch, hashlib.sha256).digest()
        r = c.authed("CHANGE_SECRET", s, bytes(a ^ b for a, b in zip(os.urandom(32), mask)), challenge=ch)
        ctx.eq("armed: CHANGE_SECRET refused with 50", r["status"] if r else None, 50)
        h.keepalive()
        r = c.authed("SET_CALIBRATION", s, simulated_set(ctx))
        ctx.eq("armed: SET_CALIBRATION refused with 57 (a P2 session runs; 57 comes before 50, Table A1-3)",
               r["status"] if r else None, 57)
        h.keepalive()
        r = c.req("SET_FIRST_SECRET", os.urandom(32))
        ctx.eq("SET_FIRST_SECRET with a secret set: 36 (before 50, Table A1-3)", r["status"] if r else None, 36)
        h.keepalive()
        r = c.authed("END_WRITE_SESSION", s)
        ctx.eq("the old secret still works (CHANGE_SECRET changed nothing)", r["status"] if r else None, 0)
        cfg1, cal1 = c.req("GET_CONFIG"), c.req("GET_CALIBRATION")
        ctx.check("no flash work while armed: configuration and calibration set unchanged",
                  bool(cfg1 and cal1) and cfg1.get("payload") == (cfg0 or {}).get("payload")
                  and cal1.get("payload") == (cal0 or {}).get("payload"),
                  "unchanged" if cfg1 and cal1 else "GET_CONFIG or GET_CALIBRATION unanswered")
        # FACTORY_RESET while armed: a commanded reset (A1.9): unkey and disarm, then the reply
        h.keepalive()
        pushes: list = []
        answered = threading.Event()

        def receive():
            while not answered.is_set():  # the reply may take longer than 1 s on an emulator
                pushes.extend(h.recv(0.1, PORT_REG))
            pushes.extend(h.recv(0.3, PORT_REG))
        t = threading.Thread(target=receive)
        netlog = "net.log" in ctx.endpoint.get("fixtures", [])
        if netlog:
            ctx.fixture("net.log", action="start")
        h.keepalive()
        st = value(h.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)
        if not ctx.eq("still armed right before FACTORY_RESET", None if st is None else st & 0xF, 1):
            return
        t.start()
        try:
            r = c.authed("FACTORY_RESET", s)
            t_reply = time.monotonic()
        finally:
            answered.set()
            t.join()
        ctx.eq("armed: FACTORY_RESET answered 0", r["status"] if r else None, 0)
        disarm = [(d, tt) for _, d, tt in pushes if (v := value(parse_regs(d), TX_ARM_STATE)) is not None and v & 0xF == 0]
        if r is not None:
            push_before_reply(ctx, "FACTORY_RESET disarmed before its reply (A1.9; no flash work while armed)", disarm, h.port,
                              r["id"], t_reply, c.port, netlog)
    # after the factory reset: the network back to its default, the secret cleared, the window open
    reset_done(ctx, "FACTORY_RESET", before)
    with m(ctx) as c, Host(ctx.net) as h:
        st = arm_once(ctx, h)
        if ctx.eq("armed again after the factory reset", None if st is None else st & 0xF, 1):
            h.keepalive()
            r = c.req("SET_FIRST_SECRET", os.urandom(32))
            ctx.eq("armed, window open: SET_FIRST_SECRET refused with 50", r["status"] if r else None, 50)
        h.stop()
        radio_pause(0.1)  # host and radio time (the host-clock audit, 2 Dec)
        new = os.urandom(32)
        r = c.req("SET_FIRST_SECRET", new)
        if ctx.eq("unarmed, window open: SET_FIRST_SECRET 0", r["status"] if r else None, 0):
            ctx.endpoint.setdefault("_learned", {})["secret"] = new.hex()
            s = new
        # unarmed SET_CONFIG: the reply comes after the flash write, so the radio is not stalled
        # once it has answered
        r = c.authed("SET_CONFIG", s, config_tlv((6, b"\x00")))
        ctx.eq("unarmed SET_CONFIG: 0", r["status"] if r else None, 0)
        from .p2 import PORT_DISC, discovery
        t0 = time.monotonic()
        h.send(PORT_DISC, discovery())
        d = h.recv(0.05, PORT_DISC, until=lambda g: bool(g))
        ctx.check("right after the SET_CONFIG reply the radio answers discovery within 50 ms (its flash write "
                  "ended before the reply)", bool(d), f"{radio_s(d[0][2] - t0) * 1000:.1f} ms" if d else "no reply within 50 ms")
        c.authed("END_WRITE_SESSION", s)  # leave the write session free for the next test


# ---------------- malformed payload (A1.4; 0056) ----------------
@test("T-A1-75")
def t_a1_75(ctx):
    """A payload without the structure of Annex M is 17 before every state check; a well-formed
    one with a disallowed value keeps its command-specific code after them."""
    s = secret_of(ctx)
    past_end = struct.pack(">IB", 0, 2) + b"tb" + struct.pack(">B", 6) + b"P-RF-1" + struct.pack(">H", 10) + b"\x01"
    unknown = calibration_payload({"P-XX-9": b"\x01"})
    with m(ctx) as c:
        _t_a1_75(ctx, c, s, past_end, unknown)


def _t_a1_75(ctx, c, s, past_end, unknown):
    with Host(ctx.net) as h:
        armed = False
        if tx_bit4(h) == 1:
            st = arm_once(ctx, h)
            armed = ctx.eq("armed during the session", None if st is None else st & 0xF, 1)
        else:
            h.start()
            ctx.notes.append("armed part not run: TX locked (record tx bit 4 = 0); the session part ran")
        where = "armed and in a P2 session" if armed else "in a P2 session"
        h.keepalive()
        r = c.req("SET_FIRST_SECRET", os.urandom(31))
        ctx.eq(f"{where}: SET_FIRST_SECRET with 31 bytes gets 17 (not 36, 57 or 50)", r["status"] if r else None, 17)
        h.keepalive()
        r = c.authed("SET_CALIBRATION", s, past_end)
        ctx.eq(f"{where}: SET_CALIBRATION with a TLV past the end gets 17", r["status"] if r else None, 17)
        h.keepalive()
        r = c.authed("SET_CALIBRATION", s, unknown)
        ctx.eq(f"{where}: well-formed SET_CALIBRATION with an unknown id gets 57", r["status"] if r else None, 57)
        h.stop()
    ctx.notes.append("'outside a session while armed, 50' not reachable over P2: an arm ends with its session "
                     "(Table A3-1); it needs another level")
    radio_pause(0.1)  # host and radio time (the host-clock audit, 2 Dec)
    # the same management socket: it holds the write session (A1.10)
    r = c.authed("SET_CALIBRATION", s, unknown)
    ctx.eq("unarmed, no session: the unknown id gets 48 (command-specific, after the state checks)",
           r["status"] if r else None, 48)
    c.authed("END_WRITE_SESSION", s)



# ---------------- link-local address used unprobed (A1.11; 0057) ----------------
FAULT_FLAGS = 0x0212


@test("T-A1-76")
def t_a1_76(ctx):
    """MACRAW on socket 0 fails to open: the chosen link-local address is used unprobed, reported
    by IDENTIFY tag 24, the log, GET_STATS ll_unprobed; IP_CONFLI still gives it up; no A3.5
    fault."""
    from .mgmt import read_log, stats
    from .p2 import Host, reread_endpoint, wait_reachable
    ctx.need("dhcp.server")
    ctx.need("power.cycle")
    from .t_linklocal import dhcp_mode_stored
    dhcp_mode_stored(ctx, "power-on with MACRAW failing")
    ctx.fixture("dhcp.stop")
    if "macraw.fail" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("macraw.fail", on=True)
    else:
        ctx.notes.append("no macraw.fail fixture: relies on the runner having no MACRAW (judged by IDENTIFY tag 24)")
    try:
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "power-on with MACRAW failing", START_LINKLOCAL_S + 5)
        ll = ctx.endpoint["radio"]["ip"]
        ctx.check("link-local address in use", ll.startswith("169.254."), ll)
        with m(ctx) as c:
            t = identify(ctx, c)
            if t.get(24) == b"\x00":
                raise Skip("MACRAW opened on this runner (IDENTIFY tag 24 = 0): not the unprobed path")
            ctx.eq("IDENTIFY tag 24 = 1 (address in use without a complete probe)", t.get(24), b"\x01")
            texts = [e[2] for e in read_log(c)]
            want = f"link-local {ll} used without a complete RFC 3927 probe"
            ctx.check(f"log entry containing '{want}'", any(want in x for x in texts),
                      f"{len(texts)} entries" + (f", last {texts[-1]!r}" if texts else ""))
            st = stats(c) or {}
            ctx.check("GET_STATS ll_unprobed raised", st.get("ll_unprobed", 0) >= 1, f"ll_unprobed {st.get('ll_unprobed')}")
        with Host(ctx.net) as h:
            ff = value(h.write([(FAULT_FLAGS, 0)]), FAULT_FLAGS)
        ctx.eq("no A3.5 fault (FAULT_FLAGS 0)", ff, 0)
        ctx.notes.append("console line 'G7250 FAULT LINKLOCAL <address> UNPROBED' not checked: no console fixture")
        if "ip.conflict" in ctx.endpoint.get("fixtures", []):
            ctx.fixture("ip.conflict", action="raise")
            time.sleep(1.0)
            took = wait_reachable(ctx, "IP_CONFLI", START_LINKLOCAL_S + 5)
            new = ctx.endpoint["radio"]["ip"]
            ctx.check("IP_CONFLI still gives the unprobed address up: a new link-local address", new != ll and new.startswith("169.254."),
                      f"{ll} -> {new} after {took:.1f} s")
        else:
            ctx.notes.append("IP_CONFLI part not run: no ip.conflict fixture (format v1.6)")
    finally:
        if "macraw.fail" in ctx.endpoint.get("fixtures", []):
            ctx.fixture("macraw.fail", on=False)
