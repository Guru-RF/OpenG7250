"""G7250-P2 host side, written from the spec (part B) only: packet builders and a host socket
set that sends from one source port per session (A2.2, B5.5) and demultiplexes what it receives
by the radio's sender port (B2.4a).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import select
import socket
import struct
import time

PORT_DISC, PORT_DDC, PORT_DUC, PORT_HP, PORT_DUCIQ, PORT_DDC0, PORT_REG, PORT_MGMT = (
    1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251)
LEVEL1_PORTS = (1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251)
ARM_MAGIC = 0x47375458
DSP_CLOCK = 122_880_000

# Table B8-2 addresses
CAP_REQUEST, STREAM_STATUS, LINK_STATUS, WRITE_STATUS = 0x0100, 0x0101, 0x0102, 0x0103
TX_ARM_TOKEN, TX_ARM, TX_ARM_STATE, TX_STATE = 0x0200, 0x0201, 0x0202, 0x0203
TX_MODE_CLASS, KEYED_TIMEOUT, WATCHDOG_STATE = 0x0204, 0x0205, 0x0206
SAFETY_STATE, FAULT_CODE, FAULT_CLEAR = 0x0210, 0x0211, 0x0215
LIMIT_TX_TIME, LIMIT_FWD_POWER, LIMIT_SWR, LIMIT_PA_TEMP = 0x0230, 0x0231, 0x0232, 0x0233
ATU_TUNE, ATU_STATE = 0x0400, 0x0401
# Table B8-3
WR = {1: "UNKNOWN_ADDRESS", 2: "READ_ONLY", 3: "NOT_OWNER", 4: "BAD_VALUE", 5: "LOOSER_LIMIT",
      6: "BUSY", 7: "NOT_CLEARABLE", 8: "KEYED", 9: "NOT_ARMED", 10: "NOT_KEYABLE",
      11: "NOT_CALIBRATED"}
WR_CODE = {v: k for k, v in WR.items()}
ARM_REJECT = {0: "none", 1: "NOT_OWNER", 2: "NOT_RUNNING", 3: "WATCHDOG_DISABLED", 4: "IN_FAULT", 5: "INHIBITED",
              6: "PTT_ACTIVE", 7: "LEVEL_NOT_ACTIVE", 8: "MAINTENANCE", 9: "NO_MODE_CLASS",
              10: "BAD_TOKEN", 11: "TX_NOT_IMPLEMENTED", 12: "NOT_CALIBRATED"}  # register map (fw point 11)


# Table A3-0, region 0 (0039): the transmit ranges in Hz, both edges inside
TX_RANGES_HZ = [(1_800_000, 2_000_000), (3_500_000, 3_900_000), (7_000_000, 7_200_000), (10_100_000, 10_150_000),
                (14_000_000, 14_350_000), (18_068_000, 18_168_000), (21_000_000, 21_450_000), (24_890_000, 24_990_000),
                (28_000_000, 29_700_000), (50_000_000, 54_000_000)]


def word_hz(word: int) -> float:
    """The frequency a phase word gives (B3.8: f = word x 122.88 MHz / 2^32)."""
    return word * DSP_CLOCK / 2**32


def phase(hz: float) -> int:
    """The phase word nearest to hz; where hz lies in a transmit range and that word's frequency would fall just
    outside it (a word aimed at a range edge), the word one step inside (B3.8: every check uses the frequency the
    word gives; spec's check of the encoders, 30 Nov)."""
    word = int(round(hz * 2**32 / DSP_CLOCK))
    for lo, hi in TX_RANGES_HZ:
        if lo <= hz <= hi:
            if word_hz(word) < lo:
                word += 1
            elif word_hz(word) > hi:
                word -= 1
            break
    return word & 0xFFFFFFFF


def discovery(pad: int = 60) -> bytes:
    b = bytearray(pad)
    b[4] = 0x02
    return bytes(b)


def general(wd: bool = True, pa: bool = False, b37: int = 0x08, b39: int = 0,
            ports: dict | None = None, reg_dest: int = 0) -> bytes:
    b = bytearray(60)
    b[4] = 0x00
    for off, val in (ports or {}).items():
        struct.pack_into(">H", b, off, val)
    struct.pack_into(">H", b, 31, reg_dest)
    b[37] = b37
    b[38] = 1 if wd else 0
    b[39] = b39
    b[58] = 1 if pa else 0
    return bytes(b)


def ddc_specific(rate: int = 192, enable: bool = True, size: int = 24) -> bytes:
    b = bytearray(1444)
    b[7] = 1 if enable else 0
    struct.pack_into(">H", b, 18, rate)
    b[22] = size
    return bytes(b)


def duc_specific(rate: int = 192, bits: int = 24, eer: bool = False, cw: int = 0,
                 speed: int = 0, weight: int = 0, hang: int = 0) -> bytes:
    """[P2] DUC specific packet: byte 5 bit [0] EER, the CW option bits [1]-[7] in `cw`
    (Table B10-1); byte 9 keyer speed, byte 10 weight, bytes 11-12 hang delay in ms."""
    b = bytearray(60)
    b[5] = (1 if eer else 0) | (cw & 0xFE)
    b[9] = speed
    b[10] = weight
    struct.pack_into(">H", b, 11, hang)
    struct.pack_into(">H", b, 14, rate)
    b[16] = bits
    return bytes(b)


def high_priority(run: bool = True, ptt: bool = False, ddc0_hz: float = 7.1e6,
                  duc0_hz: float = 14.2e6, drive: int = 0, cwx: int = 0, seq: int = 0) -> bytes:
    b = bytearray(1444)
    struct.pack_into(">I", b, 0, seq)
    b[4] = (1 if run else 0) | (2 if ptt else 0)
    b[5] = cwx
    struct.pack_into(">I", b, 9, phase(ddc0_hz))
    struct.pack_into(">I", b, 329, phase(duc0_hz))
    b[345] = drive
    return bytes(b)


def regs(pairs) -> bytes:
    return b"\0\0\0\0" + b"".join(struct.pack(">HI", a, d) for a, d in pairs)


def parse_regs(data: bytes) -> list[tuple[int, int]]:
    n = (len(data) - 4) // 6
    return [struct.unpack_from(">HI", data, 4 + 6 * i) for i in range(n)]


# Quiet DUC I&Q, fed while a host holds PTT so that the TX IQ underrun of B10.5 does not unkey: one packet's 240
# samples of I = +64 LSB, Q = 0 (about -100 dBFS, no measurable power). Not zero, on purpose: inside a PTT
# transmission with DUC I&Q, zero samples are "RF not commanded" (A3.9a item 6; Table A3-2), so a test that
# simulates the PA's output while keyed would enter RF_NOT_KEYED.
QUIET_IQ_LSB = 64
QUIET_IQ = QUIET_IQ_LSB.to_bytes(3, "big") + b"\x00\x00\x00"
QUIET_IQ *= 240
# The radio target's feed (radio_day stage 3 only; the coordinator, 1 Dec): every sample exactly 0.
ZERO_IQ = bytes(len(QUIET_IQ))
IQ_PERIOD_S = 0.00125  # 240 samples at 192 ksps


RCVBUF_TRY = (8 << 20, 4 << 20, 2 << 20)  # bytes; the first the system accepts (macOS kern.ipc.maxsockbuf 8 MiB)


class Host:
    """One P2 host: one UDP socket (one source port) for everything of its session.

    While this host holds PTT (a High Priority packet with run and PTT set) it feeds quiet DUC I&Q at 192 ksps on a
    thread of its own, as a P2 host does, so that the TX IQ underrun of B10.5 does not unkey a test that keys by PTT.
    A host that sends DUC I&Q itself takes over: the feeder stops and stays off for this host.
    `feed_iq` (class-wide): the automatic feed, on for the model and emulator targets; the radio target's guard
    turns it off (radio.Guard), so radio runs send no I&Q a test did not ask for. `ask_iq` (per host): a test's own
    request for the feed, which holds on every target (the drill)."""

    feed_iq = True
    ask_iq = False
    zero_iq = False  # class-wide: the feed sends ZERO_IQ (the radio target's keyed stage), not QUIET_IQ
    feed_starts = 0  # class-wide count of feeds started (radio.run_one notes the zero feed per test)
    # class-wide: the radio day's keyed stages (0.2: at most 30 s of continuous TX): each host writes LIMIT_TX_TIME
    # with this value once, right after its first High Priority packet with run set, so the radio enforces it
    session_tx_limit_ms = None
    # the radio day's stage 3 (fw point 4): LIMIT_FWD_POWER in each session with the time limit, and the drive (High
    # Priority byte 345) capped as the bench sends it; drive_capped counts the packets it lowered
    # the radio day's keyed stages (fw point 5): a takeover by another host ends the test and the day; open_hosts
    # counts the bench's own Hosts (a takeover by one of them is a test's own, e.g. T-A2's)
    watch_takeover = False
    takeover = None
    open_hosts = 0
    session_fwd_power_mw = None
    drive_cap = None
    drive_capped = 0
    # radio_clock: a factory of a radio-time clock (seconds), set by core.run_one for each test (core.RadioClock:
    # hw.observe on an emulator, the wall clock on the model). The feed is paced on it, a packet every 1.25 ms of
    # radio time, so what reaches the radio per radio second does not follow the host's load. None: host time
    # (the radio, the drill), where host time is radio time.
    radio_clock = None
    # radio seconds per host second on this target (the emulator block's time_scale, set by core.run_one; 1 for the
    # model and the radio). Above 1 the radio runs faster than the host: the waits then end on radio time, with a host
    # floor of timeout / time_scale, and the stimuli the bench paces in host time are sped up by it
    time_scale = 1.0
    _own_iq = False
    _feeder = None

    def __init__(self, net, idx: int = 0, port: int = 0):
        """`net`: a testbench.net.Net; `idx`: the endpoint host entry; `port`: a fixed source
        port (0 = any)."""
        self.net = net
        self.radio = net.radio_ip
        self.s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        # a receive buffer as large as the system allows (item 8 of 5 Dec): at the default (786896 bytes here) about
        # 0.66 s of DDC0 at 192 ksps fills it, and a push or answer that comes after is dropped by the kernel. The
        # waits that judge a later read also read meanwhile; this is the margin for the ones the audit cannot see
        for size in RCVBUF_TRY:
            try:
                self.s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, size)
                break
            except OSError:
                continue
        try:
            self.port = net.bind(self.s, idx, port)
        except BaseException:
            self.s.close()
            raise
        Host.open_hosts += 1
        self._counted = True

    def close(self):
        self._stop_feed()
        self.s.close()
        if self.__dict__.pop("_counted", False):
            Host.open_hosts -= 1

    def _watch(self, data: bytes):
        """fw point 5: while this host holds a confirmed session, a register packet holding only TX_ARM_STATE with drop
        reason 4 (TAKEOVER; Table B8-3 [23:16]) or a NOT_OWNER answer, with no other bench Host open: another
        host has the radio. The test ends (Takeover) and the bench never takes the radio back."""
        if not self.__dict__.get("_limit_ok"):
            # only a host that owns a confirmed session can lose it: a late notice of an earlier test's own takeover
            # reaches the next test's host at the same port; before the confirmation nothing has keyed, and a lost
            # session makes the confirmation fail, so PTT is refused anyway
            return
        pairs = parse_regs(data)
        why = None
        if pairs and all(a == TX_ARM_STATE for a, _ in pairs) and any((v >> 16) & 0xFF == 4 for _, v in pairs):
            why = "a TX_ARM_STATE notice with drop reason 4 (TAKEOVER)"
        elif any(r == "NOT_OWNER" for _, _, r in write_status(pairs)):
            why = "a WRITE_STATUS NOT_OWNER in this host's session"
        if why and Host.open_hosts <= 1:
            Host.takeover = f"takeover: {why}, with no other bench host open: another host has the radio"
            raise Takeover(Host.takeover)

    def __enter__(self):
        return self

    def __exit__(self, *a):
        self.close()

    def send(self, port: int, data: bytes, kind: str = "unicast"):
        """Send to a radio port; kind "limited" or "directed" for a broadcast."""
        if port == PORT_DUCIQ:
            self._own_iq = True  # the test's own I&Q from here on
            self._stop_feed()
        elif port == PORT_HP and len(data) > 4:
            if data[4] & 0b11 == 0b11 and (self.feed_iq or self.ask_iq) and not self._own_iq:
                self._start_feed()
            elif data[4] & 0b10 == 0 or data[4] & 1 == 0:
                self._stop_feed()
        if port == PORT_HP and Host.drive_cap is not None and len(data) > 345 and data[345] > Host.drive_cap:
            data = data[:345] + bytes([Host.drive_cap]) + data[346:]  # fw point 4: the stage's drive cap
            Host.drive_capped += 1
        if port == PORT_HP and len(data) > 4 and Host.session_tx_limit_ms:
            first = self._session_track(data)
            if data[4] & 0b11 == 0b11 and not self.__dict__.get("_limit_ok"):
                from .radio import TxRefused
                if first:
                    raise TxRefused("TX guard: PTT in a session's first High Priority packet, before LIMIT_TX_TIME is "
                                    f"confirmed ({Host.session_tx_limit_ms} ms, 0.2)")
                self._confirm_session_limit()
                if not self._limit_ok:
                    raise TxRefused(f"TX guard: PTT refused: LIMIT_TX_TIME {Host.session_tx_limit_ms} ms"
                                    + (f" and LIMIT_FWD_POWER {Host.session_fwd_power_mw} mW"
                                       if Host.session_fwd_power_mw else "")
                                    + " not confirmed in this session (no answer, or a WRITE_STATUS)")
        self.s.sendto(data, self.net.dest(port, kind))

    def _session_track(self, data: bytes) -> bool:
        """The radio day's keyed stages (Host.session_tx_limit_ms): the session as the bench sees it. fw resets the
        session limits at every session end (a stop, the watchdog, a takeover), so they are confirmed again in each
        session before its first PTT. A run clear, or a gap the watchdog would end (0.9 s since this host's last run
        packet), ends one. True where this packet starts a session."""
        now = time.monotonic()
        if not data[4] & 1:
            self._limit_ok = self._in_session = False
            return False
        if now - self.__dict__.get("_last_run_hp", -1e9) > 0.9:
            self._limit_ok = self._in_session = False
        self._last_run_hp = now
        if self.__dict__.get("_in_session"):
            return False
        self._in_session = True
        return True

    def _confirm_session_limit(self):
        """Before the session's first PTT: LIMIT_TX_TIME (and in stage 3 LIMIT_FWD_POWER) written, and the answer
        required: each (address, value) with no WRITE_STATUS (fw's cross-check, 2 Dec), with two retries (a write that
        meets the session's start before it is in force answers NOT_OWNER). Confirmed before the first PTT, not at the
        session's start, so a session that never keys is not delayed. What else arrives meanwhile is kept for the
        test's own reads (_pending), with its times."""
        want = int(Host.session_tx_limit_ms)
        limits = [(LIMIT_TX_TIME, want)] + ([(LIMIT_FWD_POWER, int(Host.session_fwd_power_mw))]
                                            if Host.session_fwd_power_mw else [])
        got = []
        self._limit_ok = False
        for _ in range(3):
            self.s.sendto(regs(limits), self.net.dest(PORT_REG, "unicast"))
            seen = lambda g: any(p == PORT_REG and any(a == LIMIT_TX_TIME for a, _ in parse_regs(d)) for p, d, _ in g)
            ans = self._recv_host(0.3, None, seen)
            got += ans
            pairs = [x for p, d, _ in ans if p == PORT_REG for x in parse_regs(d)]
            if all(x in pairs for x in limits) and not write_status(pairs):
                self._limit_ok = True
                break
        self.__dict__.setdefault("_pending", []).extend(got)

    def mute(self):
        """The host falls silent: no automatic I&Q any more (a test of a host that stops, e.g. the watchdog)."""
        self.feed_iq = self.ask_iq = False
        self._stop_feed()

    def _start_feed(self):
        if self._feeder is not None:
            return
        Host.feed_starts += 1
        payload = ZERO_IQ if Host.zero_iq else QUIET_IQ
        import threading
        stop = threading.Event()
        dest = self.net.dest(PORT_DUCIQ, "unicast")

        clock = Host.radio_clock() if Host.radio_clock else None

        def run():
            # radio time: read the clock at most every 20 ms of host time (a fixture call on an emulator), and in
            # between extrapolate with the emulated-to-wall ratio last measured
            w0 = last_w = time.perf_counter()
            r0 = last_r = clock() if clock else 0.0
            ratio, n = 1.0, 0
            while not stop.is_set():
                w = time.perf_counter()
                if clock and w - last_w >= 0.02:
                    r = clock()
                    if r - last_r <= 2 * (w - last_w) + 0.05:  # else a jump (time.advance): the ratio stays
                        ratio = min(2.0, max(0.0, (r - last_r) / (w - last_w)))
                    last_r, last_w = r, w
                r_now = (last_r + (w - last_w) * ratio) if clock else w - w0
                due = int((r_now - (r0 if clock else 0.0)) / IQ_PERIOD_S) + 1
                if due - n > 40:  # a jump of radio time (time.advance): no burst of old packets
                    n = due - 1
                if n < due:
                    try:
                        self.s.sendto(struct.pack(">I", n + 1) + payload, dest)
                    except OSError:
                        return
                    n += 1
                else:
                    time.sleep(0.0002)
        t = threading.Thread(target=run, daemon=True)
        self._feeder = (t, stop)
        t.start()

    def _stop_feed(self):
        f, self._feeder = self._feeder, None
        if f is not None:
            f[1].set()
            f[0].join(1)

    def recv(self, timeout: float = 0.5, from_port: int | None = None, until=None):
        """Datagrams (src_port, data, t) until timeout; filtered by sender port if given. Stops early when
        `until(list)` is true. The window lasts the timeout in host time and, where a radio clock is set for the test
        (Host.radio_clock: hw.observe on an emulator), in radio time too, so a slow emulator neither loses a late
        answer nor lets a late datagram pass a "nothing came" check (the host-clock audit of 2 Dec, as t_atu.read's
        hold of 03b7184); the host wait gives up after core.WALL_CAP. On the model and the radio the clock keeps host
        time, and the window is the timeout exactly."""
        if not Host.radio_clock or timeout <= 0:
            return self._recv_host(timeout, from_port, until)
        from .core import WALL_CAP
        clock = Host.radio_clock()
        # a clock that costs a fixture round trip (hw.observe, about 1.5 ms; clock_round_trip) is not read before the
        # first host step (emu, 2 Dec): a reply arriving meanwhile would be stamped that much late, so a "send, then
        # recv" timing carried it. Its radio start is read after the first step: the radio window then starts later
        # and lasts longer, never shorter, so a "nothing came" check is never looser. A clock in host time (the
        # model's wall clock) costs nothing and is read at once: the window is the timeout exactly
        w0, got = time.monotonic(), []
        r0 = None if clock_round_trip(clock) else clock()
        if Host.time_scale > 1:
            return self._recv_fast(timeout, from_port, until, clock, w0, r0)
        while True:
            w = time.monotonic() - w0
            if w > WALL_CAP[0] * timeout + WALL_CAP[1]:
                return got
            if w >= timeout and r0 is not None and clock() - r0 >= timeout:
                return got
            # steps of 50 ms at most, the last host step cut to what is left (radio_s exactly where the clock keeps
            # host time)
            got += self._recv_host(min(0.05, timeout - w) if w < timeout else 0.05, from_port,
                                   (lambda g: until(got + g)) if until else None)
            if until and until(got):
                return got
            if r0 is None:
                r0 = clock()

    def _recv_fast(self, timeout, from_port, until, clock, w0, r0):
        """Host.recv on a radio faster than the host (Host.time_scale > 1): the window ends once timeout of radio time
        has passed, and at least timeout / time_scale of host time (a floor against a clock that stood still). Host
        steps of at most 50 ms of radio time; a clock that costs a round trip is first read after a step of at most
        5 ms of host time (a late start lengthens the radio window by at most 5 ms x the scale)."""
        from .core import WALL_CAP
        k = Host.time_scale
        floor, first = timeout / k, r0 is None
        got = []
        while True:
            w = time.monotonic() - w0
            if w > WALL_CAP[0] * timeout + WALL_CAP[1]:
                return got
            if r0 is not None and w >= floor and clock() - r0 >= timeout:
                return got
            step = min(0.005, timeout) if first else max(min(0.05 / k, floor - w), 0.002)
            got += self._recv_host(step, from_port, (lambda g: until(got + g)) if until else None)
            if until and until(got):
                return got
            if r0 is None:
                r0 = clock()
            first = False

    def _recv_host(self, timeout: float, from_port: int | None = None, until=None):
        """recv on the host's clock alone; datagrams kept while the session limit was confirmed come first."""
        pend = self.__dict__.pop("_pending", None)
        got = [g for g in (pend or []) if from_port is None or g[0] == from_port]
        if got and until and until(got):
            return got
        end = time.monotonic() + timeout
        while True:
            left = end - time.monotonic()
            if left <= 0:
                break
            r, _, _ = select.select([self.s], [], [], left)
            if not r:
                break
            data, src = self.s.recvfrom(4096)
            p = self.net.radio_port(src)
            if Host.watch_takeover and p == PORT_REG:
                self._watch(data)
            if from_port is None or p == from_port:
                got.append((p, data, time.monotonic()))
                if until and until(got):
                    break
        return got

    def recv_ready(self, cap: int = 20_000):
        """The datagrams already queued, read without waiting (those kept first), host-stamped: the edge of a window
        that another socket's answer closes (fw-m4, 25 Dec: GET_STATS bracketed by the DDC0 numbers received around
        its answer, not by when the bench reads its datagrams)."""
        got = list(self.__dict__.pop("_pending", None) or [])
        while len(got) < cap and select.select([self.s], [], [], 0)[0]:
            data, src = self.s.recvfrom(4096)
            p = self.net.radio_port(src)
            if Host.watch_takeover and p == PORT_REG:
                self._watch(data)
            got.append((p, data, time.monotonic()))
        return got

    def drain(self, t: float = 0.05):
        self.recv(t)

    def recv_raw(self, timeout: float):
        """Datagrams (data, source address, time.time()) until timeout, unfiltered: for a record
        that needs the sender's address, not only its port."""
        got, end = [], time.monotonic() + timeout
        while (left := end - time.monotonic()) > 0:
            r, _, _ = select.select([self.s], [], [], left)
            if not r:
                break
            data, src = self.s.recvfrom(4096)
            got.append((data, src, time.time()))
        return got

    # --- conveniences ---
    def discover(self, timeout: float = 0.5, kind: str = "unicast"):
        self.send(PORT_DISC, discovery(), kind)
        return [d for p, d, _ in self.recv(timeout, PORT_DISC)]

    running = False

    def start(self, rate: int = 192, wd: bool = True, pa: bool = False, enable: bool = True,
              reg_dest: int = 0):
        """B5.1 order: General, DDC-specific, DUC-specific, run."""
        self.send(PORT_DISC, general(wd=wd, pa=pa, reg_dest=reg_dest))
        self.send(PORT_DDC, ddc_specific(rate, enable))
        self.send(PORT_DUC, duc_specific())
        self.send(PORT_HP, high_priority(run=True))
        self.hp_kw = {}
        self.running = True

    def keepalive(self, **kw):
        self.hp_kw = kw  # the High Priority state this host last sent (PTT, CWX, frequencies)
        self.send(PORT_HP, high_priority(run=True, **kw))
        self.running = True

    def stop(self, settle: float = 0.05):
        """Clear run, then wait: [P2] orders nothing between ports, so a General packet of the
        next test (port 1024) could otherwise overtake this stop (port 1027) and be a takeover."""
        self.send(PORT_HP, high_priority(run=False))
        self.running = False
        if settle:
            self.recv(settle)

    def recv_alive(self, timeout: float, from_port: int | None = None, every: float = 0.1):
        """recv() while sending a High Priority keepalive every 100 ms (B5.6: the host SHOULD
        send C&C every 100 ms), so that the watchdog does not end the session. The keepalive carries the
        High Priority state this host last sent (hp_kw: frequencies, PTT, CWX, drive), not the packet
        builder's defaults: a default packet would retune DDC0 and DUC0 to 7.1 and 14.2 MHz and release a
        PTT the test holds (it bit T-B5-23 and T-B6-17)."""
        from .core import WALL_CAP
        clock = Host.radio_clock() if Host.radio_clock else time.monotonic  # radio time where a test sets a clock
        r0, w0, got = clock(), time.monotonic(), []
        while True:
            w = time.monotonic() - w0
            if (w >= timeout and clock() - r0 >= timeout) or w > WALL_CAP[0] * timeout + WALL_CAP[1]:
                return got
            self.keepalive(**getattr(self, "hp_kw", {}))  # every `every` (recv: host and radio time)
            got += self.recv(min(every, timeout - w) if w < timeout else every, from_port)

    def write(self, pairs, timeout: float = 0.3, radio: bool = False):
        """Register write; returns all register pairs received within the timeout. While this
        host runs a session, a keepalive goes first (memory-mapped packets do not feed the
        watchdog, B5.6). `radio`: the timeout is radio time (recv_radio), so a slow emulator
        does not lose a late answer."""
        if self.running:
            # the same High Priority state again: a write must not release a PTT the test holds
            # (P2 orders nothing between ports, B8.4, so a PTT 0 here could reach the radio first)
            self.keepalive(**getattr(self, "hp_kw", {}))
        self.send(PORT_REG, regs(pairs))
        out = []
        for p, d, _ in (self.recv_radio if radio else self.recv)(timeout, PORT_REG):
            out += parse_regs(d)
        return out

    def recv_radio(self, radio_s: float, from_port: int | None = None) -> list:
        """The same as recv() since the host-clock audit (2 Dec): recv holds every window in radio time."""
        return self.recv(radio_s, from_port)

    def cap_request(self, timeout: float = 0.5, retry: bool = True):
        """CAP_REQUEST; without an answer, one retry after 1 s (B4.4 item 4: a non-owner is
        answered at most once per second)."""
        for attempt in range(2 if retry else 1):
            if attempt:
                radio_pause(1.05 - timeout if timeout < 1.05 else 0)  # the radio's second (B4.4 item 4)
            self.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
            for p, d, _ in self.recv(timeout, PORT_REG):
                pr = parse_regs(d)
                if pr and pr[0] == (CAP_REQUEST, 1):
                    return pr
        return None


