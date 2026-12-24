"""Commanded resets while RF is still present after the unkey (A1.9 "Commanded reset", "One commanded reset at a
time"; A1.6a; A1.4): T-A1-36, T-A1-41, T-A1-49, T-A1-51. On the reference model: an armed owner keyed by PTT, then
forward power held (sensor.set) so that RF does not go after the unkey the command causes. Status 59 arises only in
P-RF-3's threshold mode (A1.9 step 2), so the model's build runs in it for these tests (build.prf3 mode0, P_rf_off
1 W) and is put back after; an endpoint without build.prf3 runs as it is, noted. Each test ends with normal sensors
and a power cycle (the fault RF_NOT_KEYED is class 2 and not cleared otherwise).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, RadioClock, test
from .mgmt import Mgmt, read_log, stats
from .p2 import TX_ARM_STATE, TX_STATE, Host
from .t_atu import read
from .t_mgmt import challenge_of, last_seq, signed_once

HOLD_MW = 5_000  # forward power held: above P_rf_off (1 W here) and the RF-not-keyed threshold
P_RF_OFF_MW = 1_000
T_RESET_WAIT_S = 2.0  # A1.9 step 2
WAIT_S = 3.5  # the bench's wait for a reply that comes at t_reset_wait
STATUS_IN_PROGRESS, STATUS_BUSY, STATUS_RF_NOT_GONE = 1, 35, 59
MAINTENANCE = 11  # TX_ARM_STATE drop reason (Table B8-3), also when the reset is refused with 59 (A1.9)
RF_NOT_KEYED = 10  # FAULT_CODE (Table B8-3)
ARM_MAINTENANCE, ARM_IN_FAULT = 8, 4  # TX_ARM_STATE [15:8] arm reject reasons (Table B8-3)


def arm_wanted(fault_code) -> int:
    """spec a2674239 (A1.9, T-A1-49): during a commanded reset's wait an arm gets MAINTENANCE before t_blank after the
    unkey, IN_FAULT once "RF while not keyed" has entered the fault state with RF_NOT_KEYED (B10.2 item 3's order)."""
    return ARM_IN_FAULT if fault_code == RF_NOT_KEYED else ARM_MAINTENANCE


def arm_reject(st) -> tuple | None:
    """TX_ARM_STATE as (state [3:0], reject reason [15:8])."""
    return None if st is None else (st & 0xF, st >> 8 & 0xFF)
FAULT_CODE = 0x0211


def needs(ctx, *more):
    for f in ("sensor.set", "power.cycle") + more:
        ctx.need(f)


def guard_time_build(ctx) -> bool:
    """The build's P-RF-3 is the guard time (mode 1) and the endpoint cannot set threshold mode (no build.prf3): stated
    by the endpoint (emulator.build_prf3 or model.build_prf3, as build_pwr2) or params.build_prf3, "mode1". Then RF
    counts as gone t_rf_off after any unkey, the commanded reset's own included (A1.9 step 1), whatever the forward
    power: no 59 with RF held and no wait to act in can arise (fw-m3, 13 Dec: the emu-keys builds 736638d5 and
    37c15733 are mode 1, t_rf_off 30 ms)."""
    if "build.prf3" in ctx.endpoint.get("fixtures", []):
        return False
    return any(isinstance(v, str) and v.startswith("mode1") for v in stated_prf3(ctx))


def rf_off_guard_us(ctx) -> int:
    """What rf.log's key 0 lies after RF off on this build (fw-m3, 15 Dec, ek35): on a guard-time build (P-RF-3 mode 1,
    the emu-keys build) the key 0 is RF gone, t_rf_off after RF off (A3.9a item 1), so a row that bounds the unkey
    (RF off, the first step) takes t_rf_off off it; 0 elsewhere (the model's key 0 is its unkey)."""
    if not guard_time_build(ctx) or ctx.kind == "refmodel":
        return 0
    from .t_m3_rfpath import t_rf_off_us
    return t_rf_off_us(ctx)


GUARD_PART = ("needs P-RF-3's threshold mode (RF held above P_rf_off keeps RF 'not gone'): this build's P-RF-3 is the "
              "guard time (mode 1), so the radio rightly counts RF gone t_rf_off after the commanded reset's unkey")


def stated_prf3(ctx) -> list:
    """What the endpoint (emulator.build_prf3, model.build_prf3) and params.build_prf3 state of the build's P-RF-3."""
    out = [(ctx.endpoint.get(b) or {}).get("build_prf3") for b in ("emulator", "model")]
    return out + [ctx.params.get("build_prf3")]


def no_prf3_build(ctx) -> bool:
    """The build has no P-RF-3 mode at all: build_prf3 "none" (emu/bench 99c7e81c: the plain image, BUILD.txt
    'build_prf3: none'), and no build.prf3 to set one. Then A1.9's "RF gone" after the unkey has no rule in the build."""
    if "build.prf3" in ctx.endpoint.get("fixtures", []):
        return False
    return any(isinstance(v, str) and v.strip().lower() == "none" for v in stated_prf3(ctx))


NO_PRF3_PART = ("needs a P-RF-3 mode in the build, threshold mode for RF held above P_rf_off to keep RF 'not gone': "
                "this build has none (build_prf3 'none', the plain image), so status 59 and the wait for RF gone have "
                "no rule to judge here")


def rf_held_part(ctx) -> str | None:
    """Why RF held after the unkey cannot keep RF 'not gone' in this build (no 59, no wait to act in), or None: a
    guard-time build (mode 1, GUARD_PART) or a build with no P-RF-3 mode ("none", NO_PRF3_PART). Checked before any
    keying or wait, so such a build ends the row at once (the 5a33f2a7 trial: the plain image ran the whole body and
    ended at the runner's 30 s of emulated time)."""
    if guard_time_build(ctx):
        return GUARD_PART
    if no_prf3_build(ctx):
        return NO_PRF3_PART
    return None


def threshold_mode(ctx):
    """The build's P-RF-3 in threshold mode (mode0, P_rf_off 1 W) where the endpoint offers build.prf3; the value to
    put back (None where not offered: the endpoint's own mode, noted)."""
    if "build.prf3" not in ctx.endpoint.get("fixtures", []):
        ctx.notes.append("no build.prf3: the endpoint's own P-RF-3 mode (status 59 needs the threshold mode, A1.9)")
        return None
    from .encodings import P_RF_3_MODE0
    prev = (ctx.endpoint.get("model") or {}).get("build_prf3", "mode1")
    p_rf_off = int.from_bytes(P_RF_3_MODE0[1:5], "big")  # tb's simulated mode-0 value (0150), 1000 mW
    ctx.fixture("build.prf3", value=f"mode0:{p_rf_off}")
    return prev


def put_back(ctx, prev):
    from .t_m3_faults import leave
    try:
        if prev is not None:
            ctx.fixture("build.prf3", value=prev)
    finally:
        leave(ctx)  # normal sensors and a power cycle: no fault into the next test


def keyed_with_rf(ctx, h: Host):
    """An armed owner keyed by PTT, then forward power held: RF stays after the unkey. The key is held from here to the
    commanded reset's send (post_keyed): a High Priority packet with PTT 1 every 100 ms (t_a2.KeptAlive) across the
    sensor.set, the socket and the challenge, so KEYED_TIMEOUT (500 ms, B10.5) cannot unkey the radio before the
    request that is meant to arrive while keyed (openg7250, 13 Dec)."""
    from .t_a2 import KeptAlive
    from .t_m3_faults import sensors
    from .t_radio_bodies import keyed_owner
    o = keyed_owner(ctx, h)
    h._kept = KeptAlive(h).__enter__()  # h.hp_kw carries the owner's PTT 1
    sensors(ctx, fwd_power_mw=HOLD_MW)
    return o


def post_keyed(c: Mgmt, data: bytes, h: Host):
    """The commanded reset sent while the key is still held (keyed_with_rf), then the keepalive thread stopped and the
    host's quiet DUC I&Q feed (radio port 1029) ended for good (Host.mute: no PTT 0 is sent, which P2's unordered
    ports could let overtake the request): the reset's own unkey (A1.9 step 1) follows, so the feed has nothing left to
    hold, and after a reset it only loaded the radio with datagrams to an address it no longer had (emu, mxluathc:
    8328 'not our address', delivery up to 2.6 s behind). awaited() keeps the session from here."""
    c.post(data)
    stop_kept(h)
    h.mute()


def stop_kept(h: Host):
    k = h.__dict__.pop("_kept", None)
    if k is not None:
        k.__exit__(None, None, None)


def signed(ctx, c: Mgmt, s: bytes, cmd: str, payload: bytes = b"") -> bytes:
    return signed_once(c, cmd, s, payload, challenge_of(ctx, c), c.next_id())


def awaited(c: Mgmt, data: bytes, h: Host | None, limit_s: float = WAIT_S, clock=None):
    """The reply to `data` already sent, waited for up to limit_s of radio time (clock: a RadioClock; host time
    without one), the owner's session kept meanwhile; (reply or None, seconds waited)."""
    now = clock.now if clock is not None else time.monotonic
    if h is not None:
        stop_kept(h)  # the session kept by this loop's keepalives from here
    t0 = now()
    while now() - t0 < limit_s:
        r = c.listen(data, 0.1)
        if r:
            return r[0], now() - t0
        if h is not None:
            h.keepalive(**getattr(h, "hp_kw", {}))
    return None, now() - t0


def status_of(r) -> int | None:
    return None if r is None else r.get("status")


def arm_word(h: Host):
    st = read(h, TX_ARM_STATE)
    return None if st is None else (st & 0xF, st >> 16 & 0xFF)


def new_log(c: Mgmt, n0: int) -> list[str]:
    return [e[2] for e in read_log(c, n0 + 1, complete=True)]


def resets(c: Mgmt) -> int | None:
    return (stats(c) or {}).get("reset_software")


def unkeyed_disarmed_fault(ctx, h: Host, label: str) -> None:
    ts = read(h, TX_STATE)
    ctx.eq(f"{label}: unkeyed (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
    ctx.eq(f"{label}: disarmed with MAINTENANCE (TX_ARM_STATE state 0, drop reason 11)", arm_word(h), (0, MAINTENANCE))
    ctx.eq(f"{label}: the fault state with RF_NOT_KEYED (FAULT_CODE 10)", read(h, FAULT_CODE), RF_NOT_KEYED)


@test("T-A1-36", whole=True)
def t_a1_36(ctx: Ctx):
    """With forward power held above P_rf_off after the unkey, RESTART while keyed unkeys and disarms, does not reset,
    logs the event, enters the fault state with RF_NOT_KEYED and replies with status 59 after t_reset_wait (2 s);
    UPDATE_ACTIVATE (after a verified transfer) and ROLLBACK in the same state get 59 as well (A1.9)."""
    from .t_update import facts, good_package, secret, updating
    needs(ctx)
    why = rf_held_part(ctx)
    if why:
        ctx.part(f"T-A1-36: {why}")
        return
    s = secret(ctx)
    prev = threshold_mode(ctx)
    clock = RadioClock(ctx)
    try:
        with Mgmt(ctx.net) as c:
            n0, r0 = last_seq(c), resets(c)
        with Host(ctx.net) as h:
            keyed_with_rf(ctx, h)
            with Mgmt(ctx.net) as c:
                data = signed(ctx, c, s, "RESTART")
                post_keyed(c, data, h)
                r, dt = awaited(c, data, h, clock=clock)
            ctx.eq("RESTART while keyed with RF held: status 59", status_of(r), STATUS_RF_NOT_GONE)
            ctx.check(f"the 59 after t_reset_wait ({T_RESET_WAIT_S:g} s of radio time)", r is not None and
                      dt >= T_RESET_WAIT_S - 0.1, f"{dt:.2f} s")
            unkeyed_disarmed_fault(ctx, h, "RESTART")
        with Mgmt(ctx.net) as c:
            ctx.eq("no reset (GET_STATS reset_software unchanged)", resets(c), r0)
            lines = new_log(c, n0)
        ctx.check("the refusal logged (a new READ_LOG entry naming the reset)", any("reset" in x.lower() for x in lines),
                  f"{lines[-4:]}")
        with updating(ctx, s, restart_at_end=False) as u:
            data = signed(ctx, u.c, s, "ROLLBACK")  # first: a staged update makes ROLLBACK 58 (0064)
            u.c.post(data)
            r, dt = awaited(u.c, data, None, clock=clock)
            if status_of(r) in (55, 58):
                ctx.part(f"ROLLBACK with RF still present: no image here that ROLLBACK accepts (status {status_of(r)})")
                ctx.no_pass = True
            else:
                ctx.eq("ROLLBACK with RF still present: status 59", status_of(r), STATUS_RF_NOT_GONE)
            run, other, ver, lay = facts(ctx, u)
            img, hdr, _ = good_package(ctx, other, ver, 36)
            st, step = u.full(img, hdr)
            if ctx.eq(f"an update of slot {other} transferred and verified", (st, step), (0, "verified")):
                data = signed(ctx, u.c, s, "UPDATE_ACTIVATE", b"\x00")
                u.c.post(data)
                r, dt = awaited(u.c, data, None, clock=clock)
                ctx.eq("UPDATE_ACTIVATE with RF still present: status 59", status_of(r), STATUS_RF_NOT_GONE)
            u.req("UPDATE_ABORT")
    finally:
        put_back(ctx, prev)


@test("T-A1-41", whole=True)
def t_a1_41(ctx: Ctx):
    """With forward power held above P_rf_off, FACTORY_RESET while keyed gets status 59 and changes nothing of Table
    A1-4: the secret still works, no first-secret window opens, and C-1, C-2, C-6, C-7 and the TCI port (GET_CONFIG)
    are unchanged; the attempt is logged (A1.6a). The items of Table A1-4 change only with the reset (A1.6a
    "Atomicity"): until it starts they keep their old values, and a power loss before it leaves them (atomicity_case:
    a FACTORY_RESET accepted and waiting for RF gone, read from another host, then power cut before the reset). What
    the reset then restores and keeps is judged in T-A1-39, not here (spec 2ea763d3): a note."""
    from .t_store import get_config
    from .t_update import secret
    needs(ctx)
    why = rf_held_part(ctx)
    if why:
        ctx.notes.append("what FACTORY_RESET restores and keeps (Table A1-4): judged in T-A1-39 (A1.6a), not here")
        ctx.part(f"T-A1-41 (the 59 with RF held, and the atomicity case in the reset's wait for RF gone): {why}")
        return
    s = secret(ctx)
    prev = threshold_mode(ctx)
    try:
        with Mgmt(ctx.net) as c:
            n0, conf0 = last_seq(c), get_config(c)
        with Host(ctx.net) as h, Mgmt(ctx.net) as c:
            keyed_with_rf(ctx, h)
            data = signed(ctx, c, s, "FACTORY_RESET")
            post_keyed(c, data, h)
            r, dt = awaited(c, data, h)
            ctx.eq("FACTORY_RESET while keyed with RF held: status 59", status_of(r), STATUS_RF_NOT_GONE)
            # from the same source: its verified FACTORY_RESET holds the write session (A1.10)
            ok = c.authed("END_WRITE_SESSION", s)
            ctx.eq("the secret still works (an authenticated END_WRITE_SESSION: 0)", status_of(ok), 0)
            first = c.req("SET_FIRST_SECRET", bytes(32))  # A1.4's retransmission (the DHCP borrow, T-A1-99)
            ctx.check("no first-secret window opened (SET_FIRST_SECRET refused)", first is not None and
                      first.get("status") != 0, f"{first}")
            ctx.eq("Table A1-4's configuration unchanged (GET_CONFIG: C-1, C-2, C-6, C-7, the TCI port)",
                   get_config(c), conf0)
            lines = new_log(c, n0)
        ctx.check("the attempt logged (a new READ_LOG entry naming the reset)", any("reset" in x.lower() for x in lines),
                  f"{lines[-4:]}")
        ctx.notes.append("what FACTORY_RESET restores and keeps (Table A1-4): judged in T-A1-39 (A1.6a), not here")
        atomicity_case(ctx, s, conf0)
    finally:
        put_back(ctx, prev)


def atomicity_case(ctx, s: bytes, conf0: dict):
    """T-A1-41, A1.6a "Atomicity": the items of Table A1-4 change only with the reset. A's FACTORY_RESET while keyed with
    forward power held is accepted and waits for RF gone (A1.9 step 2), so the reset has not started: host B's
    GET_CONFIG and IDENTIFY then show the old values (the secret set, no first-secret window); the power is cut inside
    t_reset_wait, before the reset; after the start Table A1-4 is as before, the secret works, no window is open and
    no software reset was counted. Nothing changes, so nothing is put back; normal sensors and a power cycle end it."""
    from .mgmt import req_retransmit
    from .p2 import wait_reachable
    from .t_m3_faults import leave, sensors
    from .t_store import get_config, tlv
    label = "a power loss before the FACTORY_RESET's reset"

    def ident(c):
        return tlv((req_retransmit(c, "IDENTIFY") or {"payload": b""})["payload"])

    leave(ctx)  # the first half left forward power held after its 59 (RF while unkeyed): normal sensors, a power cycle
    clock = RadioClock(ctx)
    with Mgmt(ctx.net) as c:
        r0 = resets(c)
    with Host(ctx.net) as h, Mgmt(ctx.net) as a, Mgmt(ctx.net, idx=1) as b:
        keyed_with_rf(ctx, h)
        data = signed(ctx, a, s, "FACTORY_RESET")
        t0 = clock.now()
        post_keyed(a, data, h)
        a.listen(data, 0.2)  # the wait for RF gone: no reply yet (or status 1)
        conf_b, id_b = get_config(b), ident(b)
        ctx.eq("before the reset starts (A's FACTORY_RESET waiting for RF gone): Table A1-4 as before (B's GET_CONFIG)",
               conf_b, conf0)
        ctx.eq("before the reset starts: the secret set and no first-secret window (B's IDENTIFY tags 11, 12)",
               (id_b.get(11, b"\x00")[:1] != b"\x00", id_b.get(12, b"\x00")[:1]), (True, b"\x00"))
        waited = clock.now() - t0
        inside = ctx.check("the power cut inside t_reset_wait, before the reset could start",
                           waited < T_RESET_WAIT_S - 0.3, f"{waited:.2f} s after the request")
        h.running = False
        if inside:
            ctx.fixture("power.cycle")
    sensors(ctx, fwd_power_mw=0)
    if not inside:
        leave(ctx)
        return
    wait_reachable(ctx, label, 40)
    with Mgmt(ctx.net) as c:
        ctx.eq(f"after {label}: Table A1-4 as before (GET_CONFIG)", get_config(c), conf0)
        ok = c.authed("END_WRITE_SESSION", s)
        ctx.eq(f"after {label}: the secret still works (an authenticated END_WRITE_SESSION: 0)", status_of(ok), 0)
        ctx.eq(f"after {label}: no first-secret window (IDENTIFY tag 12)", ident(c).get(12, b"\x00")[:1], b"\x00")
        ctx.eq(f"after {label}: no reset was made (GET_STATS reset_software unchanged)", resets(c), r0)
    leave(ctx)


@test("T-A1-49", whole=True)
def t_a1_49(ctx: Ctx):
    """With forward power decaying slowly after the unkey, a RESTART while keyed is accepted; during its wait for RF
    gone a second RESTART from another host gets status 1 and a FACTORY_RESET gets 35, and an arm request of the owner
    during the wait gets MAINTENANCE before t_blank after the unkey, IN_FAULT once RF_NOT_KEYED is in force (spec
    a2674239; B10.2 item 3); exactly one reset follows (GET_STATS reset_software
    + 1), and the secret and the configuration of Table A1-4 are unchanged (A1.9). The decay: forward power held during
    the other host's requests and the arm, then set to 0 within t_reset_wait."""
    from .p2 import ARM_MAGIC, TX_ARM, need_token, value, wait_reachable
    from .t_m3_faults import sensors
    from .t_store import get_config
    from .t_update import secret
    needs(ctx, "net.hosts")
    why = rf_held_part(ctx)
    if why:
        ctx.part(f"T-A1-49: {why}")
        return
    s = secret(ctx)
    prev = threshold_mode(ctx)
    clock = RadioClock(ctx)
    try:
        with Mgmt(ctx.net) as c:
            r0, conf0 = resets(c), get_config(c)
        with Host(ctx.net) as h, Mgmt(ctx.net) as a, Mgmt(ctx.net, idx=1) as b:
            o = keyed_with_rf(ctx, h)
            data = signed(ctx, a, s, "RESTART")
            t0 = clock.now()
            post_keyed(a, data, h)
            a.listen(data, 0.2)  # nothing yet: the reply waits for RF gone
            # the 1 itself is judged: one send with its own wait (send_retransmit would retransmit on past a reset's 1,
            # fw-m2 N2, and meet the reset); it must come inside t_reset_wait anyway
            rb = b.authed("RESTART", s, timeout=0.5)
            ctx.eq("during the wait: a RESTART from another host gets status 1", status_of(rb), STATUS_IN_PROGRESS)
            fb = b.authed("FACTORY_RESET", s)
            ctx.eq("during the wait: a FACTORY_RESET from another host gets status 35", status_of(fb), STATUS_BUSY)
            h.keepalive(**dict(o.hp, ptt=False))
            st = value(h.write([(TX_ARM, need_token(ctx, h) ^ ARM_MAGIC)]), TX_ARM_STATE)
            fc = read(h, FAULT_CODE)
            want = arm_wanted(fc)
            ctx.eq(f"during the wait: the owner's arm request gets {'IN_FAULT' if want == ARM_IN_FAULT else 'MAINTENANCE'} "
                   f"(FAULT_CODE {fc}: IN_FAULT once RF_NOT_KEYED is in force, else MAINTENANCE; spec a2674239)",
                   arm_reject(st), (0, want))
            ctx.notes.append("T-A1-49's MAINTENANCE before t_blank (10 ms after the unkey): not reachable by a host's arm "
                             "after the RESTART's reply wait; the arm here judges the state it meets")
            ctx.check("all three inside t_reset_wait", clock.now() - t0 < T_RESET_WAIT_S - 0.2, f"{clock.now() - t0:.2f} s")
            sensors(ctx, fwd_power_mw=0)  # the slow decay ends: RF gone
            r, dt = awaited(a, data, None, clock=clock)
            ctx.eq("the accepted RESTART's reply once RF is gone: status 0", status_of(r), 0)
        wait_reachable(ctx, "the RESTART", 40)
        with Mgmt(ctx.net) as c:
            r1 = resets(c)
            ctx.eq("exactly one reset (GET_STATS reset_software + 1)", None if None in (r0, r1) else r1 - r0, 1)
            ok = c.authed("END_WRITE_SESSION", s)
            ctx.eq("the secret unchanged (an authenticated END_WRITE_SESSION: 0)", status_of(ok), 0)
            ctx.eq("the configuration of Table A1-4 unchanged (GET_CONFIG)", get_config(c), conf0)
    finally:
        put_back(ctx, prev)


@test("T-A1-51", whole=True)
def t_a1_51(ctx: Ctx):
    """With forward power decaying slowly, host A's RESTART while keyed is accepted: A's repeat during the wait gets
    status 1; B's RESTART during the wait gets 1, and B's stored reply of an earlier request is unchanged. With forward
    power held for t_reset_wait, A gets 59, and both A's repeat and B's retried RESTART are answered with 59; no reset
    follows (A1.4, A1.9; 0022 §87 item 3). 'A repeat after the reply gets the stored 0' needs a reset that does not
    follow its reply at once: a part where it does (the reference model)."""
    from .t_m3_faults import sensors
    from .t_update import secret
    needs(ctx, "net.hosts")
    why = rf_held_part(ctx)
    if why:
        from .t_update import secret
        ctx.part(f"T-A1-51 (the wait with RF decaying, the 59 with RF held): {why}")
        if not repeat_after_zero(ctx, secret(ctx)):
            ctx.part("A's repeat after the 0 reply gets the stored 0 until the reset: not judged here (see the notes)")
        return
    s = secret(ctx)
    prev = threshold_mode(ctx)
    clock = RadioClock(ctx)
    try:
        with Mgmt(ctx.net) as c:
            r0 = resets(c)
        with Host(ctx.net) as h, Mgmt(ctx.net) as a, Mgmt(ctx.net, idx=1) as b:
            keyed_with_rf(ctx, h)
            data = signed(ctx, a, s, "RESTART")
            t0 = clock.now()
            post_keyed(a, data, h)
            a.listen(data, 0.2)
            rep = a.raw(data, 0.3)  # A's repeat, byte for byte, during the wait
            ctx.eq("A's repeat during the wait: status 1", status_of(rep[0] if rep else None), STATUS_IN_PROGRESS)
            # B's earlier request: the GET_CHALLENGE its RESTART uses, the last reply stored for B (A1.4); its repeat
            # within 5 s gives the same challenge from the stored reply, a new one if executed again
            from .mgmt import CMD, build
            cdata = build(CMD["GET_CHALLENGE"], b"", b.next_id())
            cr = b.raw(cdata, 0.5)
            ch = cr[0]["payload"] if cr and cr[0].get("status") == 0 else bytes(16)
            bdata = signed_once(b, "RESTART", s, b"", ch, b.next_id())
            rb = b.raw(bdata, 0.3)
            ctx.eq("B's RESTART during the wait: status 1", status_of(rb[0] if rb else None), STATUS_IN_PROGRESS)
            again = b.raw(cdata, 0.3)
            ctx.check("B's stored reply unchanged by the status 1: its GET_CHALLENGE repeated within 5 s gets the "
                      "same challenge (the stored reply; not stored over by the 1)", bool(cr) and bool(again) and
                      again[0].get("payload") == cr[0].get("payload"),
                      f"first {cr[0].get('payload') if cr else None}, repeat {again[0].get('payload') if again else None}")
            ctx.check("all inside t_reset_wait", clock.now() - t0 < T_RESET_WAIT_S - 0.2, f"{clock.now() - t0:.2f} s")
            r, dt = awaited(a, data, h, clock=clock)
            ctx.eq("with RF held for t_reset_wait: A gets 59", status_of(r), STATUS_RF_NOT_GONE)
            rep = a.raw(data, 0.5)
            ctx.eq("A's repeat after the 59: the stored 59", status_of(rep[0] if rep else None), STATUS_RF_NOT_GONE)
            bdata = signed(ctx, b, s, "RESTART")  # its retry is a new request (the status 1 was not stored, A1.9)
            b.post(bdata)
            rb, _ = awaited(b, bdata, h, clock=clock)
            ctx.eq("B's retried RESTART after the refusal: 59", status_of(rb), STATUS_RF_NOT_GONE)
            sensors(ctx, fwd_power_mw=0)
        with Mgmt(ctx.net) as c:
            ctx.eq("no reset followed (GET_STATS reset_software unchanged)", resets(c), r0)
        if not repeat_after_zero(ctx, s):
            ctx.part("A's repeat after the 0 reply gets the stored 0 until the reset: the reference model resets as "
                     "it replies, so no repeat can come in between")
    finally:
        put_back(ctx, prev)


def repeat_after_zero(ctx, s) -> bool:
    """T-A1-51: 'A's repeat after the 0 reply gets the stored 0 until the reset' where the reset does not follow the
    reply at once (not the reference model): unkeyed, no forward power, A's RESTART answered 0, its repeat sent at once,
    byte for byte; answered before the reset, it must be the stored 0 (the same id). True where judged; False where
    not (the model; or no answer to the repeat, the reset first: noted). The radio is waited for after the reset."""
    from .core import is_model
    from .p2 import wait_reachable
    from .t_m3_faults import sensors
    if is_model(ctx.endpoint):
        return False
    sensors(ctx, fwd_power_mw=0)
    with Mgmt(ctx.net) as a:
        data = signed(ctx, a, s, "RESTART")
        r = a.raw(data, 2.0)
        if not ctx.eq("unkeyed, no RF: A's RESTART answered 0", status_of(r[0] if r else None), 0):
            return False
        rep = a.raw(data, 0.3)
    wait_reachable(ctx, "the RESTART after A's 0 reply", 40)
    if not rep:
        ctx.notes.append("A's repeat after the 0 reply: no answer, the reset came first (not judged)")
        return False
    ctx.eq("A's repeat after the 0 reply, before the reset: the stored 0 (the same request id)",
           (status_of(rep[0]), rep[0].get("id")), (0, r[0].get("id")))
    return True


ABANDON_NOT_MADE = "restart not made"  # the model's entry: 'update abandoned: restart not made, RF present (A1.9)'


def abandon_judgement(lines: list[str]) -> tuple[bool, str]:
    """T-A1-37's log: a new entry after the deadline that names the restart not made, and no 'restart: update-abandoned'
    (the start of a restart that should not have happened)."""
    made = [x for x in lines if x.startswith("restart: update-abandoned")]
    named = [x for x in lines if "abandon" in x.lower() and x not in made]
    return bool(named) and not made, f"{lines[-4:]}"


@test("T-A1-37", whole=True)
def t_a1_37(ctx: Ctx):
    """After UPDATE_BEGIN and 10 min without an update command, with forward power held above P_rf_off, the radio does
    not restart, logs it and stays in the update state and in fault (A1.8, A1.9 "RF not gone"; reference model). The
    forward power is held (sensor.set) after UPDATE_BEGIN, unkeyed: RF not keyed puts the radio in fault; then 610 s
    of radio time pass (time.advance). RF not keyed is judged only with TX unlocked (tx bit 4 = 1; the locked model
    gives no fault): on the emulator tb's simulated set is written first (tx_path, emu_calibrate; emu-keys: unlocked),
    before the update's write session."""
    from .t_emu_a3 import tx_path
    from .t_m3_faults import sensors, state
    from .t_update import SMALL, advance, facts, image, need_clock, newer, pkg, secret, updating, uptime_s
    needs(ctx)
    need_clock(ctx)
    if no_prf3_build(ctx):  # before the set, UPDATE_BEGIN and the 610 s
        ctx.part(f"T-A1-37 (no restart at the deadline while RF is not gone, A1.9): {NO_PRF3_PART}")
        return
    s = secret(ctx)
    with Host(ctx.net) as h:  # the set before UPDATE_BEGIN (SET_CALIBRATION needs no write session of another host)
        tx_path(ctx, h)
    prev = threshold_mode(ctx)
    try:
        with updating(ctx, s, restart_at_end=False) as u:
            run, other, ver, lay = facts(ctx, u)
            r = u.begin(pkg(image(SMALL, seed=37), newer(ver), other))
            if not ctx.eq("UPDATE_BEGIN accepted", status_of(r), 0):
                return
            sensors(ctx, fwd_power_mw=HOLD_MW)
            time.sleep(0.5)
            with Host(ctx.net) as h:
                f0 = state(h)
            in_fault = f0.get("safety") == 1
            if not in_fault:
                ctx.part(f"in fault: forward power held after UPDATE_BEGIN did not bring the fault state here ({f0})")
                ctx.no_pass = True
            with Mgmt(ctx.net) as c:
                n0, r0 = last_seq(c), resets(c)
            up0 = uptime_s(u)
            advance(ctx, 610)
            up = uptime_s(u)
            ctx.check("no restart at the 10-minute deadline with RF present (uptime goes on)",
                      up is not None and up0 is not None and up >= up0 + 600, f"uptime {up0} -> {up} s")
            with Mgmt(ctx.net) as c:
                ctx.eq("no reset (GET_STATS reset_software unchanged)", resets(c), r0)
                ok, detail = abandon_judgement(new_log(c, n0))
            ctx.check("logged: the abandonment without the restart (a new READ_LOG entry; no 'restart: update-abandoned')",
                      ok, detail)
            ctx.eq("still in the update state: UPDATE_BEGIN gets 58 (A1.8, until a restart)",
                   status_of(u.begin(pkg(image(SMALL, seed=38), newer(ver), other))), 58)
            if in_fault:
                with Host(ctx.net) as h:
                    f1 = state(h)
                ctx.eq("still in fault (SAFETY_STATE 1, FAULT_CODE as before)", (f1.get("safety"), f1.get("code")),
                       (1, f0.get("code")))
    finally:
        put_back(ctx, prev)
