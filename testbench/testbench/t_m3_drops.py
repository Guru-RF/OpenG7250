"""T-A3-01: each arm drop event of Table A3-1 while armed and keyed unkeys, disarms, issues a new token and reports
its reason in TX_ARM_STATE [23:16] (Table B8-3). One case per row, each with a fresh armed owner keyed by PTT.

Rows run here: 1 HOST_DISARM, 2 RUN_CLEARED, 3 WATCHDOG, 4 TAKEOVER, 5 RESET (power.cycle), 8 LINK_DOWN (link.set),
11 MAINTENANCE (a C-3 change), 12 REDISCOVERY. Not run (parts): 6 and 13 FAULT (no fault entry on the reference
model), 9 SESSION_CHANGED (an address change; judged by T-A1-30 and T-B3-25 with it). Not applicable in v1.0: 7 (no
limit of Table A3-2 has the action DISARM) and 10 (a level change needs level 2, after G6).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import struct

from .core import Ctx, radio_wait, test
from .p2 import (PORT_DISC, PORT_REG, TX_ARM, TX_ARM_STATE, Host, discovery, need_token, parse_regs, value,
                 wait_reachable)
from .t_atu import read, tx_state
from .t_m3_atu import CLASS_SSB, Owner

DROP = {"HOST_DISARM": 1, "RUN_CLEARED": 2, "WATCHDOG": 3, "TAKEOVER": 4, "RESET": 5, "FAULT": 6, "LINK_DOWN": 8,
        "MAINTENANCE": 11, "REDISCOVERY": 12,  # Table B8-3
        "FAULT (TX path not blocked)": 6}  # Table A3-1 event 13: action FAULT, so the drop reason is 6 FAULT
WATCHDOG_S = 1.0  # B5.6


def keyed_owner(ctx, h: Host) -> Owner | None:
    o = Owner(ctx, h)
    o.setup(CLASS_SSB)
    o.set(ptt=True)
    o.idle(0.1)
    ts = tx_state(h)
    return o if ctx.check("keyed by PTT before the event", ts is not None and ts & 1, f"TX_STATE {ts}") else None


def judged(ctx, row: str, reader: Host, tok0: int, pairs=None):
    """After the event, read by `reader` (a host with a running session): unkeyed, disarmed with the row's reason,
    and a token other than the one before."""
    st = value(pairs or [], TX_ARM_STATE) or read(reader, TX_ARM_STATE)
    ctx.eq(f"{row}: disarmed, drop reason {DROP[row]} (TX_ARM_STATE [3:0], [23:16])",
           None if st is None else (st & 0xF, (st >> 16) & 0xFF), (0, DROP[row]))
    ts = tx_state(reader)
    ctx.eq(f"{row}: unkeyed (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
    tok = need_token(ctx, reader, pairs)
    ctx.check(f"{row}: a new token", tok != tok0, f"before {tok0:#010x}, after {tok:#010x}")


def pushed(ctx, row: str, owner: Host, got=None):
    """A3.2: the drop pushes TX_ARM_STATE with the reason at the event: a pair that reads disarmed with the row's
    reason among the register packets the owner received since the event (and `got`, pairs answered to a write)."""
    pairs = list(got or []) + sum((parse_regs(d) for _, d, _ in owner.recv(0.2, PORT_REG)), [])
    sts = [v for a, v in pairs if a == TX_ARM_STATE]
    ctx.check(f"{row}: TX_ARM_STATE pushed at the event, disarmed with reason {DROP[row]} (A3.2)",
              any(v & 0xF == 0 and (v >> 16) & 0xFF == DROP[row] for v in sts), f"{[hex(v) for v in sts]}")


def new_session(h: Host) -> list:
    """Start a session of h; the register pairs pushed at its start (the token, TX_ARM_STATE)."""
    h.start()
    pairs = []
    for _ in range(3):
        h.keepalive()
        pairs += sum((parse_regs(d) for _, d, _ in h.recv(0.1, PORT_REG)), [])
    return pairs


def in_session(ctx, row: str, event):
    """A row whose event leaves the owner's session running: read on the owner's own host. An event that answers
    False did not happen (a part noted by it): nothing is judged."""
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        if o:
            h.drain(0.05)
            got = event(ctx, o)
            if got is not False:
                pushed(ctx, row, h, got if isinstance(got, list) else None)
                judged(ctx, row, h, o.tok)
        h.stop()


def armed_session(ctx, row: str, event):
    """A row whose event must meet an armed owner that is not keyed (Table A3-1 event 13: keyed, the TX path check
    does not judge the pins the key moves, 0088): read on the owner's own host."""
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.setup(CLASS_SSB)
        o.idle(0.05)
        h.drain(0.05)
        got = event(ctx, o)
        if got is not False:
            pushed(ctx, row, h, got if isinstance(got, list) else None)
            judged(ctx, row, h, o.tok)
        h.stop()