def scale() -> float:
    """Host.time_scale read on the class itself: test modules that import Host may have it patched by a unit fake."""
    return Host.time_scale


def radio_s(host_dt: float) -> float:
    """A host-time interval in radio seconds: x Host.time_scale (a faster emulator, emu's speed study); unchanged at
    1 (the model, the radio, an emulator in real time)."""
    return host_dt * Host.time_scale


def clock_round_trip(clock) -> bool:
    """True where reading `clock` costs a fixture round trip: core.RadioClock.now on an emulator (hw.observe)."""
    return bool(getattr(getattr(clock, "__self__", None), "emu", False))


class Elapsed:
    """A loop's window of s seconds in host time and, where a test sets a radio clock (Host.radio_clock), in radio
    time too (the host-clock audit, 2 Dec): `while e.more(): ... h.recv(min(step, e.left()))`. left() is the host time
    still to go, or a short step while radio time has not caught up. The host wait gives up after core.WALL_CAP."""

    def __init__(self, s: float):
        from .core import WALL_CAP
        self.s, self.cap = s, WALL_CAP[0] * s + WALL_CAP[1]
        self.k = Host.time_scale if Host.radio_clock else 1.0
        self.clock = Host.radio_clock() if Host.radio_clock else None
        self.r0, self.w0 = (self.clock() if self.clock else 0.0), time.monotonic()

    def more(self) -> bool:
        w = time.monotonic() - self.w0
        if w > self.cap:
            return False
        if self.k > 1:  # a radio faster than the host: radio time decides, with a host floor of s / scale
            return w < self.s / self.k or self.clock() - self.r0 < self.s
        return w < self.s or (self.clock is not None and self.clock() - self.r0 < self.s)

    def left(self) -> float:
        if self.k > 1:
            return max(self.s / self.k - (time.monotonic() - self.w0), 0.02 / self.k)
        return max(self.s - (time.monotonic() - self.w0), 0.02)


