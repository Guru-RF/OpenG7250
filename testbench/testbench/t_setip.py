"""T-B3-25, T-B3-29, T-B3-32, T-B3-34: Set IP on port 1024 (B3.9; [P2] Set IP Address packet; 0008 point 6, 0039;
B11.15). Emulator: power.cycle, net.endpoint (the endpoint follows the radio's address), dhcp.server, the hosts
and broadcasts of the endpoint. Each test starts from a static address it sets with SET_CONFIG, and ends with DHCP
mode stored and in force, as the address tests before it. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import ipaddress
import re
import time

from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .core import Ctx, RadioClock, test
from .p2 import PORT_DISC, Host, need_discovery, reread_endpoint, wait_reachable

NET = "192.168.73."  # dhcp.start's subnet (testlist-format, dhcp.server)
BASE = dict(ip=NET + "60", mask="255.255.255.0", gw=NET + "1")
MOVE_S = 10.0  # radio s after the reply within which the new address must be in force ("applied after the reply")
REPLY_S = 1.0  # s: the discovery reply to a Set IP waited for
QUIET_S = 2.0  # s: an ignored Set IP: the address watched for this long
SETIP_GAP_S = 60.0  # 0121: Set IP's store writes at most once per 60 s
STORE_BY_S = SETIP_GAP_S + MOVE_S  # radio s after a Set IP (or after the P2 session it waited for) by which it is stored
STORE_POLL_S = 3.0  # radio s between GET_CONFIG reads while a store write waits


# ---------------- pure parts (unit-tested) ----------------
def ip4(s: str) -> bytes:
    return bytes(int(x) for x in s.split("."))


def setip(mac: bytes, ip: str) -> bytes:
    """[P2] Set IP Address packet: byte 4 = 0x03, bytes 5-10 the MAC, bytes 11-14 the new address."""
    b = bytearray(60)
    b[4] = 0x03
    b[5:11] = mac
    b[11:15] = ip4(ip)
    return bytes(b)


def after_setip(ip: str, mask: str, gw: str, new: str) -> tuple[str, str]:
    """B3.9 (0039): (netmask, gateway) after a Set IP to `new` from `ip`/`mask` with gateway `gw`: the netmask kept
    where `new` is a host address of the subnet in use, else 255.255.255.0; the gateway kept where it lies inside the
    resulting subnet, else cleared (0.0.0.0)."""
    net = ipaddress.ip_network(f"{ip}/{mask}", strict=False)
    a = ipaddress.ip_address(new)
    inside = a in net and a not in (net.network_address, net.broadcast_address)
    m = mask if inside else "255.255.255.0"
    res = ipaddress.ip_network(f"{new}/{m}", strict=False)
    g = gw if gw != "0.0.0.0" and ipaddress.ip_address(gw) in res else "0.0.0.0"
    return m, g


def names_source(lines: list[str], src: str) -> bool:
    """A log line names the source address (A1.7): the IP as a whole, optionally with :port."""
    pat = re.compile(r"(?<![\d.])" + re.escape(src) + r"(?![\d]|\.\d)")
    return any(pat.search(t) for t in lines)


def names_value(lines: list[str], v: str) -> bool:
    """A log line names the dotted value `v` as a whole (the values, not the wording; fw's proposal for B3.9-m)."""
    return names_source(lines, v)


def names_dhcp(lines: list[str]) -> bool:
    """After a Set IP 0.0.0.0 the log says DHCP is what is applied (B3.9 "the values applied are logged"; B3.9-m): an
    entry naming DHCP as a word (fw's text 'Set IP: DHCP selected; ...'; the wording is fw's, the word is judged)."""
    return any(re.search(r"\bdhcp\b", t, re.I) for t in lines)


def names_applied(lines: list[str], addr: str, mask: str, gw: str) -> bool:
    """The values in force after a Set IP are logged (B3.9 "Netmask and gateway after Set IP": "The values applied are
    logged", A1.7; 0039): the address in an entry since the Set IP, and the netmask and the gateway together in an entry
    since it (the spec session, 7 Dec 2026: B3.9 fixes no entry shape; one entry was fw's own proposal B3.9-m). A cleared
    gateway may read 0.0.0.0 or "none"."""
    if not names_value(lines, addr):
        return False
    for t in lines:
        if not names_value([t], mask):
            continue
        if gw == "0.0.0.0":
            if names_value([t], gw) or re.search(r"\bnone\b", t, re.I):
                return True
        elif names_value([t], gw):
            return True
    return False


def dotted(b: bytes | None) -> str | None:
    return ".".join(str(x) for x in b) if b is not None and len(b) == 4 else None


# ---------------- the radio ----------------
def current_ip(ctx) -> str:
    return ctx.endpoint["radio"]["ip"]


def c1(ctx, s: bytes) -> tuple:
    """(mode, address, netmask, gateway) of GET_CONFIG, the last three dotted."""
    from .t_store import get_config
    from .t_update import updating
    with updating(ctx, s, restart_at_end=False) as u:
        c = get_config(u.c)
    return c.get(1), dotted(c.get(2)), dotted(c.get(3)), dotted(c.get(4))


def log_mark(ctx, s: bytes) -> int:
    from .t_linklocal import last_seq
    return last_seq(ctx, s)


def log_since(ctx, s: bytes, n0: int) -> list[str]:
    from .mgmt import read_log
    from .t_update import updating
    with updating(ctx, s, restart_at_end=False) as u:
        return [t for _, _, t in read_log(u.c, n0 + 1)]


def ignored_count(ctx) -> int | None:
    from .mgmt import Mgmt, stats
    with Mgmt(ctx.net) as c:
        st = stats(c)
    return None if st is None else st.get("setip_ignored")


def mac_of(ctx) -> bytes:
    with Host(ctx.net) as h:
        return need_discovery(ctx, h)[5:11]


def base(ctx, s: bytes, ip: str = BASE["ip"], mask: str = BASE["mask"], gw: str = BASE["gw"]) -> bool:
    """The static configuration the cases start from, set by SET_CONFIG and in force."""
    from .t_dhcpmode import set_config
    st = set_config(ctx, s, (1, b"\x01"), (2, ip4(ip)), (3, ip4(mask)), (4, ip4(gw)))
    if not ctx.eq(f"the static start {ip}/{mask} gateway {gw} set by SET_CONFIG: 0", st, 0):
        return False
    return arrived(ctx, f"the static start {ip}", ip)


def arrived(ctx, label: str, ip: str, limit_s: float = MOVE_S) -> bool:
    """The radio at `ip` (net.endpoint follows it) within limit_s of radio time, and answering there."""
    from .core import RadioClock
    clock, wall0 = RadioClock(ctx), time.monotonic()
    r0 = clock.now()
    while True:
        reread_endpoint(ctx)
        if current_ip(ctx) == ip or clock.now() - r0 >= limit_s or time.monotonic() - wall0 > 12 * limit_s + 60:
            break
        time.sleep(0.3)
    if not ctx.eq(f"{label}: the radio at {ip} within {limit_s:g} s of radio time (net.endpoint)", current_ip(ctx), ip):
        return False
    wait_reachable(ctx, label, 40)
    return True


def send_setip(ctx, mac: bytes, ip: str, kind: str, idx: int = 0) -> tuple[list[bytes], str]:
    """A Set IP from host `idx` to `kind` ("limited", "directed", "unicast"); (the replies from port 1024 within
    REPLY_S, the source address the radio sees)."""
    src = ctx.net.hosts[idx]["ip"]
    with Host(ctx.net, idx) as h:
        h.send(PORT_DISC, setip(mac, ip), kind)
        return [d for _, d, _ in h.recv(REPLY_S, PORT_DISC)], src


def remember(ctx, new: str):
    """The bench's record of the stored C-1 address items (mgmt.stored_record, read by p2.stored_address_note) after a
    Set IP the radio answered: it stores the address, or DHCP mode for 0.0.0.0 (B3.9). Without this the record kept
    the last SET_CONFIG's address, and each start after a Set IP gave a note that read like an address not stored."""
    from .mgmt import STORED_KEY
    rec = ctx.endpoint.setdefault(STORED_KEY, {})
    if new == "0.0.0.0":
        rec[1] = b"\x00"
        rec.pop(2, None)
    else:
        rec.update({1: b"\x01", 2: ip4(new)})


def stored(ctx, s: bytes, label: str, mode: bytes, addr: str | None = None, want_c1=None) -> bool:
    """A Set IP's result in the store (GET_CONFIG: `mode`, and `addr` where given; `want_c1` (netmask, gateway) where
    given). 0121 (B3.9): the store write of a Set IP within 60 s of the last such write waits until the 60 s have
    passed, and while a P2 session runs until it has ended; so GET_CONFIG is read again until it shows the result, up
    to STORE_BY_S of radio time from the Set IP or from the end of the session."""
    clock, wall0 = RadioClock(ctx), time.monotonic()
    r0 = clock.now()
    while True:
        got = c1(ctx, s)
        waited = clock.now() - r0
        if (got[0], got[1] if addr is not None else None) == (mode, addr):
            break
        if waited >= STORE_BY_S or time.monotonic() - wall0 > 12 * STORE_BY_S + 60:
            break
        radio_pause(STORE_POLL_S)
    what = "static mode, the address" if addr is not None else "DHCP mode, tag 1" if mode == b"\x00" else "tag 1"
    ok = ctx.eq(f"{label}: stored within {STORE_BY_S:g} s of radio time (GET_CONFIG: {what}; B3.9, 0121)",
                (got[0], got[1] if addr is not None else None), (mode, addr))
    if ok and waited >= 1.0:
        ctx.notes.append(f"{label}: stored after {waited:.0f} s of radio time (0121: the store write waited)")
    if want_c1 is not None:
        ctx.eq(f"{label}: netmask and gateway after it (GET_CONFIG; B3.9, 0039)", (got[2], got[3]), want_c1)
    return ok


def accepted(ctx, s: bytes, label: str, mac: bytes, new: str, kind: str, idx: int = 0, want_c1=None,
             later: list | None = None, log_c1: bool = False) -> bool:
    """A Set IP that must be accepted: answered with one Discovery reply (B3.9: "responds with a Discovery reply"),
    the new address in force after it and logged with its source address (A1.7), both at once; stored (GET_CONFIG:
    static, the address; `want_c1` (netmask, gateway) where given) within the 60 s of 0121. Where `later` is a list,
    as while a P2 session runs (the store write then waits for its end), the stored check is put on it for the caller
    to make with stored_later() once the session has ended."""
    n0 = log_mark(ctx, s)
    replies, src = send_setip(ctx, mac, new, kind, idx)
    ok = ctx.eq(f"{label}: one Discovery reply (datagrams from port 1024 in {REPLY_S:g} s)", len(replies), 1)
    if replies:
        remember(ctx, new)
        d = replies[0]
        ctx.check(f"{label}: the reply is a discovery reply (60 bytes, byte 4 0x02 or 0x03, the unit's MAC)",
                  len(d) == 60 and d[4] in (2, 3) and d[5:11] == mac, f"{len(d)} bytes, byte 4 {d[4] if len(d) > 4 else None}")
    if not arrived(ctx, label, new):
        return False
    lines = log_since(ctx, s, n0)
    ctx.check(f"{label}: logged with its source address {src} (A1.7; 0008 L-2)", names_source(lines, src), f"{lines[-5:]}")
    if log_c1 and want_c1 is not None:
        ctx.check(f"{label}: the log names the applied address, netmask and gateway (B3.9, A1.7; 0039)",
                  names_applied(lines, new, want_c1[0], want_c1[1]), f"want {new} {want_c1[0]} {want_c1[1]}; {lines[-5:]}")
    if later is not None:
        later.append((label, new, want_c1))
        return ok
    return stored(ctx, s, label, b"\x01", new, want_c1) and ok


def stored_later(ctx, s: bytes, later: list) -> None:
    """The stored checks of Set IPs made while a P2 session ran, after it has ended (B3.9: the write waits for it).
    Only the newest address can be in the store: an older one there was overwritten in RAM before its write."""
    if later:
        label, new, want_c1 = later[-1]
        stored(ctx, s, label, b"\x01", new, want_c1)


def ignored(ctx, label: str, mac: bytes, new: str, kind: str, idx: int) -> None:
    """A Set IP that must be ignored and counted (B3.9; setip_ignored, Table M-6): no reply, the address unchanged,
    the counter up by one."""
    held = current_ip(ctx)
    n0 = ignored_count(ctx)
    replies, src = send_setip(ctx, mac, new, kind, idx)
    ctx.eq(f"{label}: no reply (datagrams from port 1024 in {REPLY_S:g} s)", len(replies), 0)
    radio_pause(QUIET_S)  # host and radio time (the host-clock audit, 2 Dec)
    reread_endpoint(ctx)
    ctx.eq(f"{label}: the address unchanged after {QUIET_S + REPLY_S:g} s (net.endpoint)", current_ip(ctx), held)
    with Host(ctx.net) as h:
        ctx.eq(f"{label}: still answers discovery at {held}", len(h.discover()), 1)
    n1 = ignored_count(ctx)
    if n0 is None or n1 is None:
        ctx.check(f"{label}: counted in setip_ignored (GET_STATS)", False, f"GET_STATS setip_ignored {n0} before, {n1} after")
    else:
        ctx.eq(f"{label}: counted in setip_ignored (GET_STATS, Table M-6)", n1 - n0, 1)


def begin(ctx, *fx) -> bytes:
    """DHCP mode stored, no server, a power cycle: the start of the address tests (T-A1-101); the secret."""
    for f in ("power.cycle", "net.endpoint") + fx:
        ctx.need(f)
    from .t_linklocal import dhcp_mode_stored
    from .t_mgmt import secret_of
    dhcp_mode_stored(ctx, "a power cycle with no DHCP server")
    if "dhcp.server" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("dhcp.stop")
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle with no DHCP server", 40)
    return secret_of(ctx)


def end(ctx, s: bytes):
    from .t_stored import dhcp_back
    if "dhcp.server" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("dhcp.stop")
    dhcp_back(ctx, s)


def dhcp_case(ctx, s: bytes, label: str, mac: bytes):
    """Set IP 0.0.0.0 selects DHCP: answered, DHCP mode stored, a DHCPDISCOVER follows and the lease is in force."""
    from .t_mgmt import dhcp_messages
    from .t_stored import wait_dhcp_seen
    ctx.fixture("dhcp.start")
    before = len(dhcp_messages(ctx))
    replies, _ = send_setip(ctx, mac, "0.0.0.0", "limited")
    ctx.eq(f"{label}: one Discovery reply (datagrams from port 1024 in {REPLY_S:g} s)", len(replies), 1)
    if replies:
        remember(ctx, "0.0.0.0")
    kinds = wait_dhcp_seen(ctx, before)
    ctx.check(f"{label}: a DHCP exchange starts (a DHCPDISCOVER in dhcp.log)", "DISCOVER" in kinds, f"{kinds}")
    arrived(ctx, label, NET + "10", 20.0)  # dhcp.start's default offer
    stored(ctx, s, label, b"\x00")


# ---------------- the tests ----------------
@test("T-B3-25", own_boot=True)
def t_b3_25(ctx: Ctx):
    """B3.9: a Set IP with the unit's MAC to 255.255.255.255:1024 sets and stores the address, is answered with a
    Discovery reply, works while a P2 session runs and while armed, is logged with its source; 0.0.0.0 selects DHCP."""
    s = begin(ctx, "dhcp.server")
    try:
        if not base(ctx, s):
            return
        mac = mac_of(ctx)
        accepted(ctx, s, "idle, to 255.255.255.255", mac, NET + "61", "limited")
        later: list = []
        with Host(ctx.net) as a:  # a P2 session runs (another host socket sends the Set IP)
            a.start()
            a.recv_alive(0.2)
            accepted(ctx, s, "while a P2 session runs", mac, NET + "62", "limited", later=later)
            a.stop()
        stored_later(ctx, s, later)  # B3.9: the store write waits for the session's end
        armed_case(ctx, s, mac)
        dhcp_case(ctx, s, "Set IP 0.0.0.0", mac)
    finally:
        end(ctx, s)


def armed_case(ctx, s: bytes, mac: bytes):
    from .t_cw import pending_reason
    from .t_emu_a3 import tx_path
    from .t_mgmt import arm_once
    with Host(ctx.net) as a:
        if not tx_path(ctx, a):  # on the emulator tb's simulated set written first (emu-keys: unlocked)
            ctx.part(f"while armed: not run, TX cannot be armed here ({pending_reason(ctx)})")
            ctx.no_pass = True
            return
        st = arm_once(ctx, a)
        if not ctx.eq("while armed: armed first (TX_ARM_STATE 1)", None if st is None else st & 0xF, 1):
            a.stop()
            return
        a.keepalive()
        later: list = []
        accepted(ctx, s, "while armed", mac, NET + "63", "limited", later=later)
        a.stop()
    stored_later(ctx, s, later)  # B3.9: the store write waits for the session's end


@test("T-B3-29", own_boot=True)
def t_b3_29(ctx: Ctx):
    """B3.9: a Set IP with the unit's MAC to the unit's unicast address or to the subnet's directed broadcast
    address, from inside the subnet, is accepted with the same effects as one to 255.255.255.255."""
    s = begin(ctx)
    try:
        if not base(ctx, s):
            return
        mac = mac_of(ctx)
        accepted(ctx, s, "to the unit's unicast address", mac, NET + "64", "unicast")
        accepted(ctx, s, "to the directed broadcast address", mac, NET + "65", "directed")
    finally:
        end(ctx, s)


P_NET_3 = ("reported", "not-reported")  # params["P-NET-3"]: whether the controller reports the destination (Annex P)


@test("T-B3-32", own_boot=True)
def t_b3_32(ctx: Ctx):
    """B3.9, B11.15 (0039): a Set IP with the unit's MAC to the unicast or directed broadcast address from outside the
    radio's subnet is ignored and counted. To 255.255.255.255 from there: accepted where the controller reports the
    destination; where it does not (P-NET-3), and while P-NET-3 is pending (its Annex P placeholder), ignored and
    counted, except on a link-local address, where it is accepted."""
    outside = ctx.net.host_index(False)  # Skip fixture:net.hosts (outside subnet)
    s = begin(ctx)
    try:
        if not base(ctx, s):
            return
        mac = mac_of(ctx)
        ignored(ctx, "from outside, to the unicast address", mac, NET + "66", "unicast", outside)
        ignored(ctx, "from outside, to the directed broadcast address", mac, NET + "66", "directed", outside)
        p3 = ctx.params.get("P-NET-3")
        if p3 not in P_NET_3:
            # Annex P: until P-NET-3 is measured its placeholder applies, "treat every Set IP as unicast or directed
            # broadcast: own subnet only, any source while link-local", which is the not-reported case
            ctx.notes.append("P-NET-3 pending: the limited broadcast judged against its Annex P placeholder (every Set "
                             "IP as unicast or directed: own subnet only, any source while link-local)")
            p3 = "not-reported"
        if p3 == "reported":
            accepted(ctx, s, "from outside, to 255.255.255.255 (destination reported)", mac, NET + "67", "limited", outside)
            return
        ignored(ctx, "from outside, to 255.255.255.255 (destination not reported)", mac, NET + "67", "limited", outside)
        link_local_case(ctx, s, mac, outside)
    finally:
        end(ctx, s)


def link_local_case(ctx, s: bytes, mac: bytes, outside: int):
    from .t_dhcpmode import set_config
    from .t_linklocal import is_link_local
    st = set_config(ctx, s, (1, b"\x00"))
    if not ctx.eq("DHCP mode set (no server: link-local next): 0", st, 0):
        return
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle with no DHCP server", 40)
    reread_endpoint(ctx)
    if not ctx.check("on a link-local address", is_link_local(current_ip(ctx)), current_ip(ctx)):
        return
    accepted(ctx, s, "from outside, to 255.255.255.255, on a link-local address", mac, NET + "68", "limited", outside)


@test("T-B3-34", own_boot=True)
def t_b3_34(ctx: Ctx):
    """B3.9 (0039): after a Set IP to an address inside the current subnet the netmask is unchanged (and a gateway
    inside it kept); to an address outside it the netmask becomes 255.255.255.0 and a gateway outside the new subnet
    is cleared; 0.0.0.0 starts DHCP."""
    s = begin(ctx, "dhcp.server")
    try:
        wide = dict(ip=NET + "60", mask="255.255.0.0", gw="192.168.1.1")
        if not base(ctx, s, **wide):
            return
        mac = mac_of(ctx)
        ctx.notes.append("netmask and gateway are not visible on the wire here: judged through GET_CONFIG and the log")
        inside = "192.168.80.61"
        want = after_setip(wide["ip"], wide["mask"], wide["gw"], inside)
        if not accepted(ctx, s, f"to {inside}, inside {wide['ip']}/{wide['mask']}", mac, inside, "limited", want_c1=want,
                        log_c1=True):
            return
        out = "10.20.30.40"
        want2 = after_setip(inside, want[0], want[1], out)
        accepted(ctx, s, f"to {out}, outside {inside}/{want[0]}", mac, out, "limited", want_c1=want2, log_c1=True)
        n0, src = log_mark(ctx, s), ctx.net.hosts[0]["ip"]
        dhcp_case(ctx, s, "Set IP 0.0.0.0", mac)
        lines = log_since(ctx, s, n0)
        ctx.check(f"Set IP 0.0.0.0: logged with its source address {src} (A1.7)", names_source(lines, src),
                  f"{lines[-5:]}")
        ctx.check("Set IP 0.0.0.0: the log names DHCP as what is applied (B3.9, A1.7; fw-m4's B3.9-m, fw's 'Set IP: DHCP "
                  "selected; netmask and gateway from the lease')", names_dhcp(lines), f"{lines[-5:]}")
    finally:
        end(ctx, s)



WRITE_GAP_US = 10_000  # store program entries closer than this are one store write (a write's words are back to
# back, each within t_program_max_us, 580 us); the emulator burst's Set IPs are PACE_S apart
PACE_S = 0.03  # radio s between the burst's Set IPs on an emulator (20 of them stay within 1 s)
BURST_LEAD_US = 30_000  # the burst's first Set IP this far after the net.inject call (emulated time)


def write_times(entries: list[dict], lo: int, hi: int) -> list[int]:
    """The store writes in flash.log entries: program entries into the store sectors [lo, hi), those less than
    WRITE_GAP_US apart taken as one write; the t_us of each write's first entry, in order."""
    from .t_flash import in_range
    out: list[int] = []
    last = None
    for e in entries:
        if e.get("op") != "program" or not in_range(e, lo, hi) or e.get("t_us") is None:
            continue
        t = int(e["t_us"])
        if last is None or t - last >= WRITE_GAP_US:
            out.append(t)
        last = t
    return out


class ModelState:
    """The reference model's state.dump: the address in use, the stored one, the times of Set IP's store writes."""
    kind = "state.dump"

    def __init__(self, ctx, s):
        self.ctx = ctx

    def dump(self):
        return self.ctx.fixture("state.dump") or {}

    def addr(self):
        return self.dump().get("addr")

    def stored(self):
        return self.dump().get("stored_addr")

    def writes(self):
        return list(self.dump().get("setip_writes_us", []))


class EmuState:
    """The emulator without state.dump (emu, 6 Dec 2026): the address in use from net.endpoint, the stored one from
    GET_CONFIG tag 2, the store writes from the program entries into the store sectors in flash.log (the run-wide log
    the runner started with the test). Every store write counts: in the burst and the 60 s after it only Set IP
    writes are expected (the runner's own start writes come before)."""
    kind = "GET_CONFIG, net.endpoint and flash.log"

    def __init__(self, ctx, s):
        from .t_flash import store_range
        from .t_update import updating
        self.ctx, self.s = ctx, s
        with updating(ctx, s, restart_at_end=False) as u:
            self.lo, self.hi = store_range(u)

    def addr(self):
        return ((self.ctx.fixture("net.endpoint") or {}).get("radio") or {}).get("ip")

    def stored(self):
        reread_endpoint(self.ctx)
        return c1(self.ctx, self.s)[1]

    def writes(self):
        from .t_flash import flog
        return write_times(flog(self.ctx), self.lo, self.hi)


DISC_PER_S = 10  # B3.2, B11.14: discovery replies at most 10 per second per source (a Set IP's reply too, B3.9)


def disc_drops(ctx, s: bytes) -> int | None:
    """GET_STATS disc_rate_drop (Table M-6: port 1024 requests above the rate limit, dropped), or None."""
    from .mgmt import Mgmt, stats
    if "net.endpoint" in ctx.endpoint.get("fixtures", []):  # the emulator's radio moves; the model's does not
        reread_endpoint(ctx)
    with Mgmt(ctx.net) as c:
        c.clock = RadioClock(ctx)
        got = stats(c) or {}
    return got.get("disc_rate_drop")


def burst_replies(ctx, replies: int, took: float, d0: int | None, d1: int | None):
    """B3.9: a Set IP above the discovery rate limit (B3.2, B11.14: 10 per second per source) is applied and only its
    reply dropped (5a33f2a7 count: 10 replies to the 20, which the bench had judged against 20). Within 1 s at most
    10 replies; every Set IP either answered or counted in disc_rate_drop (B11.14: excess dropped and counted)."""
    cap = DISC_PER_S * max(1, int(took) + 1) if took >= 1.0 else DISC_PER_S
    ctx.check(f"the Discovery replies to the 20 within the rate limit: at least one, at most {cap} (B3.9: a Set IP "
              f"above the limit is applied, only its reply dropped; B3.2, B11.14: {DISC_PER_S} per second per source)",
              1 <= replies <= min(cap, 20), f"{replies} replies, the burst {took:.2f} s of radio time")
    if d0 is None or d1 is None:
        ctx.part("the replies dropped counted (GET_STATS disc_rate_drop): no counter read")
        return
    # at least: the bench's own discoveries after the burst (arrived) may be dropped and counted as well
    ctx.check("each Set IP answered or its reply dropped and counted (replies + disc_rate_drop's rise at least 20; "
              "B11.14)", replies + (d1 - d0) >= 20, f"{replies} replies, disc_rate_drop {d0} -> {d1}")


@test("T-B3-36")
def t_b3_36(ctx: Ctx):
    """0121 (B3.9; A1.6 C-1): 20 Set IPs alternating between two addresses within 1 s (reference model): each is
    applied and logged; the store gets at most one Set IP write in any 60 s, and 60 s after the last Set IP it holds the
    last address; a RESTART inside the 60 s starts with the address stored before. The model's state.dump gives the
    address in use, the stored one and the times of Set IP's store writes; on an emulator net.endpoint, GET_CONFIG and
    flash.log's store program entries (emu, 6 Dec 2026: no state.dump). The start address is put back."""
    from .t_mgmt import secret_of
    from .t_update import advance, updating
    fx = ctx.endpoint.get("fixtures", [])
    if "state.dump" in fx:
        way = ModelState
    elif "flash.log" in fx and "net.endpoint" in fx:
        way = EmuState
    else:
        ctx.need("state.dump")  # neither way: the model's fixture named
        return
    ctx.need("time.advance")
    s = secret_of(ctx)
    mac = mac_of(ctx)
    st = way(ctx, s)
    start, stored0 = st.addr(), st.stored()
    if not start or stored0 is None:
        ctx.part(f"{st.kind} gives no address in use or stored address (0121): not run")
        return
    # unicast follows the address on the model; on an emulator the radio moves, so the burst goes to the limited
    # broadcast, which a Set IP is accepted on as well (B3.9; T-B3-25)
    kind = "unicast" if way is ModelState else "limited"
    net = start.rsplit(".", 1)[0]
    a, b = f"{net}.70", f"{net}.71"
    w0 = len(st.writes())
    n0 = log_mark(ctx, s)
    src = ctx.net.hosts[0]["ip"]
    replies, applied = 0, 0
    d0 = disc_drops(ctx, s)
    clock = RadioClock(ctx)
    # on an emulator each Set IP is only sent and the replies drained without a wait: the address read (net.endpoint)
    # and the radio clock (hw.observe) are fixture round trips, and with them in the loop the 20 took 1.99 s of radio
    # time in 443dcf0c; the pacing is host time (PACE_S scaled), the radio clock read before and after only
    fast = way is EmuState
    inject = fast and "net.inject" in fx
    with Host(ctx.net) as h:
        r0 = clock.now()
        if inject:
            # the burst placed in emulated time (openg7250, 14 Dec, ek31: host pacing let the burst's delivery shift up
            # to 21.4 ms of radio time, the try not evidence): one net.inject call, the 20 Set IPs PACE_S apart
            offs = [BURST_LEAD_US + i * int(PACE_S * 1e6) for i in range(20)]
            r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_DISC, at_us=offs,
                            payloads=[setip(mac, a if i % 2 == 0 else b).hex() for i in range(20)]) or {}
            placed = r.get("t_us") or []
            if len(placed) != 20:
                from .core import RunnerFault
                raise RunnerFault(f"net.inject placed {len(placed)} of the 20 Set IPs: {r}")
            replies += len(h.recv(BURST_LEAD_US / 1e6 + 20 * PACE_S + 1.0, PORT_DISC))  # radio-held where offered
            took = (placed[-1] - placed[0]) / 1e6
            ctx.notes.append(f"the burst placed in emulated time (net.inject): {took * 1000:.1f} ms from the first "
                             "Set IP to the last")
        for i in range(0 if inject else 20):
            ip = a if i % 2 == 0 else b
            w = time.monotonic()
            h.send(PORT_DISC, setip(mac, ip), kind)
            replies += len(h.recv(0 if fast else 0.03, PORT_DISC))
            if fast:
                time.sleep(max(0.0, PACE_S / max(getattr(Host, "time_scale", 1.0), 1.0) - (time.monotonic() - w)))
            else:
                applied += st.addr() == ip
        if not inject:
            took = clock.now() - r0
            replies += len(h.recv(1.0, PORT_DISC))
    if took < 1.0:
        ctx.check("the 20 Set IPs sent within 1 s", True, f"{took:.2f} s of radio time")
    else:
        ctx.part(f"the burst within 1 s: this host sent the 20 Set IPs in {took:.2f} s of radio time, so 0121's burst "
                 "was not made here; the checks below judge a slower series")
        ctx.no_pass = True
    if fast:  # the last one's address: arrived() below waits for it
        ctx.part("each applied at once: on an emulator the address is read only after the burst (a read per Set IP "
                 "is a net.endpoint round trip, which stretched the burst past 1 s)")
    else:
        ctx.eq("each applied at once (the address in use after it)", applied, 20)
    if way is EmuState:
        remember(ctx, b)
        if not arrived(ctx, "after the burst", b):
            return
    burst_replies(ctx, replies, took, d0, disc_drops(ctx, s))
    lines = [x for x in log_since(ctx, s, n0) if src in x and (a in x or b in x)]
    ctx.check(f"each logged with its address and its source {src} (A1.7)", len(lines) >= 20, f"{len(lines)} lines")
    burst = st.writes()[w0:]
    ctx.check("at most one Set IP store write in the burst (0121)", len(burst) <= 1, f"{len(burst)} writes")
    advance(ctx, SETIP_GAP_S + 1)
    writes = st.writes()[w0:]
    gaps = [(y - x) / 1e6 for x, y in zip(writes, writes[1:])]
    ctx.check("no two Set IP store writes within 60 s", all(g >= SETIP_GAP_S for g in gaps), f"gaps {gaps} s")
    ctx.eq("60 s after the last Set IP the store holds the last address", st.stored(), b)
    try:
        with Host(ctx.net) as h:  # inside the 60 s of the write just made: applied, its write waits
            h.send(PORT_DISC, setip(mac, a), kind)
            h.recv(0.2, PORT_DISC)
        if way is EmuState:
            arrived(ctx, f"a Set IP to {a} inside the 60 s", a)
        ctx.eq(f"a Set IP to {a} inside the 60 s: applied", st.addr(), a)
        with updating(ctx, s):  # its RESTART at the end
            pass
        if way is EmuState:
            arrived(ctx, "the RESTART inside the 60 s", b, limit_s=40)
        wait_reachable(ctx, "the RESTART inside the 60 s", 40)
        ctx.eq("a RESTART inside the 60 s starts with the address stored before", st.addr(), b)
    finally:
        with Host(ctx.net) as h:
            h.send(PORT_DISC, setip(mac, start), kind)
            h.recv(0.2, PORT_DISC)
        if way is EmuState:
            remember(ctx, start)
            arrived(ctx, "the start address put back", start)
        advance(ctx, SETIP_GAP_S + 1)
        ctx.eq("the start address put back (in use and stored)", (st.addr(), st.stored()), (start, start))


