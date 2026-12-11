"""T-A1-35: an address change by DHCP while armed and keyed (A1.11a; Table A3-1 event 9). On the emulator with its DHCP
server (dhcp.start, dhcp.offer, dhcp.nak, dhcp.stop for the lease's end; ip.conflict for the conflict) and an image
that keys (the 0129 emu-keys build); skipped with the reason elsewhere (the reference model has no DHCP server).

Each case: a lease of LEASE_S from the bench's server after a power cycle in DHCP mode, an owner armed and keyed by
PTT, then the event. Judged: unkeyed, then the arm dropped with SESSION_CHANGED (the TX_STATE push before the
TX_ARM_STATE push), the session ended, and the address: the new one in use after a renewal with another address, the
old one no longer answering after the lease's end, a DHCPNAK or a conflict. A renewal with the same address and
netmask changes nothing (still keyed and armed after it). "Only after RF is gone" is a part, as in T-A1-30: the
address's time against the RF off needs the emulator's sock.log and hw.trace.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

from .core import Ctx, RadioClock, Skip, test
from .p2 import TX_ARM_STATE, TX_STATE, Host, reread_endpoint, wait_reachable

LEASE_S = 20  # renewal at T1 = 10 s (RFC 2131 4.4.5)
EVENT_S = 30.0  # radio time for the event to show: past T1 for a renewal, past the lease for its end
DROP_SESSION_CHANGED = 9  # TX_ARM_STATE [23:16] (Table B8-3)


def judge_drop(pushes) -> tuple[bool, int | None, str]:
    """(the TX_STATE push showing unkeyed came before the TX_ARM_STATE push showing the drop, the drop reason, detail)."""
    un = next((i for i, (a, v) in enumerate(pushes) if a == TX_STATE and v & 1 == 0), None)
    dr = next((i for i, (a, v) in enumerate(pushes) if a == TX_ARM_STATE and v & 0xF == 0), None)
    reason = None if dr is None else pushes[dr][1] >> 16 & 0xFF
    return None not in (un, dr) and un < dr, reason, f"pushes {[(hex(a), v) for a, v in pushes]}"


def watch(ctx, h: Host, o, limit_s: float, stop_at_drop: bool = True) -> list[tuple[int, int]]:
    """The owner's pushes for limit_s of radio time, PTT held; stops at the first drop where stop_at_drop."""
    import time
    from .t_radio_bodies import queued_pushes
    clock, wall0 = RadioClock(ctx), time.monotonic()
    t0, pushes = clock.now(), []
    while clock.now() - t0 < limit_s and time.monotonic() - wall0 < 12 * limit_s + 60:
        h.keepalive(**dict(o.hp, ptt=True))
        pushes += queued_pushes(h)
        if stop_at_drop and any(a == TX_ARM_STATE and v & 0xF == 0 for a, v in pushes):
            break
        time.sleep(0.02)
    return pushes


def leased(ctx) -> str | None:
    """dhcp.start with a short lease, a power cycle in DHCP mode: the leased address, or None."""
    from .t_dhcpmode import LEASED
    from .t_linklocal import current_ip
    ctx.fixture("dhcp.start", lease_s=LEASE_S)
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle with the DHCP server", 60)
    reread_endpoint(ctx)
    return current_ip(ctx) if current_ip(ctx) == LEASED else None


OTHER = 20  # the last byte of the address a renewal moves the radio to, in dhcp.start's subnet

# (label, the event, what follows: "moves" to OTHER, "stops" using the address, or "kept")
CASES = [("a renewal with another address", lambda ctx, other: ctx.fixture("dhcp.offer", address=other), "moves"),
         ("the lease's end without a new one", lambda ctx, other: ctx.fixture("dhcp.stop"), "stops"),
         ("a DHCPNAK to the renewal", lambda ctx, other: ctx.fixture("dhcp.nak", count=1), "stops"),
         ("an address conflict", lambda ctx, other: ctx.fixture("ip.conflict", action="raise"), "stops"),
         ("a renewal with the same address and netmask", lambda ctx, other: None, "kept")]


@test("T-A1-35", whole=True)
def t_a1_35(ctx: Ctx):
    """A1.11a: while armed and keyed, a DHCP renewal with another address, the lease's end, a DHCPNAK and an address
    conflict each unkey, drop the arm with SESSION_CHANGED and end the session, and the radio takes the new address
    (or stops using the old one); a renewal with the same address and netmask changes nothing."""
    from .t_dhcpmode import NET
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    from .t_radio_bodies import keyed_owner
    from .t_setip import begin, end
    from .t_stored import silent_at
    from .t_linklocal import current_ip
    ctx.need("dhcp.server")
    s = begin(ctx, "dhcp.server")
    other = NET + str(OTHER)
    try:
        with Host(ctx.net) as h:
            if not tx_path(ctx, h):
                raise Skip("an address change by DHCP while keyed: " + EMU_KEYS + LOCKED)
        for label, event, then in CASES:
            if label == "an address conflict" and "ip.conflict" not in ctx.endpoint.get("fixtures", []):
                ctx.part(f"{label}: not run, the endpoint offers no ip.conflict")
                continue
            ip = leased(ctx)
            if not ctx.check(f"{label}: a lease from the bench's server", ip is not None, current_ip(ctx)):
                continue
            old_net = ctx.net
            with Host(ctx.net) as h:
                o = keyed_owner(ctx, h)
                try:
                    event(ctx, other)
                    pushes = watch(ctx, h, o, EVENT_S, stop_at_drop=then != "kept")
                    if then == "kept":
                        detail = judge_drop(pushes)[2]
                        ctx.check(f"{label}: nothing changes (no unkey, no drop over {EVENT_S:g} s, past the renewal)",
                                  not any(a == TX_ARM_STATE and v & 0xF == 0 for a, v in pushes) and
                                  not any(a == TX_STATE and v & 1 == 0 for a, v in pushes), detail)
                        continue
                    ok, reason, detail = judge_drop(pushes)
                    ctx.check(f"{label}: unkeyed, then the arm dropped (the TX_STATE push before the TX_ARM_STATE push)",
                              ok, detail)
                    ctx.eq(f"{label}: the drop reason SESSION_CHANGED", reason, DROP_SESSION_CHANGED)
                finally:
                    o.set(ptt=False)
                    h.running = False
                    h.stop()
            if then == "moves":
                wait_reachable(ctx, f"{label}: the new address", 40)
                reread_endpoint(ctx)
                ctx.eq(f"{label}: the radio uses the new address", current_ip(ctx), other)
            silent_at(ctx, old_net, f"{label}: nothing answers at the old address {ip}")
            ctx.fixture("dhcp.stop")
        ctx.part("the address taken or given up only after RF is gone (forward power below P_rf_off or t_rf_off "
                 "passed): its time against the RF off needs the emulator's sock.log and hw.trace (as T-A1-30)")
    finally:
        end(ctx, s)