def radio_pause(s: float):
    """A pause of s seconds in host time and, where a test sets a radio clock (Host.radio_clock), in radio time too:
    a sleep before a check that counts radio seconds (the host-clock audit, 2 Dec). The host wait gives up after
    core.WALL_CAP."""
    if s <= 0:
        return
    if not Host.radio_clock:
        time.sleep(s)
        return
    from .core import WALL_CAP
    clock = Host.radio_clock()
    r0, w0 = clock(), time.monotonic()
    k = Host.time_scale
    while True:
        w = time.monotonic() - w0
        if w > WALL_CAP[0] * s + WALL_CAP[1]:
            return
        if k > 1:  # a radio faster than the host: radio time decides, with a host floor of s / scale
            if w >= s / k and clock() - r0 >= s:
                return
            time.sleep(max(min(0.02 / k, s / k - w), 0.002))
            continue
        if w >= s and clock() - r0 >= s:
            return
        time.sleep(min(0.02, s - w) if w < s else 0.02)


LOSS_FLAG_WAIT_S = 1.0  # at most this long (radio time) for the status packet that carries a forced loss's flag


def loss_flagged(got) -> bool:
    """A High Priority status packet with byte 30 bit [0] (B11.7's unintended loss) among recv() tuples."""
    return any(p == PORT_DDC and len(d) > 30 and d[30] & 1 for p, d, _ in got)