@test("T-B3-35")
def t_b3_35(ctx: Ctx):
    """0117 (B3.6; A1.7): with the model's CH394 MAC address set to all zeros, then all ones, then a group address
    (reference model, fixture ch394.mac, read at the next start), discovery reply bytes 5-10 carry a locally
    administered unicast address (first byte bit 1 set, bit 0 clear), the same after a RESTART, and the log holds the
    fallback with the rejected value; a usable CH394 address is used as it is (the start's address, put back)."""
    from .t_mgmt import secret_of
    from .t_update import updating
    ctx.need("ch394.mac")
    s = secret_of(ctx)

    def restart(label: str):
        with updating(ctx, s):  # its RESTART at the end
            pass
        wait_reachable(ctx, label, 40)
    orig = mac_of(ctx)
    try:
        for label, bad in (("all zeros", bytes(6)), ("all ones", b"\xff" * 6),
                           ("a group address", bytes([0x01, 0x00, 0x5E, 0x00, 0x00, 0x01]))):
            ctx.fixture("ch394.mac", mac=bad.hex())
            n0 = log_mark(ctx, s)
            restart(f"the CH394 MAC {label}")
            m1 = mac_of(ctx)
            ctx.check(f"CH394 MAC {label}: bytes 5-10 a locally administered unicast address (first byte bit 1 set, "
                      "bit 0 clear)", len(m1) == 6 and m1[0] & 2 == 2 and m1[0] & 1 == 0, m1.hex(":"))
            lines = log_since(ctx, s, n0)
            forms = (bad.hex(), bad.hex(":"), bad.hex("-"))
            ctx.check(f"CH394 MAC {label}: the log holds the fallback with the rejected value (A1.7)",
                      any(f in x.lower() for x in lines for f in forms), f"{lines[-4:]}")
            restart(f"the CH394 MAC {label}, a second start")
            ctx.eq(f"CH394 MAC {label}: the same address after a RESTART", mac_of(ctx).hex(":"), m1.hex(":"))
    finally:
        ctx.fixture("ch394.mac", mac=orig.hex())
        restart("the CH394 MAC put back")
    ctx.eq("a usable CH394 address is used as it is", mac_of(ctx).hex(":"), orig.hex(":"))
