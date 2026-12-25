"""T-A1-35: an address change by DHCP while armed and keyed (A1.11a; Table A3-1 event 9). On the emulator with its DHCP
server (dhcp.start, dhcp.offer, dhcp.nak, dhcp.stop for the lease's end; ip.conflict for the conflict) and an image
that keys (the 0129 emu-keys build); skipped with the reason elsewhere (the reference model has no DHCP server).

Each case: a lease of LEASE_S from the bench's server after a power cycle in DHCP mode, an owner armed and keyed by
PTT, then the event. Judged: unkeyed, then the arm dropped with SESSION_CHANGED (the TX_STATE push before the
TX_ARM_STATE push), the session ended, and the address: the new one in use after a renewal with another address, the
old one no longer answering after the lease's end, a DHCPNAK or a conflict. A renewal with the same address and
netmask changes nothing (still keyed and armed after it). "Only after RF is gone" (AddrTiming, shared with T-A1-30): on
the emulator the first source_ip WRITE in sock.log (emu/bench 62499f69: {t_us, socket null, action WRITE, reg, value,
boot}) after the key, against the time the PA DAC bias channels 2, 7 and 8 reached 0 in hw.trace, which marks RF
gone (on a guard-time build the unkey plus t_rf_off; fw-m3, 13 Dec): not before it, TOL_US + ORDER_US in the image's
favour. Where the endpoint offers no sock.log, hw.trace or hw.observe (the
reference model) it stays a part.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, RadioClock, Skip, test
from .p2 import TX_ARM_STATE, TX_STATE, Host, reread_endpoint, wait_reachable

LEASE_S = 20  # renewal at T1 = 10 s (RFC 2131 4.4.5)
EVENT_S = 30.0  # radio time for the event to show: past T1 for a renewal, past the lease for its end
DROP_SESSION_CHANGED = 9  # TX_ARM_STATE [23:16] (Table B8-3)
ADDR_REG = "source_ip"  # sock.log WRITE reg of the radio's own address (emu/bench 62499f69; subnet and gateway too)
ADDR_FIXTURES = ("sock.log", "hw.trace", "hw.observe")


def dotted(v) -> str | None:
    """A sock.log address value as a dotted quad: from "a.b.c.d", a 32-bit int (big-endian) or 4 bytes."""
    if isinstance(v, str):
        return v if len(v.split(".")) == 4 else None
    if isinstance(v, int) and not isinstance(v, bool):
        return ".".join(str(b) for b in (v & 0xFFFFFFFF).to_bytes(4, "big"))
    if isinstance(v, (list, tuple, bytes)) and len(v) == 4:
        return ".".join(str(int(b)) for b in v)
    return None


def addr_write_after(entries: list[dict], since_us: int, old: str, first_boot: bool = False) -> dict | None:
    """The first sock.log WRITE of the radio's own address (reg source_ip) from since_us on, in the last boot (or,
    first_boot, in the first boot of a log started at the event: a reset after it starts another), whose value is not
    the old address: the address taken or given up."""
    from .t_b2_sockets import last_boot
    if first_boot and any("boot" in e for e in entries):
        b0 = min(e.get("boot", 0) for e in entries)
        entries = [e for e in entries if e.get("boot", 0) == b0]
    for e in last_boot(entries):
        if str(e.get("action", "")).upper() == "WRITE" and e.get("reg") == ADDR_REG and e.get("t_us", 0) >= since_us \
                and dotted(e.get("value")) != old:
            return e
    return None


def this_boot(events: list[dict], boots: int | None = None) -> list[dict]:
    """The hw.trace events of one boot (t_us restarts at each power-on): the last one; or, with `boots` (the number
    of boot events the trace held when the event was started, boot_count), the boot then current, up to the next
    boot event (count of dedd9601, T-A1-35: the image reset itself after the event and before the judge, and the
    last boot then was the one after the reset, whose t_us lay before the event's)."""
    at = [i for i, e in enumerate(events) if e.get("kind") == "boot"]
    if boots is None:
        return events[at[-1] if at else 0:]
    lo = at[boots - 1] if 0 < boots <= len(at) else 0
    hi = at[boots] if boots < len(at) else len(events)
    return events[lo:hi]


def boot_count(ctx) -> int | None:
    """The boot events in this test's hw.trace now (this_boot's `boots`); None without a trace."""
    path = ctx.__dict__.get("_trace_path")
    if not path:
        return None
    from .trace import load
    try:
        return sum(e.get("kind") == "boot" for e in load(path))
    except (OSError, ValueError):
        return None


def bias_on_at(events: list[dict], t_us: int) -> bool:
    """A bias channel (2, 7, 8) above 0 at t_us, the state carried from the events before it."""
    from .trace import BIAS_CHANNELS
    val = {c: 0 for c in BIAS_CHANNELS}
    for e in sorted(events, key=lambda e: e.get("t_us", 0)):
        if e.get("t_us", 0) > t_us:
            break
        if e.get("kind") == "pa_dac" and e.get("channel") in BIAS_CHANNELS:
            val[e["channel"]] = e.get("value") or 0
    return any(val.values())


ORDER_US = 5_000  # RF gone comes before the bias reaches 0 (A3.9a item 1: RF off, RF gone, SEND released, then T/R,
# the bias and chain A; ek23: the bias at 0 2.1 ms after RF gone): the margin in the image's favour, so a write between
# RF gone and the bias at 0 never fails


def addr_vs_rf_off(events: list[dict], entries: list[dict], since_us: int, old: str, guard_us: int,
                   tol_us: int, boots: int | None = None) -> list[tuple[str, bool | None, str]]:
    """(name, ok, detail) for: keyed at since_us (a bias channel above 0), the address written after it, and that
    write not before RF gone, which the bias at 0 marks (fw-m3, 13 Dec, ek23: on a guard-time build RF gone is the
    unkey plus t_rf_off, and the bias reaches 0 then, so t_rf_off is not added again; guard_us is only named in the
    detail), tol_us + ORDER_US in the image's favour. ok None: no write of another address (the caller decides
    whether one is required)."""
    from .trace import bias_zero_at
    ev = this_boot(events, boots)
    out = [("keyed when the event came (a PA DAC bias channel 2, 7, 8 above 0, hw.trace)", bias_on_at(ev, since_us),
            f"at {since_us} us")]
    w = addr_write_after(entries, since_us, old, first_boot=boots is not None)
    if w is None:
        out.append((f"the address ({ADDR_REG}) written after the key (sock.log)", None,
                    f"no {ADDR_REG} WRITE of another address than {old} from {since_us} us on"))
        return out
    off = bias_zero_at(ev, since_us)
    gone = off
    t = int(w.get("t_us", 0))
    rf = f"RF gone (the bias at 0) at {off} us" + (f", the unkey about t_rf_off ({guard_us / 1000:g} ms) before"
                                                   if guard_us and off is not None else "")
    out.append(("the address applied only after RF is gone (sock.log WRITE against hw.trace)",
                gone is not None and t >= gone - tol_us - ORDER_US,
                f"{ADDR_REG} {dotted(w.get('value'))} written at {t} us; {rf}; key at {since_us} us"))
    return out


WALL_CAP_X = 8  # host seconds per radio second at most, while waiting for the write
ADDR_WAIT_S = 2.5  # after the drop: t_reset_wait (2 s, A1.9; RF gone at the latest) + 0.5 s for the write


def wait_addr_write(ctx, since_us: int, old: str, wait_s: float | None = None, step_s: float = 0.05) -> list[dict]:
    """sock.log read until the write of another address than old comes (addr_write_after), or until wait_s of radio
    time (hw.observe) has passed since the call (emu's ek26, 14 Dec: the image applies the address only after RF gone,
    bias 0 at 10.932641 s and the address at 10.932849 s, 6 ms after the bench had read and stopped sock.log at
    10.926570 s); then read once more for the judgement, so a write that comes in the last step is in it. The call
    comes after the drop, so the unkey has already happened."""
    import time
    from .p2 import radio_pause
    from .t_mgmt import sock_log_read
    wait_s = ADDR_WAIT_S if wait_s is None else wait_s
    now = lambda: int((ctx.fixture("hw.observe") or {}).get("t_us", 0))
    end, w_end = now() + int(wait_s * 1e6), time.monotonic() + WALL_CAP_X * wait_s  # a clock that stands still
    while addr_write_after(sock_log_read(ctx, judge=False), since_us, old) is None and now() < end \
            and time.monotonic() < w_end:
        radio_pause(step_s)
    return sock_log_read(ctx)


RESET_CHECK = "no reset after the event (hw.trace: no boot event after the one current at the start)"


def no_reset_after(events: list[dict], boots: int | None) -> tuple[bool | None, str]:
    """Gate 290 F1: judged in the boot current at the event (this_boot), the other checks pass after an unexpected
    reset too, so a reset after the event's start is judged on its own: no boot event in hw.trace beyond the `boots`
    (boot_count at start). ok None: the count at start not known."""
    if boots is None:
        return None, "the boot count at the start not read (no hw.trace then)"
    at = [e.get("t_us") for e in events if e.get("kind") == "boot"]
    extra = at[boots:]
    return not extra, (f"{len(at)} boot events, {boots} at the start" +
                       (f"; {len(extra)} after it (the first at t_us {extra[0]} of its own boot)" if extra else ""))


def judge_no_reset(ctx, label: str, events: list[dict], boots: int | None) -> None:
    ok, detail = no_reset_after(events, boots)
    if ok is None:
        ctx.part(f"{label}: {RESET_CHECK}: {detail}")
    else:
        ctx.check(f"{label}: {RESET_CHECK}", ok, detail)


class AddrTiming:
    """"Applies the address only after RF is gone" on an endpoint with sock.log, hw.trace and hw.observe (the
    emulator): start() right before the event, while keyed (sock.log with writes, the key's time from hw.observe);
    judge() after the drop. Elsewhere one part with the reason (the reference model has no sock.log)."""

    def __init__(self, ctx, label: str):
        fx = ctx.endpoint.get("fixtures", [])
        self.ctx, self.label, self.t0 = ctx, label, None
        self.missing = [f for f in ADDR_FIXTURES if f not in fx]

    def start(self):
        if self.missing:
            return
        self.ctx.fixture("sock.log", action="start", writes=True)
        self.boots = boot_count(self.ctx)  # the boot this event falls in (a reset may come before the judge)
        self.t0 = int((self.ctx.fixture("hw.observe") or {}).get("t_us", 0))

    def judge(self, old: str, required: bool = True):
        from .t_m3_rfpath import TOL_US, t_rf_off_us
        from .t_reset_rf import guard_time_build
        from .trace import load
        ctx = self.ctx
        if self.missing or self.t0 is None:
            ctx.part(f"{self.label}: the address applied only after RF is gone: needs {', '.join(self.missing)} "
                     "(the address write's time against the RF off)")
            return
        try:
            entries = wait_addr_write(ctx, self.t0, old)
        finally:
            ctx.fixture("sock.log", action="stop")
        path = ctx.trace_file
        if not path:
            ctx.part(f"{self.label}: the address applied only after RF is gone: no hw.trace for this test")
            return
        guard = t_rf_off_us(ctx) if guard_time_build(ctx) else 0
        events = load(path)
        for name, ok, detail in addr_vs_rf_off(events, entries, self.t0, old, guard, TOL_US,
                                               getattr(self, "boots", None)):
            if ok is None:
                if required:
                    ctx.check(f"{self.label}: {name}", False, detail)
                else:
                    ctx.part(f"{self.label}: the address given up only after RF is gone: not timed, {detail}")
            else:
                ctx.check(f"{self.label}: {name}", ok, detail)
        judge_no_reset(ctx, self.label, events, getattr(self, "boots", None))


STORE_FIXTURES = ("flash.log", "net.log", "hw.trace", "hw.observe")


def mgmt_cmd(e: dict) -> int | None:
    """The command of a management datagram from its net.log head (the 18-byte header's bytes 12-13, mgmt.build)."""
    try:
        head = bytes.fromhex(e.get("head", ""))
    except ValueError:
        return None
    return int.from_bytes(head[12:14], "big") if len(head) >= 14 else None


def flash_end(e: dict) -> int:
    """The end of a flash.log entry (emu, 14 Dec: a program's t_us is the end of its first 32-byte word, t_last_us
    that of its last; an erase's t_us its start, t_end_us its end; all on hw.trace's and net.log's clock)."""
    return int(e.get("t_last_us") or e.get("t_end_us") or e.get("t_us", 0))


def store_reply_vs_rf_gone(events: list[dict], flash: list[dict], net: list[dict], since_us: int,
                           tol_us: int, boots: int | None = None) -> list[tuple[str, bool | None, str]]:
    """A SET_CONFIG that drops the arm (spec 17aa837f: A1.6 C-1, A1.9, B2.3 "Flash work"; T-A1-30): unkey and
    disarm, RF gone, the store write, the reply. (name, ok, detail) for: the first flash program or erase from
    since_us on (flash.log) not before RF gone, which the bias at 0 in hw.trace marks (as addr_vs_rf_off, tol_us +
    ORDER_US in the image's favour); the reply (the first send net.log shows from the management port, 7251, from
    since_us on whose head names SET_CONFIG: not the challenge's) not before RF gone, and not before the store write
    starts; no store write ending after the reply (flash_end). ok None:
    no store write or no reply seen (the caller fails it)."""
    from .mgmt import CMD
    from .p2 import PORT_MGMT
    from .trace import bias_zero_at
    gone = bias_zero_at(this_boot(events, boots), since_us)
    w = sorted((e for e in flash if e.get("op") in ("program", "erase") and e.get("t_us", 0) >= since_us),
               key=lambda e: e["t_us"])
    rep = [e["t_us"] for e in net if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_MGMT
           and e.get("t_us", 0) >= since_us and mgmt_cmd(e) == CMD["SET_CONFIG"]]
    reply = min(rep) if rep else None
    lo = None if gone is None else gone - tol_us - ORDER_US
    rf = f"RF gone (the bias at 0) at {gone} us; key at {since_us} us"
    out = []
    if not w:
        out.append(("the store write after RF gone (flash.log)", None, f"no flash program or erase from {since_us} us"))
    else:
        out.append(("the store write not before RF gone (flash.log against hw.trace)",
                    lo is not None and w[0]["t_us"] >= lo, f"first {w[0].get('op')} at {w[0]['t_us']} us; {rf}"))
    if reply is None:
        out.append(("the reply after RF gone (net.log)", None,
                    f"no SET_CONFIG reply from port {PORT_MGMT} from {since_us} us"))
        return out
    out.append(("the reply not before RF gone (net.log against hw.trace)", lo is not None and reply >= lo,
                f"reply sent at {reply} us; {rf}"))
    if w:
        after = [flash_end(e) for e in w if flash_end(e) > reply]
        out.append(("the store write, then the reply (B2.3: the reply after the flash work)",
                    w[0]["t_us"] <= reply and not after,
                    f"store writes {w[0]['t_us']} to {max(flash_end(e) for e in w)} us ({len(w)}), reply at {reply} us"
                    + (f"; {len(after)} ending after the reply" if after else "")))
    return out


class StoreTiming:
    """T-A1-30's "the store write and the reply come after RF is gone, never before it" (spec 17aa837f) on an endpoint
    with flash.log, net.log, hw.trace and hw.observe (the emulator): start() right before the SET_CONFIG, while keyed;
    judge() after the reply. Elsewhere one part with the reason (the reference model has no hw.trace)."""

    def __init__(self, ctx, label: str):
        fx = ctx.endpoint.get("fixtures", [])
        self.ctx, self.label, self.t0 = ctx, label, None
        self.missing = [f for f in STORE_FIXTURES if f not in fx]

    def start(self):
        if self.missing:
            return
        from .t_a2 import netlog_start
        from .t_flash import flog_start
        flog_start(self.ctx)
        netlog_start(self.ctx)
        self.boots = boot_count(self.ctx)
        self.t0 = int((self.ctx.fixture("hw.observe") or {}).get("t_us", 0))

    def judge(self):
        from .t_a2 import netlog_read
        from .t_flash import flog
        from .t_m3_rfpath import TOL_US
        from .trace import load
        ctx = self.ctx
        if self.missing or self.t0 is None:
            ctx.part(f"{self.label}: the store write and the reply after RF gone: needs {', '.join(self.missing)}")
            return
        path = ctx.trace_file
        if not path:
            ctx.part(f"{self.label}: the store write and the reply after RF gone: no hw.trace for this test")
            return
        events = load(path)
        for name, ok, detail in store_reply_vs_rf_gone(events, flog(ctx), netlog_read(ctx), self.t0, TOL_US,
                                                     getattr(self, "boots", None)):
            ctx.check(f"{self.label}: {name}", bool(ok), detail)
        judge_no_reset(ctx, self.label, events, getattr(self, "boots", None))


def judge_drop(pushes) -> tuple[bool, int | None, str]:
    """(the TX_STATE push showing unkeyed came before the TX_ARM_STATE push showing the drop, or both in one push
    (t_radio_bodies.unkey_then_drop), the drop reason, detail)."""
    from .t_radio_bodies import unkey_then_drop
    ok, how = unkey_then_drop(pushes)
    dr = next((i for i, (a, v) in enumerate(pushes) if a == TX_ARM_STATE and v & 0xF == 0), None)
    reason = None if dr is None else pushes[dr][1] >> 16 & 0xFF
    return ok, reason, f"{how}; pushes {[(hex(a), v) for a, v in pushes]}"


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
    """dhcp.start with a short lease, a power cycle in DHCP mode: the leased address, any address in the bench's
    server's subnet, or None. Not only LEASED (the server's first offer): a client may ask for its last address again
    (RFC 2131 3.2, INIT-REBOOT) and the server may grant it, as emu's did after the renewal case moved the radio to
    OTHER (1aa884f7-emu-keys: the four later cases found 192.168.73.20 still held)."""
    from .t_dhcpmode import NET
    from .t_linklocal import current_ip
    ctx.fixture("dhcp.start", lease_s=LEASE_S)
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle with the DHCP server", 60)
    reread_endpoint(ctx)
    ip = current_ip(ctx)
    return ip if isinstance(ip, str) and ip.startswith(NET) else None


def other_than(ip: str) -> str:
    """The address the renewal moves the radio to: OTHER in the server's subnet, or OTHER + 1 where the lease is it."""
    from .t_dhcpmode import NET
    return NET + str(OTHER if ip != NET + str(OTHER) else OTHER + 1)


OTHER = 20  # the last byte of the address a renewal moves the radio to, in dhcp.start's subnet


def old_probes_judged(entries: list[dict], ports: set[int]) -> tuple[list[dict], list[dict]]:
    """(the probes net.log shows dropped as 'not our address', the probes the radio took), the probes being the
    datagrams from the bench's probe sockets (peer port in ports)."""
    from .t_dhcpmode import NOT_OURS
    mine = [e for e in entries if str(e.get("peer", "")).rsplit(":", 1)[-1] in {str(x) for x in ports}]
    return ([e for e in mine if e.get("dir") == "dropped" and e.get("reason") == NOT_OURS],
            [e for e in mine if e.get("dir") == "to_radio"])


def old_address_silent(ctx, old_net, ip: str, label: str):
    """"Stops using the old address" (A1.11a). Where the endpoint reaches the radio through radio.connect (the
    emulator), that map always reaches the current address (testlist-format v1.10), so a probe through it says nothing
    of the old one (emu, 1aa884f7: the bench's IDENTIFY went to the new .20 and was answered there). There the
    probes go through radio.former (net.endpoint after the change; former.connect reaches the chip with destination
    IP the old address, and a datagram from it reads as from the old address): nothing answers, and net.log shows
    them dropped as 'not our address' and none taken (openg7250, 13 Dec). The mapping of this address is taken from
    radio.formers (emu/bench 85e97f47: every address held in the run, so a second earlier address is judged too;
    ek27 had 'not judged' there), else radio.former. No mapping for this address, or no net.log: a part. Without radio.connect (the model, a radio) the old address is probed directly, as before."""
    from .mgmt import Mgmt
    from .core import judge_silent
    from .t_a2 import netlog_start
    from .t_dhcpmode import former_net_for, netlog_entries
    from .t_stored import FORMER_S
    name = f"{label}: nothing answers at the old address {ip}"
    if not (ctx.endpoint.get("radio") or {}).get("connect"):
        from .t_stored import silent_at
        silent_at(ctx, old_net, name)
        return
    reread_endpoint(ctx)
    fn = former_net_for(ctx, ip)
    if fn is None or not {1024, 7251} <= set(fn.connect):
        ctx.part(f"{name}: not judged, the endpoint reaches the radio through radio.connect (the current address) and "
                 f"names no radio.formers entry (or radio.former) for {ip} with ports 1024 and 7251")
        return
    if not netlog_start(ctx):
        ctx.part(f"{name}: not judged, no net.log to show the probes to {ip} reached the chip")
        return
    with Host(fn) as h, Mgmt(fn) as c:
        def probe():
            return [w for w, ok in (("discovery", bool(h.discover(0.25))),
                                    ("IDENTIFY", c.req("IDENTIFY", timeout=0.25) is not None)) if ok]
        judge_silent(ctx, f"{name} (through radio.former)", FORMER_S, probe)
        ports = {x for x in (getattr(h, "port", None), getattr(c, "port", None)) if x is not None}
    dropped, taken = old_probes_judged(netlog_entries(ctx), ports)
    ctx.check(f"{name}: the probes to {ip} reach the chip and are dropped as 'not our address' (net.log)", bool(dropped),
              f"{len(dropped)} dropped from the probe ports {sorted(ports)}")
    ctx.eq(f"{name}: none of the probes to {ip} taken by the radio (net.log to_radio)", len(taken), 0)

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
    from .t_emu_a3 import EMU_KEYS, LOCKED, tx_path
    from .t_radio_bodies import keyed_owner
    from .t_setip import begin, end
    from .t_linklocal import current_ip
    ctx.need("dhcp.server")
    s = begin(ctx, "dhcp.server")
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
            other = other_than(ip)
            old_net = ctx.net
            timing = AddrTiming(ctx, label)
            with Host(ctx.net) as h:
                o = keyed_owner(ctx, h)
                try:
                    if then != "kept":
                        h.keepalive(**dict(o.hp, ptt=True))
                        timing.start()
                    event(ctx, other)
                    pushes = watch(ctx, h, o, EVENT_S, stop_at_drop=then != "kept")
                    if then == "kept":
                        detail = judge_drop(pushes)[2]
                        ctx.check(f"{label}: nothing changes (no unkey, no drop over {EVENT_S:g} s, past the renewal)",
                                  not any(a == TX_ARM_STATE and v & 0xF == 0 for a, v in pushes) and
                                  not any(a == TX_STATE and v & 1 == 0 for a, v in pushes), detail)
                        continue
                    ok, reason, detail = judge_drop(pushes)
                    ctx.check(f"{label}: unkeyed, then the arm dropped (the TX_STATE push before the TX_ARM_STATE push, "
                              "or both in one push)", ok, detail)
                    ctx.eq(f"{label}: the drop reason SESSION_CHANGED", reason, DROP_SESSION_CHANGED)
                    timing.judge(ip, required=then == "moves")
                finally:
                    o.set(ptt=False)
                    h.running = False
                    h.stop()
            if then == "moves":
                wait_reachable(ctx, f"{label}: the new address", 40)
                reread_endpoint(ctx)
                ctx.eq(f"{label}: the radio uses the new address", current_ip(ctx), other)
            old_address_silent(ctx, old_net, ip, label)
            ctx.fixture("dhcp.stop")
    finally:
        end(ctx, s)