def take_loss_flag(h: "Host", got, limit_s: float = LOSS_FLAG_WAIT_S) -> list:
    """After a forced loss: the session kept (recv_alive) until a status packet carrying byte 30 bit [0] has come,
    or limit_s, so the flag is taken in this session and cannot reach the next test's first status packet, whatever
    the firmware does with a flag left at a stop (fw-m4's F1, 10 Dec). The datagrams received meanwhile."""
    more: list = []
    e = Elapsed(limit_s)
    while not loss_flagged(got + more) and e.more():
        more += h.recv_alive(0.05)
    return more


STOP_BOUND_S = 0.1  # B5.4 "Bound on the stop" (0132): no stream packet later than 100 ms after the stop is received
DELIVERY_S = 0.01  # the way from the radio to the host's socket: a packet sent at the bound arrives up to this much later


def late_streams(got, exempt: tuple = ()) -> list[tuple[int, int]]:
    """(radio port, length) of the stream packets in a receive list (B5.4 "Bound on the stop", 0132): DDC0,
    wideband, microphone, High Priority status and the register pushes to the owner. Not streams: discovery replies
    (1024) and the management channel (7251); a register packet whose every pair is a register in `exempt` (the unkey
    and the arm drop follow A3.9a, not the bound)."""
    out = []
    for p, d, _ in got:
        if p in (PORT_DISC, PORT_MGMT):
            continue
        if p == PORT_REG and exempt and all(a in exempt for a, _ in parse_regs(d)):
            continue
        out.append((p, len(d)))
    return out


