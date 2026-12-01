"""Bodies for the needs-radio rows that had none (after the T-B10 rows): management against TX (A1), resets, races and
takeovers, discovery, PA enable, inhibit and limits, DDC0 and telemetry. On the model first (TX unlocked); parts are
named where the model cannot judge, and such a test is whole (no pass without the part).

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import hashlib
import hmac
import time

from .core import Ctx, Skip, radio_wait, test
from .mgmt import CMD, build, config_tlv
from .p2 import ARM_MAGIC, PORT_REG, TX_ARM, TX_ARM_STATE, TX_STATE, Host, parse_regs, value
from .t_atu import read

DROP_MAINTENANCE, DROP_SESSION_CHANGED, DROP_RESET, DROP_LEVEL = 11, 9, 5, 10  # TX_ARM_STATE [23:16] (Table B8-3)
SESSION_RUNS, ARMED_ST, UPDATE_IN_PROGRESS = 57, 50, 58  # management status (Table A1-3)


def keyed_owner(ctx, h, mode_class: int = 1):
    """An owner armed and keyed by PTT (the bench's quiet I&Q feed holds the key)."""
    from .t_b10_more import armed_owner
    o = armed_owner(ctx, h, mode_class=mode_class)
    o.set(ptt=True)
    o.idle(0.15)
    ts = read(h, TX_STATE)
    if not ctx.eq("keyed by PTT", None if ts is None else ts & 1, 1):
        raise Skip("the key did not come")
    return o


def words(h: Host):
    """(TX_STATE, TX_ARM_STATE) read now."""
    return read(h, TX_STATE), read(h, TX_ARM_STATE)


def queued_pushes(h: Host) -> list[tuple[int, int]]:
    """The register pushes already waiting on the host's socket, in arrival order: [(address, value)]."""
    return sum((parse_regs(d) for _, d, _ in h.recv(0.01, PORT_REG)), [])


def drop_order(ctx, label: str, pushes, drop: int | None):
    """A3.2: the TX_STATE push showing unkeyed comes before the TX_ARM_STATE push showing the drop, both before the
    management reply (they are already queued when the reply has arrived)."""
    un = next((i for i, (a, v) in enumerate(pushes) if a == TX_STATE and v & 1 == 0), None)
    dr = next((i for i, (a, v) in enumerate(pushes) if a == TX_ARM_STATE and v & 0xF == 0), None)
    ctx.check(f"{label}: the TX_STATE push (unkeyed), then the TX_ARM_STATE push (dropped), before the reply",
              None not in (un, dr) and un < dr, f"pushes {[(hex(a), v) for a, v in pushes]}")
    if drop is not None and dr is not None:
        ctx.eq(f"{label}: the drop reason", pushes[dr][1] >> 16 & 0xFF, drop)


@test("T-A1-02")
def t_a1_02(ctx: Ctx):
    """No management request keys the radio, arms it, loosens a limit or switches an RF-path relay; RESTART,
    FACTORY_RESET, SWITCH_LEVEL and a C-3 change while armed and keyed unkey and disarm in the order of A3.2 before
    acting; every other request leaves TX_STATE and TX_ARM_STATE unchanged. RESTART, FACTORY_RESET and SWITCH_LEVEL are
    judged in T-A1-38; here the C-3 change and the other requests."""
    from .t_details import c3_rewrite
    from .t_m3_rfpath import mark
    from .t_mgmt import secret_of
    from .t_store import get_config
    from .t_update import updating
    s = secret_of(ctx)
    reads = [("IDENTIFY", b""), ("GET_STATS", b""), ("GET_CONFIG", b""), ("GET_CALIBRATION", b""), ("READ_LOG", b""),
             ("UPDATE_STATUS", b""), ("GET_CHALLENGE", b"")]
    rf = "rf.log" in ctx.endpoint.get("fixtures", [])
    # unarmed: no request keys, arms or moves a relay
    with Host(ctx.net) as h:
        from .t_b10_more import unarmed_owner
        o = unarmed_owner(ctx, h)
        try:
            if rf:
                ctx.fixture("rf.log", action="start")
            t0 = mark(ctx) if rf else 0
            with updating(ctx, s, restart_at_end=False) as u:
                for cmd, p in reads:
                    u.c.req(cmd, p)
                    o.idle(0.02)
            ts, st = words(h)
            ctx.eq("unarmed: after the requests, not keyed and not armed", ((ts or 0) & 1, (st or 0) & 0xF), (0, 0))
            if rf:
                ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
                moved = [e for e in ev if e["t_us"] >= t0 and e["kind"] in ("tr", "send", "rf", "key")]
                ctx.eq("unarmed: no T/R, SEND, RF or key event from them (rf.log)", moved, [])
        finally:
            if rf:
                ctx.fixture("rf.log", action="stop")
            h.stop()
    # armed and keyed: the other requests change nothing; a C-3 change unkeys, then disarms, before its reply
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            ts0, st0 = words(h)
            with updating(ctx, s, restart_at_end=False) as u:
                for cmd, p in reads:
                    u.c.req(cmd, p)
                    o.idle(0.02)
                ts1, st1 = words(h)
                ctx.eq("armed and keyed: the other requests leave TX_STATE and TX_ARM_STATE unchanged", (ts1, st1),
                       (ts0, st0))
                payload = c3_rewrite(get_config(u.c))
                if payload is None:
                    ctx.check("GET_CONFIG gives the TX time (tag 7)", False, "no tag 7")
                    return
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)  # drain
                r = u.req("SET_CONFIG", payload)
                pushes = queued_pushes(h)
                ctx.eq("a C-3 change while armed and keyed: answered 0", r["status"] if r else None, 0)
                drop_order(ctx, "the C-3 change", pushes, DROP_MAINTENANCE)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    ctx.notes.append("'loosens a limit': no management request writes a session limit; the C-3 limits are written by "
                     "SET_CONFIG only (A1.6), judged in the C-3 tests")