def session_ends(ctx, row: str, event, after=None):
    """A row whose event ends the session: read by a new session of another host."""
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h)
        if not o:
            return
        h.drain(0.05)
        got = event(ctx, o)  # an event may return the register pairs it read while it waited (WATCHDOG)
        if row != "RESET":  # a reset pushes nothing before it; after it the register reads RESET (Table A3-1 event 5)
            pushed(ctx, row, h, got if isinstance(got, list) else None)
        if after:
            after(ctx)
        with Host(ctx.net) as r:
            pairs = new_session(r)
            judged(ctx, row, r, o.tok, pairs)
            r.stop()


def c3_change(ctx, o: Owner):
    """A C-3 change over the management channel (A1.6; event 11): the maximum TX time 1 s tighter, then back."""
    from .mgmt import config_tlv, req_retransmit, tlv
    from .t_update import updating
    s = ctx.__dict__.get("_m3_secret")
    if s is None:
        ctx.part(f"row 11 MAINTENANCE: no C-3 change without the management secret ({ctx.__dict__.get('_m3_why')})")
        return False
    got = []  # the owner's register pairs, read around the change: the management exchange holds no read of the
    # owner's socket, so on a slow emulator its DDC0 stream could fill the receive buffer and drop the push
    with updating(ctx, s, restart_at_end=False) as u:
        conf = tlv((req_retransmit(u.c, "GET_CONFIG") or {"payload": b""})["payload"])
        ms = struct.unpack(">I", ctx.got(conf.get(7), "GET_CONFIG tag 7 (C-3 maximum TX time)"))[0]
        o.h.drain(0.02)  # the stream so far (no push yet: the change has not been made)
        r = u.req("SET_CONFIG", config_tlv((7, struct.pack(">I", ms - 1000))))
        ctx.eq("MAINTENANCE: the C-3 change answered 0", r["status"] if r else None, 0)
        got += sum((parse_regs(d) for _, d, _ in o.h.recv(0.1, PORT_REG)), [])
        o.h.keepalive(**o.hp)
        r = u.req("SET_CONFIG", config_tlv((7, struct.pack(">I", ms))))
        ctx.eq("MAINTENANCE: the C-3 limit put back toward its built-in value: 0", r["status"] if r else None, 0)
        got += sum((parse_regs(d) for _, d, _ in o.h.recv(0.1, PORT_REG)), [])
    return got