def none_for(ctx, h: "Host", name: str, radio_s: float, port: int | None = None, keep=None) -> bool:
    """The negative check "nothing from the radio at h" (from radio port `port`, or any) held for radio_s of radio
    time: core.judge_silent, so a slow emulator stretches the host wait by the emulated-to-wall ratio. `keep`:
    which received datagrams count (all where None)."""
    from .core import judge_silent

    def probe():
        got = [g for g in h.recv(min(0.05, radio_s), port) if keep is None or keep(g)]
        return f"{len(got)} datagrams, the first from radio port {got[0][0]} ({len(got[0][1])} bytes)" if got else None
    return judge_silent(ctx, name, radio_s, probe)


def discovery_silent(ctx, h: "Host", name: str, radio_s: float = 0.5) -> bool:
    """No answer to discovery for radio_s of radio time; a discovery about every 0.25 s of host time."""
    from .core import judge_silent
    return judge_silent(ctx, name, radio_s, lambda: h.discover(min(0.25, radio_s)) or None)


def collect_for(ctx, h: "Host", radio_s: float, port: int | None = None, what: str = "") -> list:
    """Everything h receives (from radio port `port`, or any) over radio_s of radio time (Host.recv tuples), for a
    count judged on the whole window. A window the bench's wall cap ended early is a part, and no pass."""
    from .core import RadioClock, WALL_CAP
    clock = RadioClock(ctx)
    r0, w0, got = clock.now(), time.monotonic(), []
    while True:
        got += h.recv(min(0.05, radio_s), port)
        el = clock.now() - r0
        if el >= radio_s:
            return got
        if time.monotonic() - w0 > WALL_CAP[0] * radio_s + WALL_CAP[1]:
            ctx.part(f"{what or 'a receive window'}: the bench's wall cap ended it after {el:.2f} of {radio_s:g} s of "
                     "radio time")
            ctx.no_pass = True
            return got


