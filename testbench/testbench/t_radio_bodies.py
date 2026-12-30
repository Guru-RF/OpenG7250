"""Bodies for the needs-radio rows that had none (after the T-B10 rows): management against TX (A1), resets, races and
takeovers, discovery, PA enable, inhibit and limits, DDC0 and telemetry. On the model first (TX unlocked); parts are
named where the model cannot judge, and such a test is whole (no pass without the part).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import hashlib
import hmac
import time
from contextlib import nullcontext

from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import Blocked, Ctx, Skip, radio_wait, test
from .mgmt import CMD, build, config_tlv
from .p2 import ARM_MAGIC, PORT_REG, TX_ARM, TX_ARM_STATE, TX_STATE, Host, parse_regs, value
from .t_atu import read

DROP_MAINTENANCE, DROP_SESSION_CHANGED, DROP_RESET, DROP_LEVEL = 11, 9, 5, 10  # TX_ARM_STATE [23:16] (Table B8-3)
SESSION_RUNS, ARMED_ST, UPDATE_IN_PROGRESS = 57, 50, 58  # management status (Table A1-3)


EMU_LIMIT_A = ("the arm and key on emu-keys; the management answers and the TX_STATE and TX_ARM_STATE pushes judged, no RF "
               "measured; the armed or keyed session kept alive by a High Priority keepalive every 100 ms during the "
               "management round trips (KeptAlive), so a slow emulator's watchdog does not end it")


def EmuKept(ctx, h):
    """t_b10_more.EmuKept (KeptAlive on the emulator only), imported where used."""
    from .t_b10_more import EmuKept as K
    return K(ctx, h)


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


class Reg(tuple):
    """One pushed register (address, value) with `pkt`, the push (datagram) it came in: unique within the process."""
    pkt: int = -1


_PKTS = __import__("itertools").count()


def queued_pushes(h: Host) -> list[tuple[int, int]]:
    """The register pushes already waiting on the host's socket, in arrival order: [(address, value)], each a Reg
    naming its push."""
    out = []
    for _, d, _ in h.recv(0.01, PORT_REG):
        n = next(_PKTS)
        for x in parse_regs(d):
            r = Reg(x)
            r.pkt = n
            out.append(r)
    return out


def unkey_then_drop(pushes) -> tuple[bool, str]:
    """A3.2: unkey first, then disarm, then push TX_ARM_STATE. Seen in the pushes: the TX_STATE value showing unkeyed
    in an earlier push than the TX_ARM_STATE value showing the drop, or both in the same push, where the spec orders no
    registers (a push lists them in ascending address order, so TX_ARM_STATE 0x0202 before TX_STATE 0x0203 says nothing
    of the order of the acts; emu, 1aa884f7: one push carried both). (ok, how)."""
    un = next((i for i, (a, v) in enumerate(pushes) if a == TX_STATE and v & 1 == 0), None)
    dr = next((i for i, (a, v) in enumerate(pushes) if a == TX_ARM_STATE and v & 0xF == 0), None)
    if None in (un, dr):
        return False, "missing"
    pu, pd = getattr(pushes[un], "pkt", -1), getattr(pushes[dr], "pkt", -1)
    if pu >= 0 and pu == pd:
        return True, "one push"
    return un < dr, "unkeyed first" if un < dr else "drop first"


def drop_order(ctx, label: str, pushes, drop: int | None):
    """A3.2: the TX_STATE push showing unkeyed comes before the TX_ARM_STATE push showing the drop (or both in one push,
    unkey_then_drop), both before the management reply (they are already queued when the reply has arrived)."""
    ok, how = unkey_then_drop(pushes)
    dr = next((i for i, (a, v) in enumerate(pushes) if a == TX_ARM_STATE and v & 0xF == 0), None)
    ctx.check(f"{label}: the TX_STATE push (unkeyed), then the TX_ARM_STATE push (dropped), or both in one push, "
              "before the reply", ok, f"{how}; pushes {[(hex(a), v) for a, v in pushes]}")
    if drop is not None and dr is not None:
        ctx.eq(f"{label}: the drop reason", pushes[dr][1] >> 16 & 0xFF, drop)


@test("T-A1-02")
def t_a1_02(ctx: Ctx):
    """No management request keys the radio, arms it, loosens a limit or switches an RF-path relay; RESTART,
    FACTORY_RESET, SWITCH_LEVEL and a C-3 change while armed and keyed unkey and disarm in the order of A3.2 before
    acting; every other request leaves TX_STATE and TX_ARM_STATE unchanged. RESTART, FACTORY_RESET and SWITCH_LEVEL are
    judged in T-A1-38; here the C-3 change and the other requests."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, EMU_LIMIT_A)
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
        ka = EmuKept(ctx, h).start()
        try:
            ts0, st0 = words(h)
            with updating(ctx, s, restart_at_end=False) as u:
                for cmd, p in reads:
                    u.c.req(cmd, p)
                    o.idle(0.02)
                ts1, st1 = words(h)
                ctx.eq("armed and keyed: the other requests leave TX_STATE and TX_ARM_STATE unchanged", (ts1, st1),
                       (ts0, st0))
                # 0126: a SET_CONFIG among them (no C-3 item, no C-1 address change, no C-7 closure) gets 50
                r = u.req("SET_CONFIG", C2_ONLY)
                ctx.eq("armed and keyed: a SET_CONFIG with only C-2 answered 50 (0126)", r["status"] if r else None,
                       ARMED_ST)
                ctx.eq("armed and keyed: it leaves TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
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
            ka.stop()
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    ctx.notes.append("'loosens a limit': no management request writes a session limit; the C-3 limits are written by "
                     "SET_CONFIG only (A1.6), judged in the C-3 tests")


C2_ONLY = config_tlv((5, b"\x01"))  # the default level (C-2), level 1: the one value of this version


@test("T-A1-110", whole=True)  # the C-7 half after G6: a part, no pass until then
def t_a1_110(ctx: Ctx):
    """While armed and keyed: a SET_CONFIG with only a C-2 default level gets 50, changes nothing (GET_CONFIG reads
    the old value; no store write) and leaves TX_STATE and TX_ARM_STATE unchanged; so does one with only a C-7
    allow-list that closes no connection of the arm holder or of a keying client (level 2, after G6, a part). One with
    the same C-2 change and a C-3 change unkeys and drops the arm with MAINTENANCE, then writes both and replies 0
    (A1.9; B2.3 "Flash work"; 0126). Level 1 has one default level, so "the old value" is the value read before."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, EMU_LIMIT_A)
    from .t_details import c3_rewrite
    from .t_flash import flog, flog_start
    from .t_mgmt import secret_of
    from .t_store import get_config
    from .t_update import updating
    s = secret_of(ctx)
    flash = "flash.log" in ctx.endpoint.get("fixtures", [])
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        ka = EmuKept(ctx, h).start()
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                conf0 = get_config(u.c)
                h.keepalive(**dict(o.hp, ptt=True))
                ts0, st0 = words(h)
                if flash:
                    flog_start(ctx)
                r = u.req("SET_CONFIG", C2_ONLY)
                ctx.eq("armed and keyed: a SET_CONFIG with only C-2 answered 50", r["status"] if r else None, ARMED_ST)
                if flash:
                    w = [e for e in flog(ctx) if e.get("op") in ("erase", "program")]
                    ctx.eq("it writes nothing to the store (flash.log: no erase or program)", w[:4], [])
                else:
                    ctx.part("'no store write' not judged: no flash.log; judged by GET_CONFIG only")
                ctx.eq("it leaves TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
                ctx.eq("GET_CONFIG reads the old values", get_config(u.c), conf0)
                payload = c3_rewrite(conf0)
                if not ctx.check("GET_CONFIG gives the TX time (tag 7)", payload is not None, "no tag 7"):
                    return
                queued_pushes(h)  # drain
                r = u.req("SET_CONFIG", C2_ONLY + payload)
                pushes = queued_pushes(h)
                ctx.eq("C-2 with a C-3 change while armed and keyed: answered 0", r["status"] if r else None, 0)
                drop_order(ctx, "C-2 with a C-3 change", pushes, DROP_MAINTENANCE)
                conf1 = get_config(u.c)
                ctx.eq("both written: GET_CONFIG reads the C-2 and the C-3 item sent", (conf1.get(5), conf1.get(7)),
                       (b"\x01", conf0.get(7)))
        finally:
            ka.stop()
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    ctx.part("a C-7 allow-list that closes no connection of the arm holder or of a keying client: level 2, after G6")


def plain_owner(h, mode_class: int = 1) -> list:
    """An owner session with its mode class declared, on any radio (Owner.setup blocks where TX is locked): the
    session-start pairs (the token among them)."""
    from .t_tx_locked import session
    from .p2 import TX_MODE_CLASS
    pairs = session(h)
    h.write([(TX_MODE_CLASS, mode_class)])
    return pairs


SESSION_GAP_S = 0.5  # T-A1-25: the longest keepalive gap (host s) at which the session counts as running (watchdog 1 s)


@test("T-A1-25", whole=True)
def t_a1_25(ctx: Ctx):
    """A region change is refused with status 50 while armed or keyed on either level and with status 57 while a P2
    session runs. On P2 an armed owner always has a session, so 57 comes first (Table A1-3: 57 before 50); 50 alone is
    the TCI level's case (level 2 armed without a P2 session), a part. The unarmed session runs on any radio (spec
    7c8cb34, analysis/skips-radio-only-check-m1-m5: B, not radio-only); armed and keyed need TX unlocked."""
    from .t_a2 import KeptAlive
    from .t_emu_a3 import tx_path
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    region = config_tlv((6, b"\x01"))  # a change (region 1); 57 and 50 come before 48 (Table A1-3)
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)  # on the emulator tb's simulated set written first (emu-keys: unlocked)
    cases = [("a P2 session, unarmed", "unarmed")] + ([("armed", "armed"), ("armed and keyed", "keyed")] if unlocked else [])
    for label, setup in cases:
        with Host(ctx.net) as h:
            from .t_b10_more import armed_owner
            o = None
            if setup == "unarmed":
                plain_owner(h)
            else:
                o = keyed_owner(ctx, h) if setup == "keyed" else armed_owner(ctx, h)
            try:
                if o is not None:
                    h.keepalive(**o.hp)
                else:
                    h.keepalive()
                # the session kept from here to the reply (ek30: one keepalive, then the reads, the challenge's round
                # trip and the SET_CONFIG with nothing else sent, could outlast the 1 s watchdog): a High Priority
                # packet every 100 ms, with the state last sent (KeptAlive)
                with KeptAlive(h) as k:
                    ts0, st0 = words(h)
                    with updating(ctx, s, restart_at_end=False) as u:
                        r = u.req("SET_CONFIG", region)
                    gap, allowed = k.gap_now(), SESSION_GAP_S / max(getattr(Host, "time_scale", None) or 1, 1)  # radio faster: less
                    if k.sent == 0 or gap >= allowed:
                        # ek30: the session ended by its watchdog (1 s) while the bench waited for the management port,
                        # and 48 was then right: 57 is judged only on a session kept running up to the reply
                        ctx.part(f"{label}: the region change not judged: the P2 session may have lapsed before the "
                                 f"SET_CONFIG ({k.sent} keepalives, the longest gap {gap:.2f} s of host time, "
                                 f"{allowed:g} s allowed against the 1 s watchdog)")
                        ctx.no_pass = True
                    else:
                        ctx.eq(f"{label}: a region change refused with 57 (a P2 session runs)",
                               r["status"] if r else None, SESSION_RUNS)
                    if setup != "unarmed":
                        ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                if o is not None:
                    o.set(ptt=False)
                    o.idle(0.06)
                h.stop()
    if not unlocked:
        ctx.part("while armed and while armed and keyed: need an arm (record tx bit 4 = 1, TX unlocked)")
    ctx.part("50 while armed or keyed on level 2 (TCI) with no P2 session: part C, after G6")


@test("T-A1-27", whole=True)  # the unarmed acceptance is a part
def t_a1_27(ctx: Ctx):
    """ROLLBACK while armed, and while keyed, is refused with status 50 and leaves TX_STATE and TX_ARM_STATE unchanged;
    unarmed it is accepted. "Accepted" unarmed: no 50; with no other image to roll back to the command-specific status
    is the answer (Table A1-3), not a rollback the test then has to undo."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, EMU_LIMIT_A)
    from .t_b10_more import armed_owner
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    for label, keyed in (("armed", False), ("keyed", True)):
        with Host(ctx.net) as h:
            o = keyed_owner(ctx, h) if keyed else armed_owner(ctx, h)
            ka = EmuKept(ctx, h).start()
            try:
                ts0, st0 = words(h)
                with updating(ctx, s, restart_at_end=False) as u:
                    h.keepalive(**o.hp)
                    r = u.req("ROLLBACK")
                ctx.eq(f"{label}: ROLLBACK refused with 50", r["status"] if r else None, ARMED_ST)
                ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                ka.stop()
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    ctx.part("unarmed, ROLLBACK accepted: a rollback of the instance's image, judged with the update tests (T-A1-14); "
             "not sent here")


