"""Radio target: the needs-radio tests on the real radio (testlist-format section 6), with the same test lists
and result files as the emulator runs, and a TX guard in front of every datagram the bench sends.

The guard reads each outgoing UDP datagram for a TX request of B10.1 (High Priority byte 4 bit [1] PTT;
byte 5 bits [1] or [2] with bit [0] set, CWX; a register write of `ATU_TUNE` other than 0) and for an arm
(a register write of `TX_ARM`). A request is refused before it leaves the host unless the run allows it:
keying needs `--allow-key`, the dummy load on both ports confirmed (HIS 90, section 6 of the format), and
the test's `params.pending` set. A refused request ends the test as a part not run (PartSkip); a test
with a refusal never passes. KEY is not a requester in v1.0 (0030), so nothing on the network can make it one.

Safety tests of M3 on the radio (design-note.md M3; the coordinator, 30 Nov 2026): the needs-radio tests
of A3 and B11 (`list --target needs-radio --section A3 --section B11`).

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import socket
from dataclasses import dataclass, field

from . import core
from .core import PartSkip
from .p2 import ATU_TUNE, PORT_HP, PORT_REG, TX_ARM, parse_regs

M3_SECTIONS = ("A3", "B11")


class TxRefused(PartSkip):
    """The TX guard refused a datagram: the part of the test that needs it did not run."""


def tx_request(port: int, data: bytes) -> str | None:
    """The TX request of B10.1 that a datagram to radio port `port` carries, or None."""
    if port == PORT_HP:
        if len(data) > 4 and data[4] & 0x02:
            return "PTT (High Priority byte 4 bit [1])"
        if len(data) > 5 and data[5] & 0x01 and data[5] & 0x06:
            return "CWX (High Priority byte 5 bit [1] or [2] with bit [0])"
    if port == PORT_REG and len(data) >= 10:
        for a, d in parse_regs(data):
            if a == ATU_TUNE and d:
                return f"ATU_TUNE = {d} (register write)"
    return None


def arm_request(port: int, data: bytes) -> str | None:
    """A register write of TX_ARM (B10.2) in a datagram to radio port `port`, or None. A write of 0 is a disarm (fw
    point 8): it passes --no-arm."""
    if port == PORT_REG and len(data) >= 10 and any(a == TX_ARM and v != 0 for a, v in parse_regs(data)):
        return "TX_ARM (register write)"
    return None


def radio_port(ep: dict, dest: tuple) -> int:
    """The radio port a datagram to `dest` reaches: through radio.connect, radio.former.connect or
    broadcast.send_to where the endpoint maps it; otherwise the destination port itself (the radio's
    own ports without mapping, section 3). Read from the endpoint at each send, since a test may move it."""
    host, port = dest[0], int(dest[1])
    maps = [(ep.get("radio") or {}).get("connect") or {},
            ((ep.get("radio") or {}).get("former") or {}).get("connect") or {},
            *(((ep.get("broadcast") or {}).get("send_to") or {}).values())]
    for m in maps:
        for rp, addr in m.items():
            h, p = str(addr).rsplit(":", 1)
            if h == host and int(p) == port:
                return int(rp)
    return port


@dataclass
class Policy:
    allow_key: bool = False  # --allow-key: TX requests may leave the host (with dummy_load and the pending set)
    allow_arm: bool = True  # an arm alone gives no RF (B10.1: no request keys without it); --no-arm refuses it
    dummy_load: bool = False  # --dummy-load: the operator confirms the dummy load on both ports (HIS 90)
    zero_iq: bool = False  # radio_day stage 3 only: zero I&Q while a test holds PTT itself (the coordinator, 1 Dec)
    tx_limit_ms: int | None = None  # radio_day's keyed stages: LIMIT_TX_TIME in each session (0.2: 30 s at most)
    # radio_day's stage 3 (fw point 4): LIMIT_FWD_POWER in each session, no write loosening it or the time limit, the
    # drive capped (byte 345), no test I&Q above the quiet feed's level
    power_limit_mw: int | None = None
    drive_cap: int | None = None
    quiet_iq_only: bool = False
    watch_takeover: bool = False  # the radio day's keyed stages (fw point 5)
    feed_approved: bool = False  # --feed-approved: a declared quiet or zero feed may run on the radio (until ON8ST)
    dry_run: bool = False  # the model or an emulator stands in: a declared feed needs no approval

    def describe(self) -> dict:
        return {"key": "allowed" if self.allow_key and self.dummy_load else "refused",
                "arm": "allowed" if self.allow_arm else "refused", "dummy_load": self.dummy_load,
                "zero_iq": self.feeds_zero(), "tx_limit_ms": self.tx_limit_ms}

    def declared_feed(self, kind: str | None) -> str | None:
        """The feed a test's declaration (core.test iq) gets: "quiet" or "zero" only where keying is allowed and, on
        the radio, with --feed-approved (a dry run needs none); None: no automatic feed ("own", none declared, or not
        allowed). The reason a declared feed is not used: why_no_feed()."""
        if kind in ("quiet", "zero") and self.allow_key and self.dummy_load and (self.dry_run or self.feed_approved):
            return kind
        return None

    def why_no_feed(self, kind: str | None) -> str | None:
        if kind not in ("quiet", "zero") or self.declared_feed(kind):
            return None
        if not (self.allow_key and self.dummy_load):
            return f"the declared {kind} I&Q feed not used: keying is not allowed"
        return f"the declared {kind} I&Q feed not used: it needs --feed-approved on the radio (until ON8ST answers)"

    def feeds_zero(self) -> bool:
        """The zero I&Q feed only where keying is allowed (--allow-key with --dummy-load) and the keyed stage of the
        radio day asked for it (its set-up confirmed: the measurement build at 5 W, the loads, the wattmeter)."""
        return self.zero_iq and self.allow_key and self.dummy_load


@dataclass
class Guard:
    """Installed around a run: every UDP datagram this process sends passes check() first (install())."""
    endpoint: dict
    policy: Policy = field(default_factory=Policy)
    test_id: str = ""
    params: dict = field(default_factory=dict)
    pending: list = field(default_factory=list)  # this test's params.pending (Annex P "Tests")
    refused: list = field(default_factory=list)  # (test id, what) of this run
    sent_keys: list = field(default_factory=list)  # (test id, what) let through under --allow-key
    _orig = None  # {method: the original} while installed
    _feed_iq = None  # p2.Host.feed_iq before install
    _zero_iq = False  # p2.Host.zero_iq before install
    _tx_limit = None  # p2.Host.session_tx_limit_ms before install
    _stage3 = (None, None)  # p2.Host.session_fwd_power_mw, drive_cap before install
    _own = None

    def begin(self, tid: str, params: dict, pending: list):
        self.test_id, self.params, self.pending = tid, params, list(pending)

    def why_not_key(self) -> str | None:
        if not self.policy.allow_key:
            return "keying is off (no --allow-key)"
        if not self.policy.dummy_load:
            return "the dummy load on both ports is not confirmed (no --dummy-load; HIS 90)"
        missing = [p for p in self.pending if p not in self.params]
        if missing:
            return "pending " + ", ".join(missing) + " not set"
        return None

    def check(self, dest, data: bytes):
        """dest None or unreadable: the datagram is judged as if meant for each radio port that can carry a request."""
        try:
            ports = [radio_port(self.endpoint, dest)]
        except (ValueError, TypeError, IndexError):
            ports = [PORT_HP, PORT_REG]
        data = bytes(data)
        for port in ports:
            self._check(port, data)

    def _check(self, port: int, data: bytes):
        what = tx_request(port, data)
        if what:
            why = self.why_not_key()
            if why:
                self.refused.append((self.test_id, what))
                raise TxRefused(f"TX guard: {what} not sent: {why}")
            self.sent_keys.append((self.test_id, what))
        loose = self.stage_breach(port, data)
        if loose:
            self.refused.append((self.test_id, loose))
            raise TxRefused(f"TX guard: {loose}")
        arm = arm_request(port, data)
        if arm and not self.policy.allow_arm:
            self.refused.append((self.test_id, arm))
            raise TxRefused(f"TX guard: {arm} not sent: arming is off (--no-arm)")

    def stage_breach(self, port: int, data: bytes) -> str | None:
        """Stage 3's caps (fw point 4): a limit write that loosens the stage's LIMIT_FWD_POWER or LIMIT_TX_TIME (0 puts
        the built-in limit back), a drive above the cap, test I&Q above the quiet feed's level. None: within them."""
        from .p2 import LIMIT_FWD_POWER, LIMIT_TX_TIME, PORT_DUCIQ, QUIET_IQ_LSB
        pol = self.policy
        if port == PORT_REG and len(data) >= 10 and (pol.power_limit_mw or pol.tx_limit_ms):
            for a, v in parse_regs(data):
                for addr, cap, name in ((LIMIT_FWD_POWER, pol.power_limit_mw, "mW"), (LIMIT_TX_TIME, pol.tx_limit_ms, "ms")):
                    if cap and a == addr and (v == 0 or v > cap):
                        return f"a write of {a:#06x} = {v} not sent: it loosens the stage's {cap} {name}"
        if port == PORT_HP and pol.drive_cap is not None and len(data) > 345 and data[345] > pol.drive_cap:
            return f"a drive of {data[345]} (byte 345) not sent: above the stage's cap of {pol.drive_cap}"
        if port == PORT_DUCIQ and pol.quiet_iq_only and len(data) > 4:
            s = data[4:]
            peak = max((abs(int.from_bytes(s[i:i + 3], "big", signed=True)) for i in range(0, len(s) - 2, 3)), default=0)
            if peak > QUIET_IQ_LSB:
                return f"DUC I&Q with a peak of {peak} LSB not sent: above the quiet feed's {QUIET_IQ_LSB} LSB (stage 3)"
        return None

    SEND_METHODS = ("sendto", "send", "sendall", "sendmsg")

    def install(self):
        """Patch every send method of socket.socket. UDP: each datagram is checked, to the address given
        (sendto, sendmsg with an address) or the connected peer (send, sendall, sendmsg). A raw socket sends
        nothing while the guard is in: the bench has no use for one, and its payload could carry any request.
        Stream sockets (the fixture control socket) pass. The bench uses no other send path (_socket or the file
        descriptor; unit/test_radio.py checks the sources)."""
        if Guard._orig is not None:
            raise RuntimeError("a TX guard is already installed")
        # no automatic quiet DUC I&Q on the radio target (p2.Host.feed_iq): only what a test asks for (ask_iq); in the
        # radio day's keyed stage alone (Policy.feeds_zero), zero I&Q while a test holds PTT itself
        from . import p2
        Guard._feed_iq, p2.Host.feed_iq = p2.Host.feed_iq, self.policy.feeds_zero()
        Guard._zero_iq, p2.Host.zero_iq = p2.Host.zero_iq, self.policy.feeds_zero()
        Guard._tx_limit, p2.Host.session_tx_limit_ms = p2.Host.session_tx_limit_ms, self.policy.tx_limit_ms
        Guard._stage3 = (p2.Host.session_fwd_power_mw, p2.Host.drive_cap)
        p2.Host.watch_takeover, p2.Host.takeover = self.policy.watch_takeover, None
        p2.Host.session_fwd_power_mw, p2.Host.drive_cap = self.policy.power_limit_mw, self.policy.drive_cap
        guard = self
        orig = {m: getattr(socket.socket, m) for m in self.SEND_METHODS}
        own = {m: m in vars(socket.socket) for m in self.SEND_METHODS}  # else inherited from _socket.socket

        def judged(sock, dest, data):
            if sock.type == socket.SOCK_RAW:
                guard.refused.append((guard.test_id, "a raw socket send"))
                raise TxRefused("TX guard: a raw socket send refused (the radio target sends UDP only)")
            if sock.type == socket.SOCK_DGRAM:
                if dest is None:
                    try:
                        dest = sock.getpeername()
                    except OSError:
                        dest = None  # not connected: the send fails by itself; the data is still checked
                guard.check(dest, data)

        def sendto(sock, data, *rest):
            judged(sock, rest[-1] if rest else None, data)
            return orig["sendto"](sock, data, *rest)

        def send(sock, data, *rest):
            judged(sock, None, data)
            return orig["send"](sock, data, *rest)

        def sendall(sock, data, *rest):
            judged(sock, None, data)
            return orig["sendall"](sock, data, *rest)

        def sendmsg(sock, buffers, *rest):
            dest = rest[2] if len(rest) > 2 else None
            judged(sock, dest, b"".join(bytes(b) for b in buffers))
            return orig["sendmsg"](sock, buffers, *rest)
        Guard._orig, Guard._own = orig, own
        for m, f in (("sendto", sendto), ("send", send), ("sendall", sendall), ("sendmsg", sendmsg)):
            setattr(socket.socket, m, f)

    def uninstall(self):
        if Guard._feed_iq is not None:
            from . import p2
            p2.Host.feed_iq, Guard._feed_iq = Guard._feed_iq, None
            p2.Host.zero_iq, Guard._zero_iq = Guard._zero_iq, False
            p2.Host.session_tx_limit_ms, Guard._tx_limit = Guard._tx_limit, None
            p2.Host.session_fwd_power_mw, p2.Host.drive_cap = Guard._stage3
            p2.Host.watch_takeover = False
        if Guard._orig is not None:
            for m, f in Guard._orig.items():
                if Guard._own[m]:
                    setattr(socket.socket, m, f)
                else:
                    delattr(socket.socket, m)
            Guard._orig = Guard._own = None

    def __enter__(self):
        self.install()
        return self

    def __exit__(self, *a):
        self.uninstall()
        return False