class Record(dict):
    """Capability record by offset; an absent register is a failed test, not a KeyError."""

    def __missing__(self, k):
        from .core import Missing
        raise Missing(f"record register 0x{k:02X}: not in the record received ({len(self)} registers)")


def record_of(pairs) -> Record:
    return Record({a: v for a, v in (pairs or []) if a < 0x0100})


def need_record(ctx, h: "Host") -> Record:
    """The capability record (B4.4), or a failed test that says so."""
    pr = ctx.got(h.cap_request(), "capability record", "no answer to CAP_REQUEST (with one retry after 1 s)")
    return record_of(pr[1:])


def need_discovery(ctx, h: "Host", timeout: float = 0.5) -> bytes:
    """Exactly one discovery reply's payload, or a failed test."""
    r = ctx.got(h.discover(timeout), "discovery reply", f"no reply on port 1024 within {timeout} s")
    return r[0]


PENDING_RX = ("pending:P-RX-2 (record streams bit 0 = 0: DDC0 not offered until P-RX-2 is set and the FPGA bus gate "
              "is open, B6.1; 0042)")


def ddc0_offered(ctx, h: "Host") -> bool:
    """Record `streams` bit 0 (B4.8): DDC0 offered, that is P-RX-2 set (B6.1; 0042)."""
    return bool(need_record(ctx, h)[0x0C] & 1)