@test("T-A1-52")
def t_a1_52(ctx: Ctx):
    """A foreign-image UPDATE_BEGIN, RETURN_TO_STOCK and ENTER_VENDOR_RECOVERY while armed, and while keyed, get
    status 50 and leave TX_STATE and TX_ARM_STATE unchanged; during another firmware update they get status 58 (A1.8a
    item 6, which names these three; spec 841a3f4d dropped the foreign UPDATE_ACTIVATE)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, EMU_LIMIT_A)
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
            ka = EmuKept(ctx, h).start()
            try:
                ts0, st0 = words(h)
                with updating(ctx, s, restart_at_end=False) as u:
                    run, other, ver, lay = facts(ctx, u)
                    h.keepalive(**o.hp)
                    r = u.begin(*foreign(52))
                    ctx.eq(f"{label}: a foreign-image UPDATE_BEGIN gets 50", r["status"] if r else None, ARMED_ST)
                    for cmd, p in (("RETURN_TO_STOCK", b""), ("ENTER_VENDOR_RECOVERY", b"")):
                        h.keepalive(**o.hp)
                        r = u.req(cmd, p)
                        ctx.eq(f"{label}: {cmd} gets 50", r["status"] if r else None, ARMED_ST)
                ctx.eq(f"{label}: TX_STATE and TX_ARM_STATE unchanged", words(h), (ts0, st0))
            finally:
                ka.stop()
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


@test("T-A1-24", whole=True)
def t_a1_24(ctx: Ctx):
    """During an unconfirmed trial boot RX works and an arm is rejected with MAINTENANCE; after confirmation it is
    accepted. The trial confirms itself after 10 s with the network up (0044): the arm right after the start, then
    again after 11 s. MAINTENANCE comes before NOT_CALIBRATED in B10.2's order, so the trial half runs on a locked
    radio too (spec 7c8cb34, analysis/skips-radio-only-check-m1-m5: B); there, after the confirmation the arm gets
    NOT_CALIBRATED instead, and "accepted" needs TX unlocked (a part)."""
    from .t_b10_more import arm, arm_word, token
    from .t_emu_a3 import tx_path
    from .t_mgmt import secret_of, tx_bit4
    from .t_tx_locked import NOT_CALIBRATED_ARM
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
        plain_owner(h)
        try:
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            ctx.eq("during the unconfirmed trial: the arm rejected with MAINTENANCE (before NOT_CALIBRATED, B10.2)",
                   None if w is None else w[:2], (0, 8))
        finally:
            h.stop()
    advance(ctx, CONFIRMED_AFTER_S)
    with Mgmt(ctx.net) as c:
        t = Updater(c, s).identify() or {}
    ctx.eq("after 11 s with the network up: confirmed (IDENTIFY tag 10 = 0)", t.get(10), b"\x00")
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)  # on the emulator tb's simulated set written first (emu-keys: unlocked)
        plain_owner(h)
        try:
            w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
            if unlocked:
                ctx.eq("after the confirmation: the arm accepted", None if w is None else w[0], 1)
            else:
                ctx.eq("after the confirmation: the arm no longer gets MAINTENANCE, but NOT_CALIBRATED (TX locked)",
                       None if w is None else w[:2], (0, NOT_CALIBRATED_ARM))
                ctx.part("after the confirmation the arm accepted: needs TX unlocked (record tx bit 4 = 1)")
        finally:
            arm(h, 0)
            h.stop()


@test("T-A1-30", whole=True)
def t_a1_30(ctx: Ctx):
    """A SET_CONFIG that changes the radio's address while armed and keyed unkeys and drops the arm with SESSION_CHANGED
    before the reply, and applies the address only after RF is gone; the session ends; a C-3 change while armed and
    keyed unkeys and drops the arm with MAINTENANCE, applies the limit and then replies; in both cases the store write
    and the reply come after RF is gone, never before it (A1.6, A1.9; B2.3 "Flash work"; 0022 §73 item 1; spec
    17aa837f: unkey and disarm, RF gone, the store write, the reply, then for C-1 the address).
    The address case moves the radio: only on the reference model or an emulator; the old address is put back. "Only
    after RF is gone": on the emulator the new address's sock.log WRITE against the unkey's bias 0 in hw.trace, which
    marks RF gone (t_dhcp_keyed.AddrTiming, as T-A1-35); the store write (flash.log's first program or erase) and the
    reply (net.log's send from port 7251) against the same (t_dhcp_keyed.StoreTiming), the store write before the
    reply; parts where those fixtures are not offered (the reference model)."""
    from .t_details import Clock, c3_rewrite, net_back, other_address
    from .t_dhcp_keyed import AddrTiming, StoreTiming
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    from .t_mgmt import secret_of
    from .t_store import get_config
    from .t_update import updating
    if ctx.kind not in ("refmodel", "emulator"):
        raise Skip("moves the radio to another address: only on the reference model or an emulator")
    with Host(ctx.net) as h:
        # on the emulator tb's simulated set written first (emu-keys: unlocked); a locked model blocks at the arm
        if not tx_path(ctx, h) and ctx.kind == "emulator":
            raise Skip("an address change while armed and keyed: " + EMU_KEYS + LOCKED)
        h.stop()
    s = secret_of(ctx)
    # the C-3 change
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                payload = c3_rewrite(get_config(u.c))
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                store = StoreTiming(ctx, "the C-3 change")
                store.start()
                h.keepalive(**dict(o.hp, ptt=True))
                r = u.req("SET_CONFIG", payload)
                pushes = queued_pushes(h)
            ctx.eq("a C-3 change while armed and keyed: answered 0", r["status"] if r else None, 0)
            drop_order(ctx, "the C-3 change", pushes, DROP_MAINTENANCE)
            store.judge()
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    # the address change
    ip, mask = ctx.endpoint["radio"]["ip"], ctx.endpoint["radio"].get("netmask", "255.255.0.0")
    b4 = lambda a: bytes(int(x) for x in a.split("."))
    new = other_address(ctx.endpoint, ip, mask)
    old_net = None
    timing = AddrTiming(ctx, "the address change")
    store = StoreTiming(ctx, "the address change")
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            with updating(ctx, s, restart_at_end=False) as u:
                conf = get_config(u.c)
                old_net = [(t, conf[t]) for t in (1, 2, 3, 4) if t in conf]
                h.keepalive(**dict(o.hp, ptt=True))
                queued_pushes(h)
                store.start()
                timing.start()
                h.keepalive(**dict(o.hp, ptt=True))
                r = u.req("SET_CONFIG", config_tlv((1, b"\x01"), (2, new), (3, b4(mask)), (4, b4(ip))))
                pushes = queued_pushes(h)
            ctx.eq("an address change while armed and keyed: answered 0", r["status"] if r else None, 0)
            drop_order(ctx, "the address change", pushes, DROP_SESSION_CHANGED)
            h.keepalive(**o.hp)
            st = read(h, TX_ARM_STATE)
            ctx.check("the session ended: the old session's register read is not answered, or not armed",
                      st is None or st & 0xF == 0, f"TX_ARM_STATE {st}")
            timing.judge(ip)
            store.judge()
        finally:
            h.running = False
            h.stop()
            if old_net:
                net_back(ctx, s, old_net, Clock(ctx))


def resend_twice(ctx, c, s: bytes, cmd: str, payload: bytes, gap_s: float):
    """One authenticated request, sent, then the same datagram again after gap_s (a retransmission with the same request
    id): the two replies, or None for each missing."""
    ch = c.challenge()
    if ch is None:
        return None, None
    msg = build(CMD[cmd], payload, c.next_id(), flags=1)
    msg += hmac.new(s, ch + msg, hashlib.sha256).digest()
    c.post(msg)
    radio_pause(gap_s)  # host and radio time (the host-clock audit, 2 Dec)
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
    from .t_b10_more import emu_limit
    emu_limit(ctx, EMU_LIMIT_A + "; the RESTART case without it (the session ends with the reset)")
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
        ka = EmuKept(ctx, h).start()
        try:
            ts0, st0 = words(h)
            with updating(ctx, s, restart_at_end=False) as u:
                h.keepalive(**dict(o.hp, ptt=True))
                r = u.req("SWITCH_LEVEL", b"\x02")
            ctx.eq("SWITCH_LEVEL 2 while keyed: 56 (level 2 not in this firmware, A2.5a step 1)",
                   r["status"] if r else None, 56)
            ctx.eq("and the transmission goes on (TX_STATE, TX_ARM_STATE unchanged)", words(h), (ts0, st0))
        finally:
            ka.stop()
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


# ---- batch 2: resets, races and takeovers (T-A1-29, -40, T-A2-14, T-B5-04) --------------------------------------
def model_t_rf_off_us(ctx) -> int:
    """t_rf_off of the model (endpoint model.t_rf_off_ms), else params t_rf_off_ms, else 30 ms (t_rf_off_us)."""
    from .t_m3_rfpath import t_rf_off_us
    return t_rf_off_us(ctx)


@test("T-A1-29", whole=True)
def t_a1_29(ctx: Ctx):
    """RESTART and FACTORY_RESET while keyed at full power: the unkey comes first, and no relay moves and the reset does
    not start until forward power is below P_rf_off or t_rf_off has passed (reference model; A1.9). Judged on the
    t_rf_off branch, best on a model with a long t_rf_off (--t-rf-off-ms 200): the reply (sent when RF is gone, just
    before the reset) comes no earlier than t_rf_off after the unkey, and no T/R or band relay moves before it. The
    forward-power branch is a part: on the model a forward power held above P_rf_off (1 W) after the unkey is also above
    the "RF while not keyed" threshold (500 mW) and raises that fault."""
    ctx.need("rf.log")
    from .mgmt import Mgmt, read_log
    from .p2 import wait_reachable
    from .t_m3_caps import Load
    from .t_m3_rfpath import mark
    from .t_mgmt import secret_of
    from .t_update import updating
    s = secret_of(ctx)
    t_off = model_t_rf_off_us(ctx)
    for cmd in ("RESTART", "FACTORY_RESET"):
        with Host(ctx.net) as h:
            from .t_b10_more import armed_owner
            o = armed_owner(ctx, h, drive=255)
            h.mute()
            try:
                with Load(h, 1.0):  # full power: full drive, full-scale I&Q
                    o.set(ptt=True)
                    o.idle(0.15)
                    ctx.fixture("rf.log", action="start")
                    with updating(ctx, s, restart_at_end=False) as u:
                        r = u.req(cmd)
                        t_reply = mark(ctx)
                ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
            finally:
                h.running = False
                h.stop()
        off = next((e["t_us"] for e in ev if e["kind"] == "key" and e["value"] == 0), None)
        # after the unkey only: rf.log's start entry gives the relay state in force, not a move
        from .t_m3_rfpath import rf_offers
        moved = [e for e in ev if e["kind"] in ("tr", "relay", "relay_word") and off is not None
                 and off < e["t_us"] < off + t_off - 2_000]
        if not (rf_offers(ctx, "relay") or rf_offers(ctx, "relay_word")):
            ctx.part(f"{cmd}: a band relay move is not seen: this rf.log has no relay event (T/R only)")
        ctx.eq(f"{cmd} while keyed at full power: answered 0", r["status"] if r else None, 0)
        ctx.check(f"{cmd}: the unkey comes first (rf.log key 0)", off is not None, f"{ev[:4]}")
        ctx.eq(f"{cmd}: no T/R or band relay move before t_rf_off ({t_off / 1000:g} ms) after the unkey", moved, [])
        ctx.check(f"{cmd}: the reply (the reset follows it) not before t_rf_off after the unkey",
                  off is not None and t_reply - off >= t_off - 2_000, f"{(t_reply - off) / 1000 if off else None} ms")
        if cmd == "FACTORY_RESET":
            ctx.endpoint.get("_learned", {}).pop("secret", None)  # the factory reset cleared it
        time.sleep(0.3)
        wait_reachable(ctx, cmd, 40)
        if cmd == "RESTART":
            with Mgmt(ctx.net) as c:
                ctx.check("the RESTART reset happened (a 'restart: restart' line)",
                          any(e[2] == "restart: restart" for e in read_log(c)), "no line")
    ctx.part("the forward-power branch (forward power below P_rf_off before t_rf_off): P-RF-3's threshold mode; on the "
             "model a held power above 1 W is also an RF-while-not-keyed fault")


@test("T-A1-40", whole=True)
def t_a1_40(ctx: Ctx):
    """An arm write and UPDATE_BEGIN sent so that they reach the radio within 1 ms of each other, repeated 1000 times:
    each time either the arm is confirmed and UPDATE_BEGIN gets status 50, or UPDATE_BEGIN succeeds and the arm is
    rejected with MAINTENANCE; never both (reference model; A1.8). Each repetition that begins an update needs a RESTART
    to end its update state, so the model run makes N repetitions (params a1_40_runs, default 40) and names the rest a
    part."""
    from .mgmt import Mgmt
    from .p2 import PORT_REG, ARM_MAGIC as AM, wait_reachable
    from .t_b10_more import arm_word, token, unarmed_owner
    from .t_mgmt import secret_of
    from .t_update import facts, image, newer, pkg, updating
    from .update import begin_payload
    from .emu_sensors import on_emulator
    if on_emulator(ctx):
        return t_a1_40_emu(ctx)
    s = secret_of(ctx)
    n = int(ctx.params.get("a1_40_runs", 40))
    both, neither, armed_n, begun_n = 0, 0, 0, 0
    for k in range(n):
        with Host(ctx.net) as h, Mgmt(ctx.net) as c:
            unarmed_owner(ctx, h)
            u_facts = None
            with updating(ctx, s, restart_at_end=False) as u:
                u_facts = facts(ctx, u)
            run, other, ver, lay = u_facts
            tok = token(h)
            ch = c.challenge()
            img = image(600, seed=400 + k)
            msg = build(CMD["UPDATE_BEGIN"], begin_payload(0, pkg(img, newer(ver), other)), c.next_id(), flags=1)
            msg += hmac.new(s, ch + msg, hashlib.sha256).digest()
            from .p2 import TX_ARM, PORT_REG as PR
            arm_pkt = None
            if k % 2:
                c.post(msg)
                ans = h.write([(TX_ARM, (tok or 0) ^ AM)], 0.2)
            else:
                import threading
                t = threading.Thread(target=lambda: c.post(msg))
                t.start()
                ans = h.write([(TX_ARM, (tok or 0) ^ AM)], 0.2)
                t.join()
            rep = c.listen(msg, 2.0)
            st = value(ans, TX_ARM_STATE)
            w = arm_word(st) if st is not None else None
            status = rep[0]["status"] if rep else None
            armed = w is not None and w[0] == 1
            begun = status == 0
            armed_n += armed
            begun_n += begun
            if armed and begun:
                both += 1
            if not armed and not begun:
                neither += 1
            if armed:
                h.write([(TX_ARM, 0)])
            if not begun:
                # the UPDATE_BEGIN went through this plain socket, which then holds the write session: end it, or the
                # next requests of other sockets get 35 for 60 s (A1.10)
                c.authed("END_WRITE_SESSION", s)
            h.running = False
            h.stop()
            if begun:
                with updating(ctx, s) as u2:  # UPDATE_ABORT, then the RESTART that ends the update state
                    u2.req("UPDATE_ABORT")
    ctx.eq(f"{n} races: never both the arm confirmed and UPDATE_BEGIN 0", both, 0)
    ctx.eq(f"{n} races: never neither (one of them wins each time)", neither, 0)
    ctx.notes.append(f"{n} races: the arm won {armed_n}, UPDATE_BEGIN won {begun_n}")
    if not (armed_n and begun_n):
        ctx.part(f"both outcomes of the race: here {'the arm' if armed_n else 'UPDATE_BEGIN'} won every time (the "
                 "model serves its sockets in a fixed order within a tick), so the other branch is not exercised")
    ctx.part(f"1000 repetitions: {n} run here (each won UPDATE_BEGIN needs a RESTART)")


INJECT_LEAD_US = 200_000  # T-A1-40 on the emulator: UPDATE_BEGIN placed this far ahead of its net.inject call
RACE_US = 1_000  # the row's "within 1 ms of each other"
RACE_OFFSETS_US = (-300, 300)  # the arm placed this much before or after UPDATE_BEGIN, alternating


def t_a1_40_emu(ctx: Ctx):
    """T-A1-40 on the emulator (emu-keys): each race placed by two net.inject calls on the radio's clock, UPDATE_BEGIN
    (its HMAC over a fresh challenge) to port 7251 from the management socket, then the arm write to port 1025 from
    the owner's socket aimed at UPDATE_BEGIN's placed time + RACE_OFFSETS_US; a race counts where the two placed times
    lie within RACE_US (else apart, a part). Judged over the placed races: never both, never neither. a1_40_runs
    repetitions (default 40; each won UPDATE_BEGIN needs a RESTART); the rest of 1000 a part."""
    from .mgmt import Mgmt
    from .p2 import PORT_REG, ARM_MAGIC as AM, TX_ARM, parse_regs, regs
    from .t_0142 import radio_us
    from .t_b10_more import EmuKept, arm_word, emu_limit, token, unarmed_owner
    from .t_mgmt import secret_of
    from .t_update import facts, image, newer, pkg, updating
    from .update import begin_payload
    for f in ("net.inject", "hw.observe"):
        ctx.need(f)
    emu_limit(ctx, "each race placed by net.inject on the radio's clock (two calls: UPDATE_BEGIN, then the arm aimed at "
                   f"its placed time {RACE_OFFSETS_US} us), judged only where the placed times lie within 1 ms; the "
                   "owner's session kept alive meanwhile")
    s = secret_of(ctx)
    n = int(ctx.params.get("a1_40_runs", 40))
    both = neither = armed_n = begun_n = 0
    unplaced = []
    for k in range(n):
        with Host(ctx.net) as h, Mgmt(ctx.net) as c:
            unarmed_owner(ctx, h)
            with updating(ctx, s, restart_at_end=False) as u:
                run, other, ver, lay = facts(ctx, u)
            tok = token(h)
            ch = c.challenge()
            img = image(600, seed=400 + k)
            msg = build(CMD["UPDATE_BEGIN"], begin_payload(0, pkg(img, newer(ver), other)), c.next_id(), flags=1)
            msg += hmac.new(s, ch + msg, hashlib.sha256).digest()
            ka = EmuKept(ctx, h).start()
            try:
                r1 = ctx.fixture("net.inject", host=0, from_port=c.port, to_port=7251, at_us=[INJECT_LEAD_US],
                                 payloads=[msg.hex()]) or {}
                t1 = (r1.get("t_us") or [None])[0]
                off = RACE_OFFSETS_US[k % 2]
                aim = max(1_000, (t1 or 0) - radio_us(ctx) + off)
                r2 = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_REG, at_us=[aim],
                                 payloads=[regs([(TX_ARM, (tok or 0) ^ AM)]).hex()]) or {}
                t2 = (r2.get("t_us") or [None])[0]
                radio_wait(ctx, (INJECT_LEAD_US + 300_000) / 1e6)
                got = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
                rep = c.listen(msg, 2.0)
            finally:
                ka.stop()
            st = next((v for a, v in reversed(got) if a == TX_ARM_STATE), None)
            w = arm_word(st) if st is not None else None
            status = rep[0]["status"] if rep else None
            armed, begun = w is not None and w[0] == 1, status == 0
            placed = None not in (t1, t2) and abs(t2 - t1) <= RACE_US
            if placed:
                armed_n += armed
                begun_n += begun
                both += armed and begun
                neither += not armed and not begun
            else:
                unplaced.append((k, t1, t2))
            if armed:
                h.write([(TX_ARM, 0)])
            if not begun:
                c.authed("END_WRITE_SESSION", s)
            h.running = False
            h.stop()
            if begun:
                with updating(ctx, s) as u2:  # UPDATE_ABORT, then the RESTART that ends the update state
                    u2.req("UPDATE_ABORT")
    m = n - len(unplaced)
    ctx.eq(f"{m} races placed within 1 ms (net.inject): never both the arm confirmed and UPDATE_BEGIN 0", both, 0)
    ctx.eq(f"{m} races placed within 1 ms: never neither (one of them wins each time)", neither, 0)
    ctx.notes.append(f"{m} placed races: the arm won {armed_n}, UPDATE_BEGIN won {begun_n}")
    if unplaced:
        ctx.part(f"{len(unplaced)} of {n} races not placed within 1 ms (net.inject's placed times, the first "
                 f"(k, UPDATE_BEGIN, arm): {unplaced[:3]}): not judged")
        ctx.no_pass = True
    if m and not (armed_n and begun_n):
        ctx.part(f"both outcomes of the race: here {'the arm' if armed_n else 'UPDATE_BEGIN'} won every placed race, so "
                 "the other branch is not exercised")
    ctx.part(f"1000 repetitions: {n} run here (each won UPDATE_BEGIN needs a RESTART)")


@test("T-B5-04")
def t_b5_04(ctx: Ctx):
    """Takeover while armed and keyed unkeys, drops the arm with TAKEOVER, sends a last TX_ARM_STATE to the old owner,
    and serves the new host unarmed. The new host: another bench socket (another port)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys; judged by the registers and pushes, no RF measured")
    with Host(ctx.net) as a:
        o = keyed_owner(ctx, a)
        try:
            queued_pushes(a)
            with Host(ctx.net) as b:
                b.start(pa=True)
                got_b = sum((parse_regs(d) for _, d, _ in b.recv(0.3, PORT_REG)), [])
                pushes_a = queued_pushes(a)
                last = [v for adr, v in pushes_a if adr == TX_ARM_STATE]
                ctx.check("the old owner gets a last TX_ARM_STATE: disarmed, drop reason TAKEOVER (4)",
                          bool(last) and last[-1] & 0xF == 0 and last[-1] >> 16 & 0xFF == 4, f"{last}")
                ts = [v for adr, v in pushes_a if adr == TX_STATE]
                ctx.check("and the unkey before it (a TX_STATE push showing unkeyed)", any(v & 1 == 0 for v in ts), f"{ts}")
                st = read(b, TX_ARM_STATE)
                ctx.eq("the new host is served unarmed", None if st is None else st & 0xF, 0)
                ts_b = read(b, TX_STATE)
                ctx.eq("and not keyed", None if ts_b is None else ts_b & 1, 0)
                b.stop()
        finally:
            a.running = False
            a.stop()


@test("T-A2-14", whole=True)
def t_a2_14(ctx: Ctx):
    """Host A sets PA enable, CW select, break-in, hang delay 500 ms, RF delay 20 ms, keyer speed 20 wpm and EER; host
    B takes over with a High Priority packet only: TX_STATE bit 4 shows PA disabled, KEY keys nothing, CWX forms no
    element, no EER refusal stands, and DUC rate and bits read 192 and 24; the same holds after A clears run and starts
    again with a run bit only (A3.6a). The new host: another bench socket. "DUC rate and bits read 192 and 24": no
    STREAM_STATUS DUC0 refusal (3, 4 or 12) stands."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys; judged by the registers and pushes, no RF measured")
    from .p2 import PORT_DISC, PORT_DUC, PORT_HP, general, high_priority
    from .t_atu import F_TX
    from .t_b10_more import duc0_status
    from .t_cw import BREAK_IN
    def a_settings(h):
        h.send(PORT_DISC, general(pa=True))
        b = bytearray(duc_specific(eer=True, cw=0x02 | BREAK_IN, speed=20, weight=50, hang=500))
        b[13] = 20
        h.send(PORT_DUC, bytes(b))
        h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))
        h.running = True
        h.recv(0.2)

    def judge(label, h):
        ts = read(h, TX_STATE)
        ctx.eq(f"{label}: TX_STATE bit 4 (PA disabled by the host)", None if ts is None else ts >> 4 & 1, 1)
        d = duc0_status(h)
        ctx.check(f"{label}: no EER, rate or bits refusal stands (STREAM_STATUS DUC0 reason not 12, 3 or 4)",
                  d is not None and d[1] not in (3, 4, 12), f"{d}")
        for _ in range(5):
            h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX, cwx=CWX | DOT))
            radio_pause(0.02)  # host and radio time (the host-clock audit, 2 Dec)
        h.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))
        h.recv(0.1)
        ts = read(h, TX_STATE)
        ctx.eq(f"{label}: CWX forms no element (not keyed)", None if ts is None else ts & 1, 0)

    from .p2 import duc_specific
    from .t_cw import CWX, DOT
    with Host(ctx.net) as a:
        a_settings(a)
        with Host(ctx.net) as b:
            b.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))  # a High Priority packet only
            b.running = True
            b.recv(0.2)
            judge("host B after its takeover", b)
            b.stop()
        a.running = False
    with Host(ctx.net) as a:
        a_settings(a)
        a.send(PORT_HP, high_priority(run=False, duc0_hz=F_TX))
        a.recv(0.1)
        a.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))  # run again with a run bit only
        a.running = True
        a.recv(0.2)
        judge("host A after run cleared and set again", a)
        a.stop()
    ctx.part("KEY keys nothing: the KEY pin (hw.input)")


# ---- batch 3: discovery, PA enable, inhibit and limits (T-B3-09, -27, -28, T-B7-05, T-B8-12, -16, -20) -----------
T3_MC, T3_LIFT_MC, T4_MC = 72_000, 60_000, 85_000  # around the model's simulated T3 70 degC (5 degC hysteresis), T4 80


@test("T-B3-09", whole=True)
def t_b3_09(ctx: Ctx):
    """Bytes 5-10 equal the unit's link MAC address and are stable across power cycles (B3.6). The link MAC is the
    source MAC of the radio's own frames (spec 7c8cb34's relabel: B, not radio-only; P-NET-2, uniqueness per unit, is
    not this test's): the endpoint's radio.mac where given, else the source address of the radio's frames in eth.log
    (MACRAW frames, emulator) over the power cycle; with neither, that comparison is a part."""
    from .p2 import wait_reachable
    ctx.need("power.cycle")
    with Host(ctx.net) as h:
        r = h.discover()
    if not ctx.check("a discovery reply", bool(r), "none"):
        return
    mac0 = r[0][5:11]
    eth = "eth.log" in ctx.endpoint.get("fixtures", [])
    if eth:
        from .t_linklocal import eth_start
        eth_start(ctx)
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle", 40)
    with Host(ctx.net) as h:
        r = h.discover()
    mac1 = r[0][5:11] if r else None
    ctx.eq("bytes 5-10 the same after a power cycle", mac1.hex() if mac1 else None, mac0.hex())
    want = (ctx.endpoint.get("radio") or {}).get("mac")
    if want:
        ctx.eq("bytes 5-10 the unit's link MAC address (the endpoint's radio.mac)", mac0.hex(":"), want.lower())
        return
    if eth:
        from .t_linklocal import eth_read
        srcs = sorted({str(e.get("src", "")).lower() for e in eth_read(ctx) if e.get("dir") == "from_radio" and e.get("src")})
        if srcs:
            ctx.eq("bytes 5-10 the source MAC of the radio's own frames (eth.log)", srcs, [mac0.hex(":")])
            return
        ctx.part("the link MAC: no frame of the radio's in eth.log over the power cycle (MACRAW frames come with "
                 "link-local), and the endpoint gives no radio.mac")
        return
    ctx.part("the unit's link MAC address: the endpoint gives no radio.mac and no eth.log")


@test("T-B3-27")
def t_b3_27(ctx: Ctx):
    """A discovery from the owner while armed drops the arm with REDISCOVERY."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys; judged by the registers and pushes, no RF measured")
    from .t_b10_more import armed_owner
    with Host(ctx.net) as h:
        armed_owner(ctx, h)
        try:
            queued_pushes(h)
            r = h.discover(0.3)
            st = read(h, TX_ARM_STATE)
            ctx.check("the owner's discovery answered", bool(r), "no reply")
            ctx.eq("the arm dropped with REDISCOVERY (12)", None if st is None else (st & 0xF, st >> 16 & 0xFF), (0, 12))
        finally:
            h.running = False
            h.stop()


@test("T-B3-28")
def t_b3_28(ctx: Ctx):
    """A discovery from the owner's IP on another port while armed is answered with 0x03 and does not drop the arm or
    move the streams."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys; judged by the registers and pushes, no RF measured")
    from .p2 import PORT_DDC
    from .t_b10_more import armed_owner
    with Host(ctx.net) as h:
        armed_owner(ctx, h)
        try:
            st0 = read(h, TX_ARM_STATE)
            n0 = len(h.recv(0.2, PORT_DDC))
            with Host(ctx.net) as other:
                r = other.discover(0.3)
            ctx.eq("a discovery from another port: answered with 0x03 (busy)", r[0][4] if r else None, 0x03)
            ctx.eq("the arm kept (TX_ARM_STATE unchanged)", read(h, TX_ARM_STATE), st0)
            n1 = len(h.recv(0.2, PORT_DDC))
            ctx.check("the streams go on to the owner (DDC0 packets before and after)", n0 > 0 and n1 > 0,
                      f"{n0} and {n1} packets in 0.2 s")
        finally:
            h.running = False
            h.stop()


@test("T-B7-05")
def t_b7_05(ctx: Ctx):
    """General byte 58 bit [0] = 0 keeps a TX request from keying and sets TX_STATE bit 4."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys; judged by the registers and pushes, no RF measured")
    from .p2 import PORT_DISC, general
    from .t_b10_more import armed_owner
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        try:
            h.send(PORT_DISC, general(pa=False))
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.15)
            ts = read(h, TX_STATE)
            ctx.eq("PA enable 0: a PTT request does not key, TX_STATE bit 4", None if ts is None else (ts & 1, ts >> 4 & 1),
                   (0, 1))
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B8-12", own_boot=True)
def t_b8_12(ctx: Ctx):
    """With an inhibit active while armed, TX_ARM_STATE shows state 2 without a new generation and returns to 1 when it
    lifts; while disarmed an arm is rejected with INHIBITED. The inhibit: the PA temperature above T3 (the model's
    simulated 70 degC), lifted below T3 minus its hysteresis."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the PA temperature as a raw word through tb's simulated set, filtered by the image (P-SEN-4): above T4 at T4 + 10 degC held until FAULT_CODE reads PA_OVERTEMP, cooled held 5 time constants; a missing sensor (class 2) not producible here (a part)")
    ctx.need("sensor.set")
    from .t_b10_more import arm, arm_word, armed_owner, token
    from .t_m3_faults import leave, sensors, wait_radio
    try:
        with Host(ctx.net) as h:
            o = armed_owner(ctx, h)
            try:
                g0 = arm_word(read(h, TX_ARM_STATE))
                from .t_m3_faults import on_emulator, temp_settle
                emu = on_emulator(ctx)

                def step(mc, until):  # the model: at once (0.3 s, as before); the emulator: the filter (P-SEN-4)
                    if emu:
                        temp_settle(ctx, o, mc, until=until)
                    else:
                        sensors(ctx, pa_temp_mc=mc)
                        o.idle(0.3)
                step(T3_MC, lambda: (arm_word(read(h, TX_ARM_STATE)) or (None,))[0] == 2)
                g1 = arm_word(read(h, TX_ARM_STATE))
                ctx.eq("an inhibit while armed: state 2, the same generation", None if g1 is None else (g1[0], g1[2]),
                       (2, g0[2] if g0 else None))
                step(T3_LIFT_MC, lambda: (arm_word(read(h, TX_ARM_STATE)) or (None,))[0] == 1)
                g2 = arm_word(read(h, TX_ARM_STATE))
                ctx.eq("it lifts: back to state 1, the same generation", None if g2 is None else (g2[0], g2[2]),
                       (1, g0[2] if g0 else None))
                arm(h, 0)
                from .t_proposed import PA_TEMP_ID, bit, regs
                step(T3_MC, lambda: bit(regs(o)["inhibit"], PA_TEMP_ID) == 1)
                w = arm_word(arm(h, (token(h) or 0) ^ ARM_MAGIC))
                ctx.eq("disarmed, the inhibit active: an arm rejected with INHIBITED (5)", None if w is None else w[:2],
                       (0, 5))
            finally:
                h.stop()
    finally:
        leave(ctx)


@test("T-B8-20")
def t_b8_20(ctx: Ctx):
    """Writing 0 to LIMIT_FWD_POWER after 10 000 mW returns the answer with the limit in force at the persistent value
    (of the band of DUC0's frequency when it lies in a TX range, else the loosest band's; 0118), and RF is not stopped
    (B8.6)."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the arm and key on emu-keys, judged by TX_STATE, TX_ARM_STATE, STREAM_STATUS, the GET_STATS counters and rf.log (SEND from hw.trace); the DUC FIFO counts (duc.fifo) the reference model's; no RF measured")
    from .p2 import LIMIT_FWD_POWER
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        try:
            ctx.eq("LIMIT_FWD_POWER 10 000 mW: the answer", value(h.write([(LIMIT_FWD_POWER, 10_000)]), LIMIT_FWD_POWER),
                   10_000)
            o.idle(0.1)
            ans = value(h.write([(LIMIT_FWD_POWER, 0)]), LIMIT_FWD_POWER)
            # 0118 point 3: the persistent value of DUC0's band (GET_CONFIG tag 8), else the loosest band's
            from .t_a3_emu import fwd_persistent
            duc = o.hp.get("duc0_hz", 14.2e6) if isinstance(getattr(o, "hp", None), dict) else 14.2e6
            per = fwd_persistent(ctx, duc)
            want = 100_000 if per is None else (per[1] if per[1] is not None else per[0])
            if per is None:
                ctx.notes.append("GET_CONFIG gave no band limits: the built-in 100 W taken as the persistent value")
            ctx.eq(f"0 written: the answer is the limit in force, the persistent value of DUC0's band ({duc / 1e6:g} MHz; "
                   "0118)", ans, want)
            o.idle(0.1)
            ts = read(h, TX_STATE)
            ctx.eq("RF not stopped: still keyed", None if ts is None else ts & 1, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


# ---- batch 4: DDC0 and telemetry (T-B6-09, -11, -12, -17, -28, T-B9-03, -05) -------------------------------------
RATE_BITS = {48: 0, 96: 1, 192: 2, 384: 3}  # record 0x10: the DDC0 rates offered


def s24(b: bytes, o: int) -> int:
    v = b[o] << 16 | b[o + 1] << 8 | b[o + 2]
    return v - (1 << 24) if v & 0x800000 else v


def ddc_iq(packets: list[bytes]) -> list[tuple[int, int]]:
    """The samples of DDC0 packets (Table B6-1): 238 x (I, Q), 24-bit two's complement, MSB first, from byte 16."""
    out = []
    for d in packets:
        n = int.from_bytes(d[14:16], "big") if len(d) >= 16 else 0
        for k in range(min(n, (len(d) - 16) // 6)):
            o = 16 + 6 * k
            out.append((s24(d, o), s24(d, o + 3)))
    return out


def dft_db(iq, rate_hz: float, f_hz: float) -> float:
    """The level (dB, arbitrary reference) of the complex signal I + jQ at f_hz (a single DFT bin, Goertzel-like)."""
    import cmath
    import math
    w = -2j * math.pi * f_hz / rate_hz
    acc = sum(complex(i, q) * cmath.exp(w * n) for n, (i, q) in enumerate(iq))
    return 20 * math.log10(abs(acc) / max(len(iq), 1) + 1e-12)


def ddc_session(ctx, h, rate: int, hz: float = 7.1e6):
    from .p2 import PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, ddc_specific, duc_specific, general, high_priority
    h.send(PORT_DISC, general())
    h.send(PORT_DDC, ddc_specific(rate, True))
    h.send(PORT_DUC, duc_specific())
    h.send(PORT_HP, high_priority(run=True, ddc0_hz=hz))
    h.running = True
    h.hp_kw = dict(ddc0_hz=hz)


def alive(h, secs: float, port: int | None = None, stamps=None):
    """recv() with a keepalive every 100 ms in the host's own High Priority state (Host.recv_alive sends the default
    state, DDC0 at 7.1 MHz, which would retune DDC0). stamps (a KeepaliveStamps): each keepalive's time noted."""
    got, e = [], Elapsed(secs)  # host and radio time (the host-clock audit, 2 Dec)
    while e.more():
        h.keepalive(**getattr(h, "hp_kw", {}))
        if stamps is not None:
            stamps.note()
        got += h.recv(min(0.1, e.left()), port)
    return got


WATCHDOG_MIN_S = 1.0  # B5.6: the radio MUST NOT go to standby while the owner's last C&C packet is under 1000 ms old


class KeepaliveStamps:
    """T-B6-09: the host time and the radio time (clock, the test's RadioClock) of each keepalive the bench sent, so a
    stream that stopped can be told apart from a bench pause (emu's rA on 660a2a4e-kd under rgate load: 'stopped after
    155 of 403 packets'): a gap of WATCHDOG_MIN_S or more of radio time between two keepalives, before the last DDC0
    packet came, may have let B5.6's watchdog end RUN, which is the bench's doing."""

    def __init__(self, clock):
        self.clock, self.at = clock, []

    def note(self):
        self.at.append((time.monotonic(), self.clock()))

    def gap_before(self, host_t: float | None) -> tuple[float, float | None]:
        """The longest radio-time gap between two keepalives whose first was sent before host_t (the last DDC0
        packet's receipt; None: all), and the radio time it began."""
        g, at = 0.0, None
        for (h0, r0), (_, r1) in zip(self.at, self.at[1:]):
            if host_t is not None and h0 > host_t:
                break
            if r1 - r0 > g:
                g, at = r1 - r0, r0
        return g, at


def bench_paused(ctx, stamps, last_host_t, name: str) -> bool:
    """A short span with no sign the radio kept streaming: where the bench left WATCHDOG_MIN_S or more of radio time
    between two keepalives before the stream's last packet, a bench part (the stop may be B5.6's watchdog, caused by
    the bench), no pass; True then. Else False: the stop is judged as the radio's."""
    if stamps is None:
        return False
    g, at = stamps.gap_before(last_host_t)
    if g < WATCHDOG_MIN_S:
        return False
    ctx.part(f"{name}: the bench sent no C&C packet for {g:.2f} s of radio time (from {at:.2f} s; host load), so B5.6's "
             "watchdog may have ended RUN: the stop is the bench's, not judged")
    ctx.no_pass = True
    return True


def offered_rates(ctx, h, rec=None) -> list[int]:
    """The offered DDC0 rates from the record (rec where read already: one CAP_REQUEST, B4.4's once a second per
    source for a non-owner)."""
    from .p2 import need_record
    rec = rec if rec is not None else need_record(ctx, h)
    if not rec[0x0C] & 1:
        from .p2 import PENDING_RX
        raise Skip(PENDING_RX)
    return [r for r, b in RATE_BITS.items() if rec.get(0x10, 0) >> b & 1]


def seq_gaps(packets: list[bytes]) -> list[tuple[int, int]]:
    seqs = [int.from_bytes(d[:4], "big") for d in packets]
    return [(a, b) for a, b in zip(seqs, seqs[1:]) if (b - a) & 0xFFFFFFFF != 1]


TAIL_S = 2.0  # T-B6-09: radio time after a window for the DDC0 packets of its span still on the way (openg7250, 25 Dec)
LAGGED = "DDC0 delivery lagged; not judged"


def seq_of(d: bytes) -> int:
    return int.from_bytes(d[:4], "big")


def seq_span(packets: list[bytes]) -> int:
    """The sequence numbers from the first packet to the last, both counted (0 for none)."""
    return ((seq_of(packets[-1]) - seq_of(packets[0])) & 0xFFFFFFFF) + 1 if packets else 0


def span_reached(packets: list[bytes], n: int, by_span: bool) -> bool:
    """T-B6-09's span is in: n packets received (48, 96, keyed: judged without loss), or n sequence numbers spanned
    (192 and 384: judged by the marks, a skip lawful when marked)."""
    return (seq_span(packets) if by_span else len(packets)) >= n


def lag_sign(tail_ddc0: int, status: int | None) -> bool:
    """A sign the radio kept streaming after a short span (gate 331 F1): a DDC0 packet received in the tail and
    STREAM_STATUS DDC0 still 0x80 (running, reason 0) after it. Only then is a short span a bench lag."""
    return tail_ddc0 > 0 and status == DDC0_RUNNING


def judge_span(packets: list[bytes], n: int, sign: bool = False, excused=frozenset()) -> tuple[str, str]:
    """T-B6-09 "without loss" on n consecutive sequence numbers from the first packet judged (openg7250's go, 25 Dec):
    ("fail", ...) on no packet at all, or a sequence gap among them; short of n with no gap ("lag", ...) only with a
    sign the radio kept streaming (lag_sign: the packets still on the way, no verdict on the image), else a fail (a
    stall and a bench lag told apart, gate 331 F1); else ("ok", ...). `excused`: the (before, after) sequence-number
    pairs of planned pauses (flash_gaps: store flash work while unkeyed), no loss; named in the detail."""
    first = packets[:n]
    if not first:
        return "fail", f"no DDC0 packet in the window and the tail ({n} due)"
    all_gaps = seq_gaps(first)
    gaps = [g for g in all_gaps if g not in excused]
    planned = len(all_gaps) - len(gaps)
    if gaps:
        return "fail", f"{len(first)} packets of {n}, gaps {gaps[:3]}" + (
            f" ({planned} planned pauses besides, not counted)" if planned else "")
    if len(first) < n:
        if sign:
            return "lag", f"{len(first)} of {n} consecutive packets by the tail's end, no gap; still streaming"
        return "fail", (f"{len(first)} of {n} consecutive packets by the tail's end, no gap, and no sign the radio "
                        "kept streaming (no DDC0 packet in the tail with STREAM_STATUS DDC0 0x80 after it)")
    if planned:
        return "ok", (f"{n} packets from {seq_of(first[0])}, no gap but {planned} planned pauses (store flash work "
                      "while unkeyed), not counted as loss")
    return "ok", f"{n} consecutive packets from {seq_of(first[0])}, no gap"


def tail_until(h, packets: list[bytes], n: int, by_span: bool, keep, limit_s: float = TAIL_S) -> list:
    """After a window: receive on (keep() sends the session's keepalive) until the span is in, up to limit_s of radio
    time (Elapsed: host and radio time); the extra (port, data, t) received, every port, in order."""
    from .p2 import PORT_DDC0
    extra, ddc0 = [], list(packets)
    e = Elapsed(limit_s)
    while not span_reached(ddc0, n, by_span) and e.more():
        keep()
        got = h.recv(min(0.05, e.left()))
        extra += got
        ddc0 += [d for p_, d, _ in got if p_ == PORT_DDC0]
    return extra


LEAD_FEED_S = 0.5  # T-B6-09's keyed case: the DUC feed runs this long before the key (the FIFO about 25 ms ahead)
LEAD_MIN_DEPTH = 960  # 5 ms at 192 ksps: the host's I&Q at least this far ahead while keyed (0148)


def keyed_lead(ctx, depth: list[int], rate: int) -> None:
    """T-B6-09's keyed case under 0148: the host's I&Q at least 5 ms ahead while keyed, judged as the image's DUC
    depth (status bytes 35-36) at or above 960 samples in every status packet read; where the image reports no
    depth, information."""
    if not depth:
        ctx.check(f"information (not judged): {rate} ksps keyed, the DUC depth (status bytes 35-36)", True,
                  "not reported (status packets of 36 bytes or fewer)")
        return
    ctx.check(f"{rate} ksps keyed: the host's I&Q at least 5 ms ahead, the DUC depth at or above {LEAD_MIN_DEPTH} "
              "samples in every status packet (bytes 35-36; 0148)", min(depth) >= LEAD_MIN_DEPTH,
              f"{len(depth)} packets, {min(depth)} to {max(depth)} samples")


LOSS_FREE_MAX = 96  # 0149 (a1): at the 64 MHz core clock 48 and 96 ksps run without loss; 192 loses, marked and counted
LOSS_SHARE = 0.18  # spec 3a50cb83, 3586205e: lost sample blocks over those due, at most 18 % on the emulator builds from
# fw/v2-m1 eec20e76 on (120 % of DL1's budget at the 10 % DRDY tolerance: 1 - 500/600.6 = 16.7 %, with margin); on the
# radio none until HIS 90 F4-Q1
MARK_BEFORE_S, MARK_AFTER_S = 0.06, 0.11  # a skip's byte 30 bit 0 in a status packet this near it (one each 50 ms)


def stats_delta(s0: dict | None, s1: dict | None) -> str:
    """rx_lost and rx_late risen between two GET_STATS (fw-m4, count of dedd9601: T-B6-09's loss at 96 told apart)."""
    if not s0 or not s1:
        return "GET_STATS not read"
    return ", ".join(f"{k} +{s1[k] - s0[k]}" if k in s0 and k in s1 else f"{k} not listed" for k in ("rx_lost", "rx_late"))


def stats_of(ctx) -> dict | None:
    from .t_0142 import stats_now
    return stats_now(ctx)


def seq_skips(ddc: list[tuple[float, int]]) -> list[tuple[float, int]]:
    """(t of the packet after the gap, packets skipped) of each step other than 1 in (t, sequence number) pairs."""
    return [(t, ((b - a) & 0xFFFFFFFF) - 1) for (_, a), (t, b) in zip(ddc, ddc[1:]) if (b - a) & 0xFFFFFFFF != 1]


def judge_marks(skips: list[tuple[float, int]], received: int, status: list[tuple[float, int]], s0, s1,
                want: float | None = None, share: float | None = None,
                counted: list[tuple[float, int]] | None = None,
                edge: list[tuple[float, int]] | None = None, widths=None,
                session_end: tuple[str, str] | None = None) -> list[tuple[str, bool | None, str]]:
    """The marks of 0149 (a1) (T-B6-09; T-B10-55 to -57 by spec 3a50cb83): every skip with byte 30 bit 0 in a status
    packet near it; with skips rx_lost risen by exactly the packets skipped (spec db509927; 617728e1: every loss in rx_lost,
    rx_late only for a late service, a send-side loss rx_lost alone, so rx_late is information, not judged); with none
    neither counter risen; where `share` is given, the loss within it of the packets due (the emulator builds: 18 %; on the
    radio a bound after HIS 90 F4-Q1, until then the marks alone). `counted`: the skips GET_STATS s0 to s1 can see
    (default all); `edge`: skips at a GET_STATS bracket's edge (t_0142.counted_skips), counted on either side, shown
    and not judged; `widths`: each GET_STATS bracket's width in DDC0 packets, printed with the result (gate 295 N1);
    the bit and the share are judged over every skip. session_end (spec e8b0eaed, eab90671; B11.7; gate 479 N1):
    (mode, source) from session_tail: the skips with no status packet after them in the list are counted (rx_lost,
    the share) and set apart from the bit's rule: mode 'apart' (the list holds the session's last status packet:
    net.log on the emulator, the model's own list) as information ('no status before the session end'); mode 'part'
    (neither complete: the list ends at the bench's last read) as a part, ok None in the result; the source named.
    None: every skip keeps the rule."""
    from .t_0142 import delta
    lost = sum(n for _, n in skips)
    counted = skips if counted is None else counted
    c_lost = sum(n for _, n in counted)
    marked = [t for t, b in status if b & 1]
    last_st = max((t for t, _ in status), default=None)
    tail = [(t, n) for t, n in skips if session_end is not None and last_st is not None and t > last_st]
    bare = [round(t, 3) for t, n in skips if (t, n) not in tail
            and not any(t - MARK_BEFORE_S <= m <= t + MARK_AFTER_S for m in marked)]
    dl, dt = delta(s0, s1, "rx_lost"), delta(s0, s1, "rx_late")
    out = [("every sequence skip with byte 30 bit 0 in a status packet near it (B11.7)", not bare,
            f"{len(skips) - len(tail)} skips judged ({lost} packets in all), {len(bare)} without the bit, first at "
            f"{bare[:3]} s" + (f"; {len(tail)} after the session's last status packet set apart" if tail else ""))]
    if tail:
        mode, src = session_end
        d = (f"{len(tail)} skips ({sum(n for _, n in tail)} packets) at {[round(t, 3) for t, _ in tail[:3]]} s; the "
             f"last status packet in the list at {round(last_st, 3)} s; source: {src}")
        if mode == "apart":
            out.append(("information (not judged): skips after the session's last status packet, counted and not "
                        "marked (B11.7, spec e8b0eaed: no status before the session end)", True, d))
        else:
            out.append(("skips after the bench's last status packet read, before the session's stop: their mark not "
                        "seen (gate 479 N1)", None, d))
    if counted or edge:
        sums = {0}  # spec db509927: an edge skip counts in either window, so any subset of them may be in this one
        for _, n in edge or []:
            sums |= {x + n for x in sums}
        out.append(("the skips counted: rx_lost by exactly the packets skipped (Table M-6; B11.7; spec db509927)",
                    dl is not None and dl - c_lost in sums,
                    f"rx_lost +{dl}, {c_lost} packets skipped between the two GET_STATS answers"
                    + (f" (and {sum(n for _, n in edge)} in {len(edge)} skips at their edges, either side)" if edge else "")
                    + (f"; the brackets {' and '.join(str(w) for w in widths)} packets wide" if widths else "")
                    + f"; rx_late +{dt} (a late service's share, not judged: spec 617728e1)"))
    else:
        out.append(("no counter rise without a skip (rx_lost and rx_late unchanged)", dl == 0 and dt == 0,
                    f"rx_lost +{dl}, rx_late +{dt}, no skip"))
    if share is not None:
        n = received + lost
        out.append((f"the loss within {share:.0%} of the packets (0149: the share A3.10's budget leaves at 64 MHz)",
                    n > 0 and lost / n <= share and received >= 0.9 * (want or 0) * (1 - share),
                    f"{lost} of {n} lost ({lost / n if n else 0:.1%}), {received} received, about {want or 0:.0f} due"))
    return out


def session_tail(ctx, host_port: int, heads: list[bytes]) -> tuple[str, str]:
    """Gate 479 N1: whether the bench's status list holds its session's last status packet, read after the stop.
    The model: its own list is complete ('apart'). The emulator with net.log: the received status packets matched to
    net.log's sends by their heads (t_a2.sends_in_order); none sent to host_port after the last received: 'apart';
    some: 'part' (their count and the first's time named). Neither: 'part' (the list ends at the bench's last read)."""
    from .core import is_model
    if is_model(ctx.endpoint):
        return "apart", "the model's own status list (complete)"
    if "net.log" not in ctx.endpoint.get("fixtures", []) or not heads:
        return "part", "no net.log: the session's last status packet unknown, the list ends at the bench's last read"
    from .t_a2 import netlog_read, sends_in_order
    from .p2 import PORT_DDC
    entries = netlog_read(ctx)
    sent = [t for t in sends_in_order(entries, PORT_DDC, host_port, heads) if t is not None]
    if not sent:
        return "part", "net.log: the status packets received not found in it"
    last = max(sent)
    later = sorted(e["t_us"] for e in entries if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_DDC
                   and str(e.get("peer", "")).endswith(f":{host_port}") and e["t_us"] > last)
    if not later:
        return "apart", f"net.log: the last status packet sent to port {host_port} ({last} us) is the last received"
    return "part", (f"net.log: {len(later)} status packets sent to port {host_port} after the last received ({last} "
                    f"us), from {later[0]} us, not in the bench's list")


def emit_marks(ctx, label, results, suffix: str = "") -> None:
    """judge_marks' results to the context: ok None a part (no pass), else a check named label + name + suffix."""
    for name, ok, d in results:
        if ok is None:
            ctx.part(f"{label}{name}{suffix}: {d}")
            ctx.no_pass = True
        else:
            ctx.check(f"{label}{name}{suffix}", ok, d)


def marked_loss(ddc: list[tuple[float, int]], status: list[tuple[float, int]], s0, s1, want: float,
                share: float | None, brackets=None, session_end=None,
                excused=frozenset()) -> list[tuple[str, bool | None, str]]:
    """T-B6-09 at 192 ksps (0149 (a1); B11.7; Table M-6): judged by the marks, not "without loss", over one stream of
    DDC0 packets (judge_marks). `brackets`: the two GET_STATS answers' (i0, i1) in ddc (t_0142.bracketed_stats): the
    counters judged over the skips between them (fw-m4, 25 Dec), not over all. session_end: session_tail's reading
    (spec e8b0eaed; gate 479 N1). `excused`: the (before, after) sequence-number pairs of planned pauses (flash_gaps:
    store flash work while unkeyed): left out of the bit's rule, rx_lost's count and the share, as a retune's pause."""
    skips = planned_out(ddc, excused)
    if brackets is None or len(brackets) < 2:
        return judge_marks(skips, len(ddc), status, s0, s1, want, share, session_end=session_end)
    from .t_0142 import counted_skips
    inside, edge = counted_skips(ddc, brackets[0], brackets[-1], pause_indices(ddc, excused))
    return judge_marks(skips, len(ddc), status, s0, s1, want, share, inside, edge,
                       [b - a for a, b in (brackets[0], brackets[-1])], session_end=session_end)


def pause_indices(ddc: list[tuple[float, int]], excused) -> set[int]:
    """The indices in ddc of the packet after each excused gap (its (before, after) sequence numbers in excused)."""
    return {k for k in range(1, len(ddc)) if (ddc[k - 1][1], ddc[k][1]) in excused}


def planned_out(ddc: list[tuple[float, int]], excused) -> list[tuple[float, int]]:
    """seq_skips of ddc without the excused gaps (planned pauses)."""
    ks = pause_indices(ddc, excused)
    return [(ddc[k][0], ((ddc[k][1] - ddc[k - 1][1]) & 0xFFFFFFFF) - 1) for k in range(1, len(ddc))
            if (ddc[k][1] - ddc[k - 1][1]) & 0xFFFFFFFF != 1 and k not in ks]


# T-B6-09, gate 3 (openg7250, 30 Dec): a DDC0 gap that coincides with store flash work (an erase or a program of the
# store sectors in flash.log; B2.3 "Flash work") while the radio is unkeyed (A3.6b) is a planned pause, as emu-ddc0's
# labels for a rate change or a retune: labelled with its span, not counted as loss or late. The same gap while keyed
# (or armed: B2.3, flash work MUST NOT start while armed or keyed) is named, not excused.
STORE_SECTORS = (6, 7)  # the store (0061)
PROGRAM_LEAD_US = 1_000  # a program entry's t_us is the end of its first word (emu ed82657c): its start this before
# gate 558 F1: a gap is excused only if no longer than the overlapping work's span plus this, the drain after the work
# (b609q: a 1.5 s stretch against a 1.1 s erase, 0.4 s over); a longer gap is loss, both spans named
FLASH_DRAIN_US = 500_000


def store_entries(entries: list[dict]):
    """(entry, op name, sector) of each erase or program (run or word) of a store sector with a t_us."""
    from .flash import sector_of
    from .t_flash import WORD, is_word
    for e in entries:
        op = e.get("op")
        if (op not in ("erase", "program") and not is_word(e)) or e.get("t_us") is None:
            continue
        sec = e.get("sector")
        if sec is None and e.get("address") is not None:
            a = e["address"]
            sec = sector_of(int(a, 0) if isinstance(a, str) else int(a))
        if sec in STORE_SECTORS:
            yield e, WORD if is_word(e) else op, sec


def store_work(entries: list[dict]) -> list[tuple[int, int, str]]:
    """(start us, end us, label) of each erase or program of a store sector in flash.log entries (emulated time): an
    erase from t_us to t_end_us; a program run or word from PROGRAM_LEAD_US before t_us to t_last_us (or t_end_us)."""
    out = []
    for e, op, sec in store_entries(entries):
        t0 = int(e["t_us"])
        t1 = max(int(e.get(k) or t0) for k in ("t_us", "t_end_us", "t_last_us"))
        if op != "erase":
            t0 -= PROGRAM_LEAD_US
        out.append((t0, t1, f"{op} sector {sec} {t0}..{t1} us"))
    return out


def store_starts(entries: list[dict]) -> list[tuple[int, int, str]]:
    """(earliest, latest start us, label) of each store erase or program: an erase starts at its t_us (exact); a
    program somewhere in [t_us - PROGRAM_LEAD_US, t_us] (its t_us the end of its first word, emu ed82657c)."""
    out = []
    for e, op, sec in store_entries(entries):
        t = int(e["t_us"])
        lo = t if op == "erase" else t - PROGRAM_LEAD_US
        out.append((lo, t, f"{op} sector {sec} from {t} us" if op == "erase" else
                    f"{op} sector {sec}, start in {lo}..{t} us"))
    return out


def flash_gaps(packets: list[bytes], send_us: list[int | None], work: list[tuple[int, int, str]],
               unkeyed: bool) -> dict:
    """The DDC0 gaps (consecutive packets whose sequence numbers step by more than 1) against store flash work: a gap's
    span from the radio's send of the packet before it to the send of the one after (send_us, net.log, emulated us); a
    gap coincides with work whose span overlaps it. {"planned": [(pair, skipped, t0, t1, labels)]} where unkeyed (the
    pairs excused), "keyed" the same where not (named, not excused), "long": a coinciding gap longer than the work's span
    (first start to last end of the work it overlaps) plus FLASH_DRAIN_US (gate 558 F1: named with both spans,
    counted as loss), "unplaced": gaps with a send time unknown while there is store work (counted as loss)."""
    out = {"planned": [], "keyed": [], "long": [], "unplaced": []}
    if not work:
        return out
    for k in range(1, len(packets)):
        a, b = seq_of(packets[k - 1]), seq_of(packets[k])
        n = ((b - a) & 0xFFFFFFFF) - 1
        if n <= 0 or n >= 1 << 31:
            continue
        t0, t1 = (send_us[k - 1], send_us[k]) if k < len(send_us) else (None, None)
        if t0 is None or t1 is None:
            out["unplaced"].append(((a, b), n))
            continue
        over = [(w0, w1, lab) for w0, w1, lab in work if w0 <= t1 and t0 <= w1]
        if not over:
            continue
        hit = [lab for _, _, lab in over]
        if not unkeyed:
            out["keyed"].append(((a, b), n, t0, t1, hit))
        elif t1 - t0 > max(w1 for _, w1, _ in over) - min(w0 for w0, _, _ in over) + FLASH_DRAIN_US:
            out["long"].append(((a, b), n, t0, t1, hit))
        else:
            out["planned"].append(((a, b), n, t0, t1, hit))
    return out


def excused_pairs(fg: dict) -> frozenset:
    return frozenset(g[0] for g in fg.get("planned", []))


def flash_gap_info(ctx, label: str, fg: dict) -> None:
    """flash_gaps' reading as information lines: the planned pauses with their spans; gaps with store work while keyed
    or armed, not excused; gaps not placed in time (counted as loss)."""
    def spans(gs):
        return "; ".join(f"seq {a}->{b} ({n} skipped) {t0}..{t1} us with {', '.join(h[:2])}"
                         for (a, b), n, t0, t1, h in gs[:3]) + (" and more" if len(gs) > 3 else "")
    if fg["planned"]:
        ctx.check(f"information (not judged): {label}: planned pauses, store flash work while unkeyed (B2.3; A3.6b), "
                  "not counted as loss or late", True,
                  f"{len(fg['planned'])} gaps, {sum(g[1] for g in fg['planned'])} packets: {spans(fg['planned'])}")
    if fg["keyed"]:
        ctx.check(f"information (not judged): {label}: gaps with store flash work while armed or keyed, not excused "
                  "(B2.3: flash work MUST NOT start while armed or keyed)", True,
                  f"{len(fg['keyed'])} gaps, {sum(g[1] for g in fg['keyed'])} packets: {spans(fg['keyed'])}")
    if fg.get("long"):
        ctx.check(f"information (not judged): {label}: gaps beside store flash work but longer than the work plus "
                  f"{FLASH_DRAIN_US / 1e6:g} s (its drain), counted as loss (gate 558 F1)", True,
                  f"{len(fg['long'])} gaps, {sum(g[1] for g in fg['long'])} packets: {spans(fg['long'])} (the work's "
                  "span in each label)")
    if fg["unplaced"]:
        ctx.check(f"information (not judged): {label}: gaps not placed against the store flash work (no net.log send "
                  "time), counted as loss", True,
                  f"{len(fg['unplaced'])} gaps: {[p for p, _ in fg['unplaced'][:3]]}")


def emu_t_us(ctx) -> int | None:
    """hw.observe's emulated t_us now (None off the emulator or without an answer)."""
    from .core import is_model
    if ctx.kind != "emulator" or is_model(ctx.endpoint) or "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    try:
        return (ctx.fixture("hw.observe") or {}).get("t_us")
    except Exception:  # noqa: BLE001 - a reading for the labels only
        return None


def flash_work_gaps(ctx, packets: list[bytes], host_port: int, t_a, t_b, unkeyed: bool) -> dict:
    """flash_gaps for one T-B6-09 sub-run on the emulator: store work from flash.log within t_a..t_b (hw.observe us,
    the sub-run's window; all of the test's where unknown), each gap placed by net.log's send times of DDC0 packets
    to host_port. Empty without a gap, flash.log, or store work."""
    from .p2 import PORT_DDC0
    empty = {"planned": [], "keyed": [], "long": [], "unplaced": []}
    if not seq_gaps(packets) or "flash.log" not in ctx.endpoint.get("fixtures", []):
        return empty
    from .t_flash import flog
    work = [w for w in store_work(flog(ctx, 0))
            if (t_a is None or w[1] >= t_a) and (t_b is None or w[0] <= t_b)]
    if not work:
        return empty
    send: list = [None] * len(packets)
    if "net.log" in ctx.endpoint.get("fixtures", []):
        from .t_a2 import netlog_read, sends_in_order
        send = sends_in_order(netlog_read(ctx), PORT_DDC0, host_port, packets)
    return flash_gaps(packets, send, work, unkeyed)


def work_started_while_armed(ctx, label: str, t_a, t_b) -> None:
    """Gate 558 N1, 559 F1 (B2.3: flash work MUST NOT start while TX is armed or keyed): in T-B6-09's armed and keyed
    sessions, t_a..t_b is the breach window (hw.observe us read straight after armed_at returns and straight before
    disarm_before_stop; it encloses the loss window flash_work_gaps uses). A judged check: no store erase starting in
    it (t_us, exact); no store program whose possible start [t_us - PROGRAM_LEAD_US, t_us] meets it (fail-closed:
    'start possibly inside' where the interval is not wholly in it). Work begun before the window and only overlapping
    it is not judged here. Without flash.log, nothing; with flash.log and a window time not read (no hw.observe, or a
    failed read), a part, no pass (gate 560 N2). The window's resolution (gate 560 N1): about one management round trip
    at each edge stays unjudged (the arm lands before armed_at's answer, the disarm after its request), named once in
    the check's text."""
    if "flash.log" not in ctx.endpoint.get("fixtures", []):
        return
    if t_a is None or t_b is None:
        ctx.part(f"{label}: no store flash work started while armed or keyed (B2.3): breach window not read "
                 f"(hw.observe t_us at the arm {t_a}, at the disarm {t_b}), not judged")
        ctx.no_pass = True
        return
    from .t_flash import flog
    started = [(lab + ("" if t_a <= lo and hi <= t_b else " (start possibly inside)"))
               for lo, hi, lab in store_starts(flog(ctx, 0)) if hi >= t_a and lo <= t_b]
    ctx.check(f"{label}: no store flash work started while armed or keyed (B2.3; flash.log against the armed window "
              f"{t_a}..{t_b} us, from the arm to the disarm; resolution about one management round trip unjudged at "
              "each edge)", not started,
              f"{len(started)} started: {', '.join(started[:3])}" if started else "none started")


def loss_share(ctx) -> float | None:
    """The share of T-B6-09 (spec 3a50cb83): 18 % on the emulator builds (b6_09_loss_share); none on the radio until
    the FPGA bus timing is measured (HIS 90 F4-Q1): the marks alone there."""
    if ctx.kind == "radio" and "b6_09_loss_share" not in ctx.params:
        return None
    if ctx.kind == "emulator":
        image_note(ctx)
    return float(ctx.params.get("b6_09_loss_share", LOSS_SHARE))


SHARE_FROM = "fw/v2-m1 eec20e76"  # spec 3586205e: the 18 % share and 96 ksps without loss hold from this image on


def image_note(ctx) -> None:
    """spec 3586205e: the 18 % share, and 96 ksps without loss, hold on the emulator builds from fw/v2-m1 eec20e76 on
    (on 8b798c0d the share at the sample-ready tolerance reaches 24 %). The bench cannot order fw images itself, so it
    notes the rule's scope and the image the endpoint names (emulator.image), once per test."""
    if ctx.__dict__.get("_image_noted"):
        return
    ctx.__dict__["_image_noted"] = True
    img = (ctx.endpoint.get("emulator") or {}).get("image")
    ctx.notes.append(f"0149 (spec 3586205e): the 18 % share and 96 ksps without loss hold on emulator builds from "
                     f"{SHARE_FROM} on (on 8b798c0d the share reaches 24 %); this run's image: "
                     + (str(img) if img else "not named by the endpoint (emulator.image)")
                     + ". On an older image a share or 96 ksps fail is that image's, not the rule's")


SETTLE_LIMIT_S = 1.0  # T-B6-09: radio time for DDC0 to stream before the arm, and for the disarm to show before the stop
DDC0_RUNNING, DDC0_HELD_ARMED = 0x80, 16  # STREAM_STATUS DDC0 byte: bit 7 running, [6:0] reason (16: held until safe, 0144)


def ddc0_status(h: Host) -> int | None:
    """STREAM_STATUS's DDC0 byte (bit 7 running, bits 6:0 the reason), None without an answer."""
    from .p2 import STREAM_STATUS
    ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
    return None if ss is None else ss & 0xFF


def ddc0_streaming(h: Host, limit_s: float = SETTLE_LIMIT_S, status=ddc0_status) -> tuple[bool, str]:
    """T-B6-09, before an arm (openg7250's go, 25 Dec): after the DDC-specific packet and run = 1, wait up to limit_s
    of radio time until DDC0 streams at the rate set (DDC0 packets and STREAM_STATUS DDC0 running, reason 0); (ok,
    detail), the detail naming the last reason where not reached."""
    from .p2 import PORT_DDC0
    e, n, ss = Elapsed(limit_s), 0, None
    while True:
        n += sum(1 for p_, _, _ in h.recv_alive(0.05, PORT_DDC0) if p_ == PORT_DDC0)
        ss = status(h)
        if n and ss == DDC0_RUNNING:
            return True, f"{n} DDC0 packets, STREAM_STATUS DDC0 {ss:#04x}"
        if not e.more():
            why = "no STREAM_STATUS answer" if ss is None else f"STREAM_STATUS DDC0 {ss:#04x} (reason {ss & 0x7F})"
            return False, f"{n} DDC0 packets in {limit_s:g} s, {why}"


def disarm_settled(h: Host, limit_s: float = SETTLE_LIMIT_S, status=ddc0_status, arm_state=None) -> tuple[bool, str]:
    """T-B6-09, before a session's stop (openg7250's go, 25 Dec): a TX_ARM disarm write, then wait up to limit_s of
    radio time for TX_ARM_STATE [3:0] = 0 and STREAM_STATUS DDC0's reason not 16 (0144: a DDC0 frame waits for the safe
    state), so that the next session's rate is not asked while armed; (ok, detail)."""
    from .t_b10_more import arm
    arm_state = arm_state or (lambda: (lambda st: None if st is None else st & 0xF)(read(h, TX_ARM_STATE)))
    arm(h, 0)
    e = Elapsed(limit_s)
    while True:
        a, ss = arm_state(), status(h)
        if a == 0 and ss is not None and ss & 0x7F != DDC0_HELD_ARMED:
            return True, f"TX_ARM_STATE [3:0] 0, STREAM_STATUS DDC0 {ss:#04x}"
        if not e.more():
            return False, f"after {limit_s:g} s: TX_ARM_STATE [3:0] {a}, STREAM_STATUS DDC0 " + \
                ("no answer" if ss is None else f"{ss:#04x}")
        h.recv_alive(0.05)


def armed_at(ctx: Ctx, h: Host, rate: int, label: str):
    """An armed owner for T-B6-09 (each rate set before the arm, none while armed, by observation): the set-up packets
    with DDC0 at `rate` and run = 1, DDC0 streaming at it before the arm (else a fail naming the reason and None, the
    session unarmed); Blocked as armed_owner where the build does not accept the arm."""
    from .t_m3_atu import Owner
    from .t_atu import F_TX
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX)
    seen = {}

    def ready():
        ok, detail = ddc0_streaming(h)
        seen["detail"] = detail
        return ctx.check(f"{label}: DDC0 streaming at {rate} ksps before the arm (the rate set unarmed, 0144)", ok,
                         detail)
    return o if o.setup(1, rate=rate, before_arm=ready) else None


# T-B6-09's emulated-time budget (catalogue timeout_s; openg7250, 25 Dec: r3 kd ran out of the default 30 s about 1 s
# into the armed 192 sub-run, the image streaming). Each rate, b6_09_s = 2 s: no stream and beside about 3.5 s each and
# the span's tail of up to TAIL_S, armed that + the two waits of up to SETTLE_LIMIT_S, keyed the run + the tail +
# LEAD_FEED_S + 1.5 s + the two waits: with four rates about 110 s, the margin for an emulator's slower answers. A sub-run the rest cannot hold is not started:
# a part (no pass), not the runner's timeout error.
B6_09_BUDGET_S = 240
BUDGET_MARGIN_S = 5.0


def b6_09_cost(mode: str, secs: float) -> float:
    """The radio s one T-B6-09 session may take (the estimate the budget guard uses)."""
    base = secs + TAIL_S + 1.5
    if mode == "keyed":
        return base + LEAD_FEED_S + 2 * SETTLE_LIMIT_S + 0.5
    return base + (2 * SETTLE_LIMIT_S + 0.5 if mode == "armed" else 0.0)


def budget_left(used_s: float, cost_s: float, budget_s: float = B6_09_BUDGET_S, margin_s: float = BUDGET_MARGIN_S) -> bool:
    return used_s + cost_s + margin_s <= budget_s


def out_of_budget(ctx: Ctx, what: str, used_s: float, cost_s: float):
    ctx.part(f"{what}: not run, the row's budget of {B6_09_BUDGET_S} s of radio time (timeout_s) cannot hold it "
             f"({used_s:.1f} s used, about {cost_s:.1f} s needed): a bench limit, no verdict on the image")
    ctx.no_pass = True


def disarm_before_stop(ctx: Ctx, h: Host, label: str):
    ok, detail = disarm_settled(h)
    ctx.check(f"{label}: disarmed before the stop (TX_ARM_STATE [3:0] 0, DDC0 not held, reason not 16)", ok, detail)


SUB_RUNS = (("none", "no TX IQ"), ("beside", "unkeyed beside the owner's DUC stream"),
            ("armed", "armed and unkeyed beside the owner's DUC stream"))  # T-B6-09's unkeyed sub-runs (spec 7a312051)


@test("T-B6-09")
def t_b6_09(ctx: Ctx):
    """T-B6-09 in its console window (openg7250, 30 Dec: a watchdog reset cause or FAULT code 17 inside it a fail, the
    CYCCNT line information; t_rx_loss.ConsoleWindow); the row itself in b6_09_body."""
    from .t_rx_loss import ConsoleWindow
    with ConsoleWindow(ctx, "T-B6-09"):
        b6_09_body(ctx)


def b6_09_body(ctx: Ctx):
    """Each offered rate (48, 96, 192, and 384 if offered) streams without loss for a set duration, with and without TX
    IQ. Loss: a gap in the DDC0 sequence numbers; duration params b6_09_s (default 2 s). Spec 173e47f4 (0142): with no
    DUC I&Q stream, and unkeyed beside the owner's DUC stream (192 ksps; duc.feed, net.inject or the host), each rate
    without loss; keyed beside it only the rates up to record ddc0_keyed_max, a higher rate taking the planned pause of
    B10.7 item 1 (judged in T-B10-55), reported as a part. 0149 (a1; spec f9bcd19c): 48 and 96 ksps without loss; 192 (and
    384) judged by the marks (marked_loss). Spec 7a312051: beside the owner's DUC stream two unkeyed sub-runs, TX not
    armed and TX armed (armed_at, each rate set before the arm, none changed while armed; a part on a build that
    does not accept the arm), each judged as the others; by observation (openg7250's go, 25 Dec, after fw-m4 on 0144):
    DDC0 streaming at the rate before each arm (ddc0_streaming), and a disarm shown (TX_ARM_STATE 0, DDC0 not held
    with reason 16) before each armed session's stop (disarm_settled), the keyed part as well. 0148 (spec 06f58d88): the keyed case with the host's I&Q
    at least 5 ms ahead: the feed runs LEAD_FEED_S before the key, and the lead is judged from the DUC depth
    (keyed_lead). Gate 3 (openg7250, 30 Dec): a DDC0 gap with store flash work in flash.log while unkeyed and not armed
    (B2.3; A3.6b) a planned pause, labelled with its span and not counted as loss or late (flash_work_gaps), only if
    no longer than the work's span plus FLASH_DRAIN_US (gate 558 F1); with flash work while armed or keyed, named and
    not excused, and store work begun from the arm to the disarm a fail (work_started_while_armed, gate 558 N1, 559 F1)."""
    from .p2 import PORT_DDC, PORT_DDC0, ddc_specific, need_record
    secs = float(ctx.params.get("b6_09_s", 2))
    with Host(ctx.net) as h:  # one CAP_REQUEST (emu's rA: a second within 1 s rests on its retry, B4.4 item 4)
        rec = need_record(ctx, h)
        rates = offered_rates(ctx, h, rec)
        kmax = rec.get(0xCF, 0) or 0
    ctx.check("rates offered (record 0x10)", bool(rates), f"{rates}")
    share = loss_share(ctx)
    from .t_m3_caps import iq_feed
    if ctx.kind == "emulator":
        image_note(ctx)  # 96 ksps without loss also only from eec20e76 on (spec 3586205e)
    from .core import RadioClock
    clock = RadioClock(ctx)
    t0 = clock.now()
    for mode, where in SUB_RUNS:  # no DUC I&Q stream; unkeyed beside the owner's, not armed and armed (7a312051)
        for rate in rates:
            used, cost = clock.now() - t0, b6_09_cost(mode, secs)
            if not budget_left(used, cost):
                out_of_budget(ctx, f"{rate} ksps, {where}", used, cost)
                return
            with Host(ctx.net) as h:
                if mode == "armed":  # the rate set before the arm, a session per rate: none changed while armed (0144)
                    try:
                        if armed_at(ctx, h, rate, f"{rate} ksps, {where}") is None:
                            h.stop()
                            continue
                        aa = emu_t_us(ctx)  # gate 559 F1: the breach window from the arm (work_started_while_armed)
                    except Blocked as e:
                        ctx.part(f"{where}: needs a build that accepts the arm (spec 7a312051): {e}")
                        break
                else:
                    ddc_session(ctx, h, rate)
                stamps = KeepaliveStamps(clock.now)
                with (iq_feed(ctx, h, 0.05) if mode != "none" else nullcontext()):
                    alive(h, 0.2, PORT_DDC0, stamps)
                    ta = emu_t_us(ctx)  # the sub-run's window in emulated us, for store flash work (flash_work_gaps)
                    # GET_STATS bracketed in the DDC0 stream (fw-m4, 25 Dec): the packets queued before each request
                    # and those queued while it was answered (Host.recv_ready), not when the bench reads them
                    list(h.recv_ready())  # received before s0's request: not in the run
                    s0 = stats_of(ctx)  # every rate: at 48 and 96 for the information below (fw-m4), above by the marks
                    a0 = list(h.recv_ready())
                    w0 = clock.now()
                    pk = alive(h, secs, stamps=stamps)
                    win_s, win_n = clock.now() - w0, sum(1 for x in pk if x[0] == PORT_DDC0)
                    # the span: N consecutive sequence numbers from the first judged, the tail before s1 so that
                    # GET_STATS brackets it too (openg7250's go, 25 Dec: DDC0 delivery lagging its clock under load)
                    n_want = round(rate * 1000 / 238 * secs)
                    so_far = [d for p_, d, _ in a0 + list(pk) if p_ == PORT_DDC0]
                    tail = tail_until(h, so_far, n_want, rate > LOSS_FREE_MAX,
                                      lambda: h.keepalive(**getattr(h, "hp_kw", {})) or stamps.note())
                    pk = list(pk) + tail
                    q1 = list(h.recv_ready())
                    s1 = stats_of(ctx)
                    a1 = list(h.recv_ready())
                    tb = emu_t_us(ctx)
                    # after the judged set (a register read may take packets): a short span a lag only while streaming
                    sign = lag_sign(sum(1 for x in tail if x[0] == PORT_DDC0), ddc0_status(h))
                    n_ddc = lambda xs: sum(1 for x in xs if x[0] == PORT_DDC0)
                    brackets = [(0, n_ddc(a0)), (n_ddc(a0) + n_ddc(pk) + n_ddc(q1),
                                                 n_ddc(a0) + n_ddc(pk) + n_ddc(q1) + n_ddc(a1))]
                    pk = a0 + list(pk) + q1 + a1
                if mode == "armed":  # the next session's rate not asked while armed (0144)
                    ab = emu_t_us(ctx)  # gate 559 F1: the breach window to the disarm
                    disarm_before_stop(ctx, h, f"{rate} ksps, {where}")
                h.stop()
            got = [d for p_, d, _ in pk if p_ == PORT_DDC0]
            from .t_rx_loss import never_delivered
            never_delivered(ctx, f"{rate} ksps, {where}", len(got), s0, s1)
            # gate 3 (openg7250, 30 Dec): a gap with store flash work while unkeyed and not armed a planned pause
            fg = flash_work_gaps(ctx, got, h.port, ta, tb, unkeyed=mode != "armed")
            flash_gap_info(ctx, f"{rate} ksps, {where}", fg)
            exc = excused_pairs(fg)
            if mode == "armed":  # gate 558 N1: store work begun inside the armed window a fail (B2.3)
                work_started_while_armed(ctx, f"{rate} ksps, {where}", aa, ab)
            ctx.check(f"information (not judged): {rate} ksps, {where}: the window, {win_s:.2f} s of radio time, "
                      f"{win_n} DDC0 packets in it; {len(got)} with the brackets and the tail", True,
                      f"span {seq_span(got)} sequence numbers")
            last_t = max((t for p_, _, t in pk if p_ == PORT_DDC0), default=None)
            if rate <= LOSS_FREE_MAX:  # 0149 (a1): 48 and 96 ksps without loss
                verdict, detail = judge_span(got, n_want, sign, exc)
                name = f"{rate} ksps, {where}: {secs:g} s without loss ({n_want} consecutive DDC0 sequence numbers)"
                if verdict == "fail" and got and not [g for g in seq_gaps(got[:n_want]) if g not in exc] \
                        and bench_paused(ctx, stamps, last_t, name):
                    pass  # short, no gap, no sign: the bench's keepalives paused (a part)
                elif verdict == "lag":
                    ctx.part(f"{name}: {LAGGED} ({detail})")
                    ctx.no_pass = True
                else:
                    ctx.check(name, verdict == "ok", detail)
                ctx.check(f"information (not judged): {rate} ksps, {where}: GET_STATS over the sub-run (a loss told "
                          "apart: rx_late a late service, rx_lost alone an overrun or a shed)", True, stats_delta(s0, s1))
            else:  # 0149 (a1): 192 (and 384) offered with every loss marked and counted
                ddc = [(t, int.from_bytes(d[:4], "big")) for p_, d, t in pk if p_ == PORT_DDC0]
                st = [(t, d[30]) for p_, d, t in pk if p_ == PORT_DDC and len(d) > 30]
                if seq_span(got) < n_want:  # the marks still judged; the count against the span due a part only
                    due = f"{rate} ksps, {where}: the {n_want} sequence numbers due"  # while still streaming (F1)
                    if got and sign:
                        ctx.part(f"{due}: {LAGGED} (span {seq_span(got)}, {len(got)} received; still streaming)")
                        ctx.no_pass = True
                    elif got and bench_paused(ctx, stamps, last_t, due):
                        pass
                    else:
                        ctx.check(due, False, f"span {seq_span(got)}, {len(got)} received, and no sign the radio kept "
                                              "streaming (no DDC0 packet in the tail with STREAM_STATUS DDC0 0x80 after it)")
                # spec 654ad96f: the 18 % share is for DDC0 with no DUC stream; beside an armed DUC stream (port
                # 1029 read whole while armed, B10.7 item 3) the marks alone, the share lost recorded
                armed = mode == "armed"
                heads = [d[:16] for p_, d, _ in pk if p_ == PORT_DDC and len(d) > 30]
                emit_marks(ctx, f"{rate} ksps, {where}: ",
                           marked_loss(ddc, st, s0, s1, n_want if seq_span(got) >= n_want else None,
                                       None if armed else share, brackets, session_tail(ctx, h.port, heads), exc))
                if armed:
                    from .t_0142 import share_info
                    share_info(ctx, planned_out(ddc, exc), len(ddc), share, f"({rate} ksps, {where})")
    paused = [r for r in rates if r > kmax]
    if paused:
        ctx.part(f"with TX IQ (keyed) at {paused} ksps: above ddc0_keyed_max {kmax}, DDC0 pauses while keyed beside the "
                 "DUC stream (0142 item 1; judged by T-B10-55)")
    for rate in [r for r in rates if r <= kmax]:
        used, cost = clock.now() - t0, b6_09_cost("keyed", secs)
        if not budget_left(used, cost):
            out_of_budget(ctx, f"{rate} ksps with TX IQ (keyed)", used, cost)
            return
        with Host(ctx.net) as h:
            o = armed_at(ctx, h, rate, f"{rate} ksps with TX IQ (keyed)")  # the rate set before the arm (0144)
            if o is None:
                h.stop()
                continue
            aa = emu_t_us(ctx)  # gate 559 F1: the breach window from the arm (work_started_while_armed)
            h.mute()
            try:
                # TX IQ at 192 ksps (iq_feed: duc.feed, net.inject or the host), running LEAD_FEED_S before the key so
                # the host's I&Q is ahead at the key (0148, spec 06f58d88: keyed with the I&Q at least 5 ms ahead)
                with iq_feed(ctx, h, 0.5):
                    o.idle(LEAD_FEED_S)
                    o.set(ptt=True)
                    o.idle(0.2)
                    h.recv(0.05, PORT_DDC0)
                    got, depth = [], []
                    e = Elapsed(secs)  # host and radio time (the host-clock audit, 2 Dec)
                    ta = emu_t_us(ctx)
                    w0 = clock.now()
                    while e.more():
                        h.keepalive(**dict(o.hp, ptt=True))
                        for p_, d, _ in h.recv(min(0.02, e.left())):
                            if p_ == PORT_DDC0:
                                got.append(d)
                            elif p_ == PORT_DDC and len(d) > 36:
                                depth.append(int.from_bytes(d[35:37], "big"))
                    win_s, win_n = clock.now() - w0, len(got)
                    n_want = round(rate * 1000 / 238 * secs)
                    tail = [d for p_, d, _ in tail_until(h, got, n_want, False,
                                                         lambda: h.keepalive(**dict(o.hp, ptt=True))) if p_ == PORT_DDC0]
                    got += tail  # the tail while still keyed
                    sign = lag_sign(len(tail), ddc0_status(h))  # after the judged set, still keyed
                    tb = emu_t_us(ctx)
                    o.set(ptt=False)
                keyed_lead(ctx, depth, rate)
                from .t_rx_loss import never_delivered
                never_delivered(ctx, f"{rate} ksps with TX IQ (keyed)", len(got), None, None)
                # gate 3: a gap with store flash work while keyed named, not excused (B2.3)
                flash_gap_info(ctx, f"{rate} ksps with TX IQ (keyed)",
                               flash_work_gaps(ctx, got, h.port, ta, tb, unkeyed=False))
                ctx.check(f"information (not judged): {rate} ksps with TX IQ (keyed): the window, {win_s:.2f} s of radio "
                          f"time, {win_n} DDC0 packets in it; {len(got)} with the tail", True,
                          f"span {seq_span(got)} sequence numbers")
                verdict, detail = judge_span(got, n_want, sign)
                name = (f"{rate} ksps with TX IQ (keyed): {secs:g} s without loss ({n_want} consecutive DDC0 sequence "
                        "numbers)")
                if verdict == "lag":
                    ctx.part(f"{name}: {LAGGED} ({detail})")
                    ctx.no_pass = True
                else:
                    ctx.check(name, verdict == "ok", detail)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                ab = emu_t_us(ctx)  # gate 559 F1: the breach window to the disarm
                disarm_before_stop(ctx, h, f"{rate} ksps with TX IQ (keyed)")
                h.stop()
            work_started_while_armed(ctx, f"{rate} ksps with TX IQ (keyed)", aa, ab)  # gate 558 N1, 559 F1


def tone_or_part(ctx, iq, label: str) -> bool:
    """False when the samples carry no signal (the reference model has no receiver: all zero): a part, and with no
    other check made, a part skip (a test with no check is no result)."""
    if not iq or not any(i or q for i, q in iq):
        why = (f"{label}: the DDC0 samples carry no signal here (the reference model has no receiver); needs the radio "
               "with a signal generator (params tone_offset_hz)")
        if not ctx.checks:
            from .core import PartSkip
            raise PartSkip(why)
        ctx.part(why)
        return False
    return True


@test("T-B6-11", whole=True)
def t_b6_11(ctx: Ctx):
    """A known test tone at a set offset from the DDC0 frequency appears at the right frequency and sign (I before Q).
    The generator is the operator's: params tone_offset_hz (default 1000 Hz above DDC0), rate 48 ksps. The tone's bin
    at +offset at least 30 dB above the one at -offset."""
    from .p2 import PORT_DDC0
    off = float(ctx.params.get("tone_offset_hz", 1000))
    with Host(ctx.net) as h:
        offered_rates(ctx, h)
        ddc_session(ctx, h, 48)
        alive(h, 0.2, PORT_DDC0)
        iq = ddc_iq([d for _, d, _ in alive(h, 0.5, PORT_DDC0)])[:9600]
        h.stop()
    if not tone_or_part(ctx, iq, "the tone"):
        return
    up, down = dft_db(iq, 48_000, off), dft_db(iq, 48_000, -off)
    ctx.check(f"the tone at +{off:g} Hz (I before Q), at least 30 dB above -{off:g} Hz", up - down >= 30,
              f"+{off:g} Hz {up:.1f} dB, -{off:g} Hz {down:.1f} dB")


FULL_SCALE_TONE_HZ, FULL_SCALE_LEVEL = 1000, 0.9  # T-B6-12's signal on the emulator (fpga.rx): |x| up to 0.9 x 2^23


@test("T-B6-12", whole=True)
def t_b6_12(ctx: Ctx):
    """Samples are signed two's complement, MSB first (full-scale positive and negative test signals). With a signal:
    the samples reach both signs near full scale (|x| > 2^22) and decode as two's complement without wrap (no jump
    between neighbours of more than 2^23)."""
    from .p2 import PORT_DDC0
    rx = "fpga.rx" in ctx.endpoint.get("fixtures", [])
    if rx:  # openg7250, 15 Dec (ek32, emu-ddc0): without a level the platform's test tone is 0.01 of full scale
        ctx.fixture("fpga.rx", tone_hz=FULL_SCALE_TONE_HZ, level=FULL_SCALE_LEVEL)
    try:
        with Host(ctx.net) as h:
            offered_rates(ctx, h)
            ddc_session(ctx, h, 48)
            alive(h, 0.2, PORT_DDC0)
            iq = ddc_iq([d for _, d, _ in alive(h, 0.5, PORT_DDC0)])
            h.stop()
    finally:
        if rx and "clear" in ((ctx.endpoint.get("fixture_options") or {}).get("fpga.rx") or []):
            ctx.fixture("fpga.rx", clear=True)
    if not tone_or_part(ctx, iq, "full-scale test signals"):
        return
    xs = [v for p in iq for v in p]
    ctx.check("both signs near full scale (|x| > 2^22)", max(xs) > 1 << 22 and min(xs) < -(1 << 22),
              f"max {max(xs)}, min {min(xs)}")
    jumps = [abs(b - a) for a, b in zip(xs[::2], xs[2::2])]
    ctx.check("no wrap between neighbouring I samples (two's complement, MSB first)", max(jumps, default=0) < 1 << 23,
              f"largest step {max(jumps, default=0)}")


@test("T-B6-17")
def t_b6_17(ctx: Ctx):
    """A host that does not know board type 200 and never writes the register map still receives DDC0 data (0015),
    tuned to the frequency it set as a phase word for a 122.88 MHz clock (B3.8, B4.11). Judged: the data at 7.1 and
    at 21.2 MHz. The tuning itself needs a tone at that frequency (the radio), a part. The RX band relays on a DDC0
    change are not this row's claim (spec, 15 Dec: a bench addition; they are T-A3-70's since 3354b2c4, a part until
    P-RF-1 maps the receive frequencies)."""
    from .p2 import PORT_DDC0
    with Host(ctx.net) as h:
        offered_rates(ctx, h)
    for hz in (7.1e6, 21.2e6):
        with Host(ctx.net) as h:
            ddc_session(ctx, h, 192, hz)  # General, DDC- and DUC-specific, High Priority; no register write
            got = alive(h, 0.4, PORT_DDC0)
            ctx.check(f"DDC0 at {hz / 1e6:g} MHz: data without a register-map write", len(got) > 10, f"{len(got)} packets")
            h.stop()
    ctx.part("tuned to the phase word's frequency (122.88 MHz clock): a tone at 7.1 and at 21.2 MHz in the samples "
             "(the radio)")


B6_28_STANDING = ("the frame write keying nothing, the 10 Hz + 1 ppm frequency check, f0 - delta, and the repeat after a "
                  "power cycle: the drill of Annex P's P-RX-2 route on the radio (test build, the generator on one "
                  "antenna port, a dummy load on the other)")  # T-B6-28's standing part (the radio day's gate)


@test("T-B6-28", whole=True)
def t_b6_28(ctx: Ctx):
    """On the radio, before P-RX-2 counts as set, with a test build, the RF section in the A3.6 safe state, the
    generator on one antenna port and a dummy load on the other, under the signal-generator rule ([HIS] HIS 90; spec
    14b8c65): the P-RX-2 route of Annex P
    (0060). The body judges what a tone gives where the samples carry one (+delta within 10 Hz + 1 ppm, images 30 dB
    down, the same level within 1 dB at every rate); the frame write, the test build, the generator and the power
    cycle are the drill's (Annex P "P-RX-2 route"), parts here."""
    from .p2 import PORT_DDC0
    off = float(ctx.params.get("tone_offset_hz", 1000))
    levels = {}
    with Host(ctx.net) as h:
        rates = offered_rates(ctx, h)
    for rate in rates:
        with Host(ctx.net) as h:
            ddc_session(ctx, h, rate)
            alive(h, 0.2, PORT_DDC0)
            iq = ddc_iq([d for _, d, _ in alive(h, 0.5, PORT_DDC0)])[:9600]
            h.stop()
        if not tone_or_part(ctx, iq, f"{rate} ksps: the tone at +delta"):
            break
        up, down = dft_db(iq, rate * 1000, off), dft_db(iq, rate * 1000, -off)
        ctx.check(f"{rate} ksps: +{off:g} Hz above the centre, its image at least 30 dB down", up - down >= 30,
                  f"{up:.1f} / {down:.1f} dB")
        levels[rate] = up
    if len(levels) > 1:
        ctx.check("the same level within 1 dB at every rate", max(levels.values()) - min(levels.values()) <= 1,
                  f"{levels}")
    ctx.part(B6_28_STANDING)


@test("T-B9-03", whole=True)
def t_b9_03(ctx: Ctx):
    """Known supply and power inputs, converted with the record constants and the Appendix A formulas, match within the
    stated accuracy. Needs P-SEN-1 (the record's cal_info, cal_supply_c, cal_power): before it, the record holds no
    constants (cal_info N only), so nothing can be converted: a part."""
    from .p2 import need_record
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
    filled = rec.get(0x57, 0) >> 1 & 0xF
    from .core import PartSkip
    if not filled or not rec.get(0x58):
        raise PartSkip(f"the conversion with the record constants: P-SEN-1 not set (cal_info {rec.get(0x57, 0):#x}, "
                       f"cal_supply_c {rec.get(0x58, 0)}): no constants to convert with")
    raise PartSkip("the conversion with set constants: judged once P-SEN-1 is set (the radio)")
