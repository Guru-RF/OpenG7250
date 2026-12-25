"""Management channel client (spec A1.4, A1.10; payloads provisional as in
product/refmodel/docs/mgmt-payloads.md). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import hashlib
import hmac
import select
import socket
import struct
import time

MAGIC = 0x47374D47
CMD = dict(IDENTIFY=0x0001, GET_STATS=0x0002, GET_CHALLENGE=0x0010, SET_FIRST_SECRET=0x0011,
           CHANGE_SECRET=0x0012, END_WRITE_SESSION=0x0013, GET_CONFIG=0x0020, SET_CONFIG=0x0021,
           FACTORY_RESET=0x0022, SWITCH_LEVEL=0x0023, RESTART=0x0024, READ_LOG=0x0030,
           CLEAR_LOG=0x0031, UPDATE_BEGIN=0x0040, UPDATE_BLOCK=0x0041, UPDATE_VERIFY=0x0042,
           UPDATE_ACTIVATE=0x0043, UPDATE_ABORT=0x0044, UPDATE_STATUS=0x0045, ROLLBACK=0x0046,
           RETURN_TO_STOCK=0x0050, ENTER_VENDOR_RECOVERY=0x0051, GET_CALIBRATION=0x0060,
           SET_CALIBRATION=0x0061, CLEAR_CALIBRATION=0x0062,
           GET_SENSORS_RAW=0x0063,  # 0098 (accepted 5 Dec 2026)
           SET_MEASUREMENT_FLAG=0x0070,  # 0105 (accepted 5 Dec 2026)
           RF_PATH_TEST=0x0071)  # 0125 (accepted 6 Dec 2026): measurement builds only

# Annex P freeze rule: every parameter of groups P-RF, P-PWR, P-SEN, P-TIM, and P-TX-1, P-ATU-1,
# P-ANT-1 (Table P-1).
FREEZE_SET = ([f"P-RF-{i}" for i in range(1, 6)] + [f"P-PWR-{i}" for i in range(1, 6)]
              + [f"P-SEN-{i}" for i in range(1, 5)] + ["P-SEN-6", "P-TIM-1", "P-TIM-2", "P-RX-2", "P-TX-1", "P-ATU-1",
                                                                      "P-ANT-1", "P-SYS-9"])
# P-RX-2: 0042; P-SYS-9: 0050; the freeze rule names P-SEN-1 to P-SEN-4 and P-SEN-6, not P-SEN-5 (0096, 0102)


def calibration_payload(entries: dict[str, bytes], date: int = 0, source: str = "testbench") -> bytes:
    """SET_CALIBRATION payload (Annex M Tables M-1, M-5)."""
    b = struct.pack(">IB", date, len(source)) + source.encode()
    for k, v in entries.items():
        b += struct.pack(">B", len(k)) + k.encode() + struct.pack(">H", len(v)) + v
    return b


def config_tlv(*items: tuple[int, bytes]) -> bytes:
    """SET_CONFIG payload (Annex M Table M-3)."""
    return b"".join(bytes([t, len(v)]) + v for t, v in items)


STORED_KEY = "_stored_c1"  # endpoint key ("_": the bench's own, kept by reread_endpoint) for stored_record()


def stored_record(ep: dict | None, sent: dict | None, rep: dict):
    """The C-1 address items (tag 1 address mode, tag 2 address) of each SET_CONFIG the radio answered with 0,
    kept in the endpoint for the run (A1.6: they are stored and in force at the next start); a FACTORY_RESET
    answered with 0 makes them unknown again. Read by p2.stored_address_note(); a note, never a verdict."""
    if ep is None or sent is None or rep.get("status") != 0 or rep.get("cmd") != sent["cmd"]:
        return
    if sent["cmd"] == CMD["FACTORY_RESET"]:
        ep.pop(STORED_KEY, None)
    elif sent["cmd"] == CMD["SET_CONFIG"]:
        items = {k: v for k, v in tlv(sent["payload"]).items() if k in (1, 2)}
        if items:
            ep.setdefault(STORED_KEY, {}).update(items)


def build(cmd: int, payload: bytes = b"", rid: int = 1, major: int = 1, minor: int = 0,
          typ: int = 1, flags: int = 0, declared_n: int | None = None) -> bytes:
    n = len(payload) if declared_n is None else declared_n
    return struct.pack(">IBBBBIHHH", MAGIC, major, minor, typ, flags, rid, cmd, 0, n) + payload


def parse(d: bytes) -> dict | None:
    if len(d) < 18 or struct.unpack_from(">I", d)[0] != MAGIC:
        return None
    magic, ma, mi, typ, flags, rid, cmd, status, n = struct.unpack_from(">IBBBBIHHH", d)
    return dict(major=ma, minor=mi, type=typ, flags=flags, id=rid, cmd=cmd, status=status,
                payload=d[18:18 + n], raw=d)


def tlv(payload: bytes) -> dict[int, bytes]:
    out, i = {}, 0
    while i + 2 <= len(payload):
        t, ln = payload[i], payload[i + 1]
        out[t] = payload[i + 2:i + 2 + ln]
        i += 2 + ln
    return out


class Mgmt:
    def __init__(self, net, idx: int = 0, port: int = 0):
        self.net = net
        self.radio = net.radio_ip
        self.s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        try:
            self.port = net.bind(self.s, idx, port)
        except BaseException:
            self.s.close()
            raise
        self.rid = int(time.time() * 1000) & 0xFFFF

    def close(self):
        self.s.close()

    def __enter__(self):
        return self

    def __exit__(self, *a):
        self.close()

    pace = 0  # requests per second at most from this socket (0 = unpaced; A1.10 S4 caps at 20)
    clock = None  # core.RadioClock: pacing and reply waits also in radio time (an emulator)
    host_time = False  # True: reply waits in host time only, calling no fixture (a load thread beside a blocking
    # fixture such as time.wait: its hw.observe would wait for it; T-B5-23, count of dedd9601)
    why = ""  # why the last retransmitted request has no reply

    def raw(self, data: bytes, timeout: float = 0.5, kind: str = "unicast") -> list[dict]:
        self.post(data, kind)
        return self.listen(data, timeout)

    def post(self, data: bytes, kind: str = "unicast"):
        """Send one datagram, paced on the wall clock and, on an emulator, in radio time. The radio time of a datagram
        is taken after it has been sent, never before: a send that reaches the radio later than a time taken before it
        (host load) would let one more in within a radio second (the flake of 30 Nov)."""
        if self.pace:
            sent = self.__dict__.setdefault("_sent", [])
            now = time.monotonic()
            sent[:] = [t for t in sent if now - t < 1.0]
            if len(sent) >= self.pace:
                time.sleep(max(0.0, 1.0 - (now - sent[0])) + 0.005)
        rt = None
        if self.pace and self.clock is not None and self.clock.emu:
            # the radio counts its cap in radio time: at most `pace` datagrams in any second of it
            rt = self.__dict__.setdefault("_sent_rt", [])
            now, w0 = self.clock.now(), time.monotonic()
            while len(rt) >= self.pace and now - rt[-self.pace] < 1.0 and time.monotonic() - w0 < 20:
                time.sleep(0.02)
                now = self.clock.now()
        self.s.sendto(data, self.net.dest(7251, kind))
        if self.pace:
            self.__dict__["_sent"].append(time.monotonic())
        if rt is not None:
            rt.append(self.clock.now())
            del rt[:-self.pace]

    def listen(self, data: bytes, timeout: float) -> list[dict]:
        """The reply to the request `data`, within timeout seconds of host time and, where a test sets a radio clock
        (p2.Host.radio_clock: hw.observe on an emulator), of radio time too (the host-clock audit, 2 Dec); [] if none.
        The host wait gives up after core.WALL_CAP."""
        # only the reply to this request: a late reply to an earlier one (same socket) is not its
        # answer and is counted in self.stale (a framing-error reply, 16-19, may not carry the id)
        from .core import WALL_CAP
        from .p2 import Host
        sent = parse(data)
        clock = Host.radio_clock() if Host.radio_clock and not self.host_time else None
        # a clock that costs a fixture round trip is read after the first select's datagram is handled, not before it
        # (as Host.recv, emu 2 Dec): a reply is not delayed by it; the radio window only gets longer
        from .p2 import clock_round_trip
        w0, got = time.monotonic(), []
        r0 = (None if clock_round_trip(clock) else clock()) if clock else 0.0
        first = [True]

        k = Host.time_scale if clock else 1.0

        def left() -> float:
            nonlocal r0
            if clock and r0 is None and not first[0]:
                r0 = clock()
            first[0] = False
            w = time.monotonic() - w0
            if w > WALL_CAP[0] * timeout + WALL_CAP[1]:
                return 0.0
            if k > 1:  # a radio faster than the host: radio time decides, with a host floor of timeout / scale
                if r0 is None:
                    return min(0.005, timeout)
                if w >= timeout / k and clock() - r0 >= timeout:
                    return 0.0
                return max(min(0.05 / k, timeout / k - w), 0.002)
            if w < timeout:
                return min(0.05, timeout - w) if clock else timeout - w
            return 0.05 if clock and (r0 is None or clock() - r0 < timeout) else 0.0
        while (wait := left()) > 0:
            r, _, _ = select.select([self.s], [], [], wait)
            if not r:
                continue  # left() ends the window (host and radio time)
            d, src = self.s.recvfrom(4096)
            if self.net.radio_port(src) == 7251:
                rep = parse(d)
                if sent and rep and rep["id"] != sent["id"] and rep["status"] not in (16, 17, 18, 19):
                    self.stale = getattr(self, "stale", 0) + 1
                    continue
                got.append(rep or {"raw": d})
                if rep is not None:
                    stored_record(getattr(self.net, "ep", None), sent, rep)
                break
        return got

    def next_id(self) -> int:
        self.rid = (self.rid + 1) & 0xFFFFFFFF
        return self.rid

    def once(self, cmd: str, data: bytes, timeout: float | None):
        """With no `timeout`, a request as a host sends it (A1.4): the same datagram every 500 ms, up to 5 times, or for
        16 s where it may do flash work (0069), so that one that meets the management port closed while the DHCP client
        borrows its socket (A1.11, up to 2 s; 0041) is resent, not lost (T-A1-99 in 1137a46d). A `timeout` given by the
        caller: one datagram and that wait (a test that sends once on purpose)."""
        if timeout is None:
            return send_retransmit(self, data, FLASH_WINDOW_S if cmd in FLASH_CMDS else None, cmd)
        r = self.raw(data, timeout)
        return r[0] if r else None

    def req(self, cmd: str, payload: bytes = b"", timeout: float | None = None, rid: int | None = None):
        return self.once(cmd, build(CMD[cmd], payload, rid if rid is not None else self.next_id()), timeout)

    def challenge(self) -> bytes | None:
        r = self.req("GET_CHALLENGE")
        return r["payload"] if r and r["status"] == 0 else None

    def authed(self, cmd: str, secret: bytes, payload: bytes = b"", challenge: bytes | None = None,
               rid: int | None = None, timeout: float | None = None, mangle: bool = False):
        ch = challenge
        if ch is None:
            ch = self.challenge()  # retransmitted per A1.4 (once())
        if ch is None:
            return None
        msg = build(CMD[cmd], payload, rid if rid is not None else self.next_id(), flags=1)
        mac = hmac.new(secret, ch + msg, hashlib.sha256).digest()
        if mangle:
            mac = bytes([mac[0] ^ 1]) + mac[1:]
        return self.once(cmd, msg + mac, timeout)


RETRANSMIT_S, RETRANSMITS = 0.5, 5  # A1.4 host retransmission: every 500 ms, up to 5 times (0041)


FLASH_WINDOW_S = 16.0  # a request that may do flash work: at least 16 s (0069)
FLASH_CMDS = {"SET_CONFIG", "SET_FIRST_SECRET", "CHANGE_SECRET", "FACTORY_RESET", "SET_CALIBRATION", "CLEAR_CALIBRATION",
              "UPDATE_BEGIN", "UPDATE_BLOCK", "UPDATE_ACTIVATE", "ROLLBACK"}


REPEAT_WINDOW_S = 5.0  # the radio answers a repeat from its stored reply within 5 s (A1.4); later it may execute anew
RESET_CMDS = {"RESTART", "FACTORY_RESET", "UPDATE_ACTIVATE", "ROLLBACK"}  # commanded resets (A1.9)


def send_retransmit(c: "Mgmt", data: bytes, window: float | None = None, what: str = "request"):
    """One request datagram sent as a host does (A1.4): the same bytes, so the same request id,
    every 500 ms, up to 5 retransmissions (a DHCP borrow of at most 2 s is covered, A1.11), or,
    with `window`, for that many seconds (0069). Each wait lasts 500 ms of wall time and, on an
    emulator, also 500 ms of radio time (an erase can run at a fifth of real time); `window` counts
    radio time. The reply, or None with the reason in c.why.
    fw-m2's review of 7d8d38c: (N1) a reply to a retransmission sent more than 5 s after the first send may be a new
    execution, not the stored reply (A1.4's repeat window; 33 for an authenticated request, 36 for SET_FIRST_SECRET
    after a lost 0): it is returned and flagged in c.why (c.late_repeat True). (N2) a commanded reset answered 1 (in
    progress: the reset waits for RF gone, fw-m3 18f98451) is retransmitted on until its final reply; the 1 is
    returned only where none came. (N3) a repeat that the radio's 4-host store or an address change has forgotten is
    executed again, as A1.4 allows: nothing to do here."""
    clock = c.clock if c.clock is not None and c.clock.emu else None
    w0, t0, sends = time.monotonic(), None, 0
    limit = window if window is not None else (1 + RETRANSMITS) * RETRANSMIT_S
    cap = limit * 12 + 60  # wall: the emulator stands still
    c.late_repeat, pending = False, None

    def final(rep):
        """The reply to return, or None to retransmit on (N2); c.why set (N1)."""
        nonlocal pending
        if rep.get("status") == 1 and what in RESET_CMDS:
            pending = rep
            return None
        since = (clock.now() - t0) if clock is not None and t0 is not None else time.monotonic() - w0
        c.late_repeat = sends > 1 and since - RETRANSMIT_S > REPEAT_WINDOW_S
        c.why = (f"{what}: the reply came to a retransmission sent {since - RETRANSMIT_S:.1f} s after the first send, "
                 f"past the radio's {REPEAT_WINDOW_S:g} s repeat window (A1.4): status {rep.get('status')} may be a new "
                 "execution, not the stored reply") if c.late_repeat else ""
        return rep
    while True:
        r = c.raw(data, timeout=RETRANSMIT_S)
        sends += 1
        if r and final(r[0]) is not None:
            return r[0]
        if clock is not None:  # no reply in 500 ms of wall time: look at the radio's clock
            t_send = clock.now() if t0 is None else t_send_next
            if t0 is None:
                t0 = t_send  # the first wait is not counted: never shorter than the rule
            while clock.now() - t_send < RETRANSMIT_S and time.monotonic() - w0 < cap:
                r = c.listen(data, 0.1)
                if r and final(r[0]) is not None:
                    return r[0]
            t_send_next = clock.now()
            spent = t_send_next - t0
        else:
            spent = time.monotonic() - w0
        done = spent >= limit if window is not None else sends > RETRANSMITS
        wall = time.monotonic() - w0
        if done or wall >= cap:
            if pending is not None:  # N2: only the 1 came in the window
                c.why = f"{what}: answered 1 (in progress) and no final reply in {sends} sends over {spent:.1f} s"
                return pending
            if not done and clock is not None:  # the radio's clock stood still: the bench gave up, not the radio
                c.why = (f"{what} not answered: the radio's clock advanced only {spent:.1f} s in {wall:.1f} s wall, so the "
                         f"bench's wall cap ({cap:.0f} s) ended the wait after {sends} sends; the radio did not have the "
                         f"{limit:g} s of radio time to answer (an emulator that stood still; "
                         f"{getattr(c, 'stale', 0)} replies to earlier ids set aside so far)")
            else:
                c.why = (f"no reply to {what} in {sends} sends over {spent:.1f} s of radio time, {wall:.1f} s wall"
                         f" ({getattr(c, 'stale', 0)} replies to earlier ids set aside so far)")
            return None


def req_retransmit(c: "Mgmt", cmd: str, payload: bytes = b""):
    """An unauthenticated request with A1.4 retransmission (16 s where it may do flash work)."""
    return send_retransmit(c, build(CMD[cmd], payload, c.next_id()), FLASH_WINDOW_S if cmd in FLASH_CMDS else None, cmd)


def signed(c: "Mgmt", cmd: str, secret: bytes, payload: bytes = b"") -> bytes | None:
    """The signed request datagram, with a fresh challenge (GET_CHALLENGE retransmitted per A1.4);
    None with the reason in c.why when the radio gives no challenge."""
    r = req_retransmit(c, "GET_CHALLENGE")
    if not r or r["status"] != 0:
        c.why = f"{cmd} not sent: " + (f"GET_CHALLENGE answered {r['status']}" if r else c.why)
        return None
    msg = build(CMD[cmd], payload, c.next_id(), flags=1)
    return msg + hmac.new(secret, r["payload"] + msg, hashlib.sha256).digest()


def authed_retransmit(c: "Mgmt", cmd: str, secret: bytes, payload: bytes = b"", window: float | None = None):
    """An authenticated request with A1.4 retransmission: GET_CHALLENGE retransmitted, then the
    signed request retransmitted unchanged (same id, same challenge and MAC: a retransmission the
    radio already answered is answered from its stored reply)."""
    data = signed(c, cmd, secret, payload)
    if data is None:
        return None
    if window is None and cmd in FLASH_CMDS:
        window = FLASH_WINDOW_S
    t0 = c.clock.now() if getattr(c, "timed", False) and c.clock is not None else None
    r = send_retransmit(c, data, window, cmd)
    if t0 is not None:
        c.reply_s = c.clock.now() - t0  # at most this long, radio time
    return r


def identify(ctx, c: Mgmt) -> dict[int, bytes]:
    """IDENTIFY TLVs (Annex M Table M-2), or a failed test."""
    r = ctx.got(req_retransmit(c, "IDENTIFY"), "IDENTIFY",
                f"no reply on port 7251 to the request and {RETRANSMITS} retransmissions 500 ms apart (A1.4)")
    if r.get("status") != 0:
        from .core import Missing
        raise Missing(f"IDENTIFY: status {r.get('status')}")
    return tlv(r["payload"])


def parse_calibration(payload: bytes):
    """GET_CALIBRATION reply (Annex M Table M-1, M-5): (set id, date, source, {id: value})."""
    set_id = payload[:32]
    date, sl = struct.unpack_from(">IB", payload, 32)
    source = payload[37:37 + sl].decode("ascii", "replace")
    i, entries = 37 + sl, {}
    while i < len(payload):
        il = payload[i]
        k = payload[i + 1:i + 1 + il].decode("ascii", "replace")
        vl = struct.unpack_from(">H", payload, i + 1 + il)[0]
        entries[k] = payload[i + 3 + il:i + 3 + il + vl]
        i += 3 + il + vl
    return set_id, date, source, entries


class SavedCalibration:
    """Save the radio's calibration set at the start of a test and put it back at the end, so a
    test that writes or clears it leaves the radio as it found it (with the secret in force then)."""

    def __init__(self, ctx, c: Mgmt):
        self.ctx, self.c = ctx, c
        g = ctx.got(c.req("GET_CALIBRATION"), "GET_CALIBRATION", f"no reply on port 7251 to the request and {RETRANSMITS} retransmissions 500 ms apart (A1.4)")
        self.set_id, self.date, self.source, self.entries = parse_calibration(g["payload"])

    @property
    def empty(self) -> bool:
        return self.set_id == bytes(32)

    def restore(self, secret: bytes):
        import time
        for _ in range(4):  # 57 while the test's P2 session still runs: it ends by its watchdog in 1 s
            if self.empty:
                r = self.c.authed("CLEAR_CALIBRATION", secret)
            else:
                r = self.c.authed("SET_CALIBRATION", secret, calibration_payload(self.entries, self.date, self.source))
            if not r or r.get("status") != 57:
                break
            from .p2 import radio_pause
            radio_pause(0.6)  # the session's watchdog ends it in a radio second (the host-clock audit, 2 Dec)
        if not r or r.get("status") != 0:
            self.ctx.notes.append(f"calibration set not restored: {None if not r else r.get('status')}")
        self.c.authed("END_WRITE_SESSION", secret)


def parse_stats(payload: bytes) -> dict[str, int]:
    """GET_STATS reply (Table M-1): repeated name length (u8), name (ASCII), value (u64)."""
    out, i = {}, 0
    while i < len(payload):
        n = payload[i]
        name = payload[i + 1:i + 1 + n].decode("ascii", "replace")
        out[name] = int.from_bytes(payload[i + 1 + n:i + 9 + n], "big")
        i += 9 + n
    return out


def parse_log(payload: bytes) -> list[tuple[int, int, str]]:
    """READ_LOG reply (Table M-1): repeated sequence (u32), uptime ms (u32), text length (u8),
    text (ASCII)."""
    out, i = [], 0
    while i + 9 <= len(payload):
        seq = int.from_bytes(payload[i:i + 4], "big")
        up = int.from_bytes(payload[i + 4:i + 8], "big")
        n = payload[i + 8]
        out.append((seq, up, payload[i + 9:i + 9 + n].decode("ascii", "replace")))
        i += 9 + n
    return out


def stats(c: "Mgmt") -> dict[str, int] | None:
    """GET_STATS with the host's retransmission of A1.4: a request that falls into a socket borrow (at most
    2 s, A1.11) gets no answer, and the retransmission covers it."""
    r = req_retransmit(c, "GET_STATS")
    return parse_stats(r["payload"]) if r and r.get("status") == 0 else None


LOG_PAGES_MAX = 256  # READ_LOG pages in one read: a bound for the bench, far above any log an image keeps


def read_log(c: "Mgmt", first: int = 0, complete: bool = False) -> list[tuple[int, int, str]]:
    """Every log entry from sequence `first` on, page by page (L-3). `complete`: a page without an
    answer fails the test instead of ending the list. Only entries numbered `first` or later are kept, and a
    page with none of them ends the read (c.log_stall says what came; with `complete` the test fails): READ_LOG
    gives the entries from the first sequence number wanted (Table M-1), and a reply that does not move on must
    not make the bench ask again for ever (emu's T-A3-80 on a0558f5b: 351 requests in a row, a timeout)."""
    out: list = []
    c.log_stall = ""
    for _ in range(LOG_PAGES_MAX):
        r = req_retransmit(c, "READ_LOG", first.to_bytes(4, "big"))
        if not r or r.get("status") != 0:
            if complete:
                from .core import Missing
                raise Missing(f"READ_LOG: {'status ' + str(r.get('status')) if r else c.why}")
            return out
        page = parse_log(r["payload"])
        if not page:
            return out
        new = [e for e in page if e[0] >= first]
        if not new:
            c.log_stall = (f"READ_LOG from sequence {first} answered {len(page)} entries, none numbered {first} or "
                           f"later (sequences {page[0][0]} to {page[-1][0]}; Table M-1: from the first wanted)")
            if complete:
                from .core import Missing
                raise Missing(c.log_stall)
            return out
        out += new
        first = max(e[0] for e in new) + 1
    c.log_stall = f"READ_LOG: still more after {LOG_PAGES_MAX} pages ({len(out)} entries; the bench's bound)"
    if complete:
        from .core import Missing
        raise Missing(c.log_stall)
    return out