EMU_DDC0 = ("needs DDC0 offered (record streams bit 0): on the emulator the emu-ddc0 build (Annex P \"Emulator DDC0 "
            "build\"; 0134); this image does not offer DDC0, or the emulator's identity was absent at start (READ_LOG: "
            "TEST emu-ddc0: no emulator identity)")  # fw-m2, 10 Dec: bit 0 is fixed when set_rx_cal runs


def need_ddc0(ctx, h: "Host", emu_build: bool = False):
    """A test that needs DDC0 to stream cannot be decided before P-RX-2: blocked, not failed. `emu_build`: a row
    that names the emu-ddc0 build for its emulator run (T-B11-05, -17, -18; spec ad7bb34): on the emulator a skip
    naming that build (it waits for a build, not a value); elsewhere blocked as before."""
    if not ddc0_offered(ctx, h):
        from .core import Blocked, Skip
        if emu_build and ctx.kind == "emulator":
            raise Skip(EMU_DDC0)
        raise Blocked(PENDING_RX)


def need_token(ctx, h: "Host", pairs=None) -> int:
    """TX_ARM_TOKEN from the session-start push, else read by a write (B8.4a)."""
    t = value(pairs or [], TX_ARM_TOKEN)
    if t is None:
        t = value(h.write([(TX_ARM_TOKEN, 0)]), TX_ARM_TOKEN)
    return ctx.got(t, "TX_ARM_TOKEN", "no session-start push and no answer to a write of 0x0200")


def value(pairs, addr):
    vals = [v for a, v in pairs if a == addr]
    return vals[-1] if vals else None


class Takeover(Exception):
    """Another host took the radio during a keyed stage (fw point 5)."""


def write_status(pairs):
    """List of (address, counter, reason name) of the WRITE_STATUS pairs."""
    return [((v >> 16) & 0xFFFF, (v >> 8) & 0xFF, WR.get(v & 0xFF, v & 0xFF))
            for a, v in pairs if a == WRITE_STATUS]