@test("T-A1-25", whole=True)
def t_a1_25(ctx: Ctx):
    """A region change is refused with status 50 while armed or keyed on either level and with status 57 while a P2
    session runs. On P2 an armed owner always has a session, so 57 comes first (Table A1-3: 57 before 50); 50 alone is
    the TCI level's case (level 2 armed without a P2 session), a part."""
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    region = config_tlv((6, b"\x01"))  # a change (region 1); 57 and 50 come before 48 (Table A1-3)
    for label, setup in (("a P2 session, unarmed", "unarmed"), ("armed", "armed"), ("armed and keyed", "keyed")):
        with Host(ctx.net) as h:
            from .t_b10_more import armed_owner, unarmed_owner
            o = unarmed_owner(ctx, h) if setup == "unarmed" else (keyed_owner(ctx, h) if setup == "keyed"
                                                                  else armed_owner(ctx, h))
            try:
                ts0, st0 = words(h)
                with updating(ctx, s, restart_at_end=False) as u:
                    r = u.req("SET_CONFIG", region)
                ctx.eq(f"{label}: a region change refused with 57 (a P2 session runs)", r["status"] if r else None,
                       SESSION_RUNS)
                if setup != "unarmed":
                    ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    ctx.part("50 while armed or keyed on level 2 (TCI) with no P2 session: part C")


@test("T-A1-27", whole=True)  # the unarmed acceptance is a part
def t_a1_27(ctx: Ctx):
    """ROLLBACK while armed, and while keyed, is refused with status 50 and leaves TX_STATE and TX_ARM_STATE unchanged;
    unarmed it is accepted. "Accepted" unarmed: no 50; with no other image to roll back to the command-specific status
    is the answer (Table A1-3), not a rollback the test then has to undo."""
    from .t_b10_more import armed_owner
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    for label, keyed in (("armed", False), ("keyed", True)):
        with Host(ctx.net) as h:
            o = keyed_owner(ctx, h) if keyed else armed_owner(ctx, h)
            try:
                ts0, st0 = words(h)
                with updating(ctx, s, restart_at_end=False) as u:
                    h.keepalive(**o.hp)
                    r = u.req("ROLLBACK")
                ctx.eq(f"{label}: ROLLBACK refused with 50", r["status"] if r else None, ARMED_ST)
                ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    ctx.part("unarmed, ROLLBACK accepted: a rollback of the instance's image, judged with the update tests (T-A1-14); "
             "not sent here")