@test("T-A3-01", whole=True)
def t_a3_01(ctx: Ctx):
    fx = ctx.endpoint.get("fixtures", [])
    from .core import Skip
    from .t_update import secret
    try:  # before anything is keyed: a SET_FIRST_SECRET in the open window is a write of its own
        ctx.__dict__["_m3_secret"] = secret(ctx)
    except Skip as e:
        ctx.__dict__["_m3_why"] = str(e)
    in_session(ctx, "HOST_DISARM", lambda c, o: o.write([(TX_ARM, 0)], 0.2))  # its answer may carry the push
    session_ends(ctx, "RUN_CLEARED", lambda c, o: o.h.stop(settle=0))  # no read: the push stays for pushed()
    # the owner falls silent; its socket is read meanwhile, keeping the register pairs: unread, a second of DDC0
    # streaming can fill the UDP receive buffer, and the TX_ARM_STATE push at the watchdog's end is dropped (about one
    # run in three on the model)
    session_ends(ctx, "WATCHDOG", lambda c, o: (o.h.mute(), sum((parse_regs(d) for _, d, _ in
                                                                o.h.recv(WATCHDOG_S + 0.5, PORT_REG)), []))[1])

    in_session(ctx, "MAINTENANCE", c3_change)  # before the power cycle below
    with Host(ctx.net) as h, Host(ctx.net) as b:  # 4: B's C&C takes the session over
        o = keyed_owner(ctx, h)
        if o:
            h.drain(0.05)
            pairs_b = new_session(b)
            pushed(ctx, "TAKEOVER", h)  # the old owner gets the final TX_ARM_STATE (A2.4 step 1 copies)
            judged(ctx, "TAKEOVER", b, o.tok, pairs_b)
            b.stop()

    if "power.cycle" in fx:
        session_ends(ctx, "RESET", lambda c, o: c.fixture("power.cycle"),
                     after=lambda c: wait_reachable(c, "T-A3-01 RESET"))
    else:
        ctx.part("row 5 RESET: no power.cycle here")
    if "link.set" in fx:
        def down(c, o):
            from .t_b5_more import link
            c.fixture("link.set", speed=10)  # renegotiated below 100 Mbit/s (B5.8)
            radio_wait(c, 0.2)
            link(c, 100)  # and up at 100 Mbit/s before the next session (a renegotiation, emulator a33fd61)
        session_ends(ctx, "LINK_DOWN", down)
    else:
        ctx.part("row 8 LINK_DOWN: no link.set here")
    in_session(ctx, "REDISCOVERY", lambda c, o: o.h.send(PORT_DISC, discovery()))  # no read: the push stays
    if "sensor.set" in fx and "power.cycle" in fx:
        from .t_m3_faults import HOT_MC, NORMAL, sensors

        def fault(c, o):  # a PA above T4 (Table A3-2: FAULT PA_OVERTEMP; A3.5 entry)
            sensors(c, pa_temp_mc=HOT_MC)
            radio_wait(c, 0.05)  # no read: the push stays for pushed()
        try:
            in_session(ctx, "FAULT", fault)
        finally:  # the fault state ends with a reset (no 10 s hold-off for the next rows and tests)
            sensors(ctx, **NORMAL)
            ctx.fixture("power.cycle")
            wait_reachable(ctx, "T-A3-01 after the FAULT row", 40)
    else:
        ctx.part("row 6 FAULT: no sensor.set or power.cycle here to enter and leave the fault state")
    if "gpio.force" in fx and "power.cycle" in fx:
        from .t_a3 import TX_PINS
        pin = "PB14"  # Table A3-6b: a TX-side pin the check judges armed and unkeyed (T-A3-61)

        def unblocked(c, o):  # its level held at the other value from outside for 30 ms (>= 20 ms counts, A3.6b)
            c.fixture("gpio.force", pin=pin, level=1 - TX_PINS[pin], target="idr")
            radio_wait(c, 0.03)
        try:
            armed_session(ctx, "FAULT (TX path not blocked)", unblocked)
        finally:  # class 2: the fault state ends with a reset, the force released first
            ctx.fixture("gpio.force", pin=pin, level=None, target="idr")
            ctx.fixture("power.cycle")
            wait_reachable(ctx, "T-A3-01 after row 13", 40)
    else:
        ctx.part("row 13 FAULT (a TX path found not blocked, A3.7): needs gpio.force (the emulator) and power.cycle, "
                 "to hold a pin of Table A3-6b at the other level while armed and unkeyed")
    ctx.part("row 9 SESSION_CHANGED: an address change while armed and keyed; T-A1-30 and T-B3-25 judge it")
    ctx.notes.append("row 7 has no limit with the action DISARM in this version, row 10 needs level 2 (after G6)")