# After a power cycle the image is not reachable until its power-on DHCP exchange has ended
# with a lease or a link-local address (A1.11: it runs before the P2 sockets are opened). The
# spec gives no bound for that (finding SF-24, sent 2026-11-21); the bench waits up to this.
REACH_S = 20.0


def reread_endpoint(ctx):
    """net.endpoint (v1.4): the endpoint as it is now (hosts[] follow the radio to a new subnet)."""
    from .core import Skip
    try:
        ep = ctx.fixture("net.endpoint")
    except Skip as e:
        ctx.notes.append(f"net.endpoint answered {e}: the endpoint not read again (the test is skipped on it)")
        raise
    old = dict(ctx.endpoint)
    ctx.endpoint.clear()
    ctx.endpoint.update(ep)
    # the answer is a full endpoint: a key it lost is kept as it was and named, not dropped silently
    lost = sorted(k for k in old if k not in ep)
    ctx.endpoint.update({k: old[k] for k in lost})
    named = ctx.__dict__.setdefault("_lost_keys", set())
    new = [k for k in lost if not k.startswith("_") and k not in named]  # "_": the bench's own
    if new:
        named.update(new)
        ctx.notes.append(f"runner: net.endpoint answers without {', '.join(new)}: the values of the endpoint before kept")
    ctx.__dict__.pop("_net", None)


def stored_address_note(ep: dict, reached: str) -> str | None:
    """A note (never a verdict) when the address the radio was reached at is not the one the stored C-1
    configuration gives (A1.6: in force at every start; fw/v2 512764a), as the bench last set it
    (mgmt.stored_record); None when they agree or the bench does not know a stored static address."""
    from .mgmt import STORED_KEY
    rec = ep.get(STORED_KEY) or {}
    mode, addr = rec.get(1), rec.get(2)
    if mode != b"\x01" or addr is None or len(addr) != 4:
        return None
    want = ".".join(str(b) for b in addr)
    if want == reached:
        return None
    return (f"reached at {reached}, while the stored configuration the bench last set (SET_CONFIG answered 0) gives "
            f"static {want}: a fall-back (C-4), a store not kept, or an earlier test's setting")


def reach_state(wall: float, radio: float, limit_s: float, emu: bool, k: float = 1.0) -> str:
    """Where a start-up wait stands (wait_reachable): "wait", "missing" (limit_s gone by in host time and, on an
    emulator, in radio time too: the image's) or "capped" (core.WALL_CAP's wall time ran out before limit_s of radio
    time: the host's load, not the image). As Elapsed: with a radio faster than the host (k > 1) radio time decides,
    with a host floor of limit_s / k."""
    from .core import WALL_CAP
    if not emu:
        return "wait" if wall < limit_s else "missing"
    floor = limit_s / k if k > 1 else limit_s
    if wall >= floor and radio >= limit_s:
        return "missing"
    if wall > WALL_CAP[0] * limit_s + WALL_CAP[1]:
        return "capped"
    return "wait"


def load_text() -> str:
    """The host's load averages, for a runner fault that names the load."""
    import os
    try:
        return "host load {:.0f} / {:.0f} / {:.0f}".format(*os.getloadavg())
    except OSError:
        return "host load not known"


def wait_reachable(ctx, what: str = "power-on", limit_s: float = REACH_S) -> float:
    """Poll discovery until the radio answers (rereading the endpoint where the runner offers
    net.endpoint, since the address can change); the wall seconds it took. The wait counts in radio
    time where a radio clock is offered (hw.observe t_us on an emulator), as Elapsed does: limit_s of
    host time and limit_s of radio time, so a loaded host lengthens it (emu's soft trial of 660a2a4e
    at m5 load 90 to 112). No reply by then is a failed test; core.WALL_CAP's wall time run out first
    is a runner fault naming the load, not a verdict on the image."""
    from .core import Missing, RadioClock, RunnerFault, Skip
    t0, clock = time.monotonic(), RadioClock(ctx)
    r0 = clock.now()
    k = getattr(Host, "time_scale", 1.0) if clock.emu else 1.0
    while True:
        if "net.endpoint" in ctx.endpoint.get("fixtures", []):
            reread_endpoint(ctx)
        try:
            with Host(ctx.net) as h:
                if h.discover(0.5):
                    took = time.monotonic() - t0
                    ctx.notes.append(f"reachable {took:.1f} s after {what} (discovery answered"
                                     + (f"; {clock.now() - r0:.1f} s of radio time)" if clock.emu else ")"))
                    note = stored_address_note(ctx.endpoint, ctx.endpoint["radio"]["ip"])
                    if note:
                        ctx.notes.append(f"after {what}: {note}")
                    return took
        except Skip:
            time.sleep(0.5)
        wall = time.monotonic() - t0
        radio = clock.now() - r0 if clock.emu else wall
        state = reach_state(wall, radio, limit_s, clock.emu, k)
        if state == "capped":
            raise RunnerFault(f"runner: no discovery reply after {what} within the wall cap: {wall:.0f} s wall gave only "
                              f"{radio:.1f} of {limit_s:.0f} s of radio time ({load_text()}): the emulator ran too "
                              "slowly to judge the start, not an image error")
        if state == "missing":
            raise Missing(f"no discovery reply within {limit_s:.0f} s after {what}"
                          + (f" ({radio:.1f} s of radio time)" if clock.emu else "")
                          + " (bench bound; the spec gives none for the power-on DHCP exchange, A1.11)")