@test("T-A1-52")
def t_a1_52(ctx: Ctx):
    """A foreign-image UPDATE_BEGIN and UPDATE_ACTIVATE, RETURN_TO_STOCK and ENTER_VENDOR_RECOVERY while armed, and
    while keyed, get status 50 and leave TX_STATE and TX_ARM_STATE unchanged; during another firmware update they get
    status 58 (A1.8a item 6)."""
    from .t_b10_more import armed_owner
    from .t_mgmt import secret_of
    from .t_update import facts, image, newer, pkg, updating
    from .update import FLAG_FOREIGN, header

    def foreign(seed):
        img = image(600, seed=seed)
        return header(len(img), hashlib.sha256(img).digest(), version=(0, 0, 0), slot=0), FLAG_FOREIGN
    s = secret_of(ctx)
    for label, keyed in (("armed", False), ("keyed", True)):
        with Host(ctx.net) as h:
            o = keyed_owner(ctx, h) if keyed else armed_owner(ctx, h)
            try:
                ts0, st0 = words(h)
                with updating(ctx, s, restart_at_end=False) as u:
                    run, other, ver, lay = facts(ctx, u)
                    h.keepalive(**o.hp)
                    r = u.begin(*foreign(52))
                    ctx.eq(f"{label}: a foreign-image UPDATE_BEGIN gets 50", r["status"] if r else None, ARMED_ST)
                    for cmd, p in (("UPDATE_ACTIVATE", b"\x01"), ("RETURN_TO_STOCK", b""), ("ENTER_VENDOR_RECOVERY", b"")):
                        h.keepalive(**o.hp)
                        r = u.req(cmd, p)
                        ctx.eq(f"{label}: {cmd} gets 50", r["status"] if r else None, ARMED_ST)
                ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    # during another update: 58 (no session needed)
    with updating(ctx, s) as u:
        run, other, ver, lay = facts(ctx, u)
        r = u.begin(pkg(image(600, seed=53), newer(ver), other))
        if not ctx.eq("an update begun (unarmed)", r["status"] if r else None, 0):
            return
        r = u.begin(*foreign(54))
        ctx.eq("during it: a foreign-image UPDATE_BEGIN gets 58", r["status"] if r else None, UPDATE_IN_PROGRESS)
        for cmd, p in (("RETURN_TO_STOCK", b""), ("ENTER_VENDOR_RECOVERY", b"")):
            r = u.req(cmd, p)
            ctx.eq(f"during it: {cmd} gets 58", r["status"] if r else None, UPDATE_IN_PROGRESS)
        u.req("UPDATE_ABORT")


@test("T-A1-24")
def t_a1_24(ctx: Ctx):
    """During an unconfirmed trial boot RX works and an arm is rejected with MAINTENANCE; after confirmation it is
    accepted. The trial confirms itself after 10 s with the network up (0044): the arm right after the start, then
    again after 11 s."""
    from .t_b10_more import arm, arm_word, token, unarmed_owner
    from .t_mgmt import secret_of
    from .t_update import CONFIRMED_AFTER_S, Updater, activate_new, advance, rx_works
    from .mgmt import Mgmt
    s = secret_of(ctx)
    got = activate_new(ctx, s, seed=24)
    if got is None:
        ctx.check("a trial image activated", False, ctx.__dict__.get("_upd_fail", ""))
        return
    with Mgmt(ctx.net) as c:
        t = Updater(c, s).identify() or {}
    if t.get(10) != b"\x01":
        raise Skip(f"the trial confirmed itself before the test could arm (IDENTIFY tag 10 {t.get(10)!r})")
    # rx_works opens a session of its own: first, so that it does not take over the owner's
    ctx.check("during the trial: RX works (DDC0 status packets)", rx_works(ctx), "no status packet")
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        try:
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            ctx.eq("during the unconfirmed trial: the arm rejected with MAINTENANCE", None if w is None else w[:2],
                   (0, 8))
        finally:
            h.stop()
    advance(ctx, CONFIRMED_AFTER_S)
    with Mgmt(ctx.net) as c:
        t = Updater(c, s).identify() or {}
    ctx.eq("after 11 s with the network up: confirmed (IDENTIFY tag 10 = 0)", t.get(10), b"\x00")
    with Host(ctx.net) as h:
        unarmed_owner(ctx, h)
        try:
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            ctx.eq("after the confirmation: the arm accepted", None if w is None else w[0], 1)
        finally:
            arm(h, 0)
            h.stop()


@test("T-A1-30", whole=True)
def t_a1_30(ctx: Ctx):
    """A SET_CONFIG that changes the radio's address while armed and keyed unkeys and drops the arm with SESSION_CHANGED
    before the reply, and applies the address only after RF is gone; the session ends; a C-3 change while armed and
    keyed unkeys and drops the arm with MAINTENANCE, applies the limit and then replies (A1.6, A1.9; 0022 §73 item 1).
    The address case moves the radio: only on the reference model or an emulator; the old address is put back."""
    from .t_details import Clock, c3_rewrite, net_back, other_address
    from .t_mgmt import secret_of
    from .t_store import get_config
    from .t_update import updating
    if ctx.kind not in ("refmodel", "emulator"):
        raise Skip("moves the radio to another address: only on the reference model or an emulator")
    s = secret_of(ctx)
    # the C-3 change
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                payload = c3_rewrite(get_config(u.c))
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                r = u.req("SET_CONFIG", payload)
                pushes = queued_pushes(h)
            ctx.eq("a C-3 change while armed and keyed: answered 0", r["status"] if r else None, 0)
            drop_order(ctx, "the C-3 change", pushes, DROP_MAINTENANCE)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    # the address change
    ip, mask = ctx.endpoint["radio"]["ip"], ctx.endpoint["radio"].get("netmask", "255.255.0.0")
    b4 = lambda a: bytes(int(x) for x in a.split("."))
    new = other_address(ctx.endpoint, ip, mask)
    old_net = None
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                conf = get_config(u.c)
                old_net = [(t, conf[t]) for t in (1, 2, 3, 4) if t in conf]
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                r = u.req("SET_CONFIG", config_tlv((1, b"\x01"), (2, new), (3, b4(mask)), (4, b4(ip))))
                pushes = queued_pushes(h)
            ctx.eq("an address change while armed and keyed: answered 0", r["status"] if r else None, 0)
            drop_order(ctx, "the address change", pushes, DROP_SESSION_CHANGED)
            h.keepalive(**o.hp)
            st = read(h, TX_ARM_STATE)
            ctx.check("the session ended: the old session's register read is not answered, or not armed",
                      st is None or st & 0xF == 0, f"TX_ARM_STATE {st}")
        finally:
            h.running = False
            h.stop()
            if old_net:
                net_back(ctx, s, old_net, Clock(ctx))
    ctx.part("the address applied only after RF is gone: the address's time against RF off needs the emulator's "
             "sock.log and hw.trace")