def preflight(ep: dict, policy: Policy, dry_run: bool) -> list[str]:
    """What stops a run on this endpoint: an empty list runs. A radio run needs an endpoint of kind
    "radio"; a dry run takes any other kind (the reference model or an emulator stands in for the radio)
    and never one of kind "radio"."""
    bad = []
    kind = ep.get("kind")
    if dry_run and kind == "radio":
        bad.append("a dry run never talks to the radio: give an endpoint of the reference model or an emulator")
    if not dry_run and kind != "radio":
        bad.append(f"endpoint kind {kind!r}: a radio run needs kind \"radio\" (or --dry-run for a stand-in)")
    if not (ep.get("radio") or {}).get("ip"):
        bad.append("endpoint has no radio.ip")
    if policy.allow_key and not policy.dummy_load:
        bad.append("--allow-key needs --dummy-load: the dummy load on both ports confirmed (HIS 90)")
    return bad


def run_one(guard: Guard, tid: str, ctx: core.Ctx, pending: list) -> dict:
    """core.run_one under the guard: a test with a refusal never passes, and its result names each refusal."""
    from . import p2, readings
    if readings.SOURCES is not None and "rf.log" not in ctx.endpoint.get("fixtures", []):
        # with operator inputs, scope captures stand in for rf.log (core.Ctx.fixture, t_m3_rfpath.scope_rflog)
        ctx.endpoint.setdefault("fixtures", []).append("rf.log")
    if p2.Host.takeover:  # fw point 5: nothing more runs after a takeover
        return {"id": tid, "status": "blocked", "reason": f"not run: {p2.Host.takeover}", "checks": [],
                "takeover": p2.Host.takeover}
    guard.begin(tid, ctx.params, pending)
    n0, f0, d0 = len(guard.refused), p2.Host.feed_starts, p2.Host.drive_capped
    # the feed for this test: its declaration (core.test iq) where the policy allows it; an undeclared test gets the
    # stage-3 zero rule (feeds_zero, 5e80dee) or no feed; "own" gets none
    declared = getattr(core.REGISTRY.get(tid), "iq", None)
    kind = guard.policy.declared_feed(declared) if declared else ("zero" if guard.policy.feeds_zero() else None)
    saved = (p2.Host.feed_iq, p2.Host.zero_iq)
    p2.Host.feed_iq, p2.Host.zero_iq = kind is not None, kind == "zero"
    try:
        r = core.run_one(tid, ctx)
    finally:
        p2.Host.feed_iq, p2.Host.zero_iq = saved
    if kind and p2.Host.feed_starts > f0:  # logged with the result (the coordinator, 1 Dec)
        r["reason"] = "; ".join(filter(None, [r.get("reason", ""), f"{kind} I&Q feed while PTT held"]))
        r["iq_feed"] = kind
        if kind == "zero":
            r["zero_iq_feed"] = p2.Host.feed_starts - f0
    if p2.Host.drive_capped > d0:
        r["reason"] = "; ".join(filter(None, [r.get("reason", ""), f"drive capped at {guard.policy.drive_cap} "
                                              f"(byte 345, {p2.Host.drive_capped - d0} packets; stage 3)"]))
    if p2.Host.takeover:
        r["status"], r["takeover"] = "error", p2.Host.takeover
        r["reason"] = "; ".join(filter(None, [p2.Host.takeover, r.get("reason", "")]))
    why = guard.policy.why_no_feed(declared)
    if why:
        r["reason"] = "; ".join(filter(None, [r.get("reason", ""), why]))
    mine = [w for t, w in guard.refused[n0:]]
    if mine:
        seen = sorted(set(mine), key=mine.index)
        note = "TX guard refused " + ", ".join(f"{w} x{mine.count(w)}" for w in seen)
        if r.get("status") == "pass":  # judged on the checks before the refusal: the claim was not shown
            r["status"] = "skip"
            if "TX guard" not in r.get("reason", ""):
                r["reason"] = "; ".join(filter(None, [f"part not run: {note}", r.get("reason", "")]))
        elif "TX guard" not in r.get("reason", ""):
            r["reason"] = "; ".join(filter(None, [r.get("reason", ""), note]))
    return r


def plan(tests: list[dict], ep: dict, policy: Policy, params: dict) -> list[dict]:
    """Without sending anything: per test, what a run on this endpoint can give at most (not implemented,
    a fixture the endpoint lacks, a pending parameter, a TX part refused by the guard)."""
    have = set(ep.get("fixtures", []))
    out = []
    for t in tests:
        tid = t["id"]
        e = {"id": tid}
        if tid not in core.REGISTRY:
            e["at_most"], e["why"] = "skip", "not implemented in the test bench yet"
        else:
            lack = [n for n in t.get("needs", []) if n not in have and core.FIXTURE_GROUP.get(n, n) not in have]
            pend = [p for p in (t.get("params") or {}).get("pending", []) if p not in params]
            why = []
            if lack:
                why.append("fixtures not offered: " + ", ".join(lack))
            if pend:
                why.append("pending: " + ", ".join(pend))
            if t.get("tx_part") and policy.describe()["key"] == "refused":
                why.append("TX part refused by the guard")
            e["at_most"] = "pass" if not why else "skip or blocked"
            if why:
                e["why"] = "; ".join(why)
        out.append(e)
    return out
