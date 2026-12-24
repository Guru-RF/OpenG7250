"""B7 P2 field table: the fields marked "ignored" have no effect (T-B7-01); byte 4 bits [2]-[7], the TUNE bit and byte
1401 never key or switch anything (T-B7-02); a General packet with the frequency word (byte 37 bit [3] = 0) stops DDC0
with reason 13 and keeps PTT from keying, logged, until a matching one (T-B7-06). "No effect" is judged against a
snapshot of what the radio shows: the status registers read by a write (B8.4a), DDC0 running or not, and, where
offered, hw.observe without its time.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, test
from .p2 import (LINK_STATUS, PORT_DDC, PORT_DDC0, PORT_DISC, PORT_DUC, PORT_HP, STREAM_STATUS, TX_ARM_STATE, TX_STATE,
                 WATCHDOG_STATE, Host, duc_specific, general, high_priority, need_record, value)

SNAP_REGS = (STREAM_STATUS, LINK_STATUS, TX_STATE, WATCHDOG_STATE, TX_ARM_STATE)

# (label, port, [(byte, mask)]): the rows of Tables B7-1, B7-2 and B10-1 marked ignored; a byte ignored only "until"
# a parameter is set (High Priority 1443, DUC-specific 59: P-RF-4) or "unless" more ADCs exist is left out where it
# depends; one ADC (HIS-03) is taken for DUC-specific 57-58 and High Priority 1442.
rng = lambda a, b, m=0xFF: [(i, m) for i in range(a, b + 1)]
IGNORED = [
    ("General 13-14 DDC audio port", PORT_DISC, rng(13, 14)),
    ("General 33-36 envelope PWM", PORT_DISC, rng(33, 36)),
    ("General 40-55 reserved", PORT_DISC, rng(40, 55)),
    ("General 56 Atlas bus", PORT_DISC, [(56, 0xFF)]),
    ("General 57 10 MHz reference source", PORT_DISC, [(57, 0xFF)]),
    ("General 58 bits [1]-[3] Apollo ATU, Mercury frequency, clock source", PORT_DISC, [(58, 0x0E)]),
    ("General 59 Alex enable", PORT_DISC, [(59, 0xFF)]),
    ("High Priority 4 bits [2]-[7] PTT1-3, reserved", PORT_HP, [(4, 0xFC)]),
    ("High Priority 6-8 CWX1-3", PORT_HP, rng(6, 8)),
    ("High Priority 13-328 DDC1-79 frequency", PORT_HP, rng(13, 328)),
    ("High Priority 333-344 DUC1-3 frequency", PORT_HP, rng(333, 344)),
    ("High Priority 346-348 DUC1-3 drive", PORT_HP, rng(346, 348)),
    ("High Priority 1396-1397 client control word, bits other than TUNE", PORT_HP, [(1396, 0xFF), (1397, 0xFE)]),
    ("High Priority 1398-1399 CAT port", PORT_HP, rng(1398, 1399)),
    ("High Priority 1400 transverter and audio", PORT_HP, [(1400, 0xFF)]),
    ("High Priority 1401 open-collector outputs", PORT_HP, [(1401, 0xFF)]),
    ("High Priority 1402-1403 Metis outputs, Mercury attenuator", PORT_HP, rng(1402, 1403)),
    ("High Priority 1404-1427 Alex 2-7", PORT_HP, rng(1404, 1427)),
    ("High Priority 1428-1435 Alex 0, 1 words", PORT_HP, rng(1428, 1435)),
    ("High Priority 1436-1441 step attenuators 2-7", PORT_HP, rng(1436, 1441)),
    ("High Priority 1442 step attenuator ADC1", PORT_HP, [(1442, 0xFF)]),
    ("DUC-specific 4 number of DACs", PORT_DUC, [(4, 0xFF)]),
    ("DUC-specific 6-8 sidetone", PORT_DUC, rng(6, 8)),
    ("DUC-specific 18-49 reserved", PORT_DUC, rng(18, 49)),
    ("DUC-specific 50-51 line in, mic boost", PORT_DUC, rng(50, 51)),
    ("DUC-specific 52-56 reserved", PORT_DUC, rng(52, 56)),
    ("DUC-specific 57-58 RX attenuator ADC1, ADC2 during TX", PORT_DUC, rng(57, 58)),
]
NEVER_KEY = [("High Priority 4 bits [2]-[7]", [(4, 0xFC)]), ("the TUNE bit (1397 bit [0])", [(1397, 0x01)]),
             ("byte 1401", [(1401, 0xFF)])]


def with_bytes(base: bytes, sets: list[tuple[int, int]]) -> bytes:
    """base with each (byte, mask) ORed in."""
    b = bytearray(base)
    for i, m in sets:
        b[i] |= m
    return bytes(b)


def strip_time(o):
    """hw.observe without its time stamps (the rest is the state compared)."""
    if isinstance(o, dict):
        return {k: strip_time(v) for k, v in o.items() if "t_us" not in k}
    if isinstance(o, list):
        return [strip_time(v) for v in o]
    return o


def snapshot(ctx, h: Host) -> dict:
    """What the radio shows: the status registers (one write, B8.4a), DDC0 running, hw.observe where offered."""
    ans = h.write([(r, 0) for r in SNAP_REGS])
    snap = {f"{r:#06x}": value(ans, r) for r in SNAP_REGS}
    snap["DDC0 running"] = any(p == PORT_DDC0 for p, _, _ in h.recv_alive(0.15, PORT_DDC0))
    if "hw.observe" in ctx.endpoint.get("fixtures", []):
        snap["hw.observe"] = strip_time(ctx.fixture("hw.observe") or {})
    return snap


def diff(a: dict, b: dict) -> list[str]:
    return sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k))


def send_field(h: Host, port: int, sets):
    if port == PORT_DISC:
        h.send(PORT_DISC, with_bytes(general(), sets))
    elif port == PORT_HP:
        h.send(PORT_HP, with_bytes(high_priority(run=True, **h.hp_kw), sets))
    else:
        h.send(PORT_DUC, with_bytes(duc_specific(), sets))
    h.recv(0.05)


@test("T-B7-01")
def t_b7_01(ctx: Ctx):
    """Every field marked "ignored" in Tables B7-1, B7-2 and B10-1 has no effect: each row set to all ones in one
    packet of its own, the snapshot (status registers, DDC0, hw.observe) the same as before; the packet with the row
    back at 0 after it (B7, B1.7)."""
    with Host(ctx.net) as h:
        h.start()
        h.recv_alive(0.2)
        base = snapshot(ctx, h)
        changed = []
        for label, port, sets in IGNORED:
            send_field(h, port, sets)
            now = snapshot(ctx, h)
            if diff(base, now):
                changed.append((label, diff(base, now)))
            send_field(h, port, [])  # the row at 0 again
        ctx.check(f"none of the {len(IGNORED)} ignored rows changed what the radio shows", not changed, f"{changed[:4]}")
        h.stop()


@test("T-B7-02", whole=True)
def t_b7_02(ctx: Ctx):
    """High Priority byte 4 bits [2]-[7], the TUNE bit and byte 1401 never key or switch anything (B7; 0007 rule 4,
    Decision 6): under an arm where TX is unlocked, each set with PTT 0: not keyed and the snapshot unchanged (no relay,
    no pin). Where TX is locked the snapshot is judged and "under an arm" is a part."""
    from .t_emu_a3 import arm, tx_path, up
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)  # before the session: on the emulator tb's simulated set written first
        pairs = up(h, mode_class=1)
        if unlocked:
            st = arm(ctx, h, pairs)
            ctx.check("armed (TX unlocked)", st is not None and st[0] == 1, f"{st}")
        else:
            ctx.part("never keys under an arm: TX locked here (record tx bit 4 = 0)")
        h.recv_alive(0.1)
        base = snapshot(ctx, h)
        for label, sets in NEVER_KEY:
            send_field(h, PORT_HP, sets)
            h.recv(0.05)
            now = snapshot(ctx, h)
            ctx.eq(f"{label}: not keyed (TX_STATE bit 0)", (now.get(f"{TX_STATE:#06x}") or 0) & 1, 0)
            ctx.eq(f"{label}: nothing switched (registers, DDC0, hw.observe as before)", diff(base, now), [])
            send_field(h, PORT_HP, [])
        h.stop()


@test("T-B7-06", whole=True)
def t_b7_06(ctx: Ctx):
    """A General packet whose byte 37 bit [3] differs from discovery byte 21 stops DDC0 with STREAM_STATUS reason 13,
    keeps PTT from keying and is logged; a General packet with the matching bit ends it (B3.8, Table B7-1). PTT under
    an arm where TX is unlocked, else a part."""
    from .mgmt import Mgmt, read_log
    from .t_a2 import KeptAlive
    from .t_emu_a3 import arm, tx_path, up
    with Mgmt(ctx.net) as c:
        s0 = max([e[0] for e in read_log(c, complete=True)], default=-1)
    with Host(ctx.net) as h:
        unlocked = tx_path(ctx, h)  # before the session: on the emulator tb's simulated set written first
        d = h.discover()
        ctx.eq("discovery byte 21: the phase word (1)", d[0][21] if d else None, 1)
        pairs = up(h, mode_class=1)
        armed = False
        if unlocked:
            st = arm(ctx, h, pairs)
            armed = ctx.check("armed (TX unlocked)", st is not None and st[0] == 1, f"{st}")
        # the entries since the test began (a few pages): the session's own lines are older; the session (and its
        # arm) kept alive across the read (a slow emulator: T-A2-09's watchdog end, 13 Dec)
        with KeptAlive(h), Mgmt(ctx.net) as c:
            s0 = max([e[0] for e in read_log(c, s0 + 1, complete=True)], default=s0)
        h.send(PORT_DISC, general(pa=True, b37=0x00))  # bit [3] = 0: the frequency word, a mismatch
        h.recv(0.1)
        ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
        ctx.eq("the mismatch: STREAM_STATUS DDC0 reason 13", None if ss is None else ss & 0x7F, 13)
        ctx.eq("and DDC0 does not run", any(p == PORT_DDC0 for p, _, _ in h.recv_alive(0.2, PORT_DDC0)), False)
        if armed:
            h.keepalive(**dict(h.hp_kw, ptt=True))
            h.recv(0.1)
            ts = value(h.write([(TX_STATE, 0)]), TX_STATE)
            ctx.eq("a PTT edge during the mismatch does not key", None if ts is None else ts & 1, 0)
            h.keepalive(**dict(h.hp_kw, ptt=False))
            h.recv(0.05)
        else:
            ctx.part("PTT kept from keying during the mismatch: needs an arm, TX locked here")
        with Mgmt(ctx.net) as c:
            new = [e[2] for e in read_log(c, s0 + 1, complete=True)]
        ctx.check("the mismatch logged (a new log line; the text is not fixed)", bool(new), f"{new[-3:]}")
        h.send(PORT_DISC, general(pa=True))  # bit [3] = 1 again
        h.recv(0.1)
        ss = value(h.write([(STREAM_STATUS, 0)]), STREAM_STATUS)
        ctx.check("a matching General ends it: reason 13 gone", ss is not None and ss & 0x7F != 13, f"STREAM_STATUS {ss}")
        h.stop()