def resend_twice(ctx, c, s: bytes, cmd: str, payload: bytes, gap_s: float):
    """One authenticated request, sent, then the same datagram again after gap_s (a retransmission with the same request
    id): the two replies, or None for each missing."""
    ch = c.challenge()
    if ch is None:
        return None, None
    msg = build(CMD[cmd], payload, c.next_id(), flags=1)
    msg += hmac.new(s, ch + msg, hashlib.sha256).digest()
    c.post(msg)
    time.sleep(gap_s)
    c.post(msg)
    a = c.listen(msg, 1.0)
    b = c.listen(msg, 1.0)
    return (a[0] if a else None), (b[0] if b else None)


@test("T-A1-38", own_boot=True, whole=True)  # SWITCH_LEVEL keyed needs level 2
def t_a1_38(ctx: Ctx):
    """RESTART, FACTORY_RESET and SWITCH_LEVEL while keyed: the TX_STATE push showing unkeyed and the TX_ARM_STATE push
    showing the drop leave the radio before the management reply; a retransmission of RESTART with the same request id
    during the wait for RF gone is answered with status 1 and does not start a second reset (A1.9, A2.5a). Its own boot:
    FACTORY_RESET clears the secret (the bench sets a new one in the first-secret window)."""
    from .mgmt import Mgmt, read_log
    from .p2 import wait_reachable
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    # RESTART, with its retransmission
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with Mgmt(ctx.net) as c:
                n0 = max([e[0] for e in read_log(c)], default=-1)
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                a, b = resend_twice(ctx, c, s, "RESTART", b"", 0.005)
                pushes = queued_pushes(h)
            # same id: the replies in arrival order; the repeat's 1 comes at once, the accepted request's 0 after RF gone
            ctx.eq("the retransmission (same id) during the wait for RF gone answered 1, then the RESTART's 0 after RF "
                   "gone", (a["status"] if a else None, b["status"] if b else None), (1, 0))
            drop_order(ctx, "RESTART", pushes, None)
        finally:
            h.running = False
            h.stop()
    time.sleep(0.3)
    wait_reachable(ctx, "RESTART", 40)
    with Mgmt(ctx.net) as c:
        texts = [e[2] for e in read_log(c) if e[0] > n0]
    ctx.eq("one reset only (one 'restart:' line)", sum(t.startswith("restart:") for t in texts), 1)
    # SWITCH_LEVEL: level 2 is not in this firmware (before G6): 56 in the validation of A2.5a step 1, before any
    # unkey, so the transmission goes on
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            ts0, st0 = words(h)
            with updating(ctx, s, restart_at_end=False) as u:
                h.keepalive(**dict(o.hp, ptt=True))
                r = u.req("SWITCH_LEVEL", b"\x02")
            ctx.eq("SWITCH_LEVEL 2 while keyed: 56 (level 2 not in this firmware, A2.5a step 1)",
                   r["status"] if r else None, 56)
            ctx.eq("and the transmission goes on (TX_STATE, TX_ARM_STATE unchanged)", words(h), (ts0, st0))
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    ctx.part("SWITCH_LEVEL to a level that exists, while keyed (unkey and LEVEL_CHANGE before the reply): needs "
             "level 2 (G6)")
    # FACTORY_RESET last: it clears the secret
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                r = u.req("FACTORY_RESET")
                pushes = queued_pushes(h)
            ctx.eq("FACTORY_RESET while keyed: answered 0", r["status"] if r else None, 0)
            drop_order(ctx, "FACTORY_RESET", pushes, None)
        finally:
            h.running = False
            h.stop()
            ctx.endpoint.get("_learned", {}).pop("secret", None)  # the factory reset cleared it
    time.sleep(0.3)
    wait_reachable(ctx, "FACTORY_RESET", 40)

