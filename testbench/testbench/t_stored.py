"""T-A1-101: a stored static C-1 configuration is in force after a power cycle, a RESTART and a processor watchdog
reset; stored DHCP mode starts with a DHCP exchange (A1.6 C-1, "configuration ... survive a restart"; A1.11;
0008, 0035; spec/draft cab14fe). Emulator: power.cycle, reset.wdt, net.endpoint, radio.former (v1.10), dhcp.server
(dhcp.log). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import time

from .core import Ctx, test
from .mgmt import Mgmt, req_retransmit
from .p2 import Host, wait_reachable

NET = "192.168.73."  # dhcp.start's subnet (testlist-format, dhcp.server); no server runs in this test
STORED = dict(ip=NET + "60", mask="255.255.255.0", gw=NET + "1")  # not the factory C-1 (DHCP, A1.6 Table A1-4)
FORMER_S = 2.0  # radio s: "nothing answers at the former address" watched for this long
DHCP_SEEN_S = 10.0  # radio s after reachable: a DHCP exchange of a DHCP-mode start shows within this


def ip4(s: str) -> bytes:
    return bytes(int(x) for x in s.split("."))


def items(conf: dict) -> tuple:
    """The C-1 items (tags 1 to 4) of a GET_CONFIG, as (mode, address, netmask, gateway)."""
    return tuple(conf.get(t) for t in (1, 2, 3, 4))


def want_items() -> tuple:
    return (b"\x01", ip4(STORED["ip"]), ip4(STORED["mask"]), ip4(STORED["gw"]))


CLIENT_KINDS = ("DISCOVER", "REQUEST", "DECLINE", "RELEASE", "INFORM")  # [RFC2131] 3.1: the client's messages


def client_dhcp(msgs: list[dict]) -> list[str]:
    """The kinds of the DHCP messages the radio sent (pure), in order."""
    from .t_mgmt import mtype
    return [k for k in (mtype(m) for m in msgs) if k in CLIENT_KINDS]


def since(msgs: list[dict], before: int) -> list[dict]:
    """dhcp.log messages after index `before`; all of them where the log is shorter than before (emptied at a
    start)."""
    return msgs[before:] if len(msgs) >= before else msgs


def wait_dhcp_seen(ctx, before: int, limit_s: float = DHCP_SEEN_S) -> list[str]:
    """The kinds the radio sent since `before`, read for limit_s of radio time or until a DISCOVER is in."""
    from .core import RadioClock
    from .t_mgmt import dhcp_messages
    clock, wall0 = RadioClock(ctx), time.monotonic()
    r0 = clock.now()
    while True:
        kinds = client_dhcp(since(dhcp_messages(ctx), before))
        if "DISCOVER" in kinds or clock.now() - r0 >= limit_s or time.monotonic() - wall0 > 12 * limit_s + 60:
            return kinds
        time.sleep(0.5)


def answers_at(net, wait_s: float | None = None) -> tuple[bool, dict | None]:
    """(discovery answered, the IDENTIFY reply or None) for requests sent to `net`'s radio address: each waited for
    wait_s, or with the A1.4 retransmission where wait_s is None."""
    with Host(net) as h:
        disc = bool(h.discover(wait_s if wait_s is not None else 0.5))
    with Mgmt(net) as c:
        ident = c.req("IDENTIFY", timeout=wait_s) if wait_s is not None else req_retransmit(c, "IDENTIFY")
    return disc, ident


def silent_at(ctx, net, name: str, radio_s: float = FORMER_S) -> bool:
    """Discovery and IDENTIFY sent to `net`'s radio address again and again for radio_s of radio time (scaled by the
    emulated-to-wall ratio on an emulator): the check fails on any answer."""
    from .core import judge_silent
    with Host(net) as h, Mgmt(net) as c:
        def probe():
            return [w for w, ok in (("discovery", bool(h.discover(0.25))),
                                    ("IDENTIFY", c.req("IDENTIFY", timeout=0.25) is not None)) if ok]
        return judge_silent(ctx, name, radio_s, probe)


def judge_start(ctx, label: str, s: bytes, before: int):
    """After one start with the static configuration stored: at the stored address (discovery and IDENTIFY, the
    chip's own address the source of each send), silent at the former one, GET_CONFIG the stored items, and no
    DHCP message from the radio."""
    from .t_dhcpmode import current_ip, former_net
    from .t_mgmt import dhcp_messages
    from .t_store import get_config
    from .t_update import updating
    ip = current_ip(ctx)
    ctx.eq(f"{label}: the radio at the stored address (net.endpoint: the chip's own address, the IP source of its "
           "sends)", ip, STORED["ip"])
    disc, r = answers_at(ctx.net)
    ctx.check(f"{label}: discovery and IDENTIFY sent to the stored address answered",
              disc and r is not None and r.get("status") == 0,
              f"discovery {'answered' if disc else 'silent'}, IDENTIFY {r.get('status') if r else 'no reply'}")
    f = former_net(ctx)
    if f is None or f.radio_ip == STORED["ip"]:
        ctx.part(f"{label}: 'nothing answers at the former address' not judged: the endpoint gives no radio.former "
                 f"other than the stored address ({f.radio_ip if f else None})")
        ctx.no_pass = True
    else:
        silent_at(ctx, f, f"{label}: nothing answers at the former address {f.radio_ip} (discovery, IDENTIFY; "
                          f"{FORMER_S:g} s of radio time)")
    with updating(ctx, s, restart_at_end=False) as u:
        got = items(get_config(u.c))
    ctx.eq(f"{label}: GET_CONFIG shows the stored C-1 items (mode, address, netmask, gateway)", got, want_items())
    kinds = client_dhcp(since(dhcp_messages(ctx), before))
    ctx.eq(f"{label}: stored static mode starts with no DHCP exchange (dhcp.log)", kinds, [])


def restart_cmd(ctx, s: bytes) -> bool:
    from .t_update import updating
    with updating(ctx, s, restart_at_end=False) as u:
        r = u.req("RESTART")
    if not ctx.eq("RESTART: 0", r["status"] if r else None, 0):
        return False
    time.sleep(0.2)
    return True


def watchdog_reset(ctx) -> bool:
    ctx.fixture("reset.wdt")
    time.sleep(0.3)
    return True


def power_cycle(ctx) -> bool:
    ctx.fixture("power.cycle")
    return True


def dhcp_back(ctx, s: bytes):
    """DHCP mode stored and in force (a power cycle), as the test began; the set repeated once if it did not
    hold."""
    from .t_dhcpmode import address_mode, set_config
    for i in range(2):
        if address_mode(ctx, s) == b"\x00":
            return
        st = set_config(ctx, s, (1, b"\x00"))
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "T-A1-101: DHCP mode set again", 40)
        if st != 0:
            ctx.part(f"DHCP mode not stored back (status {st}): a static mode stored is in force at the next start")
            return


@test("T-A1-101", own_boot=True)
def t_a1_101(ctx: Ctx):
    """A1.6 C-1: the stored static configuration in force after a power cycle, a RESTART and a watchdog reset;
    stored DHCP mode starts with a DHCP exchange, stored static mode with none."""
    for f in ("power.cycle", "net.endpoint", "dhcp.server"):
        ctx.need(f)
    from .t_dhcpmode import current_ip, set_config
    from .t_linklocal import dhcp_mode_stored
    from .t_mgmt import dhcp_messages, secret_of
    dhcp_mode_stored(ctx, "a power cycle with no DHCP server")
    ctx.fixture("dhcp.stop")
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle with no DHCP server", 40)
    s = secret_of(ctx)
    start_ip = current_ip(ctx)
    ctx.notes.append("netmask and gateway are not visible on the wire here: judged through GET_CONFIG only (T-A1-101)")
    try:
        st = set_config(ctx, s, (1, b"\x01"), (2, ip4(STORED["ip"])), (3, ip4(STORED["mask"])), (4, ip4(STORED["gw"])))
        if not ctx.eq(f"the static configuration {STORED['ip']}/{STORED['mask']} gateway {STORED['gw']} set: 0", st, 0):
            return
        time.sleep(0.5)
        wait_reachable(ctx, "the static address", 40)
        if not ctx.eq("running on the static address before the starts", current_ip(ctx), STORED["ip"]):
            return
        fx = ctx.endpoint.get("fixtures", [])
        starts = [("a power cycle", lambda: power_cycle(ctx)), ("a RESTART", lambda: restart_cmd(ctx, s)),
                  ("a processor watchdog reset", lambda: watchdog_reset(ctx))]
        for label, go in starts:
            if label.endswith("watchdog reset") and "reset.wdt" not in fx:
                ctx.part(f"after {label}: not run, no reset.wdt")
                ctx.no_pass = True
                continue
            before = len(dhcp_messages(ctx))
            if not go():
                continue
            wait_reachable(ctx, label, 40)
            judge_start(ctx, f"after {label}", s, before)
        # stored DHCP mode: the next start begins with a DHCP exchange (no server: DISCOVER, then link-local)
        st = set_config(ctx, s, (1, b"\x00"))
        if ctx.eq("DHCP mode set: 0", st, 0):
            time.sleep(0.5)
            wait_reachable(ctx, "DHCP mode set", 40)
            before = len(dhcp_messages(ctx))
            ctx.fixture("power.cycle")
            wait_reachable(ctx, "a power cycle in DHCP mode", 40)
            kinds = wait_dhcp_seen(ctx, before)
            ctx.check("after a power cycle with DHCP mode stored: a DHCP exchange (a DHCPDISCOVER in dhcp.log)",
                      "DISCOVER" in kinds, f"{kinds}")
            ctx.check("and the radio not at the static address it had before", current_ip(ctx) != STORED["ip"], current_ip(ctx))
    finally:
        dhcp_back(ctx, s)
    ctx.notes.append(f"the radio started on {start_ip}; the stored static address used was {STORED['ip']}")
