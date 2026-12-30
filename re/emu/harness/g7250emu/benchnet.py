#!/usr/bin/env python3
"""Network bridge, agent link and fixture server for product runs
(docs/PRODUCT-RUNNER.md; test list format g7250-testlist v1.1, section 3-4).

- CH394 link: the emulated Ethernet chip connects here (TCP). Frames:
  [type 1 B][len 2 B BE][payload]; type 1 radio->host: srcPort(2) dstIP(4)
  dstPort(2) data; type 8 host->radio: capture time(8) srcIP(4) dstIP(4)
  srcPort(2) dstPort(2) flags(1) data (flags bit 0 = broadcast; the chip drops a
  unicast whose dstIP is not its SIPR, "not our address" in net.log); types 2 and 7
  (no dstIP, delivered by port alone) are still read by the model, the bridge no
  longer sends them; type 3 radio->host: the address the image programmed
  (SIPR(4) SUBR(4)), sent when SIPR is complete. MACRAW socket 0 (format v1.6):
  type 10 radio->host: SEND time(8) and the Ethernet frame the image sent; type 11
  host->radio: capture time(8) and an Ethernet frame for it; type 12 as 11, from
  arp.peer while ip.conflict auto is on (the chip raises CONFLICT when the frame's
  ARP sender IP is its SIPR). The image's frames go to the capture and to arp.peer,
  never onto the host network.
- Address mapping: per radio port P a local UDP socket radio.connect[P]
  (127.0.0.1:40000+P); per host i a local port range hosts[i].ports on
  hosts[i].bind; broadcast.send_to limited 40100+P, directed 40200+P. A datagram
  the bench sends from local port p reaches the radio from hosts[i].ip:p (same
  port); a radio datagram to hosts[i].ip:p goes to bind:p from connect[srcPort].
  After the radio moves address, radio.former {ip, connect} names the address
  before the last move: a datagram to former.connect[P] (127.0.0.1:B+300+P)
  reaches the chip with dstIP = former.ip on port P. radio.formers (2026-12-14)
  lists every address the radio has held in the run, each with its own
  connect map for ports 1024 and 7251 (B + 1340 + k and B + 1370 + k, slot k).
- pcapng capture of every datagram (Ethernet/IPv4/UDP, both directions).
- Agent link: the bench agent in the emulator connects here (TCP, line
  protocol, see models/csharp/G7250BenchAgent.cs).
- Fixture server: JSON Lines on a TCP port for the test bench.
"""
from __future__ import annotations
import errno
import ipaddress
import json
import os
import queue
import re
import select
import socket
import statistics
import struct
import sys
import threading
import time

SPEC_PORTS = list(range(1024, 1036)) + [7250, 7251]
# Local port plan per run (format section 3): connect = B + P, limited send_to =
# B + 100 + P, directed send_to = B + 200 + P, former connect = B + 300 + P
# (format v1.10, radio.former), host ranges from B + 8000. The base B is chosen per boot from bases whose whole span (B + 1024 .. B + 8299)
# stays clear of the ports the format doc uses as examples (41024-47451,
# 52000-52299), and only if every port in that span can be bound.
PORT_BASES = (10000, 17500, 25000, 32500, 12500, 15000, 20250, 28250)
# Four bases since 2026-11-29 (up to 4 lanes per host): their spans B + 1024 .. B + 8299 are 11024-18299, 18524-25799,
# 26024-33299 and 33524-40799; they don't overlap, stay above 11000 (the fixed host ports and the bench's own lie
# below), below 41024 (the format doc's example ports) and below macOS's ephemeral range (49152-65535, where the
# agent and CH394 links bind port 0). A lane pins its base with G7250_LANE_PORT_BASE (lane/lib.sh exports it from
# local.config lane_port_base): only these values, and a held one fails by name, never moving to another lane's.
# Eight since 2026-11-30 (up to 8 lanes per host, calibration C6 and C8 on m5cmini): a base binds only its used
# ports (base_ports below: three blocks of about 300 ports in its span), not the whole span, so the four added bases
# sit between the blocks of the first four. Every base's used ports are disjoint from every other base's, inside
# 11024-40799, and clear of the reference model's default ports (base 20000: 21024-21035, 27250, 27251, 27290,
# 29000-29199); tests/baseline/port_base_check.py checks this. The first four keep their order, so a runner without
# a lane base still takes 10000 first.
LANE_PORT_ENV = "G7250_LANE_PORT_BASE"


SPAN_WAIT_ENV = "G7250_SPAN_WAIT_TEST_S"   # a busy pinned lane base: seconds a Bridge waits for it


def span_of(b):
    """(first, last) port a Bridge on base b binds or probes."""
    return b + CONNECT_OFF + 1024, b + HOST_OFF + HOST_PORTS - 1


def span_holders(lo, hi, most=5):
    """Who binds a UDP port in lo..hi (2026-12-11, the coordinator, after a count's lane 4 met its span bound by another
    process): "<command> pid <pid> (<user>) UDP <port>" for up to most sockets, from lsof; a process of another user may
    not be visible to this one, which the answer then says. Never raises."""
    import subprocess
    out = []
    try:
        # UDP only (the Bridge binds and probes UDP), and only sockets whose own (local) port lies in the span: lsof's
        # range also matches a socket by its remote port
        r = subprocess.run(["lsof", "-n", "-P", "-iUDP:%d-%d" % (lo, hi)], capture_output=True, text=True, timeout=10)
        lines = r.stdout.splitlines()[1:]
    except (OSError, subprocess.SubprocessError):
        lines = []
    for ln in lines:
        f = ln.split()
        if len(f) < 9:
            continue
        port = f[8].split("->")[0].rsplit(":", 1)[-1]
        if port.isdigit() and lo <= int(port) <= hi:
            out.append("%s pid %s (%s) UDP %s" % (f[0], f[1], f[2], port))
    if not out:
        return "holder not visible to this user (lsof shows none)"
    return "; ".join(out[:most]) + (" (and %d more)" % (len(out) - most) if len(out) > most else "")


def base_free(b):
    """True when every port a Bridge on base b binds is free now (a probe: each socket bound, then all closed)."""
    got = []
    try:
        for p in SPEC_PORTS:
            for kind, off in (("connect", CONNECT_OFF), ("limited", LIMITED_OFF), ("directed", DIRECTED_OFF), ("former", FORMER_OFF)):
                if kind in ("limited", "directed") and p not in (1024, 7251):
                    continue
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                got.append(s)
                s.bind(("127.0.0.1", b + off + p))
        for p, off in FORMERS_PORTS.items():
            for k in range(FORMERS_SLOTS):
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                got.append(s)
                s.bind(("127.0.0.1", b + off + k))
        for port in range(b + HOST_OFF, b + HOST_OFF + HOST_PORTS):
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            got.append(s)
            s.bind(("127.0.0.1", port))
        return True
    except OSError:
        return False
    finally:
        for s in got:
            s.close()


def lane_bases():
    """The bases this Bridge may take: the lane's own (G7250_LANE_PORT_BASE), or all of PORT_BASES in order."""
    v = os.environ.get(LANE_PORT_ENV)
    if not v:
        return PORT_BASES, False
    try:
        b = int(v)
    except ValueError:
        b = None
    if b not in PORT_BASES:
        raise RuntimeError("%s=%s: not one of the lane port bases %s" % (LANE_PORT_ENV, v, ", ".join(str(x) for x in PORT_BASES)))
    return (b,), True
CONNECT_OFF, LIMITED_OFF, DIRECTED_OFF, FORMER_OFF, HOST_OFF = 0, 100, 200, 300, 8000
# radio.formers (2026-12-14): every address the radio held in the run, each in a slot k < FORMERS_SLOTS with its own
# local ports for radio ports 1024 and 7251: B + 1340 + k and B + 1370 + k (inside the former block's free part, clear
# of every other base's ports: port_base_check); a ninth address takes the slot of the oldest
FORMERS_PORTS = {1024: 1340, 7251: 1370}
FORMERS_SLOTS = 8
HOST_PORTS = 300    # three hosts of 100 ports each from B + HOST_OFF


def base_ports(b):
    """Every local port a Bridge on base b binds or hands out (what _claim binds and the host ranges)."""
    ps = set()
    for p in SPEC_PORTS:
        ps.update((b + CONNECT_OFF + p, b + FORMER_OFF + p))
        if p in (1024, 7251):
            ps.update((b + LIMITED_OFF + p, b + DIRECTED_OFF + p))
    ps.update(range(b + HOST_OFF, b + HOST_OFF + HOST_PORTS))
    for p, off in FORMERS_PORTS.items():
        ps.update(b + off + k for k in range(FORMERS_SLOTS))
    return ps
# The fixed source ports the spec tests need (T-B3-33: 1024, T-B8-19: 7250).
# Format v1.4: hosts[0].fixed_ports lists them; the bench binds one only when a
# test asks for that exact port, so they are not in hosts[0].ports. Each is
# offered when it is free at the start of the run (G7250_NO_FIXED_PORTS=1:
# never). A datagram from such a local port maps to hosts[0] with that port.
# No runner port lies there (every base puts them above 11000), and the
# reference model never binds 1024-7251 (v1.4).
HOST0_FIXED = (1024, 7250)
NO_FIXED = os.environ.get("G7250_NO_FIXED_PORTS") == "1"
# the old synced timer and CYCCNT reads (G7250_TIM_SYNCED_CNT=1, A/B runs): no core_time_reads, no cpu.timebase
SYNCED_TIME = os.environ.get("G7250_TIM_SYNCED_CNT") == "1"
# power.cut, flash.fault and cpu.fault {clear: true}: offered always since 2026-11-28 (tb's request, format
# v1.11 to come), and named in the endpoint's fixture_options
CLEAR_OPS = ("power.cut", "flash.fault", "cpu.fault", "ram.cut", "pa_dac.fail", "rx.late", "rf_off.fail", "cpu.stall",
             "cpu.timebase", "adc.stall", "hw.pcgap")
FIXTURE_OPTIONS = {op: ["clear"] for op in CLEAR_OPS + ("sensor.raw", "fpga.rx", "sensor.set")}
# sensor.set takes raw (tb ee60839: the bench sends {name, raw} where fixture_options lists "raw", converting with the
# endpoint's sensor_conv {name: [scale, offset]}). No sensor_conv is given: no run's calibration set has one yet (P-SEN-1
# has no encoding until 0095), so the bench skips those tests rather than guess a scale
FIXTURE_OPTIONS["sensor.set"] = ["clear", "raw", "follow_drive"]
# flash.ecc takes bus_fault (2026-12-01): a double mark whose every CPU read is also a bus error (CFSR PRECISERR, a
# BusFault pended, HardFault by escalation while BUSFAULTENA is clear; stacked PC the reading instruction's). BFAR is
# not delivered (BFARVALID clear). ST RM0468's flash ECC section, a public reference, not checked on this unit
FIXTURE_OPTIONS["flash.ecc"] = ["bus_fault"]
# sensor.raw: each signal's ADC1 input (RM0468's pin table; fw-m2's reader): PA1_C INP1, PF11 INP2, PA6 INP3, PC4 INP4,
# PB1 INP5. A value set holds from the next conversion on, until set again, cleared or a power cycle (the ADC's reset)
SENSOR_RAW_INPUTS = {"supply": 1, "forward": 2, "reverse": 3, "pa_current": 4, "pa_temp": 5}
# sensor.set (format v1.11) in raw form: the same inputs by the format's names. The HIS gives no conversion constants
# for them (calibration on the radio), so a value in engineering units is refused "not in HIS"; the bench converts
# with the simulated calibration set it writes and passes raw. while_keyed: the raw value reads only while RF is on
# (the TX levels off their safe levels, as key.log's key 1 with the bias on), else 0. follow_drive (2026-12-15, the
# coordinator for T-A3-73: a fault case, power that does not follow the drive; only with while_keyed true, default true):
# false holds the level while key and bias are on whatever the drive (no RF-off word read since the key latch), and
# still 0 while not keyed
SENSOR_SET_NAMES = {"supply_mv": 1, "fwd_power_mw": 2, "rev_power_mw": 3, "current_ma": 4, "pa_temp_mc": 5}
ETH_LOG_CAP = 100000    # eth.log entries kept (the CH394's LogCap); more are counted as dropped
RADIO_MAC = "02:00:00:00:72:50"


def measurement_build(image_dir):
    """True when the image folder's BUILD.txt has the exact line "measurement_build: true" (fw's marker of its
    measurement image, 2026-12-08; a release folder never carries it). Only that line is looked for."""
    p = os.path.join(image_dir or "", "BUILD.txt")
    try:
        with open(p) as f:
            return any(l.rstrip("\r\n") == "measurement_build: true" for l in f)
    except OSError:
        return False


# emulator.image (2026-12-22, tb's notes for the eec20e76 count, the coordinator's go): the fw image as text.
# G7250_EMULATOR_IMAGE as the run gives it (the count sets "fw/v2-m1 <8-char id>"); unset: BUILD.txt's revision (8
# characters) and its build lines ("emu_keys_build", "emu_ddc0_build", joined by "+"; none of them: "repro");
# neither: not stated. Text only: printable ASCII, at most 80 characters, else the run stops.
IMAGE_TEXT_RE = re.compile(r"^[\x20-\x7e]{1,80}$")


def image_text(image_dir):
    v = os.environ.get("G7250_EMULATOR_IMAGE")
    if v is not None:
        if not IMAGE_TEXT_RE.match(v):
            raise ValueError("G7250_EMULATOR_IMAGE must be printable text of 1 to 80 characters, not %r" % v)
        return v
    p = os.path.join(image_dir or "", "BUILD.txt")
    rev, builds = None, []
    try:
        with open(p) as f:
            for l in f:
                l = l.rstrip("\r\n")
                if l.startswith("revision:"):
                    rev = l[len("revision:"):].strip()[:8]
                m = re.match(r"^([a-z0-9_]+)_build: true$", l)
                if m:
                    builds.append(m.group(1) + "_build")
    except OSError:
        return None
    if not rev:
        return None
    return "%s %s" % (rev, "+".join(builds) or "repro")


# "none" (2026-12-14, the coordinator after the 5a33f2a7 count stalled): a build with no P-RF-3 mode, given as
# emulator.build_prf3 "none" (explicit, unlike a folder with no line)
BUILD_PRF3_RE = re.compile(r"^(mode[0-9]+|none)$")


def build_prf3(image_dir):
    """The build's P-RF-3 mode from the image folder's BUILD.txt line "build_prf3: <mode>" (2026-12-13, tb d18fde5b
    reads emulator.build_prf3; fw-m3: every current build is "mode1"; "none" since 2026-12-14), or None when the file has no such line. A line
    whose mode is not "mode<n>" or "none" stops the run (ValueError) rather than be stated wrong."""
    p = os.path.join(image_dir or "", "BUILD.txt")
    try:
        with open(p) as f:
            for l in f:
                l = l.rstrip("\r\n")
                if l.startswith("build_prf3:"):
                    m = l[len("build_prf3:"):].strip()
                    if not BUILD_PRF3_RE.match(m):
                        raise ValueError("BUILD.txt build_prf3 must be mode<n> or none, not %r" % m)
                    return m
    except OSError:
        pass
    return None


LISTEN_BACKLOG = 128   # connections waiting for accept(): the bench opens one per fixture call, from more than one thread


def _listen_tcp():
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", 0))
    # Until 2026-12-05 the backlog was 1: two bench connections arriving before accept() took the first, and macOS
    # reset the second at once ("Connection reset by peer after 0.0 s"; T-B10-L11 in the fourth trial and in 189be1f's
    # regression run, after about 1200 calls in 20 s, with no accept error logged)
    s.listen(LISTEN_BACKLOG)
    return s



def accept_fatal(e, stopping):
    """Whether an accept() error ends a server's accept loop: only when it is stopping or its socket is gone (EBADF,
    EINVAL, ENOTSOCK). Anything else (ECONNABORTED, EMFILE for a moment, EINTR) is one connection's or a passing state:
    the loop logs it and goes on (2026-12-02)."""
    import errno as _errno
    return bool(stopping) or getattr(e, "errno", None) in (_errno.EBADF, _errno.EINVAL, _errno.ENOTSOCK)


class Pcap:
    """Minimal pcapng writer, link type Ethernet."""

    def __init__(self, path):
        self.f = open(path, "wb")
        shb_body = struct.pack("<IHHq", 0x1A2B3C4D, 1, 0, -1)
        self._block(0x0A0D0D0A, shb_body)
        self._block(0x00000001, struct.pack("<HHI", 1, 0, 65535))
        self.lock = threading.Lock()

    def _block(self, btype, body):
        body += b"\0" * ((4 - len(body) % 4) % 4)
        n = 12 + len(body)
        self.f.write(struct.pack("<II", btype, n) + body + struct.pack("<I", n))

    @staticmethod
    def _csum(b):
        if len(b) % 2:
            b += b"\0"
        s = sum(struct.unpack("!%dH" % (len(b) // 2), b))
        while s >> 16:
            s = (s & 0xFFFF) + (s >> 16)
        return ~s & 0xFFFF

    def frame(self, frame):
        """An Ethernet frame as it is (MACRAW socket 0)."""
        t = int(time.time() * 1e6)
        body = struct.pack("<IIIII", 0, t >> 32, t & 0xFFFFFFFF, len(frame), len(frame)) + frame
        with self.lock:
            self._block(0x00000006, body)
            self.f.flush()

    def udp(self, src_ip, sport, dst_ip, dport, data, from_radio):
        mac_r = bytes.fromhex(RADIO_MAC.replace(":", ""))
        mac_h = bytes.fromhex("020000000001")
        if dst_ip.endswith(".255") or dst_ip == "255.255.255.255":
            dmac = b"\xff" * 6
        else:
            dmac = mac_h if from_radio else mac_r
        smac = mac_r if from_radio else mac_h
        udp = struct.pack("!HHHH", sport, dport, 8 + len(data), 0) + data
        ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, 20 + len(udp), 0, 0, 64, 17, 0,
                         socket.inet_aton(src_ip), socket.inet_aton(dst_ip))
        ip = ip[:10] + struct.pack("!H", self._csum(ip)) + ip[12:]
        frame = dmac + smac + b"\x08\x00" + ip + udp
        t = int(time.time() * 1e6)
        body = struct.pack("<IIIII", 0, t >> 32, t & 0xFFFFFFFF, len(frame), len(frame)) + frame
        with self.lock:
            self._block(0x00000006, body)
            self.f.flush()

    def close(self):
        self.f.close()


class Bridge:
    """CH394 link + address mapping. One per boot."""

    def __init__(self, pcap_path):
        self.ch_srv = _listen_tcp()
        self.ch_port = self.ch_srv.getsockname()[1]
        self.ch = None
        self.radio_ip = None
        # the radio's source IP as its CH394 has it now (SIPR): 0.0.0.0 from power-on
        # until the image programs an address; radio_ip is the published address
        # for the bench and survives a power cycle, the source address does not
        self.src_ip = "0.0.0.0"
        self.netmask = "255.255.255.0"
        self.hosts = []
        self.pcap = Pcap(pcap_path)
        self.socks = {}       # local socket -> (kind, radio port)
        self.by_port = {}     # radio port -> connect socket
        self.former_by_port = {}  # radio port -> former connect socket (radio.former)
        self.former_ip = None     # the radio's address before its last move; None before any move
        # radio.formers: every address held in the run (0.0.0.0 not), oldest first, and the slot of each
        self.held = []            # ips in the order first held
        self.given_up = None      # the address given up by a SIPR 0.0.0.0 (radio.ip keeps it), until the next address
        self.held_slot = {}       # ip -> slot k
        self.slot_ip = {}         # slot k -> ip
        self.formers_by_slot = {} # slot k -> {radio port: socket}
        # arp.peer (format v1.6): simulated hosts on the link, kept across power cycles
        self.peers = {}           # ip -> {"mac": bytes, "answer_probe": bool, "defend": bool}
        self.conflict_auto = False
        self.stop = False
        self.stats = {"to_radio": 0, "from_radio": 0, "unroutable": 0, "frames_from_radio": 0, "frames_to_radio": 0}
        self.dhcp = DhcpServer(self._dhcp_send, lambda: self.now_us() if self.now_us else None)
        self.now_us = None
        self.base = None
        try:
            bases, pinned = lane_bases()
        except RuntimeError:
            self.close()
            raise
        self.span_waited_s = 0.0      # a pinned lane base found busy: how long this Bridge waited for it (0: not)
        try:
            for b in bases:
                if self._claim(b):
                    self.base = b
                    break
            # a lane's pinned base held by another process (2026-12-12, the coordinator, after the 443dcf0c count:
            # another user's process held lane 1's span for about 45 min in mid-run): wait it out between tests, up to
            # G7250_SPAN_WAIT_TEST_S (default 900 s), trying again every 15 s, then the error names the wait
            if self.base is None and pinned:
                limit = float(os.environ.get(SPAN_WAIT_ENV, "900"))
                t0 = time.monotonic()
                while self.base is None and time.monotonic() - t0 < limit:
                    time.sleep(min(15.0, max(0.0, limit - (time.monotonic() - t0))))
                    if self._claim(bases[0]):
                        self.base = bases[0]
                self.span_waited_s = round(time.monotonic() - t0, 1)
        except RuntimeError:
            self.close()
            raise
        if self.base is None:
            self.close()
            if pinned:
                lo, hi = span_of(bases[0])
                raise RuntimeError("the lane's port base %d is in use (%s): a port of its span %d-%d is bound by another "
                                   "process, still after waiting %.0f s (%s): %s"
                                   % (bases[0], LANE_PORT_ENV, lo, hi, self.span_waited_s, SPAN_WAIT_ENV,
                                      span_holders(lo, hi)))
            raise RuntimeError("no free local port base (tried %s): a port of every span is in use" %
                               ", ".join(str(b) for b in PORT_BASES))
        threading.Thread(target=self._accept, daemon=True).start()
        threading.Thread(target=self._udp_loop, daemon=True).start()

    def _dhcp_send(self, src_ip, dst_ip, dport, payload, broadcast):
        """A datagram from the DHCP server on the LAN into the Ethernet controller."""
        self.pcap.udp(src_ip, 67, dst_ip, dport, payload, False)
        if self.ch is None:
            return
        frame = struct.pack("!Q", int(time.time() * 1e6)) + socket.inet_aton(src_ip) + socket.inet_aton(dst_ip) + struct.pack("!HHB", 67, dport, 1 if broadcast else 0) + payload
        try:
            self.ch.sendall(struct.pack("!BH", 8, len(frame)) + frame)
        except OSError:
            pass

    def _claim(self, b):
        """Bind the bridge sockets for base b, without SO_REUSEADDR so that a port
        another process holds makes the bind fail; check the host ranges are free."""
        got = []
        try:
            for p in SPEC_PORTS:
                for kind, off in (("connect", CONNECT_OFF), ("limited", LIMITED_OFF), ("directed", DIRECTED_OFF), ("former", FORMER_OFF)):
                    if kind in ("limited", "directed") and p not in (1024, 7251):
                        continue
                    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                    got.append((s, kind, p))
                    s.bind(("127.0.0.1", b + off + p))
            for p, off in FORMERS_PORTS.items():
                for k in range(FORMERS_SLOTS):
                    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                    got.append((s, "formers:%d" % k, p))
                    s.bind(("127.0.0.1", b + off + k))
            for port in range(b + HOST_OFF, b + HOST_OFF + HOST_PORTS):
                t = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                try:
                    t.bind(("127.0.0.1", port))
                finally:
                    t.close()
        except OSError as e:
            for s, _, _ in got:
                s.close()
            # out of file descriptors is not a port in use: say so (an rgate job on m5cmini has a soft limit of 256,
            # and eight Bridges in one process need more; port_base_check, 2026-11-30)
            if e.errno in (errno.EMFILE, errno.ENFILE):
                import resource
                raise RuntimeError("out of open files (%s) while claiming port base %d: RLIMIT_NOFILE soft %d; not a "
                                   "port in use" % (errno.errorcode.get(e.errno), b,
                                                    resource.getrlimit(resource.RLIMIT_NOFILE)[0])) from e
            return False
        self.fixed = []
        if not NO_FIXED:
            for port in HOST0_FIXED:
                t = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                try:
                    t.bind(("127.0.0.1", port))
                    self.fixed.append(port)
                except OSError:
                    pass
                finally:
                    t.close()
        for s, kind, p in got:
            self.socks[s] = (kind, p)
            if kind == "connect":
                self.by_port[p] = s
            elif kind == "former":
                self.former_by_port[p] = s
            elif kind.startswith("formers:"):
                self.formers_by_slot.setdefault(int(kind.split(":")[1]), {})[p] = s
        return True

    def set_radio(self, ip, netmask="255.255.255.0"):
        # The image gives its address up (2026-12-14, the coordinator's go after ek29: T-A1-35's DHCPNAK case): the
        # chip reports a SIPR write of 0.0.0.0; the address the radio held becomes radio.former and its radio.formers
        # entry is no longer current (given_up). radio.ip keeps that address (the coordinator, after the 5a33f2a7
        # count at 99c7e81c: radio.ip 0.0.0.0 in the window after every start, where the image writes SIPR 0.0.0.0,
        # cost the bench its discovery after a RESTART, a power cycle or a FACTORY_RESET); the hosts stay; 0.0.0.0 is
        # never held nor made radio.former. Before the first address (radio_ip None) a 0.0.0.0 is published as before.
        if ip == "0.0.0.0" and self.radio_ip not in (None, "0.0.0.0"):
            if getattr(self, "given_up", None) is None:
                self.former_before_clear = self.former_ip
                self.former_ip = self.given_up = self.radio_ip
            return
        if getattr(self, "given_up", None) is not None:
            # back from 0.0.0.0: to the address it gave up, no move (radio.former as before the 0.0.0.0);
            # to another address, a move from the address it gave up (radio.former stays that address)
            if ip == self.given_up:
                self.former_ip = self.former_before_clear
            self.given_up = None
        # a move (format v1.10): the address before it becomes radio.former, kept until the next move
        elif self.radio_ip not in (None, "0.0.0.0") and ip != self.radio_ip:
            self.former_ip = self.radio_ip
        self._hold(ip)
        # The hosts' addresses are fixed for the boot, as the endpoint gave them: worked out again
        # only when the radio moves to another subnet (or onto a host's own address), not while
        # SUBR reads 0.0.0.0. Until 2026-11-25 they were worked out at every change of the radio's
        # address with the radio's own address skipped in the count, so a lease to .10 moved host 0
        # from .20 to .21 (T-A1-100), and a SUBR of 0 gave a /24 around the radio (169.254.109.20).
        if netmask == "0.0.0.0":
            if self.hosts:
                self.radio_ip = ip            # SUBR not written yet: the hosts stay as they are
                return
            netmask = "255.255.255.0"     # the first address: a /24 until SUBR is written
        net = ipaddress.ip_network("%s/%s" % (ip, netmask), strict=False)
        if self.hosts and getattr(self, "host_net", None) == net and ip not in [h["ip"] for h in self.hosts]:
            self.netmask, self.directed = netmask, str(net.broadcast_address)
            self.radio_ip = ip
            return
        self.host_net = net
        hosts_in = []
        for h in net.hosts():             # the 20th and 21st host of the subnet (no full list for big nets)
            if str(h) == ip:
                continue
            hosts_in.append(str(h))
            if len(hosts_in) >= 21:
                break
        hosts_in = hosts_in[19:21]
        outside = "10.99.0.20" if not ipaddress.ip_address("10.99.0.20") in net else "192.0.2.20"
        hosts = []
        for i, hip in enumerate(hosts_in + [outside]):
            lo = self.base + HOST_OFF + 100 * i
            h = {"ip": hip, "in_subnet": i < 2, "bind": "127.0.0.1", "ports": [lo, lo + 99]}
            if i == 0 and getattr(self, "fixed", None):
                h["fixed_ports"] = list(self.fixed)
            hosts.append(h)
        # publish the address last: the runner waits for radio_ip
        self.hosts, self.directed, self.netmask = hosts, str(net.broadcast_address), netmask
        self.radio_ip = ip

    def _hold(self, ip):
        """radio.formers: note an address the radio holds (0.0.0.0 is none); a new one takes the next slot, the
        oldest held address giving its slot up after FORMERS_SLOTS."""
        if not ip or ip == "0.0.0.0" or ip in self.held_slot:
            return
        k = len(self.held) % FORMERS_SLOTS
        old = self.slot_ip.get(k)
        if old is not None:
            self.held_slot.pop(old, None)
        self.held.append(ip)
        self.held_slot[ip], self.slot_ip[k] = k, ip

    def endpoint(self, control_port, fixtures):
        ep = {
            "format": "g7250-endpoint", "version": 1, "minor": 1, "kind": "emulator",
            "radio": {"ip": self.radio_ip, "netmask": self.netmask, "mac": RADIO_MAC,
                      "connect": {str(p): "127.0.0.1:%d" % (self.base + CONNECT_OFF + p) for p in SPEC_PORTS}},
            "hosts": self.hosts,
            "broadcast": {"limited": True, "directed": self.directed,
                          "send_to": {"limited": {str(p): "127.0.0.1:%d" % (self.base + LIMITED_OFF + p) for p in (1024, 7251)},
                                      "directed": {str(p): "127.0.0.1:%d" % (self.base + DIRECTED_OFF + p) for p in (1024, 7251)}}},
            "control": {"transport": "tcp", "address": "127.0.0.1:%d" % control_port},
            # format v1.12: the flag fixed_ports where hosts[0] lists every fixed port the tests with that need bind
            # (1024 and 7250): the lane that offers them (lane 1 of a split run), never with G7250_NO_FIXED_PORTS
            "fixtures": list(fixtures) + (["fixed_ports"] if self.hosts and set(HOST0_FIXED) <= set(self.hosts[0].get("fixed_ports") or ())
                                          and "fixed_ports" not in fixtures else []),
            "fixture_options": {k: list(v) for k, v in FIXTURE_OPTIONS.items() if k in fixtures},
            # every error answer of a fixture has carried_out: false or "unknown" (2026-11-28; PRODUCT-RUNNER.md)
            "fixture_error_fields": {"carried_out": {"false": CARRIED_OUT["false"], "unknown": CARRIED_OUT["unknown"]}},
            # fixtures for the runner's own self-checks, offered always but not in the format until tb asks (2026-11-29)
            "self_check_fixtures": [k for k in ("eth.frame", "model.state", "model.poweron", "model.timebase") if k in fixtures],
            "time_scale": 1.0,
            "runner": {"port_base": self.base},
        }
        # an uncounted trial of proposed decisions (2026-12-01): G7250_MODEL_PROPOSED="0084,0085,..." names the
        # decisions the image follows, as the reference model's --proposed does; the bench's proposed rows run only then.
        # Never set in a counted run. Under "emulator", never "model": the bench takes an endpoint with a "model" key for
        # a reference model (tb core.py: emu = "hw.observe" in fixtures and "model" not in endpoint) and then counts its
        # radio-time waits in host time (the trial of 2026-12-01 lost 21 tests to that)
        prop = [x.strip() for x in os.environ.get("G7250_MODEL_PROPOSED", "").split(",") if x.strip()]
        if prop:
            ep["emulator"] = {"proposed": prop}
        # emulator.build_pwr2 (2026-12-01, tb ae2f360 for 0094): whether the build holds S2 and T3 (P-PWR-2). A fact of
        # the build that the emulator cannot see, so stated only as the run is told: G7250_BUILD_PWR2=1 or 0; unset,
        # not stated (the bench then skips 0094's parts by name). Any other value stops the endpoint
        # emulator.core_time_reads (2026-12-30, gate and tb through the coordinator): timer CNT and DWT CYCCNT reads at the
        # core's own time (the synced time plus the instructions since), so a row can tell the read-fixed model; absent on
        # the earlier models and with G7250_TIM_SYNCED_CNT=1. The second sign: cpu.timebase in the fixtures
        if not SYNCED_TIME:
            ep.setdefault("emulator", {})["core_time_reads"] = True
        bp = os.environ.get("G7250_BUILD_PWR2")
        if bp is not None:
            if bp not in ("0", "1"):
                raise ValueError("G7250_BUILD_PWR2 must be 1 or 0, not %r" % bp)
            ep.setdefault("emulator", {})["build_pwr2"] = bp == "1"
        # emulator.build_prf3 (2026-12-13, tb d18fde5b for T-A1-36, -41, -49, -51): the build's P-RF-3 mode, read from
        # the image folder's BUILD.txt line "build_prf3: <mode>" when it has one, else as the run is told:
        # G7250_BUILD_PRF3=mode<n> (or none); neither: not stated. Another value, or the run's value against the image's, stops
        # the endpoint
        pe = os.environ.get("G7250_BUILD_PRF3")
        if pe is not None and not BUILD_PRF3_RE.match(pe):
            raise ValueError("G7250_BUILD_PRF3 must be mode<n> or none, not %r" % pe)
        pi = getattr(self, "build_prf3", None)
        if pi is not None and pe is not None and pi != pe:
            raise ValueError("G7250_BUILD_PRF3=%s but the image's BUILD.txt says build_prf3: %s" % (pe, pi))
        if pi or pe:
            ep.setdefault("emulator", {})["build_prf3"] = pi or pe
        # emulator.time_scale (2026-12-02, the pacer; uncounted studies only): radio seconds per host second, stated
        # where G7250_TIME_SCALE runs the emulation faster than real time (tb 3f9f6f5 reads it there first). Unset or
        # 1: not stated, the top-level 1.0 stands
        if getattr(self, "measurement_build", False):
            ep.setdefault("emulator", {})["measurement_build"] = True
        it = getattr(self, "image_text", None)
        if it:
            ep.setdefault("emulator", {})["image"] = it
        ts = env_time_scale()
        if ts > 1.0:
            ep.setdefault("emulator", {})["time_scale"] = ts
            ep["time_scale"] = ts
        if self.former_ip is not None:
            ep["radio"]["former"] = {"ip": self.former_ip,
                                     "connect": {str(p): "127.0.0.1:%d" % (self.base + FORMER_OFF + p) for p in SPEC_PORTS}}
        # radio.formers (2026-12-14): every address the radio held in the run, oldest first, the current one with
        # current true; a datagram to an entry's connect[P] reaches the chip with that address as destination
        if getattr(self, "held_slot", None):
            ep["radio"]["formers"] = [
                {"ip": ip, "current": ip == self.radio_ip and getattr(self, "given_up", None) is None,
                 "connect": {str(p): "127.0.0.1:%d" % (self.base + off + self.held_slot[ip]) for p, off in FORMERS_PORTS.items()}}
                for ip in self.held if ip in self.held_slot]
        return ep

    def _host_for_port(self, p):
        for h in self.hosts:
            if h["ports"][0] <= p <= h["ports"][1]:
                return h
        return self.hosts[0] if self.hosts else None

    def _accept(self):
        self.ch_srv.settimeout(1.0)
        while not self.stop:
            try:
                c, _ = self.ch_srv.accept()
            except socket.timeout:
                continue
            except OSError as e:
                if accept_fatal(e, self.stop):
                    return
                sys.stderr.write("benchnet: chip link accept: %s (going on)\n" % e)
                time.sleep(0.02)
                continue
            self.ch = c
            self.src_ip = "0.0.0.0"            # a new emulator: the CH394 starts with SIPR 0.0.0.0
            self._ch_reader(c)

    def _ch_reader(self, c):
        buf = b""
        while not self.stop:
            try:
                d = c.recv(65536)
            except OSError:
                return
            if not d:
                return
            buf += d
            while len(buf) >= 3:
                n = struct.unpack("!H", buf[1:3])[0]
                if len(buf) < 3 + n:
                    break
                t, p = buf[0], buf[3:3 + n]
                buf = buf[3 + n:]
                if t == 1 and len(p) >= 8:
                    self._from_radio(p)
                elif t == 6 and len(p) >= 16:
                    # the CH394's emulated SEND time in front of the frame
                    self._from_radio(p[8:], t_us=struct.unpack("!Q", p[0:8])[0])
                elif t == 10 and len(p) >= 8 + 14:
                    self._frame_from_radio(p[8:], struct.unpack("!Q", p[0:8])[0])
                elif t == 3 and len(p) >= 8:
                    self.src_ip = socket.inet_ntoa(p[0:4])
                    if self.src_ip == "0.0.0.0" and self.radio_ip is None:
                        continue        # no address yet: the runner waits for the first real one
                    self.set_radio(socket.inet_ntoa(p[0:4]), socket.inet_ntoa(p[4:8]))

    def _frame_from_radio(self, frame, t_us):
        """An Ethernet frame the image sent in MACRAW: to the capture, and to arp.peer."""
        self.stats["frames_from_radio"] += 1
        self.pcap.frame(frame)
        if len(frame) < 42 or frame[12:14] != b"\x08\x06":
            return
        op = struct.unpack("!H", frame[20:22])[0]
        sha, spa, tpa = frame[22:28], socket.inet_ntoa(frame[28:32]), socket.inet_ntoa(frame[38:42])
        for ip, pr in list(self.peers.items()):
            if op == 1 and tpa == ip:
                if spa == "0.0.0.0":
                    if pr["answer_probe"]:
                        self.send_frame(self.arp_frame(2, sha, pr["mac"], ip, sha, spa))   # a probe of its address
                elif spa == ip:
                    if pr["defend"]:
                        self.send_frame(self.arp_frame(1, b"\xff" * 6, pr["mac"], ip, b"\0" * 6, ip))   # the radio announces it
                else:
                    self.send_frame(self.arp_frame(2, sha, pr["mac"], ip, sha, spa))   # an ordinary request
            elif spa == ip and pr["defend"]:
                self.send_frame(self.arp_frame(1, b"\xff" * 6, pr["mac"], ip, b"\0" * 6, ip))   # the radio uses it

    @staticmethod
    def arp_frame(op, dst, sha, spa, tha, tpa):
        """An Ethernet II ARP frame (IPv4 over Ethernet), no padding."""
        return (dst + sha + b"\x08\x06" + struct.pack("!HHBBH", 1, 0x0800, 6, 4, op) + sha + socket.inet_aton(spa)
                + tha + socket.inet_aton(tpa))

    @staticmethod
    def peer_mac(ip, mac=None):
        if mac:
            b = bytes(int(x, 16) for x in mac.split(":"))
            if len(b) != 6:
                raise ValueError("mac must be six bytes, aa:bb:cc:dd:ee:ff")
            return b
        return bytes([0x02, 0, 0, 0, 0x99, int(ip.split(".")[3])])   # the peer's default MAC

    def peer_announce(self, ip, mac, count):
        """count gratuitous ARP announcements of ip, 2 s of radio time apart (RFC 3927 ANNOUNCE_INTERVAL;
        the gap is an emulator choice, the format leaves it open); the first at once."""
        def run():
            for k in range(count):
                if k:
                    t0 = self.now_us() if self.now_us else None
                    w0 = time.time()
                    while not self.stop:
                        now = self.now_us() if self.now_us else None
                        if (now is not None and t0 is not None and now - t0 >= 2000000) or time.time() - w0 > 120 \
                                or (t0 is None and time.time() - w0 >= 2.0):
                            break
                        time.sleep(0.01)
                self.send_frame(self.arp_frame(1, b"\xff" * 6, mac, ip, b"\0" * 6, ip))
        threading.Thread(target=run, daemon=True).start()

    def send_frame(self, frame):
        """An Ethernet frame to the chip (MACRAW socket 0), placed like a datagram; type 12 while
        ip.conflict auto is on."""
        if self.ch is None:
            return False
        self.pcap.frame(frame)
        payload = struct.pack("!Q", int(time.time() * 1e6)) + frame
        try:
            self.ch.sendall(struct.pack("!BH", 12 if self.conflict_auto else 11, len(payload)) + payload)
            self.stats["frames_to_radio"] += 1
            return True
        except OSError:
            return False

    def _from_radio(self, p, t_us=None):
        sport, = struct.unpack("!H", p[0:2])
        dip = socket.inet_ntoa(p[2:6])
        dport, = struct.unpack("!H", p[6:8])
        data = p[8:]
        self.stats["from_radio"] += 1
        self.pcap.udp(self.src_ip, sport, dip, dport, data, True)
        if dport == 67 and sport == 68:
            self.dhcp.handle(self.src_ip, dip, data, t_us=t_us)
            return
        bcast = dip == "255.255.255.255" or dip == getattr(self, "directed", None)
        if not bcast and dip not in [h["ip"] for h in self.hosts]:
            self.stats["unroutable"] += 1
            return
        s = self.by_port.get(sport)
        if self.former_ip is not None and self.src_ip == self.former_ip:
            s = self.former_by_port.get(sport)   # never after the SIPR write, but the map is distinct
        if s is None:
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            s.bind(("127.0.0.1", 0))
            self.by_port[sport] = s
        try:
            s.sendto(data, ("127.0.0.1", dport))
        except OSError:
            self.stats["unroutable"] += 1

    def _udp_loop(self):
        while not self.stop:
            try:
                r, _, _ = select.select(list(self.socks.keys()), [], [], 0.5)
            except (OSError, ValueError):
                return                      # sockets closed at the end of the boot
            for s in r:
                try:
                    data, (_, lport) = s.recvfrom(65536)
                except OSError:
                    continue
                kind, rport = self.socks[s]
                h = self._host_for_port(lport)
                if h is None or self.ch is None or self.radio_ip is None:
                    self.stats["unroutable"] += 1
                    continue
                bcast = kind in ("limited", "directed")
                if kind == "former":
                    if self.former_ip is None:
                        self.stats["unroutable"] += 1       # no move yet: no former address
                        continue
                    dst = self.former_ip
                elif kind.startswith("formers:"):
                    dst = self.slot_ip.get(int(kind.split(":")[1]))
                    if dst is None:
                        self.stats["unroutable"] += 1       # a slot no address has taken
                        continue
                else:
                    dst = self.radio_ip if not bcast else ("255.255.255.255" if kind == "limited" else self.directed)
                cap_us = int(time.time() * 1e6)       # the capture time, passed on for host_delay_us
                self.pcap.udp(h["ip"], lport, dst, rport, data, False)
                payload = struct.pack("!Q", cap_us) + socket.inet_aton(h["ip"]) + socket.inet_aton(dst) + struct.pack("!HHB", lport, rport, 1 if bcast else 0) + data
                try:
                    self.ch.sendall(struct.pack("!BH", 8, len(payload)) + payload)
                    self.stats["to_radio"] += 1
                except OSError:
                    self.stats["unroutable"] += 1

    def close(self):
        self.stop = True
        for s in (list(self.socks) + list(self.by_port.values()) + list(self.former_by_port.values())
                  + [x for m in self.formers_by_slot.values() for x in m.values()]):
            try:
                s.close()
            except OSError:
                pass
        for s in (self.ch, self.ch_srv):
            try:
                s and s.close()
            except OSError:
                pass
        self.pcap.close()


class DhcpServer:
    """A DHCP server on the emulated LAN (RFC 2131), for the dhcp.* fixtures.
    Answers DISCOVER with OFFER and REQUEST with ACK or NAK by the client state
    (SELECTING: options 50 + 54; INIT-REBOOT: 50 only; RENEWING/REBINDING:
    ciaddr, no 50/54); RELEASE and DECLINE drop the binding. Replies go to
    ciaddr:68 when the client has an address and the broadcast flag is clear,
    else to 255.255.255.255:68; a NAK is always broadcast. Off until started."""

    def __init__(self, send, now_us):
        self.send = send            # send(src_ip, dst_ip, dport, payload, broadcast)
        self.now_us = now_us
        self.running = False
        self.server = "192.168.73.1"
        self.address = "192.168.73.10"
        self.netmask = "255.255.255.0"
        self.router = "192.168.73.1"
        self.lease_s = 3600
        self.nak_next = 0
        self.binding = None         # address bound to the client, if any
        self.log = []

    def configure(self, args):
        for k in ("server", "address", "netmask", "router"):
            if k in args:
                socket.inet_aton(args[k])
                setattr(self, k, args[k])
        if "lease_s" in args:
            self.lease_s = int(args["lease_s"])

    @staticmethod
    def _opts(data):
        o, i = {}, 240
        while i < len(data):
            t = data[i]
            if t == 255:
                break
            if t == 0:
                i += 1
                continue
            n = data[i + 1]
            o[t] = data[i + 2:i + 2 + n]
            i += 2 + n
        return o

    def _record(self, direction, kind, **kw):
        # Called in the bridge's reader thread: it never asks the agent. Until 2026-11-27 it read the
        # emulated time from the agent for every message, so during a long agent request (time.wait,
        # time.advance) the reader waited for the agent's lock and held every radio datagram behind a
        # DHCP message until the request ended (T-A1-100: 8.4 s, then a burst).
        e = {"t_wall": round(time.time(), 3), "dir": direction, "type": kind}
        exact = kw.pop("t_us_exact", None)
        near = kw.pop("t_us_near", None)
        e.update(kw)
        if exact is not None:
            e["t_us"] = exact               # the radio's message: its emulated SEND time in the CH394
        else:
            e["t_us"] = near                # a reply: the SEND time of the message it answers (the
            e["t_us_approx"] = True         # chip takes it later; net.log has its arrival)
        if "broadcast_flag" in e:
            e["broadcast"] = e["broadcast_flag"]        # the key format v1.4 reads (dhcp.log, T-A1-74)
        self.log.append(e)

    def handle(self, src_ip, dst_ip, data, t_us=None):
        if len(data) < 240 or data[236:240] != b"\x63\x82\x53\x63":
            return
        o = self._opts(data)
        mtype = o.get(53, b"\x00")[0]
        names = {1: "DISCOVER", 3: "REQUEST", 4: "DECLINE", 7: "RELEASE", 8: "INFORM"}
        ciaddr = socket.inet_ntoa(data[12:16])
        req = socket.inet_ntoa(o[50]) if 50 in o else None
        sid = socket.inet_ntoa(o[54]) if 54 in o else None
        bflag = (data[10] & 0x80) != 0
        self._record("from_radio", names.get(mtype, str(mtype)), src=src_ip, dst=dst_ip, ciaddr=ciaddr,
                     opt50=req, opt54=sid, broadcast_flag=bflag, running=self.running, t_us_exact=t_us)
        self.t_req = t_us                                # the replies below carry it, approximate
        if not self.running:
            return
        if mtype == 1:                                   # DISCOVER
            self._reply(data, 2, self.address, ciaddr, bflag)
        elif mtype == 3:                                 # REQUEST
            if sid is not None and sid != self.server:
                self.binding = None                      # the client chose another server
                return
            if self.nak_next > 0:
                self.nak_next -= 1
                self._reply(data, 6, "0.0.0.0", ciaddr, True)
                return
            if sid is not None:                          # SELECTING
                if req == self.address:
                    self.binding = self.address
                    self._reply(data, 5, self.address, ciaddr, bflag)
                else:
                    self._reply(data, 6, "0.0.0.0", ciaddr, True)
            elif req is not None:                        # INIT-REBOOT
                if req == self.address and (self.binding in (None, req)):
                    self.binding = req
                    self._reply(data, 5, req, ciaddr, bflag)
                else:
                    self._reply(data, 6, "0.0.0.0", ciaddr, True)
            elif ciaddr != "0.0.0.0":                    # RENEWING / REBINDING
                if self.binding is None:
                    self._reply(data, 6, "0.0.0.0", ciaddr, True)
                else:
                    self.binding = self.address          # dhcp.offer may have changed the address (A1.11a)
                    self._reply(data, 5, self.address, ciaddr, False)
        elif mtype in (4, 7):                            # DECLINE, RELEASE
            self.binding = None

    def _reply(self, req, mtype, yiaddr, ciaddr, broadcast):
        pkt = bytearray(240)
        pkt[0] = 2; pkt[1] = 1; pkt[2] = 6
        pkt[4:8] = req[4:8]                              # xid
        pkt[10:12] = req[10:12]                          # flags
        pkt[12:16] = req[12:16] if mtype != 6 else b"\0\0\0\0"
        pkt[16:20] = socket.inet_aton(yiaddr)
        pkt[20:24] = socket.inet_aton(self.server)
        pkt[28:44] = req[28:44]                          # chaddr
        pkt[236:240] = b"\x63\x82\x53\x63"
        o = bytearray([53, 1, mtype, 54, 4]) + socket.inet_aton(self.server)
        if mtype in (2, 5):
            L = self.lease_s
            o += bytes([51, 4]) + struct.pack("!I", L)
            o += bytes([58, 4]) + struct.pack("!I", L // 2) + bytes([59, 4]) + struct.pack("!I", L * 7 // 8)
            o += bytes([1, 4]) + socket.inet_aton(self.netmask) + bytes([3, 4]) + socket.inet_aton(self.router)
        o += b"\xff"
        pkt += o
        bcast = broadcast or mtype == 6 or ciaddr == "0.0.0.0"
        dst = "255.255.255.255" if bcast else ciaddr
        name = {2: "OFFER", 5: "ACK", 6: "NAK"}[mtype]
        self._record("to_radio", name, src=self.server, dst=dst, yiaddr=yiaddr, lease_s=self.lease_s if mtype != 6 else None,
                     broadcast_flag=(req[10] & 0x80) != 0,          # the flags field the reply carries (copied from the request)
                     t_us_near=getattr(self, "t_req", None))
        self.send(self.server, dst, 68, bytes(pkt), bcast)


class Agent:
    """Link to the bench agent inside the emulator (line protocol)."""

    def __init__(self, trace_dir):
        self.srv = _listen_tcp()
        self.port = self.srv.getsockname()[1]
        self.conn = None
        self.replies = queue.Queue()
        self.trace_dir = trace_dir
        self.trace = None
        self.traces = []
        self.closed = False
        self.on_cut = None
        self.cycling = False
        self.cut_us = None                    # emulated time of the cut of this emulator; nothing after it counts
        self.slow_asks = []                   # requests over SLOW_ASK_S (wall), with their answer
        self.events = 0
        self.lock = threading.Lock()
        self.tl = threading.local()           # per request thread: the waits for a power cycle, why a request got None
        self.desync = False                   # the last request timed out: its late reply may still come
        threading.Thread(target=self._accept, daemon=True).start()

    def _accept(self):
        self.srv.settimeout(1.0)
        while True:
            try:
                c, _ = self.srv.accept()
            except socket.timeout:
                if self.closed:
                    return
                continue
            except OSError as e:
                if accept_fatal(e, self.closed):
                    return
                sys.stderr.write("benchnet: agent accept: %s (going on)\n" % e)
                time.sleep(0.02)
                continue
            self.conn = c
            try:
                self._serve(c.makefile("r"))
            except (OSError, ValueError):
                pass    # the emulator went away (power cycle, cut): accept the next one
            # no emulator until the next one connects: asks fail at once ("emulator
            # not ready") instead of waiting their timeout on a dead connection
            if self.conn is c:
                self.conn = None

    def _serve(self, f):
        for line in f:
                line = line.rstrip("\n")
                if line.startswith("cut "):
                    self.cut_us = int(line.split()[1])
                    if self.on_cut:
                        threading.Thread(target=self.on_cut, daemon=True).start()
                    continue
                if line.startswith("ev "):
                    self.events += 1
                    t = self.trace
                    if t is not None and not t.closed:
                        t.write(line[3:] + "\n")
                        t.flush()
                else:
                    self.replies.put(line)

    def before_cut(self, e):
        """False for a log entry made after the cut of this emulator."""
        return self.cut_us is None or e.get("t_us") is None or e["t_us"] <= self.cut_us

    def wait_connected(self, timeout):
        t0 = time.time()
        while self.conn is None and time.time() - t0 < timeout:
            time.sleep(0.05)
        return self.conn is not None

    def ask(self, line, timeout=None, internal=False):
        # timeout None: the bench call's own agent_timeout_s (take_agent_timeout, kept in tl.ask_s for the call) or
        # G7250_AGENT_ASK_S (agent_ask_s, default 10 s); the runner's own steps pass theirs
        if timeout is None:
            timeout = getattr(self.tl, "ask_s", None) or agent_ask_s()
        # during a power cycle only the runner's own steps (halt, flash dump) reach the
        # emulator. A bench request waits until the cycle has ended (the new emulator connected
        # and its clock running), at most CYCLE_WAIT_S (G7250_CYCLE_WAIT_S, default 20 s: below
        # the bench's 30 s socket timeout). Each wait is kept (cycle_waits) for the fixture log;
        # a wait that ends with the cycle still running gives None ("emulator not ready", named by
        # the caller with the wait). Before 2026-11-28 the request got None at once: a bench that
        # had an answer of the new image already could meet it (T-EMU-28 in calibA).
        if self.cycling and not internal:
            t0, lim = time.time(), float(os.environ.get("G7250_CYCLE_WAIT_S", "20"))
            while self.cycling and time.time() - t0 < lim:
                time.sleep(0.02)
            w = {"request": line.split(" ", 1)[0], "wait_s": round(time.time() - t0, 3), "ended": not self.cycling,
                 "limit_s": lim}
            if not hasattr(self.tl, "waits"):
                self.tl.waits = []
            self.tl.waits.append(w)
            if self.cycling:
                self._why(internal, {"why": "cycle", "request": w["request"], "limit_s": lim, "wait_s": w["wait_s"]})
                return None
        if self.conn is None:
            self._why(internal, {"why": "no_link", "request": line.split(" ", 1)[0]})
            return None
        with self.lock:
            if self.desync:
                # the request before timed out: its late reply may still come; let it come and drop it
                # (the line protocol has no request ids)
                time.sleep(0.5)
                self.desync = False
            while not self.replies.empty():
                self.replies.get_nowait()
            self.conn.sendall((line + "\n").encode())
            t = time.time()
            try:
                r = self.replies.get(timeout=timeout)
            except queue.Empty:
                r = None
                self.desync = True
                self._why(internal, {"why": "timeout", "request": line.split(" ", 1)[0], "timeout_s": timeout})
            if time.time() - t > SLOW_ASK_S:
                self.slow_asks.append({"t_wall": t, "request": line[:60], "wait_s": round(time.time() - t, 3), "answered": r is not None})
            return r

    def _why(self, internal, v):
        # why a bench request got None (cycle: the power cycle did not end within its limit; no_link: no
        # emulator connected; timeout: sent, no answer within the timeout, so it may have been carried out)
        if internal:
            return
        if not hasattr(self.tl, "why"):
            self.tl.why = []
        self.tl.why.append(v)

    def new_trace(self):
        """Open trace-<n>.jsonl (one file per start); returns its absolute path."""
        self.end_trace()
        path = os.path.abspath(os.path.join(self.trace_dir, "trace-%d.jsonl" % (len(self.traces) + 1)))
        self.trace = open(path, "w")
        self.traces.append(path)
        return path

    def append_event(self, ev):
        t = self.trace
        if t is not None and not t.closed:
            t.write(json.dumps(ev) + "\n")
            t.flush()

    def end_trace(self):
        if self.trace is not None and not self.trace.closed:
            self.trace.close()

    def now_us(self):
        r = self.ask("time")
        return int(r.split()[1]) if r and r.startswith("time ") else None

    def close(self):
        self.closed = True
        for s in (self.conn, self.srv):
            try:
                s and s.close()
            except OSError:
                pass
        self.end_trace()


SLOW_CALL_S = 10.0      # a fixture call that took longer is written to the result (the stand-in waits 30 s)

# The agent request timeout of a bench call (2026-12-27, tb's T-A3-13 on cd323efe through the coordinator): how long
# the runner waits for the emulator's answer to each agent request a fixture call sends (sensor.set's adcraw,
# hw.observe, hw.trace, ...). No answer within it gives the call an error answer with carried_out "unknown". The job
# sets it with G7250_AGENT_ASK_S, a call with the optional argument agent_timeout_s; both from 1 to 25 s, below the
# bench's 30 s socket timeout; default 10 s. The runner's own steps keep their own timeouts.
AGENT_ASK_DEFAULT_S = 10.0
AGENT_ASK_MIN_S, AGENT_ASK_MAX_S = 1.0, 25.0


def agent_ask_s():
    """G7250_AGENT_ASK_S as seconds: unset or empty is AGENT_ASK_DEFAULT_S; not a number, or outside 1 to 25, stops
    the run (ValueError), so a typo never runs a row with a limit nobody chose."""
    v = os.environ.get("G7250_AGENT_ASK_S", "").strip()
    if not v:
        return AGENT_ASK_DEFAULT_S
    try:
        f = float(v)
    except ValueError:
        raise ValueError("G7250_AGENT_ASK_S must be a number from 1 to 25, not %r" % v)
    if not AGENT_ASK_MIN_S <= f <= AGENT_ASK_MAX_S:
        raise ValueError("G7250_AGENT_ASK_S must be a number from 1 to 25, not %r" % v)
    return f


def take_agent_timeout(args):
    """Remove the optional agent_timeout_s from a fixture call's args (in place, so the fixture never sees it).
    Returns (seconds or None, error text or None): a number from 1 to 25 (not a boolean) is taken, anything else is
    an error, and the call is then refused with carried_out false."""
    if not isinstance(args, dict) or "agent_timeout_s" not in args:
        return None, None
    v = args.pop("agent_timeout_s")
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not AGENT_ASK_MIN_S <= v <= AGENT_ASK_MAX_S:
        return None, "agent_timeout_s must be a number from 1 to 25, not %r" % (v,)
    return float(v), None


def env_time_scale():
    """G7250_TIME_SCALE as a number (the pacer, 2026-12-02): unset or empty is 1.0; a value below 1 or not a number
    stops the run (ValueError), as the boot script's TimeScale line and the endpoint must agree."""
    v = os.environ.get("G7250_TIME_SCALE", "").strip()
    if not v:
        return 1.0
    try:
        f = float(v)
    except ValueError:
        raise ValueError("G7250_TIME_SCALE must be a number of 1 or more, not %r" % v)
    if not f >= 1.0 or f > 16.0:
        raise ValueError("G7250_TIME_SCALE must be from 1 to 16, not %r" % v)
    return f


WAIT_RATIO_N = 20            # time.wait's limit (2026-12-20): the median of the row's last 20 radio-to-wall ratios
WAIT_RATIO_MIN_US = 100000   # of time.wait calls of 100 ms or more
WAIT_RATIO_FLOOR = 0.1       # never below 0.1, so a stall is still noted


def wait_ratio_median(ratios):
    """The radio-to-wall ratio time.wait's limit uses: the median of the last WAIT_RATIO_N ratios given, at least
    WAIT_RATIO_FLOOR; None with none."""
    rs = list(ratios)[-WAIT_RATIO_N:]
    return max(WAIT_RATIO_FLOOR, statistics.median(rs)) if rs else None


def slow_limit(op, args, ratio=None):
    """The wall time over which a fixture call is noted as slow in the result (only a note, never a status). A
    time.advance blocks by design for the advance asked: its limit is the bench's own wall timeout for it, the advance
    plus 60 s and at least 120 s (tb, 2026-12-02), so a normal advance is not noted and a stalled one still is. A
    time.wait gets SLOW_CALL_S plus 1.5 times its wait divided by ratio, the row's measured radio-to-wall ratio
    (wait_ratio_median; 1.0 before the row has one) (2026-12-20, the coordinator for a381f: at about 0.22 with the
    image keyed at 192 kS/s every paced 5.2 s wait of T-A3-81 (b) went over the old SLOW_CALL_S plus twice the wait)."""
    if op == "time.advance":
        try:
            us = int((args or {}).get("us", 0))
        except (TypeError, ValueError):
            us = 0
        return max(120.0, us / 1e6 + 60.0)
    if op == "time.wait":
        # time.wait: it waits for its us of emulated time, which takes longer in wall time when the emulator runs
        # below real time (about 0.79 unkeyed: 10 s took 12.7 s in every count's T-A1-100; about 0.22 keyed at
        # 192 kS/s); its limit is SLOW_CALL_S plus 1.5 times the wall time the row's own ratio gives, so a wait at
        # the row's speed is not noted and a stalled one still is
        try:
            us = int((args or {}).get("us", 0))
        except (TypeError, ValueError):
            us = 0
        r = max(WAIT_RATIO_FLOOR, ratio) if ratio is not None else 1.0
        return SLOW_CALL_S + 1.5 * max(0, us) / 1e6 / r
    return SLOW_CALL_S
SLOW_ASK_S = 1.0        # an agent request that took longer is named with it

# carried_out (2026-11-28, docs/PRODUCT-RUNNER.md "Error answers"): every error answer of a fixture says whether
# the request may have changed anything. false: not carried out (refused, a power cycle that did not end within its
# limit, no link to the emulator, or the emulator said no); a retry is safe. "unknown": an agent request was sent and
# not answered within its timeout, or a step after a first one failed (time.advance ran out): it may have been
# carried out, fully or partly; no blind retry.
CARRIED_OUT = {"false": "not carried out: a retry is safe",
               "unknown": "it may have been carried out, fully or partly: do not retry blindly"}


def mark_error(rep, why, no_agent):
    """Set carried_out on an error answer and name a None of the agent (why: Agent.ask's reasons)."""
    if "carried_out" in rep:
        return
    t = [w for w in why if w["why"] == "timeout"]
    c = [w for w in why if w["why"] == "cycle"]
    n = [w for w in why if w["why"] == "no_link"]
    err = str(rep.get("error"))
    if t:
        rep["carried_out"] = "unknown"
        rep["error"] = "no answer from the emulator within %g s to '%s': it may have been carried out (%s)" % (
            t[-1]["timeout_s"], t[-1]["request"], err)
    elif err.startswith("advance timed out"):
        rep["carried_out"] = "unknown"
    elif c and "not ready" in err:
        rep["carried_out"] = False
        rep["error"] = "emulator not ready: the power cycle did not end within %g s (waited %.1f s): not carried out" % (
            c[-1]["limit_s"], c[-1]["wait_s"])
    elif (n or no_agent) and "not ready" in err:
        rep["carried_out"] = False
        rep["error"] = "emulator not ready (no link to the emulator): not carried out"
    else:
        rep["carried_out"] = False


def small_args(a):
    """The arguments of a request for the fixture log, long values (fill data) shortened."""
    out = {}
    for k, v in a.items():
        s = json.dumps(v)
        out[k] = v if len(s) <= 80 else "<%d chars>" % len(s)
    return out


class FixtureServer:
    """JSON Lines control socket for the test bench (format section 4)."""

    OFFERED = ["hw.observe", "hw.trace", "hw.input", "ctrl.set", "time.scale", "eth.frame", "model.state", "model.poweron", "model.timebase",
               "net.broadcast", "net.hosts",
               # format v1.11 (tb 97b288f): hosts has an entry with in_subnet false (the last, 10.99.0.20, or
               # 192.0.2.20 when 10.99.0.20 is in the radio's subnet), reaching the radio by connect and both broadcasts
               "net.outside",
               "power.cycle", "power.cut", "reset.wdt", "link.set",
               "dhcp.server",
               # the operations of dhcp.server and net.endpoint by name too: the bench's
               # fixture() looks up the operation name (cdfe899, T-A1-66 dhcp.stop)
               "dhcp.start", "dhcp.stop", "dhcp.offer", "dhcp.nak", "dhcp.expire", "dhcp.log", "net.endpoint",
               # format v1.6: datagram times and the keyer log, emulated time
               "net.log", "key.log", "cw.log", "eth.log", "arp.peer", "ip.conflict",
               # format v1.7: datagrams placed at exact emulated offsets; waits in emulated time
               "net.inject", "duc.feed", "duc.fifo", "bus.load", "time.wait", "sock.log",
               # format v1.8
               "gpio.force", "dac.force", "time.advance", "console.log",
               # format v1.8 with the flash controller model (docs/FLASH-model.md)
               "flash.log", "flash.timing", "flash.fault", "flash.ecc", "slot.corrupt", "ch394.silent",
               # format v1.6 item 4: socket 0 fails to open in MACRAW (T-A1-76)
               "macraw.fail",
               # format v1.9
               "flash.dump", "flash.fill", "reset.flags",
               # 0075, way (a): an undefined instruction at a chosen emulated time (name and shape proposed, not yet agreed)
               "cpu.fault",
               # 2026-12-22 (agreed with tb): thread mode or one handler held from S while interrupts run (T-A3-82)
               "cpu.stall",
               # 2026-12-30 (tb's T-A3-83; the form proposed, tb's provisional name kept): the DWT cycle counter held from a
               # time, only on the read-fixed model (not offered with G7250_TIM_SYNCED_CNT=1)
               "cpu.timebase",
               # 2026-12-30 (gate through the coordinator, fw-m4's ADC wait finding): an ADC1 conversion that never ends,
               # on demand, once or sticky, optionally only while RF is on
               "adc.stall",
               # 2026-12-30 (gate and tb through the coordinator, tb's T-A3-82 (f) tick-gap point): the longest gap between
               # two hits of one code address (from the image's ELF), keyed or not
               "hw.pcgap",
               # tb's ADC1 fixture (2026-11-30, name and shape agreed with tb, format version to come): a conversion
               # result per signal, as given (SENSOR_RAW_INPUTS)
               "sensor.raw",
               # the FPGA model at the bench (2026-11-30, names and shapes proposed to tb, not yet agreed): the last
               # 0x01 configuration frame, and the RX tone that 0x04 reads
               "fpga.frame", "fpga.rx",
               # format v1.12 (agreed with tb): the boot stage's supply check, from the next power-on
               "supply.sim",
               # format v1.11's sensor.set in raw form (2026-12-01, agreed with tb): SENSOR_SET_NAMES
               "sensor.set",
               # 0104 (2026-12-01, agreed with tb): the build's store map from the image folder, verbatim
               "store.map",
               # format section 4 (2026-12-06, the model's shape): a power cycle onto the image as loaded at the first start
               "vendor.install",
               # 0117 (2026-12-06, the format's shape): the CH394's own MAC from the next start
               "ch394.mac",
               # B11.10 (2026-12-06, the format's shape): an ICMP port unreachable reported by the CH394
               "icmp.unreach",
               # tb's shapes (2026-12-06, through the coordinator): the RF keying log, first tier (key, tr, tr_lines, rf)
               "rf.log",
               # tb's shape (2026-12-08, T-A3-62): an MCU reset that keeps RAM at the n-th image write into a range
               "ram.cut",
               # tb's shape (2026-12-08, T-B11-17): DDC0 samples carrying their own index at the base rate
               "rx.signal",
               # tb's shape (2026-12-08, T-A3-79, spec 05dcf2b): an SPI2 mode fault at a PA DAC channel's next word
               "pa_dac.fail",
               # tb's shapes (2026-12-10, T-B11-05, T-B11-18, T-A3-80): the DDC0 socket's TX buffer full for a time, late
               # DRDY services, the emu-keys build's RF off word failing
               "rx.overrun", "rx.late", "rf_off.fail"] + (
               # log.corrupt: only where the runner knows the ring (G7250_LOG_RING, not in the endpoint)
               ["log.corrupt"] if os.environ.get("G7250_LOG_RING") else []) + (
               # diagnostics only (2026-12-06, the clock-slowdown watch item): the guest's executed instructions
               # against emulated time; offered only with G7250_INSN_LOG set (never in a counted run), where the
               # agent also samples both into that file every 250 ms of host time (T-EMU-68)
               ["insn.count"] if os.environ.get("G7250_INSN_LOG") else [])

    STORE = (0x080C0000, 0x08100000)          # flash.fill: the store sectors
    LOG_HEADER, LOG_ENTRY, LOG_ENTRIES = 48, 96, 64      # two header copies of 3 words, then 64 entries of 12 words
    SLOT_BASE = {1: 0x08040000, 2: 0x08080000}
    FLASH_TIMING = {"erase_us": None, "program_us": 0, "t_erase_max_us": 4000000,
                    "source": "ST DS13311 Rev 5 Table 48: sector erase by PSIZE, typical 2.0/1.8/1.1 s (x8/x16/x32), "
                              "maximum 4/3.6/2.2 s; x64 not listed: typical as x32, maximum the longest listed (4 s, x8); "
                              "word programming time not modelled (0)"}

    def __init__(self, agent_getter, on_power_cycle, bridge_getter=None):
        self.bridge_getter = bridge_getter
        self.srv = _listen_tcp()
        self.port = self.srv.getsockname()[1]
        self.agent_getter = agent_getter
        self.on_power_cycle = on_power_cycle
        self.boot_no = 1
        self.boot_forces = []                 # (pin, level) for the next emulator's start-up script
        self.con_entries = []                 # console.log: every line since the first power-on
        self.con_next = 0
        self.con_origin = 0
        self.con_on = True
        self.sock_on = False
        self.sock_entries = []
        self.sock_next = 0
        # eth.log across power cycles (2026-11-27): kept here from the chip's always-on frame log,
        # as sock.log is; before that date it lived in each emulator and a power cycle ended it
        self.eth_on = False
        self.eth_entries = []
        self.eth_next = 0
        self.eth_dropped = 0
        self.eth_run_dropped = 0              # the chip's own count in this emulator, already added
        # flash.log across power cycles; what a new emulator must carry over
        self.fl_entries = []
        self.slow_calls = []                  # fixture calls over SLOW_CALL_S
        self.wait_ratios = []                 # (t_wall, radio-to-wall ratio) of time.wait calls of WAIT_RATIO_MIN_US or more
        self.row_t0 = 0.0                     # the row's start (the runner sets it): ratios from before it do not count
        self.calls_open = {}                  # calls not answered yet (a hang stays visible)
        self.local = threading.local()        # .parts: seconds of the power cycle this thread's call made
        self.fx_records = []
        self.fill_after = None
        self.cut_rec = None                   # the power.cut record in force for this boot (fixture log)
        self.cut_next_rec = None              # power.cut at_power_on: armed at the next power-on
        self.fl_next = 0
        self.fl_origin = 0
        self.fl_on = True
        self.fl_open = None
        self.erase_us = None                  # flash.timing erase_us in force
        self.freeze_us = []                   # host us of the copy at each cut or power cycle
        self.ecc_spans = {"spans": 0, "instructions": 0, "max_instructions": 0}
        self.endpoint_extra = {}              # the runner's own endpoint keys, also in net.endpoint
        # word address -> "double", "double+bus_fault" or "single" (the emulator's ecclist), kept like the flash
        self.ecc = {}
        self.corrupt = {}                     # slot -> (address, xor)
        self.silent_left = 0                  # ch394.silent boots still to come at a power cycle
        self.macraw_fail = False              # macraw.fail on: kept across power cycles, gone with the test's emulator
        self.ch394_mac = None                 # ch394.mac: the chip's own MAC, kept across power cycles (12 hex digits)
        self.image_dir = None                 # store.map: the image folder (the runner sets it from the ELF's path)
        self.supply_sim = None                # supply.sim: "mismatch" or "timeout" from the next power-on, until null
        self.supply_boots = []                # (t_wall, boot, result) of each power-on that started with it
        self.ctrl_state = "present"           # ctrl.set: present (the boot's state, the put-back), absent or silent
        self.trace_pins = []
        self.stop = False
        threading.Thread(target=self._accept, daemon=True).start()

    def _accept(self):
        self.srv.settimeout(1.0)
        while not self.stop:
            try:
                c, _ = self.srv.accept()
            except socket.timeout:
                continue
            except OSError as e:
                # A transient error on one connection (ECONNABORTED: the bench gave up on a connect before it was
                # taken, under load) must not end the server. Until 2026-12-02 any OSError ended this loop, the
                # listener stayed open with nobody taking connections, and every later fixture call of the test was
                # reset at once (the fourth trial's T-B10-L11: "ConnectionResetError ... after 0.0 s wall").
                if accept_fatal(e, self.stop):
                    return
                self.fx_records.append({"op": "accept_error", "errno": e.errno, "error": str(e)[:200],
                                        "boot": self.boot_no, "t_wall": time.time()})
                time.sleep(0.02)
                continue
            threading.Thread(target=self._serve, args=(c,), daemon=True).start()

    def _serve(self, c):
        f = c.makefile("rw")
        for line in f:
            req = None
            try:
                req = json.loads(line)
                key, t = object(), time.time()
                ratio = self.wait_ratio() if req.get("op") == "time.wait" else None
                lim = slow_limit(req.get("op"), req.get("args"), ratio)
                self.calls_open[key] = (req.get("op"), t, self.boot_no, lim)
                agent = self.agent_getter()
                n = len(agent.slow_asks) if agent else 0
                self.local.parts = None
                if agent:
                    agent.tl.waits, agent.tl.why = [], []
                waits, why = [], []
                ats, ats_err = take_agent_timeout(req.get("args"))
                if agent:
                    agent.tl.ask_s = ats
                try:
                    if ats_err:
                        rep = {"ok": False, "error": ats_err, "carried_out": False}
                    else:
                        rep = self.handle(req.get("op"), req.get("args") or {})
                    waits = list(getattr(agent.tl, "waits", [])) if agent else []
                    why = list(getattr(agent.tl, "why", [])) if agent else []
                    for w in waits:
                        # every bench request that had to wait for a power cycle, in the fixture log
                        self.fx_records.append({"op": "cycle_wait", "of": req.get("op"), "boot": self.boot_no,
                                                "t_wall": time.time(), **w})
                    if isinstance(rep, dict) and not rep.get("ok"):
                        mark_error(rep, why, agent is None)
                finally:
                    self.calls_open.pop(key, None)
                    took = time.time() - t
                    if took > lim:
                        v = {"op": req.get("op"), "boot": self.boot_no, "t_wall": t, "wait_s": round(took, 3)}
                        if req.get("op") == "time.wait":
                            v["limit_s"] = round(lim, 3)
                            v["ratio"] = None if ratio is None else round(ratio, 3)
                        if self.local.parts:
                            v["parts"] = self.local.parts
                        v["load_1min"] = round(os.getloadavg()[0], 1)
                        v["agent_requests_over_1s"] = list(agent.slow_asks[n:]) if agent else []
                        self.slow_calls.append(v)
                if req.get("op") == "time.wait" and isinstance(rep, dict) and rep.get("ok"):
                    self.note_wait(t, (req.get("args") or {}).get("us"), took)
                self.record(req.get("op"), req.get("args") or {}, rep)
                # every request and its answer in the fixture log (2026-11-28): name, time, wall time, ok or the
                # error with carried_out, the waits for a power cycle and why an agent request got no answer
                cr = {"op": "call", "of": req.get("op"), "boot": self.boot_no, "t_wall": t, "wall_s": round(time.time() - t, 3),
                     "args": small_args(req.get("args") or {}), "ok": bool(isinstance(rep, dict) and rep.get("ok"))}
                if not cr["ok"]:
                    cr["error"], cr["carried_out"] = rep.get("error"), rep.get("carried_out")
                if waits:
                    cr["cycle_waits"] = waits
                if ats is not None:
                    cr["agent_timeout_s"] = ats
                if agent:
                    agent.tl.ask_s = None
                if why:
                    cr["why"] = why
                # G7250_KEEP_ANSWERS (2026-12-09, tb's T-A3-13): the whole answer of the named fixtures (','-separated,
                # e.g. rf.log) kept in the call's entry; diagnostics, off by default
                if req.get("op") in [x.strip() for x in os.environ.get("G7250_KEEP_ANSWERS", "").split(",") if x.strip()]:
                    cr["answer"] = rep
                self.fx_records.append(cr)
            except Exception as e:  # noqa: BLE001
                # a handler that raised may have done part of its work: unknown, not false
                rep = {"ok": False, "error": "bad request: %s" % e,
                       "carried_out": False if req is None else "unknown"}
                try:
                    self.fx_records.append({"op": "call", "of": req.get("op") if isinstance(req, dict) else None,
                                            "boot": self.boot_no, "t_wall": time.time(), "ok": False,
                                            "error": rep["error"], "carried_out": rep["carried_out"]})
                except Exception:  # noqa: BLE001
                    pass
            f.write(json.dumps(rep) + "\n")
            f.flush()

    def note_wait(self, t, us, took):
        """A time.wait answered ok: its radio-to-wall ratio (us of radio time over the call's wall seconds) is kept
        when it waited WAIT_RATIO_MIN_US or more (shorter ones are mostly call overhead)."""
        try:
            us = int(us)
        except (TypeError, ValueError):
            return
        if us >= WAIT_RATIO_MIN_US and took > 0:
            self.wait_ratios.append((t, us / 1e6 / took))
            del self.wait_ratios[:-WAIT_RATIO_N]

    def wait_ratio(self):
        """The ratio time.wait's limit uses now: the median of this row's last WAIT_RATIO_N (wait_ratio_median), None
        before the row has one."""
        return wait_ratio_median(r for t, r in list(self.wait_ratios) if t >= self.row_t0)

    def slow_since(self, t0):
        """Fixture calls of a test that took over their slow_limit (SLOW_CALL_S; a time.advance its own), also one
        not answered yet."""
        out = [x for x in list(self.slow_calls) if x["t_wall"] >= t0]
        for op, t, boot, lim in list(self.calls_open.values()):
            if t >= t0 and time.time() - t > lim:
                out.append({"op": op, "boot": boot, "t_wall": t, "wait_s": round(time.time() - t, 3), "not_answered": True,
                            "load_1min": round(os.getloadavg()[0], 1)})
        return out

    def record(self, op, args, rep):
        """flash.ecc, flash.fill, log.corrupt, cpu.fault, ip.conflict (raise: t_us and already_set), macraw.fail and
        power.cut calls and their answers; flash.dump calls with address, len, ok and the length given or the error
        (not the data); sock.log read and stop calls with their whole answer, entries included (2026-12-07, tb for
        the B2 rows: the WRITE entries and each OPEN's rxbuf and txbuf are otherwise not kept in the run folder)
        (fixture-log.jsonl). A power.cut entry gets its outcome later: fired, the boot it fired in
        and the flash.log entry it ended (cut_outcome)."""
        if op in CLEAR_OPS and "clear" in args:
            # logged as its own op, so the readers of power.cut entries (cut_pon_check, flash_dump_check)
            # never count a clear as a cut
            self.fx_records.append({"op": "clear", "of": op, "boot": self.boot_no, "t_wall": time.time(), "answer": rep})
            return
        if op == "power.cut":
            v = getattr(self.local, "cut_rec", None) or {"op": op, "boot": self.boot_no, "t_wall": time.time(), "args": args}
            self.local.cut_rec = None
            v["answer"] = rep
            self.fx_records.append(v)
            return
        if op == "flash.dump":
            # the call and its outcome, never the data: address, len asked, ok, length given or the error
            h = (rep.get("value") or {}).get("hex") if rep.get("ok") else None
            a = {"ok": bool(rep.get("ok"))}
            if h is not None:
                a["len"] = len(h) // 2
            else:
                a["error"] = rep.get("error")
            self.fx_records.append({"op": op, "boot": self.boot_no, "t_wall": time.time(),
                                    "args": {"address": args.get("address"), "len": args.get("len")}, "answer": a})
            return
        if op == "sock.log" and args.get("action") in ("read", "stop"):
            self.fx_records.append({"op": op, "boot": self.boot_no, "t_wall": time.time(), "args": args, "answer": rep})
            return
        if op in ("flash.ecc", "flash.fill", "log.corrupt", "cpu.fault", "ram.cut", "pa_dac.fail", "ip.conflict", "macraw.fail",
                  "rx.overrun", "rx.late", "rf_off.fail", "cpu.stall"):
            v = {"op": op, "boot": self.boot_no, "t_wall": time.time(), "args": args, "answer": rep}
            if op == "flash.fill":
                v["after"] = self.fill_after         # number of flash.log entries before it
            self.fx_records.append(v)

    def _sock_count(self, agent):
        r = agent.ask("socklog 1000000000", timeout=30, internal=True) if agent else None
        return json.loads(r[3:]).get("count", 0) if r and r.startswith("ok ") else 0

    def sock_pull(self, boot=None):
        """Append the CH394's new OPEN/CLOSE entries (sock.log); called on reads and by
        the runner before a power cycle (sock.log reads across the reset)."""
        agent = self.agent_getter()
        if not getattr(self, "sock_on", False) or not agent:
            return
        for _ in range(100):
            r = agent.ask("socklog %d" % self.sock_next, timeout=30, internal=True)
            if not r or not r.startswith("ok "):
                return
            v = json.loads(r[3:])
            for e in v.get("entries", []):
                if not agent.before_cut(e):
                    continue
                e["boot"] = self.boot_no
                self.sock_entries.append(e)
            if v.get("next", 0) <= self.sock_next:
                return
            self.sock_next = v["next"]

    def eth_pull(self):
        """Append the chip's new MACRAW frame entries (eth.log) with their boot; called on reads and
        by the runner before a power cycle (eth.log reads across power cycles, as sock.log)."""
        agent = self.agent_getter()
        if not self.eth_on or not agent:
            return
        for _ in range(200):
            r = agent.ask("ethlog runner %d" % self.eth_next, timeout=30, internal=True)
            if not r or not r.startswith("ok "):
                return
            v = json.loads(r[3:])
            if v.get("dropped", 0) > self.eth_run_dropped:     # the chip's own log full (200000)
                self.eth_dropped += v["dropped"] - self.eth_run_dropped
                self.eth_run_dropped = v["dropped"]
            for e in v.get("entries", []):
                if not agent.before_cut(e):
                    continue
                if len(self.eth_entries) >= ETH_LOG_CAP:
                    self.eth_dropped += 1
                    continue
                e["boot"] = self.boot_no
                self.eth_entries.append(e)
            if v.get("next", 0) <= self.eth_next:
                return
            self.eth_next = v["next"]

    def flash_pull(self):
        """Append the flash layer's new flash.log entries; also before a power cycle. A torn
        word of a cut is kept as a double ECC error for the boots after it."""
        agent = self.agent_getter()
        if not agent:
            return
        # an erase still running is re-read until it has its result
        if getattr(self, "fl_open", None) is not None:
            c_idx, local = self.fl_open
            del self.fl_entries[local:]
            self.fl_next = c_idx
            self.fl_open = None
        for _ in range(100):
            r = agent.ask("ft log %d" % self.fl_next, timeout=30, internal=True)
            if not r or not r.startswith("ok "):
                return
            v = json.loads(r[3:])
            for i, e in enumerate(v.get("entries", [])):
                e["boot"] = self.boot_no
                if e.get("result") == "running" and self.fl_open is None:
                    self.fl_open = (v["from"] + i, len(self.fl_entries))
                self.fl_entries.append(e)
                if e.get("result") == "cut" and e.get("torn"):
                    self.ecc[int(e["torn"], 16)] = "double"
            if v.get("next", 0) <= self.fl_next:
                return
            self.fl_next = v["next"]

    def ecc_span_pull(self):
        """Add this boot's spans without ECC watchpoints (a power cycle starts a new count)."""
        agent = self.agent_getter()
        r = agent.ask("ft info", timeout=10, internal=True) if agent else None
        try:
            v = json.loads(r[5:]) if r and r.startswith("info ") else {}
        except ValueError:
            v = {}
        n, tot, mx = v.get("EccSpans", 0), v.get("EccSpanInstr", 0), v.get("EccSpanInstrMax", 0)
        last = getattr(self, "_span_last", (0, 0, 0)) if getattr(self, "_span_boot", None) == self.boot_no else (0, 0, 0)
        if v.get("FreezeUs", -1) >= 0:
            self.freeze_us.append(v["FreezeUs"])
        s = self.ecc_spans
        s["spans"] += n - last[0]
        s["instructions"] += tot - last[1]
        s["max_instructions"] = max(s["max_instructions"], mx)
        self._span_last, self._span_boot = (n, tot, mx), self.boot_no

    def cut_outcome(self, cut, why=None):
        """The outcome of the power.cut in force for this boot: fired (the boot ended by a cut) and
        the flash.log entry it ended, or not fired (why). Called before a power cycle and at the
        test's end."""
        rec, self.cut_rec = self.cut_rec, None
        if rec is None:
            return
        if cut:
            rec["fired"] = True
            rec["fired_boot"] = self.boot_no
            hit = [e for e in self.fl_entries if e.get("boot") == self.boot_no and e.get("result") == "cut"]
            if hit:
                e = hit[-1]
                rec["fired_entry"] = {k: e[k] for k in ("op", "address", "t_us", "fraction_done", "words", "torn",
                                                      "same_data", "unidentified", "overwrite") if k in e}
            else:
                agent = self.agent_getter()
                rec["fired_entry"] = {"at_us": getattr(agent, "cut_us", None)}
        else:
            rec["fired"] = False
            rec["outcome"] = why or "not fired: boot %d ended by a power cycle" % self.boot_no

    def cut_finish(self):
        """At the test's end: a cut still armed did not fire; an at_power_on one never got a power-on."""
        self.cut_outcome(False, "not fired by the end of the test (boot %d)" % self.boot_no)
        rec, self.cut_next_rec = self.cut_next_rec, None
        if rec is not None:
            rec["fired"] = False
            rec["outcome"] = "not armed: no power-on after it before the end of the test"

    def before_power_cycle(self, cut=False):
        self.flash_pull()
        self.cut_outcome(cut)
        agent = self.agent_getter()
        self.ecc_span_pull()
        r = agent.ask("ft ecclist", timeout=10, internal=True) if agent else None
        if r is not None and r.startswith("ok"):      # what the flash holds now (an erase clears marks)
            torn = {int(e["torn"], 16): "double" for e in self.fl_entries
                    if e.get("boot") == self.boot_no and e.get("result") == "cut" and e.get("torn")}
            self.ecc = {int(x.split("=")[0], 16): x.split("=")[1] for x in r[2:].strip().split(",") if x}
            self.ecc.update(torn)
            for e in self.fl_entries:                 # a cut erase: the first fraction is erased
                if e.get("boot") == self.boot_no and e.get("op") == "erase" and e.get("result") == "cut":
                    lo = int(e["address"], 16)
                    hi = lo + (int(e["len"] * e.get("fraction_done", 0)) & ~31)
                    self.ecc = {a: t for a, t in self.ecc.items() if not lo <= a < hi}
        r = agent.ask("ch394silent ?", timeout=10, internal=True) if agent else None
        self.silent_left = int(r.split()[1]) if r and r.startswith("ok ") else 0

    def boot_lines(self):
        """Monitor lines for a new emulator (power cycle): what the flash and the fixtures keep."""
        out = []
        if self.erase_us is not None:
            out.append("sysbus.flashtiming SetEraseUs %d" % self.erase_us)
        for a, t in sorted(self.ecc.items()):
            # a double mark keeps its bus_fault over a power cycle (2026-12-01: "double+bus_fault" was taken for
            # single here, so a bus_fault mark came back as a single error without its bus fault)
            dbl, bus = t.split("+")[0] == "double", "+bus_fault" in t
            out.append('sysbus.flashtiming AddEccText "0x%08X" %s %s' % (a, "true" if dbl else "false", "true" if bus else "false"))
        rec, self.cut_next_rec = self.cut_next_rec, None
        if rec is not None:                       # power.cut at_power_on: armed from this power-on, used once
            a = rec["args"]
            out.append("sysbus.flashtiming NotifyCut true")
            if "during_erase" in a:
                out.append("sysbus.flashtiming CutDuringErase %s" % repr(float(a["during_erase"])))
            else:
                out.append("sysbus.flashtiming CutAfterWords %d" % a["after_flash_words"])
            rec["armed_boot"] = self.boot_no + 1
            self.cut_rec = rec
        if self.supply_sim:                   # every power-on (power.cycle, the start after power.cut) until null
            out.append('sysbus.pwr SetSupplySim "%s"' % self.supply_sim)
            self.supply_boots.append((time.time(), self.boot_no + 1, self.supply_sim))
        if self.macraw_fail:
            out.append("sysbus.spi6.ch394 MacrawFail true")
        if getattr(self, "rx_counter", False):  # rx.signal counter: on again from this power-on, n from 0
            out.append("sysbus.gpioPortE SetRxCounter true")
        if self.ch394_mac is not None:        # the chip's own MAC at this power-on
            out.append('sysbus.spi6.ch394 SetFactoryMac "%s" true' % self.ch394_mac)
        if getattr(self, "sock_on", False) and getattr(self, "sock_writes", False):   # sock.log writes over the cycle
            out.append("sysbus.spi6.ch394 SockWrites true")
        if getattr(self, "hold_next", None) is not None:   # ch394.silent until_us at_power_on: this power-on only
            out.append("sysbus.spi6.ch394 SilentUntilUs %d" % self.hold_next)
            self.hold_next = None
        if self.silent_left > 0:
            out.append("sysbus.spi6.ch394 SilentNow true")
            out.append("sysbus.spi6.ch394 SilentBoots %d" % (self.silent_left - 1))
            self.silent_left = 0
        return out

    def sock_new_boot(self, boot):
        self.fl_next = 0
        self.fl_open = None
        self.boot_no = boot
        self.sock_next = 0                    # the new emulator's log starts empty
        self.eth_next = 0                     # so does its frame log
        self.eth_run_dropped = 0
        self.con_next = 0

    def console_pull(self):
        """Append the agent's new console lines (console.log); also before a power cycle."""
        agent = self.agent_getter()
        if not agent:
            return
        for _ in range(100):
            r = agent.ask("consolelog %d" % self.con_next, timeout=30, internal=True)
            if not r or not r.startswith("ok "):
                return
            v = json.loads(r[3:])
            for e in v.get("entries", []):
                if not agent.before_cut(e):
                    continue
                e["boot"] = self.boot_no
                self.con_entries.append(e)
            if v.get("next", 0) <= self.con_next:
                return
            self.con_next = v["next"]

    def _cpu_fault_ext(self, agent, args):
        """cpu.fault next_boot and on_write (2026-12-08, tb and fw-m4 for T-A3-62): {next_boot: true, in_us, mode?,
        exception?, within_us?, faultmask?} waits for the next MCU reset's boot event and counts in_us from it;
        {on_write: {address, size?: 8, count?: 1, when?: "after"|"before"}, next_boot?: true} faults at the count-th
        image write to [address, address + size). Both are kept over MCU resets until the fault is taken."""
        nb = args.get("next_boot", False)
        if "next_boot" in args and nb is not True:
            return {"ok": False, "error": "next_boot must be true"}
        if "at_us" in args and nb:
            return {"ok": False, "error": "next_boot takes in_us (from that boot) or on_write, not at_us"}
        ow = args.get("on_write")
        if ow is not None:
            if not isinstance(ow, dict) or set(ow) - {"address", "size", "count", "when"}:
                return {"ok": False, "error": "on_write: {address, size?, count?, when?}"}
            if set(args) - {"on_write", "next_boot", "mode"} or args.get("mode", "any") != "any":
                return {"ok": False, "error": "on_write takes only next_boot beside it (no at_us, in_us, exception, "
                                              "within_us or faultmask; mode any)"}
            a = ow.get("address")
            try:
                a = int(a, 0) if isinstance(a, str) else a
            except ValueError:
                a = None
            size, count, when = ow.get("size", 8), ow.get("count", 1), ow.get("when", "after")
            if not isinstance(a, int) or isinstance(a, bool) or not 0x20000000 <= a <= 0x3FFFFFFF:
                return {"ok": False, "error": "on_write.address: a RAM address (integer or hex string)"}
            if not isinstance(size, int) or isinstance(size, bool) or not 1 <= size <= 8 or a + size - 1 > 0x3FFFFFFF:
                return {"ok": False, "error": "on_write.size must be 1 to 8"}
            if not isinstance(count, int) or isinstance(count, bool) or count < 1:
                return {"ok": False, "error": "on_write.count must be a positive integer"}
            if when not in ("before", "after"):
                return {"ok": False, "error": "on_write.when must be before or after"}
            r = agent.ask("fault armw 0x%08X %d %d %s %d" % (a, size, count, when, 1 if nb else 0)) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"on_write": {"address": "0x%08X" % a, "size": size, "count": count, "when": when},
                                          "next_boot": bool(nb), "mode": "any", "armed_at_us": int(r.split()[1]),
                                          "stub": "0x0FFF0000"}}
        if "in_us" not in args or set(args) - {"next_boot", "in_us", "mode", "exception", "within_us", "faultmask"}:
            return {"ok": False, "error": "next_boot takes in_us (from that boot) or on_write"}
        mode, exc, within, t = args.get("mode", "any"), args.get("exception"), args.get("within_us", 1000000), args["in_us"]
        if mode not in ("any", "thread", "handler"):
            return {"ok": False, "error": "mode must be any, thread or handler"}
        if exc is not None and (mode != "handler" or not isinstance(exc, int) or not 2 <= exc <= 178):
            return {"ok": False, "error": "exception: an exception number 2 to 178, only with mode handler"}
        if not isinstance(within, int) or not 0 <= within <= 60000000:
            return {"ok": False, "error": "within_us must be an integer 0 to 60000000"}
        fm = args.get("faultmask")
        if "faultmask" in args and (fm != 1 or isinstance(fm, bool) or mode != "handler"):
            return {"ok": False, "error": "faultmask: only 1, only with mode handler"}
        if not isinstance(t, int) or isinstance(t, bool) or t < 0:
            return {"ok": False, "error": "at_us and in_us are non-negative integers"}
        r = agent.ask("fault armn %d %s %d %d%s" % (t, mode, -1 if exc is None else exc, within,
                                                    " faultmask1" if fm == 1 else "")) if agent else None
        if not r or not r.startswith("ok "):
            return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
        v = {"next_boot": True, "in_us": t, "mode": mode, "exception": exc, "within_us": within,
             "armed_at_us": int(r.split()[1]), "stub": "0x0FFF0000"}
        if fm == 1:
            v["faultmask"] = 1
        return {"ok": True, "value": v}

    def _cpu_stall_duty(self, agent, args):
        """cpu.stall's duty form (2026-12-28, the coordinator's go for gate's item 8): {mode: "handler", exception: N,
        duty_us: D, period_us: P, at_us | in_us | on_hp (+ delay_us), for_us? | release_at_us?}. In each period P from S
        the handler's first entry is held D us, then runs on. Ends at for_us after S, release_at_us, {release: true} or
        an MCU reset. The record is {read: true}'s "duty"."""
        known = {"mode", "exception", "duty_us", "period_us", "at_us", "in_us", "on_hp", "delay_us", "for_us", "release_at_us"}
        extra = sorted(set(args) - known)
        if extra:
            return {"ok": False, "error": "unknown argument with duty_us: %s (within_us, release_on and release_after_us are "
                                          "the one-shot form's)" % extra[0]}

        def is_int(v):
            return isinstance(v, int) and not isinstance(v, bool)
        if "duty_us" not in args or "period_us" not in args:
            return {"ok": False, "error": "the duty form needs both duty_us and period_us"}
        if args.get("mode") != "handler":
            return {"ok": False, "error": "the duty form needs mode \"handler\" with an exception"}
        exc = args.get("exception")
        if not is_int(exc) or not 2 <= exc <= 178:
            return {"ok": False, "error": "exception: an exception number 2 to 178, needed with mode handler"}
        p, d = args["period_us"], args["duty_us"]
        if not is_int(p) or not 100 <= p <= 1000000:
            return {"ok": False, "error": "period_us must be an integer 100 to 1000000"}
        if not is_int(d) or not 1 <= d < p:
            return {"ok": False, "error": "duty_us must be an integer 1 to period_us - 1"}
        trig = [k for k in ("at_us", "in_us", "on_hp") if k in args]
        if len(trig) != 1:
            return {"ok": False, "error": "give one of at_us (emulated us since boot), in_us (from now) or on_hp (the n-th "
                                          "1027 datagram the image reads)"}
        if "delay_us" in args and trig[0] != "on_hp":
            return {"ok": False, "error": "delay_us: only with on_hp"}
        if "delay_us" in args and not (is_int(args["delay_us"]) and 0 <= args["delay_us"] <= 9999):
            return {"ok": False, "error": "delay_us must be an integer 0 to 9999"}
        if "on_hp" in args and (not is_int(args["on_hp"]) or args["on_hp"] < 1):
            return {"ok": False, "error": "on_hp must be an integer 1 or more"}
        rel = [k for k in ("release_at_us", "for_us") if k in args]
        if len(rel) > 1:
            return {"ok": False, "error": "give at most one of release_at_us or for_us"}
        for k in ("release_at_us", "for_us", "at_us", "in_us"):
            if k in args and not (is_int(args[k]) and 0 <= args[k] <= 1 << 62):
                return {"ok": False, "error": "%s must be a non-negative integer" % k}
        if not agent:
            return {"ok": False, "error": "emulator not ready"}
        if trig[0] == "on_hp":
            tw = "hp:%d:%d" % (args["on_hp"], args.get("delay_us", 0))
        else:
            t = args[trig[0]]
            if trig[0] == "in_us":
                r = agent.ask("time")
                if not r or not r.startswith("time "):
                    return {"ok": False, "error": "emulator not ready"}
                t += int(r.split()[1])
            tw = "at:%d" % t
        rw = "rat:%d" % args["release_at_us"] if "release_at_us" in args else "for:%d" % args["for_us"] if "for_us" in args else "none"
        r = agent.ask("stall duty %d %d %d %s %s" % (exc, d, p, tw, rw))
        if not r or not r.startswith("ok "):
            return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
        v = {"state": "armed", "form": "duty", "mode": "handler", "exception": exc, "duty_us": d, "period_us": p, "stub": "0x0FFF0C00"}
        if trig[0] == "on_hp":
            v.update({"on_hp": args["on_hp"], "delay_us": args.get("delay_us", 0), "armed_at_us": int(r.split()[1])})
        else:
            v["at_us"] = int(r.split()[1])
        for k in rel:
            v[k] = args[k]
        return {"ok": True, "value": v}

    def handle(self, op, args):
        agent = self.agent_getter()
        if op == "hw.observe":
            r = agent.ask("observe") if agent else None
            if not r or not r.startswith("obs "):
                return {"ok": False, "error": "emulator not ready"}
            return {"ok": True, "value": json.loads(r[4:])}
        if op == "hw.trace":
            action = args.get("action")
            if action == "start":
                if not agent:
                    return {"ok": False, "error": "emulator not ready"}
                path = agent.new_trace()
                self.trace_pins = list(args.get("pins", []))
                r = agent.ask(("trace start " + " ".join(self.trace_pins)).strip())
                if not r or not (r == "ok" or r.startswith("ok ")):
                    return {"ok": False, "error": r or "emulator not ready"}
                # "ok <t_us>": the emulated time the trace started; replayed boot
                # events lie before it, live events at or after it
                v = {"file": path}
                if r.startswith("ok "):
                    v["t_us"] = int(r.split()[1])
                return {"ok": True, "value": v}
            if action == "stop":
                r = agent.ask("trace stop") if agent else None
                if not r or not r.startswith("ok"):
                    return {"ok": False, "error": r or "emulator not ready"}
                time.sleep(0.2)
                path = agent.trace.name if agent.trace is not None else None
                agent.end_trace()
                n = sum(1 for _ in open(path)) if path else 0
                w = r.split()
                return {"ok": True, "value": {"events": n, "dropped": int(w[2]) if len(w) > 2 else 0, "file": path}}
            return {"ok": False, "error": "hw.trace needs action start|stop"}
        if op == "hw.input":
            pin, level = args.get("pin"), args.get("level")
            if level not in (0, 1):
                return {"ok": False, "error": "level must be 0 or 1"}
            r = agent.ask("input %s %d" % (pin, level)) if agent else None
            return {"ok": True} if r == "ok" else {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
        if op == "model.timebase":
            # the runner's own self-checks (the in-process reset study, 2026-12-02): the time base of every model with a
            # power-on copy and the agent ("now": their clocks read 0 from here; 0: back to the machine's time)
            v = args.get("us")
            if v != "now" and not (isinstance(v, (int, float)) and not isinstance(v, bool) and v >= 0):
                return {"ok": False, "error": "us must be \"now\" or a number >= 0"}
            r = agent.ask("timebase " + (v if v == "now" else repr(float(v))), timeout=30) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"base_us": int(r.split()[1])}}
        if op == "model.poweron":
            # the runner's own self-checks (the in-process reset study, 2026-12-02): the core halted, then one model's
            # power-on reset (the agent's poweron: its cleanup, every field back to its value as built); the answer
            # says whether model.state is then the same as before the machine first started. The machine stays halted
            name = args.get("peripheral")
            if not isinstance(name, str) or not re.fullmatch(r"sysbus(\.[A-Za-z0-9_]+)*", name):
                return {"ok": False, "error": "peripheral must be a peripheral name such as sysbus.flashtiming"}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            agent.ask("halt", timeout=30)
            r = agent.ask("poweron " + name, timeout=30)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"same": r == "ok same", "differs": r[len("ok differs "):].split() if r.startswith("ok differs") else []}}
        if op == "model.state":
            # the runner's own self-checks (the in-process reset study, 2026-12-02): a model's whole internal state by
            # reflection (the agent's modelstate), to compare a power-on reset with a real restart
            name = args.get("peripheral")
            if not isinstance(name, str) or not re.fullmatch(r"sysbus(\.[A-Za-z0-9_]+)*", name):
                return {"ok": False, "error": "peripheral must be a peripheral name such as sysbus.flashtiming"}
            r = agent.ask("modelstate " + name, timeout=30) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            fields = dict(x.split("=", 1) for x in r[3:].split(";") if "=" in x)
            return {"ok": True, "value": {"fields": fields}}
        if op == "ctrl.set":
            st = args.get("state")
            if st not in ("present", "absent", "silent") or set(args) - {"state"}:
                return {"ok": False, "error": "state must be present|absent|silent"}
            self.ctrl_state = st   # all three: no Control unit emulated, no bytes on the Main's interlink RX
            return {"ok": True}
        if op.startswith("dhcp."):
            br = self.bridge_getter() if self.bridge_getter else None
            if br is None:
                return {"ok": False, "error": "no network bridge"}
            d = br.dhcp
            try:
                if op == "dhcp.start":
                    d.configure(args); d.running = True
                elif op == "dhcp.stop":
                    d.running = False
                elif op == "dhcp.offer":
                    d.configure(args); d.running = True
                elif op == "dhcp.nak":
                    d.nak_next = int(args.get("count", 1))
                elif op == "dhcp.expire":
                    d.binding = None             # the server forgets the lease: a renewal gets NAK
                elif op == "dhcp.log":
                    return {"ok": True, "value": {"messages": list(d.log)}}
                else:
                    return {"ok": False, "error": "fixture not offered: %s" % op}
            except (ValueError, OSError) as e:
                return {"ok": False, "error": "bad arguments: %s" % e}
            return {"ok": True, "value": {"running": d.running, "server": d.server, "address": d.address,
                                          "lease_s": d.lease_s, "nak_next": d.nak_next, "binding": d.binding}}
        if op == "net.endpoint":
            br = self.bridge_getter() if self.bridge_getter else None
            sn = getattr(self, "stub_needs", None)
            offered = [f for f in self.OFFERED if f not in ("cpu.fault", "cpu.stall")
                       or (f in sn if sn is not None else (f == "cpu.fault" and getattr(self, "fault_stub", True)))]
            if SYNCED_TIME:
                offered = [f for f in offered if f != "cpu.timebase"]
            return {"ok": True, "value": dict(br.endpoint(self.port, offered), **self.endpoint_extra)} if br else {"ok": False, "error": "no bridge"}
        if op == "link.set":
            sp = args.get("speed")
            if sp not in (0, 10, 100):
                return {"ok": False, "error": "speed must be 0, 10 or 100"}
            r = agent.ask("link %d" % sp) if agent else None
            return {"ok": True} if r == "ok" else {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
        if op == "console.log":
            action = args.get("action")
            if action not in ("start", "read", "stop"):
                return {"ok": False, "error": "action must be start|read|stop"}
            self.console_pull()
            if action == "start":
                self.con_origin = len(self.con_entries)
                self.con_on = True
                return {"ok": True, "value": {"t_us": agent.now_us() if agent else None}}
            ents = self.con_entries[self.con_origin:]
            frm = max(0, int(args.get("from", 0)))
            page = ents[frm:frm + 5000]
            if action == "stop":
                self.con_on = False
            return {"ok": True, "value": {"t_us": agent.now_us() if agent else None, "count": len(ents), "dropped": 0,
                                          "from": frm, "next": frm + len(page), "entries": page}}
        if op == "gpio.force" and args.get("at_power_on"):
            if args.get("target", "idr") != "idr":
                return {"ok": False, "error": "bad arguments: at_power_on only for target idr"}
            lv = args.get("level")
            pin = str(args.get("pin"))
            self.boot_forces = [f for f in self.boot_forces if f[0] != pin]
            if lv is not None:
                self.boot_forces.append((pin, int(lv)))
            return {"ok": True, "value": {"pin": pin, "target": "idr", "level": lv, "at_power_on": True}}
        if op == "gpio.force":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            target = args.get("target", "idr")
            if target == "moder":
                val = args.get("mode")
                val = "null" if val is None else str(val)
                if val not in ("input", "output", "af", "analog", "null"):
                    return {"ok": False, "error": "bad arguments: mode input|output|af|analog|null"}
            else:
                lv = args.get("level")
                val = "null" if lv is None else str(int(lv))
            dur = args.get("duration_us")
            r = agent.ask("force %s %s %s %d %s" % (args.get("pin"), target, val, int(args.get("from_us", 0) or 0),
                                                   "-" if dur is None else int(dur)), timeout=40)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            v = {"pin": args.get("pin"), "target": target, "t_us": int(r.split()[1])}
            v["mode" if target == "moder" else "level"] = args.get("mode" if target == "moder" else "level")
            return {"ok": True, "value": v}
        if op == "dac.force":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            ch = int(args.get("channel", 0))
            if ch not in (2, 7, 8):
                return {"ok": False, "error": "bad arguments: channel 2|7|8"}
            val = args.get("value")
            # the DAC is 10-bit (his/85, BU2506FV type): a value outside 0..1023 is refused (2026-12-06; before, its low
            # 10 bits were taken, so 0x800 wrote 0); hold: true keeps the word against the image's later latches
            if val is not None and (isinstance(val, bool) or not isinstance(val, int) or not 0 <= val <= 1023):
                return {"ok": False, "error": "bad arguments: value 0..1023 (10-bit DAC) or null"}
            hold = args.get("hold", False)
            if not isinstance(hold, bool) or (hold and val is None):
                return {"ok": False, "error": "bad arguments: hold true or false, with a value"}
            r = agent.ask("dacforce %d %d %d%s" % (ch, -1 if val is None else int(val), int(args.get("from_us", 0) or 0),
                                                   " hold" if hold else ""), timeout=40)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": dict({"channel": ch, "value": val, "t_us": int(r.split()[1])}, **({"hold": True} if hold else {}))}
        if op == "insn.count":
            if "insn.count" not in self.OFFERED:
                return {"ok": False, "error": "fixture not offered: insn.count"}
            if args:
                return {"ok": False, "error": "insn.count takes no arguments"}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            r = agent.ask("insn")
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            w = r.split()
            return {"ok": True, "value": {"t_us": int(w[1]), "instructions": int(w[2])}}
        if op == "sensor.raw":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if "clear" in args:
                if args["clear"] is not True or len(args) != 1:
                    return {"ok": False, "error": "clear must be true and alone"}
                r = agent.ask("adcraw all -1")
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": {}}
            sig, val = args.get("signal"), args.get("value")
            if sig not in SENSOR_RAW_INPUTS:
                return {"ok": False, "error": "unknown signal %r: one of %s" % (sig, ", ".join(SENSOR_RAW_INPUTS))}
            if isinstance(val, bool) or not isinstance(val, int) or val < 0:
                return {"ok": False, "error": "value must be an integer >= 0 (the raw conversion result)"}
            if set(args) - {"signal", "value"}:
                return {"ok": False, "error": "unknown arguments %s" % sorted(set(args) - {"signal", "value"})}
            r = agent.ask("adcraw %d %d" % (SENSOR_RAW_INPUTS[sig], val))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "sensor.set":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            name = args.get("name")
            if name not in SENSOR_SET_NAMES:
                return {"ok": False, "error": "unknown name %r: one of %s" % (name, ", ".join(SENSOR_SET_NAMES))}
            ch = SENSOR_SET_NAMES[name]
            if "clear" in args:
                if args["clear"] is not True or set(args) != {"name", "clear"}:
                    return {"ok": False, "error": "clear must be true, with the name only"}
                r = agent.ask("adcraw %d -1" % ch)
            elif "raw" not in args:
                return {"ok": False, "error": "not in HIS: %s (no conversion constants; give raw)" % name}
            else:
                raw, wk = args.get("raw"), args.get("while_keyed", False)
                fd = args.get("follow_drive", True)
                if isinstance(raw, bool) or not isinstance(raw, int) or raw < 0:
                    return {"ok": False, "error": "raw must be an integer >= 0 (the conversion result)"}
                if not isinstance(wk, bool) or set(args) - {"name", "raw", "while_keyed", "follow_drive"}:
                    return {"ok": False, "error": "arguments: name, raw, while_keyed (true or false), follow_drive (true or false)"}
                if not isinstance(fd, bool):
                    return {"ok": False, "error": "follow_drive must be true or false"}
                if not fd and not wk:
                    return {"ok": False, "error": "follow_drive false needs while_keyed true"}
                r = agent.ask("adcraw %d %d%s" % (ch, raw, "" if not wk else " keyed" if fd else " keyedhold"))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "store.map":
            # {} -> {file, sha256, text}: the store map fw lists in the image folder's SHA256SUMS (a file named
            # *store-map*.txt), checked against its sum, as fw wrote it; the emulator does not interpret it
            if args:
                return {"ok": False, "error": "store.map takes no arguments"}
            d = self.image_dir
            sums = os.path.join(d, "SHA256SUMS") if d else None
            ent = []
            if sums and os.path.isfile(sums):
                for line in open(sums):
                    f = line.split()
                    if len(f) == 2 and re.search(r"store-map[^/]*\.txt$", os.path.basename(f[1])):
                        ent.append((f[0], os.path.basename(f[1])))
            if not ent:
                return {"ok": False, "error": "no store map in the image folder", "carried_out": False}
            want, name = ent[0]
            fp = os.path.join(d, name)
            if not os.path.isfile(fp):
                return {"ok": False, "error": "the store map %s listed in SHA256SUMS is missing" % name, "carried_out": False}
            import hashlib
            raw = open(fp, "rb").read()
            got = hashlib.sha256(raw).hexdigest()
            if got != want.lower():
                return {"ok": False, "error": "the store map %s does not match its SHA256SUMS entry" % name, "carried_out": False}
            return {"ok": True, "value": {"file": name, "sha256": got, "text": raw.decode("utf-8", errors="replace")}}
        if op == "supply.sim":
            res = args.get("result", "missing")
            if set(args) != {"result"} or res not in ("mismatch", "timeout", None):
                return {"ok": False, "error": 'result must be "mismatch", "timeout" or null, and alone'}
            self.supply_sim = res
            return {"ok": True, "value": {}}
        if op == "fpga.frame":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if args:
                return {"ok": False, "error": "fpga.frame takes no arguments"}
            r = agent.ask("fpga frame")
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            _, n, hx = r.split(" ", 2)
            return {"ok": True, "value": {"frame": None if hx.strip() == "-" else hx.strip().lower(), "writes": int(n)}}
        if op == "rx.signal":
            # {kind: "counter"}: DDC0 sample n carries I = n mod 2^24, Q = 2^24 - 1 - I, n counted at 384 kS/s (+8 per
            # DRDY edge); {kind: "off"}: the tone again (tb's shape, 2026-12-08, T-B11-17)
            k = args.get("kind")
            if k not in ("counter", "off") or len(args) != 1:
                return {"ok": False, "error": "kind must be counter or off, and alone"}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            r = agent.ask("fpga signal %s" % k)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            self.rx_counter = k == "counter"
            return {"ok": True, "value": {"kind": k, "state": "on" if k == "counter" else "off", "n_next_block": int(r.split()[1])}}
        if op == "fpga.rx":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if "clear" in args:
                if args["clear"] is not True or len(args) != 1:
                    return {"ok": False, "error": "clear must be true and alone"}
                r = agent.ask("fpga rxdefault")
            else:
                hz, lv = args.get("tone_hz"), args.get("level")
                num = lambda x: isinstance(x, (int, float)) and not isinstance(x, bool)
                if not num(hz) or not num(lv) or hz < 0 or not 0 <= lv <= 1:
                    return {"ok": False, "error": "tone_hz (a number >= 0) and level (0 to 1 of full scale) needed"}
                if set(args) - {"tone_hz", "level"}:
                    return {"ok": False, "error": "unknown arguments %s" % sorted(set(args) - {"tone_hz", "level"})}
                r = agent.ask("fpga rx %r %r" % (float(hz), float(lv)))
            if r != "ok":
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "time.advance":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            r0 = agent.ask("advance_on", timeout=30)
            if not r0 or not r0.startswith("ok "):
                return {"ok": False, "error": (r0 or "emulator not ready").replace("err ", "", 1)}
            target = int(r0.split()[1]) + int(args.get("us", 0))
            now = 0
            t_end = time.time() + 3600
            try:
                while time.time() < t_end:
                    now = agent.now_us() or 0
                    if now >= target:
                        break
                    time.sleep(0.05)
            finally:
                agent.ask("advance_off", timeout=30)
            if now < target:
                return {"ok": False, "error": "advance timed out at %d us" % now}
            return {"ok": True, "value": {"t_us": now}}
        if op == "sock.log":
            action = args.get("action")
            if action not in ("start", "read", "stop"):
                return {"ok": False, "error": "action must be start|read|stop"}
            wr = args.get("writes", False)
            if not isinstance(wr, bool) or (wr and action != "start") or set(args) - {"action", "from", "writes"}:
                return {"ok": False, "error": "writes must be true or false, with start"}
            if action == "start":
                if not agent:
                    return {"ok": False, "error": "emulator not ready"}
                # writes (2026-12-06, B2.3-l and B2.3-m): every image write to Sn_MR, Sn_PORT and the buffer sizes
                # as a WRITE entry; kept over power cycles (boot_lines) until a stop or a start without it
                r = agent.ask("sockwrites %d" % (1 if wr else 0))
                if wr and (not r or not r.startswith("ok ")):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                self.sock_writes = wr
                self.sock_on = True
                self.sock_entries = []
                self.sock_next = self._sock_count(agent)     # record from now
                return {"ok": True, "value": {"t_us": agent.now_us()}}
            if not getattr(self, "sock_on", False) and action == "read":
                return {"ok": False, "error": "sock.log not started"}
            self.sock_pull()
            if action == "stop":
                self.sock_on = False
                if getattr(self, "sock_writes", False) and agent:
                    agent.ask("sockwrites 0")
                self.sock_writes = False
            ents = getattr(self, "sock_entries", [])
            frm = max(0, int(args.get("from", 0)))
            page = ents[frm:frm + 5000]
            return {"ok": True, "value": {"t_us": agent.now_us() if agent else None, "count": len(ents), "dropped": 0,
                                          "from": frm, "next": frm + len(page), "entries": page}}
        if op == "bus.load":
            # bus.load (2026-12-15): the network chip's bus busy share over a window of radio time (SPI6 timing only)
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if set(args) - {"action"} or args.get("action") not in ("start", "read"):
                return {"ok": False, "error": "action must be start|read, no other argument"}
            r = agent.ask("busload %s" % args["action"], timeout=30)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": json.loads(r[3:])}
        if op == "duc.fifo":
            # duc.fifo (2026-12-19, the coordinator for tb's T-B10-58, spec 0145 (c)): the FPGA model's DUC FIFO, read-only
            # for the image. {action: start, rate_ksps (default 192)} starts it empty from now; {action: read} -> the
            # state; {action: log, from (default 0)} -> its change log in radio time (drain_start, drain_stop, underflow,
            # resume, a level entry at most every 1 ms of radio time while samples arrive); {action: stop} -> the
            # last state. Model assumptions (depth, drain from the key latch at rate_ksps, empty = underflow, hold,
            # resume): FIXTURES.md.
            act = args.get("action")
            if act not in ("start", "read", "log", "stop"):
                return {"ok": False, "error": "action must be start, read, log or stop"}
            allowed = {"start": {"action", "rate_ksps"}, "read": {"action"}, "log": {"action", "from"}, "stop": {"action"}}[act]
            if not set(args) <= allowed:
                return {"ok": False, "error": "unknown arguments %s for %s" % (sorted(set(args) - allowed), act)}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if act == "start":
                rate = args.get("rate_ksps", 192)
                if isinstance(rate, bool) or not isinstance(rate, (int, float)) or not 0 < rate <= 10000:
                    return {"ok": False, "error": "rate_ksps must be a number above 0 and at most 10000"}
                r = agent.ask("ducfifo start %s" % repr(float(rate)), timeout=40)
            elif act == "log":
                fr = args.get("from", 0)
                if isinstance(fr, bool) or not isinstance(fr, int) or fr < 0:
                    return {"ok": False, "error": "from must be an integer 0 or more"}
                r = agent.ask("ducfifo log %d" % fr)
            else:
                r = agent.ask("ducfifo %s" % act)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": json.loads(r[3:])}
        if op == "duc.feed":
            # duc.feed (2026-12-15, tb 2b43eeea): a DUC0 feed the emulator makes on its radio clock (tb's packet layout)
            br = self.bridge_getter() if self.bridge_getter else None
            if not agent or br is None or not br.hosts:
                return {"ok": False, "error": "emulator not ready"}
            if args.get("stop") is not None:
                if args != {"stop": True}:
                    return {"ok": False, "error": "stop must be true and alone"}
                r = agent.ask("ducfeed stop", timeout=30)
            elif "pause_us" in args:
                # pause (2026-12-26, tb through the coordinator): the running feed sends nothing for N radio us
                if set(args) != {"pause_us"}:
                    return {"ok": False, "error": "pause_us must be alone"}
                try:
                    n = int(args["pause_us"])
                except (TypeError, ValueError):
                    return {"ok": False, "error": "bad arguments: pause_us an integer"}
                if not 1 <= n <= 10000000:
                    return {"ok": False, "error": "pause_us must be 1 to 10000000"}
                r = agent.ask("ducfeed pause %d" % n, timeout=40)
            elif "ahead" in args or "spacing_us" in args:
                # ahead (2026-12-26): n packets more, S radio us apart from the call, the feed going on
                if set(args) != {"ahead", "spacing_us"}:
                    return {"ok": False, "error": "ahead and spacing_us together, nothing else"}
                try:
                    n, sp = int(args["ahead"]), int(args["spacing_us"])
                except (TypeError, ValueError):
                    return {"ok": False, "error": "bad arguments: ahead and spacing_us integers"}
                if not 1 <= n <= 64 or not 0 <= sp <= 100000:
                    return {"ok": False, "error": "ahead must be 1 to 64, spacing_us 0 to 100000"}
                r = agent.ask("ducfeed ahead %d %d" % (n, sp), timeout=40)
            else:
                known = {"host", "from_port", "to_port", "rate_ksps", "amp", "tone_hz", "seq_start"}
                if set(args) - known:
                    return {"ok": False, "error": "unknown arguments %s" % sorted(set(args) - known)}
                try:
                    hi = int(args.get("host", 0))
                    h = br.hosts[hi]
                    fp = int(args["from_port"]); tp = int(args.get("to_port", 1029))
                    rate = int(args["rate_ksps"]); amp = float(args["amp"]); tone = float(args.get("tone_hz", 0))
                    seq = int(args.get("seq_start", 1))
                except (KeyError, IndexError, TypeError, ValueError) as ex:
                    return {"ok": False, "error": "bad arguments: %s" % ex}
                if rate not in (48, 96, 192, 384):
                    return {"ok": False, "error": "rate_ksps must be 48, 96, 192 or 384"}
                if not 0 <= amp <= 1 or tone < 0 or not 0 < fp < 65536 or not 0 < tp < 65536 or not 0 <= seq < 2 ** 32:
                    return {"ok": False, "error": "bad arguments: amp 0..1, tone_hz >= 0, ports 1..65535, seq_start u32"}
                r = agent.ask("ducfeed start %s %d %d %d %r %r %d" % (h["ip"], fp, tp, rate, amp, tone, seq), timeout=40)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": json.loads(r[3:])}
        if op == "net.inject":
            br = self.bridge_getter() if self.bridge_getter else None
            if not agent or br is None or not br.hosts:
                return {"ok": False, "error": "emulator not ready"}
            try:
                h = br.hosts[int(args.get("host", 0))]
                offs = [int(x) for x in args["at_us"]]
                pls = [str(x).lower() for x in args["payloads"]]
                fp, tp = int(args["from_port"]), int(args["to_port"])
            except (KeyError, ValueError, IndexError, TypeError) as e:
                return {"ok": False, "error": "bad arguments: %s" % e}
            if len(offs) != len(pls) or not offs or any(o < 0 for o in offs):
                return {"ok": False, "error": "bad arguments: at_us and payloads must match, offsets >= 0"}
            r = agent.ask("inject %s %d %d %s %s" % (h["ip"], fp, tp, ",".join(map(str, offs)), ",".join(pls)), timeout=40)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"t_us": [int(x) for x in r[3:].split(",")]}}
        if op == "time.wait":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            try:
                us = int(args["us"])
            except (KeyError, ValueError, TypeError) as e:
                return {"ok": False, "error": "bad arguments: %s" % e}
            r = agent.ask("wait %d" % us, timeout=620)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"t_us": int(r.split()[1])}}
        if op == "arp.peer":
            br = self.bridge_getter() if self.bridge_getter else None
            if br is None:
                return {"ok": False, "error": "no bridge"}
            action = args.get("action")
            if action not in ("set", "announce", "clear"):
                return {"ok": False, "error": "action must be set|announce|clear"}
            try:
                if action == "clear":
                    ip = args.get("ip")
                    if ip is None:
                        br.peers.clear()
                    else:
                        br.peers.pop(str(ipaddress.IPv4Address(ip)), None)
                    return {"ok": True, "value": {"peers": sorted(br.peers)}}
                ip = str(ipaddress.IPv4Address(args["ip"]))
                if action == "set":
                    ap, df = args.get("answer_probe", False), args.get("defend", False)
                    if not isinstance(ap, bool) or not isinstance(df, bool):
                        return {"ok": False, "error": "answer_probe and defend must be true or false"}
                    br.peers[ip] = {"mac": br.peer_mac(ip, args.get("mac")), "answer_probe": ap, "defend": df}
                    return {"ok": True, "value": {"peers": sorted(br.peers)}}
                if action == "announce":
                    n = args.get("count", 1)
                    if not isinstance(n, int) or isinstance(n, bool) or n < 1:
                        return {"ok": False, "error": "count must be an integer of 1 or more"}
                    mac = br.peers[ip]["mac"] if ip in br.peers and not args.get("mac") else br.peer_mac(ip, args.get("mac"))
                    if br.ch is None:
                        return {"ok": False, "error": "emulator not ready"}
                    br.peer_announce(ip, mac, n)
                    return {"ok": True, "value": {"t_us": agent.now_us() if agent else None, "count": n}}
            except (KeyError, ValueError, TypeError) as e:
                return {"ok": False, "error": "bad arguments: %s" % e}
            return {"ok": False, "error": "action must be set|announce|clear"}
        if op == "icmp.unreach":
            # B11.10 (2026-12-06, the format's shape): the CH394 reports an ICMP port unreachable for ip:port now (IR bit 6
            # UNREACH, UIPR, UPORTR); ip defaults to hosts[0]'s address, the bench's first host
            port, ip = args.get("port"), args.get("ip")
            br = self.bridge_getter() if self.bridge_getter else None
            if ip is None and br is not None and br.hosts:
                ip = br.hosts[0]["ip"]
            if not isinstance(port, int) or isinstance(port, bool) or not 0 <= port <= 65535 or set(args) - {"port", "ip"} \
                    or not isinstance(ip, str) or len(ip.split(".")) != 4:
                return {"ok": False, "error": "port 0..65535, ip a.b.c.d (default hosts[0])"}
            r = agent.ask("unreach %s %d" % (ip, port), timeout=30) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "ip.conflict":
            action = args.get("action")
            if action == "auto":
                on = args.get("on")
                if not isinstance(on, bool):
                    return {"ok": False, "error": "on must be true or false"}
                br = self.bridge_getter() if self.bridge_getter else None
                if br is None:
                    return {"ok": False, "error": "no bridge"}
                br.conflict_auto = on
                return {"ok": True, "value": {"auto": on}}
            if action == "raise":
                if not agent:
                    return {"ok": False, "error": "emulator not ready"}
                r = agent.ask("ipconflict", timeout=30)
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            return {"ok": False, "error": "action must be raise|auto"}
        if op == "eth.log":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            action = args.get("action")
            if action not in ("start", "read", "stop"):
                return {"ok": False, "error": "action must be start|read|stop"}
            if action == "start":
                r = agent.ask("ethlog runner 1000000000", timeout=30, internal=True)
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                v = json.loads(r[3:])
                self.eth_on, self.eth_entries, self.eth_dropped = True, [], 0
                self.eth_next, self.eth_run_dropped = v.get("count", 0), v.get("dropped", 0)   # record from now
                return {"ok": True, "value": {"t_us": v.get("t_us")}}
            self.eth_pull()
            if action == "stop":
                self.eth_on = False
            frm = max(0, int(args.get("from", 0)))
            page = self.eth_entries[frm:frm + 5000]
            return {"ok": True, "value": {"t_us": agent.now_us(), "count": len(self.eth_entries), "dropped": self.eth_dropped,
                                          "from": frm, "next": frm + len(page), "entries": page}}
        if op == "rf.log":
            # {action: start} -> {t_us}; {action: read|stop, from} -> {t_us, count, dropped, from, next, events: [{t_us,
            # kind, value}]}, at most 5000 events a page, 100000 kept; a power cycle ends it
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            action = args.get("action")
            frm = args.get("from", 0)
            if action not in ("start", "read", "stop") or not isinstance(frm, int) or isinstance(frm, bool) or frm < 0 \
                    or set(args) - {"action", "from"}:
                return {"ok": False, "error": "action must be start|read|stop, from an integer >= 0"}
            r = agent.ask("rflog %s %d" % (action, frm), timeout=30)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": json.loads(r[3:])}
        if op in ("net.log", "key.log", "cw.log"):
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            action = args.get("action")
            if action not in ("start", "read", "stop"):
                return {"ok": False, "error": "action must be start|read|stop"}
            if op == "net.log":
                cmd = "netlog %s %d" % (action, int(args.get("from", 0)))
            elif op == "cw.log":
                cmd = "cwlog %s %d" % (action, int(args.get("from", 0)))
            else:
                cmd = "keylog %s %d %d %d" % (action, int(args.get("from_key", 0)), int(args.get("from_hp", 0)),
                                              int(args.get("from_rf", 0)))
            r = agent.ask(cmd, timeout=30)
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": json.loads(r[3:])}
        if op == "reset.wdt":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            def resets():
                q = agent.ask("resets")
                return int(q.split()[1]) if q and q.startswith("resets ") else None
            n0 = resets()
            r = agent.ask("wdt")
            if r != "ok":
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            # return once the reset has happened (the emulator applies it at its next
            # synchronisation point, and emulated time can run slower than wall time)
            t0 = time.time()
            while n0 is not None and time.time() - t0 < 30.0:
                n = resets()
                if n is not None and n > n0:
                    break
                time.sleep(0.02)
            return {"ok": True}
        if op == "flash.log":
            action = args.get("action")
            if action not in ("start", "read", "stop"):
                return {"ok": False, "error": "action must be start|read|stop"}
            self.flash_pull()
            if action == "start":
                self.fl_on = True
                self.fl_origin = len(self.fl_entries)
                return {"ok": True, "value": {"t_us": agent.now_us() if agent else None}}
            ents = self.fl_entries[self.fl_origin:] if self.fl_on or action == "stop" else []
            if action == "stop":
                self.fl_on = False
            frm = max(0, int(args.get("from", 0)))
            page = ents[frm:frm + 5000]
            return {"ok": True, "value": {"t_us": agent.now_us() if agent else None, "count": len(ents), "dropped": 0,
                                          "from": frm, "next": frm + len(page), "entries": page}}
        if op == "flash.timing":
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            pu = args.get("program_us")
            if pu not in (None, 0):
                return {"ok": False, "error": "program_us: the word programming time is not modelled (0 only)"}
            eu = args.get("erase_us")
            if eu is not None and (not isinstance(eu, int) or eu < 0):
                return {"ok": False, "error": "erase_us must be a non-negative integer or null"}
            r = agent.ask("ft erase-us %d" % (eu if eu is not None else -1))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            self.erase_us = eu
            return {"ok": True, "value": {"erase_us": eu, "program_us": 0, "source": self.FLASH_TIMING["source"]
                                          if eu is None else "set by the bench (flash.timing); the datasheet maximum is %d us"
                                          % self.FLASH_TIMING["t_erase_max_us"]}}
        if op in CLEAR_OPS and "clear" in args:
            # nothing armed is no error ({cleared: []} or false); no clear resets the radio or moves the clock
            if args["clear"] is not True or len(args) != 1:
                return {"ok": False, "error": "clear must be true and alone"}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if op == "power.cut":
                r = agent.ask("cutclear")
                if not r or not r.startswith("ok"):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                cleared = []
                for attr in ("cut_rec", "cut_next_rec"):     # armed in this boot, and at_power_on for the next
                    rec = getattr(self, attr)
                    if rec is not None:
                        rec["fired"] = False
                        rec["outcome"] = "cleared by power.cut clear (boot %d)" % self.boot_no
                        cleared.append(rec.get("args"))
                        setattr(self, attr, None)
                return {"ok": True, "value": {"cleared": cleared}}
            if op == "flash.fault":
                r = agent.ask("ft fault-clear")
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": {"cleared": r[3:].strip() == "1"}}
            r = agent.ask({"ram.cut": "ramcut clear", "pa_dac.fail": "padacfail clear", "rx.late": "rxlate clear",
                           "rf_off.fail": "roffail clear", "cpu.stall": "stall clear",
                           "cpu.timebase": "cyctb clear", "adc.stall": "adcstall clear",
                           "hw.pcgap": "pcgap clear"}.get(op, "fault clear"))
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            was = r[3:].strip() or None
            # rf_off.fail: a fired arm (the word reading 1) is cleared too
            return {"ok": True, "value": {"cleared": was == "armed" or (op == "rf_off.fail" and was == "fired")
                                          or (op in ("cpu.timebase", "adc.stall") and was in ("stopped", "held"))
                                          or (op == "hw.pcgap" and was == "running"),
                                          "state_before": was}}
        if op == "flash.fault":
            fop = args.get("op")
            after = int(args.get("after") or 0)
            flag = args.get("flag") or "-"
            end = args.get("end_after_us")
            if end is not None and (isinstance(end, bool) or not isinstance(end, int)):
                return {"ok": False, "error": "end_after_us must be an integer (us of emulated time)"}
            if end is not None and end < 1:
                return {"ok": False, "error": "end_after_us must be 1 or more"}
            r = agent.ask("ft fault %s %d %s %d %d" % (fop, after, flag, 1 if args.get("never_end") else 0,
                                                     -1 if end is None else end)) if agent else None
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True}
        if op == "flash.ecc":
            a = args.get("address")
            a = int(a, 0) if isinstance(a, str) else a
            typ = args.get("type", "double")
            bus = args.get("bus_fault", False)
            if not isinstance(a, int) or typ not in ("double", "single"):
                return {"ok": False, "error": "address (integer) and type double|single needed"}
            if not isinstance(bus, bool) or (bus and typ != "double"):
                return {"ok": False, "error": "bus_fault is true or false, and true only with type double"}
            r = agent.ask("ft ecc 0x%08X %s%s" % (a, typ, " busfault" if bus else "")) if agent else None
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            self.ecc[a & ~31] = typ + ("+bus_fault" if bus else "")
            return {"ok": True, "value": {"address": "0x%08X" % (a & ~31), "type": typ, "in_force": not r.endswith("pending"),
                                          **({"bus_fault": True} if bus else {})}}
        if op == "slot.corrupt":
            slot = args.get("slot")
            if slot not in self.SLOT_BASE:
                return {"ok": False, "error": "slot must be 1 or 2"}
            if args.get("restore"):
                if slot not in self.corrupt:
                    return {"ok": False, "error": "slot %d: nothing to restore" % slot}
                addr, x = self.corrupt.pop(slot)
                kind = "slot_restore"
            else:
                off = args.get("offset")
                if not isinstance(off, int) or off < 0 or off >= 0x40000:
                    return {"ok": False, "error": "offset must be an integer within the slot"}
                addr, x = self.SLOT_BASE[slot] + off, int(args.get("xor", 1)) & 0xFF
                if x == 0:
                    return {"ok": False, "error": "xor 0 changes nothing"}
                kind = "slot_corrupt"
            r = agent.ask("ft corrupt 0x%08X %d %s %d" % (addr, x, kind, slot)) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            v = json.loads(r[3:])
            if kind == "slot_corrupt":
                self.corrupt[slot] = (addr, x)
                return {"ok": True, "value": {"slot": slot, "address": v["address"], "old": v["old"], "new": v["new"], "t_us": v["t_us"]}}
            return {"ok": True, "value": {"slot": slot, "address": v["address"], "restored": v["new"], "t_us": v["t_us"]}}
        if op == "flash.dump":
            a, n = args.get("address"), args.get("len")
            a = int(a, 0) if isinstance(a, str) else a
            if not isinstance(a, int) or not isinstance(n, int):
                return {"ok": False, "error": "address and len (integers) needed"}
            if getattr(self, "flash_preloaded", False):
                return {"ok": False, "error": "refused: the runner was started with --flash-preload"}
            if a < 0x08020000:
                return {"ok": False, "error": "refused: below 0x08020000"}
            if n < 1 or n > 32768 or a + n > 0x08100000:
                return {"ok": False, "error": "len 1..32768 within the bank"}
            r = agent.ask("ft dump 0x%08X %d" % (a, n), timeout=60) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"hex": r[3:]}}
        if op == "flash.fill":
            a, n, data = args.get("address"), args.get("len"), args.get("data")
            a = int(a, 0) if isinstance(a, str) else a
            if not isinstance(a, int) or not isinstance(n, int) or n < 32 or a % 32 or n % 32:
                return {"ok": False, "error": "address and len (integers) aligned to 32 bytes needed"}
            if not (self.STORE[0] <= a and a + n <= self.STORE[1]):
                return {"ok": False, "error": "refused: outside the store sectors"}
            try:
                raw = bytes.fromhex(data) if data is not None else b""
            except ValueError:
                return {"ok": False, "error": "data must be hex"}
            if data is not None and (not raw or n % len(raw)):
                return {"ok": False, "error": "len must be a multiple of the data's length"}
            self.flash_pull()
            self.fill_after = len(self.fl_entries)
            r = agent.ask("ft fill 0x%08X %d %s" % (a, n, raw.hex() if raw else "-"), timeout=60) if agent else None
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            self.ecc = {w: t for w, t in self.ecc.items() if not a <= w < a + n}
            return {"ok": True, "value": {"address": "0x%08X" % a, "len": n}}
        if op == "reset.flags":
            fl = args.get("flags")
            if not isinstance(fl, list) or not all(isinstance(x, str) for x in fl):
                return {"ok": False, "error": "flags must be a list of names"}
            r = agent.ask("resetflags %s" % ",".join(fl)) if agent else None
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"rsr": r[3:]}}
        if op == "log.corrupt" and os.environ.get("G7250_LOG_RING"):
            seq = args.get("seq")
            if not isinstance(seq, int) or seq < 0:
                return {"ok": False, "error": "seq must be a non-negative integer"}
            base = int(os.environ["G7250_LOG_RING"], 0)
            ent = base + self.LOG_HEADER + (seq % self.LOG_ENTRIES) * self.LOG_ENTRY
            r = agent.ask("peek 0x%08X" % ent) if agent else None
            if not r or not r.startswith("ok 0x"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            if int(r.split()[1], 16) != seq & 0xFFFFFFFF:
                return {"ok": False, "error": "entry %d is not in the ring" % seq}
            r = agent.ask("ramxor 0x%08X %d 0x%08X 1" % (ent, seq, ent + 16))       # a bit of the first text word, at the next reset
            if not r or not r.startswith("ok"):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"seq": seq}}
        if op == "ram.cut":
            # {from, to, after_writes?: 1, drop?: false} arms one (tb's shape, 2026-12-08, T-A3-62); {read: true};
            # {clear: true}. An MCU reset that keeps RAM (the watchdog's) right after the after_writes-th image store
            # into [from, to) has reached the RAM, or with drop true without that store
            if args.get("read"):
                r = agent.ask("ramcut read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            a, b = args.get("from"), args.get("to")
            try:
                a = int(a, 0) if isinstance(a, str) else a
                b = int(b, 0) if isinstance(b, str) else b
            except ValueError:
                a = b = None
            if set(args) - {"from", "to", "after_writes", "drop", "reset"} or not all(isinstance(x, int) and not isinstance(x, bool) for x in (a, b)) \
                    or not 0x20000000 <= a < b <= 0x40000000 or b - a > 4096:
                return {"ok": False, "error": "from and to: an address range in kept RAM, from < to (at most 4096 bytes)"}
            n, drop = args.get("after_writes", 1), args.get("drop", False)
            if not isinstance(n, int) or isinstance(n, bool) or n < 1:
                return {"ok": False, "error": "after_writes must be a positive integer"}
            if not isinstance(drop, bool):
                return {"ok": False, "error": "drop must be true or false"}
            rs = args.get("reset", "watchdog")
            if rs not in ("watchdog", "software"):
                return {"ok": False, "error": "reset must be watchdog or software"}
            r = agent.ask("ramcut arm 0x%08X 0x%08X %d %d %s" % (a, b, n, 1 if drop else 0, rs)) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"from": "0x%08X" % a, "to": "0x%08X" % b, "after_writes": n, "drop": drop,
                                          "reset": rs, "state": "armed", "armed_at_us": int(r.split()[1])}}
        if op == "rx.overrun":
            # {ms} (tb's shape, 2026-12-10, T-B11-05, T-B11-18): for ms of radio time the DDC0 socket (source port 1035)
            # shows no free transmit space and a SEND on it sends nothing (net.log "dropped", "tx buffer full (rx.overrun)")
            ms = args.get("ms")
            if set(args) != {"ms"} or not isinstance(ms, int) or isinstance(ms, bool) or not 1 <= ms <= 60000:
                return {"ok": False, "error": "ms must be an integer 1..60000, no other argument"}
            r = agent.ask("rxoverrun %d" % ms) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "rx.late":
            # {count, delay_us} arms (tb's shape, 2026-12-10, T-B11-18; B11.7, HIS 80 F4-Q6): each of the next count
            # late services is a gap of delay_us without a DRDY edge at PE10 while the FPGA's blocks run on, then the late
            # edge; {read: true} -> {armed, fired}; {clear: true} (CLEAR_OPS)
            if args.get("read"):
                if set(args) != {"read"} or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("rxlate read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            c, d = args.get("count"), args.get("delay_us")
            if set(args) != {"count", "delay_us"} or not all(isinstance(x, int) and not isinstance(x, bool) for x in (c, d)) \
                    or not 1 <= c <= 100 or not 1 <= d <= 1000000:
                return {"ok": False, "error": "count must be an integer 1..100 and delay_us 1..1000000, no other argument"}
            r = agent.ask("rxlate arm %d %d" % (c, d)) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "rf_off.fail":
            # {when: key|next} arms (T-A3-80, fw-m3's 0129 build): from the first read of the RF off word at 0x58024BF8 after
            # when, every read returns 1 (RF off did not take) until {clear: true}; {read: true} -> {state, attempts, first_t_us}
            if args.get("read"):
                if set(args) != {"read"} or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("roffail read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                v = json.loads(r[3:])
                return {"ok": True, "value": {k: v.get(k) for k in ("state", "attempts", "first_t_us", "taken_t_us")}}
            when = args.get("when")
            if set(args) != {"when"} or when not in ("key", "next"):
                return {"ok": False, "error": "when must be key or next, no other argument"}
            r = agent.ask("roffail arm %s" % when) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {}}
        if op == "pa_dac.fail":
            # {when: key|next, channel?: 1} arms one (tb's shape, 2026-12-08, T-A3-79; fw-m3's driver answer); {read: true};
            # {clear: true}. The armed channel's next SPI2 word (when key: the first after the next key 1) fails: MODF from
            # the image's first status read after the word's first byte, the word never latched
            if args.get("read"):
                if set(args) != {"read"} or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("padacfail read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            when, ch = args.get("when"), args.get("channel", 1)
            if set(args) - {"when", "channel"} or when not in ("key", "next"):
                return {"ok": False, "error": "when must be key or next (and channel 1..8), no other argument"}
            if not isinstance(ch, int) or isinstance(ch, bool) or not 1 <= ch <= 8:
                return {"ok": False, "error": "channel must be an integer 1..8"}
            r = agent.ask("padacfail arm %s %d" % (when, ch)) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"when": when, "channel": ch, "state": "armed", "armed_at_us": int(r.split()[1])}}
        if op == "cpu.fault":
            # {at_us | in_us, mode?: any|thread|handler, exception?, within_us?, faultmask?: 1} arms one;
            # {read: true} gives the record
            if args.get("read"):
                r = agent.ask("fault read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                rec = json.loads(r[3:])
                # mode thread waits out FAULTMASK 1 (2026-12-01); a window that held only such moments is no fault
                # of the image: ok false, naming FAULTMASK, with the record
                if rec.get("mode") == "thread" and rec.get("state") == "missed" and rec.get("held_by_faultmask_set"):
                    return {"ok": False, "error": "no thread-mode moment with FAULTMASK 0 within within_us (%d samples held by "
                                                  "FAULTMASK 1)" % rec["held_by_faultmask_set"], "carried_out": False, "value": rec}
                return {"ok": True, "value": rec}
            if not getattr(self, "fault_stub", True) or "cpu.fault" not in (getattr(self, "stub_needs", None) or {"cpu.fault"}):
                # the stub memory is mapped only for a test that needs cpu.fault (2026-12-01): a read or a clear is
                # answered as before, an arming call is not carried out
                return {"ok": False, "error": "cpu.fault not offered in this test: its stub memory is mapped only for a test "
                                              "that needs cpu.fault (the list's needs; lane/mklist.py CPU_FAULT_TESTS until "
                                              "the bench declares it)", "carried_out": False}
            if "on_write" in args or "next_boot" in args:
                return self._cpu_fault_ext(agent, args)
            mode, exc, within = args.get("mode", "any"), args.get("exception"), args.get("within_us", 1000000)
            if mode not in ("any", "thread", "handler"):
                return {"ok": False, "error": "mode must be any, thread or handler"}
            if exc is not None and (mode != "handler" or not isinstance(exc, int) or not 2 <= exc <= 178):
                return {"ok": False, "error": "exception: an exception number 2 to 178, only with mode handler"}
            if not isinstance(within, int) or not 0 <= within <= 60000000:
                return {"ok": False, "error": "within_us must be an integer 0 to 60000000"}
            fm = args.get("faultmask")
            if "faultmask" in args and (fm != 1 or isinstance(fm, bool) or mode != "handler"):
                return {"ok": False, "error": "faultmask: only 1, only with mode handler"}
            if ("at_us" in args) == ("in_us" in args):
                return {"ok": False, "error": "give one of at_us (emulated us since boot) or in_us (from now)"}
            t = args.get("at_us", args.get("in_us"))
            if not isinstance(t, int) or t < 0:
                return {"ok": False, "error": "at_us and in_us are non-negative integers"}
            if "in_us" in args:
                r = agent.ask("time") if agent else None
                if not r or not r.startswith("time "):
                    return {"ok": False, "error": "emulator not ready"}
                t += int(r.split()[1])
            r = agent.ask("fault arm %d %s %d %d%s" % (t, mode, -1 if exc is None else exc, within,
                                                       " faultmask1" if fm == 1 else "")) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            v = {"at_us": int(r.split()[1]), "mode": mode, "exception": exc, "within_us": within, "stub": "0x0FFF0000"}
            if fm == 1:
                v["faultmask"] = 1
            return {"ok": True, "value": v}
        if op == "hw.pcgap":
            # 2026-12-30 (gate and tb through the coordinator): {address, from_us | in_us, for_us | until_us, keyed?} arms
            # one code hook at address; {read: true} the record; {clear: true} (CLEAR_OPS) ends it
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if args.get("read"):
                if len(args) != 1 or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("pcgap read")
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            extra = sorted(set(args) - {"address", "from_us", "in_us", "for_us", "until_us", "keyed"})
            if extra:
                return {"ok": False, "error": "unknown argument: %s" % extra[0], "carried_out": False}
            a = args.get("address")
            try:
                av = int(a, 16) if isinstance(a, str) else a
            except ValueError:
                av = None
            if not isinstance(av, int) or isinstance(av, bool) or not (0x08000000 <= av < 0x08100000 or 0x24000000 <= av < 0x24080000):
                return {"ok": False, "error": "address must be a code address in the main flash or AXI SRAM (a hex string or an integer)",
                        "carried_out": False}
            keyed = args.get("keyed", False)
            if not isinstance(keyed, bool):
                return {"ok": False, "error": "keyed must be true or false", "carried_out": False}
            st = [k for k in ("from_us", "in_us") if k in args]
            en = [k for k in ("for_us", "until_us") if k in args]
            if len(st) > 1 or len(en) > 1:
                return {"ok": False, "error": "give at most one of from_us or in_us, and of for_us or until_us", "carried_out": False}
            for k in st + en:
                v = args[k]
                if not isinstance(v, int) or isinstance(v, bool) or v < 0 or v > (1 << 62):
                    return {"ok": False, "error": "%s must be a non-negative integer" % k, "carried_out": False}
            now = None
            if (st and st[0] == "in_us") or not st or (en and en[0] == "for_us"):
                t = agent.ask("time")
                if not t or not t.startswith("time "):
                    return {"ok": False, "error": (t or "emulator not ready").replace("err ", "", 1)}
                now = int(float(t.split()[1]))
            fr = args["from_us"] if st and st[0] == "from_us" else now + (args["in_us"] if st else 0)
            to = 0
            if en:
                to = args["until_us"] if en[0] == "until_us" else fr + args["for_us"]
                if to <= fr:
                    return {"ok": False, "error": "the end must come after the start", "carried_out": False}
            r = agent.ask("pcgap arm %x %d %d %d" % (av, fr, to, 1 if keyed else 0))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1), "carried_out": False}
            return {"ok": True, "value": {"state": "armed", "address": "0x%08X" % (av & ~1), "from_us": fr,
                                          "until_us": to or None, "keyed": keyed}}
        if op == "adc.stall":
            # 2026-12-30 (gate through the coordinator): {signal?: supply|forward|reverse|pa_current|pa_temp|any (default
            # any), keyed?: bool (default false: only a conversion while RF is on hangs), at_us | in_us (default now),
            # sticky?: bool (default false: once), keep_over_reset?: bool (default false)} arms; {read: true} the record;
            # {clear: true} (CLEAR_OPS) ends it
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if args.get("read"):
                if len(args) != 1 or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("adcstall read")
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                v = json.loads(r[3:])
                ch = v.pop("channel", -1)
                hc = v.pop("held_channel", -1)
                names = {c: n for n, c in SENSOR_RAW_INPUTS.items()}
                v["signal"] = "any" if ch < 0 else names.get(ch, "channel %d" % ch)
                v["held_signal"] = None if hc < 0 else names.get(hc, "channel %d" % hc)
                return {"ok": True, "value": v}
            extra = sorted(set(args) - {"signal", "keyed", "at_us", "in_us", "sticky", "keep_over_reset"})
            if extra:
                return {"ok": False, "error": "unknown argument: %s" % extra[0], "carried_out": False}
            sig = args.get("signal", "any")
            if sig != "any" and sig not in SENSOR_RAW_INPUTS:
                return {"ok": False, "error": "signal must be one of %s or any" % ", ".join(SENSOR_RAW_INPUTS), "carried_out": False}
            keyed, sticky, keep = args.get("keyed", False), args.get("sticky", False), args.get("keep_over_reset", False)
            if not all(isinstance(x, bool) for x in (keyed, sticky, keep)):
                return {"ok": False, "error": "keyed, sticky and keep_over_reset must be true or false", "carried_out": False}
            trig = [k for k in ("at_us", "in_us") if k in args]
            if len(trig) > 1:
                return {"ok": False, "error": "give at most one of at_us or in_us", "carried_out": False}
            at = 0
            if trig:
                v = args[trig[0]]
                if not isinstance(v, int) or isinstance(v, bool) or v < 0 or v > (1 << 62):
                    return {"ok": False, "error": "%s must be a non-negative integer" % trig[0], "carried_out": False}
                at = v
                if trig[0] == "in_us":
                    t = agent.ask("time")
                    if not t or not t.startswith("time "):
                        return {"ok": False, "error": (t or "emulator not ready").replace("err ", "", 1)}
                    at += int(float(t.split()[1]))
            ch = -1 if sig == "any" else SENSOR_RAW_INPUTS[sig]
            r = agent.ask("adcstall arm %d %d %d %d %d" % (ch, 1 if keyed else 0, at, 1 if sticky else 0, 1 if keep else 0))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1), "carried_out": False}
            return {"ok": True, "value": {"state": "armed", "signal": sig, "keyed": keyed, "at_us": at, "sticky": sticky, "keep_over_reset": keep,
                                          "armed_at_us": int(float(r.split()[1]))}}
        if op == "cpu.timebase":
            # 2026-12-30 (tb's T-A3-83 through the coordinator; form proposed): the DWT cycle counter held from a time.
            # {action: "stop", at_us | in_us, keep_over_reset?: false}: from that emulated time CYCCNT holds its count and
            # DWT_CTRL's CYCCNTENA reads 0, whatever the image writes (its bit is kept and counts again at the clear);
            # keep_over_reset: the stop stays over an MCU reset (else a reset drops it); a power-on drops it always.
            # {action: "clear"} (or {clear: true}) ends a stop or an arm; {action: "read"} the record
            if SYNCED_TIME:
                return {"ok": False, "error": "cpu.timebase not offered with G7250_TIM_SYNCED_CNT=1 (the old synced reads)",
                        "carried_out": False}
            act = args.get("action")
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if act in ("read", "clear"):
                if len(args) != 1:
                    return {"ok": False, "error": "action %s takes no other argument" % act}
                r = agent.ask("cyctb " + act)
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                if act == "read":
                    return {"ok": True, "value": json.loads(r[3:])}
                was = r[3:].strip()
                return {"ok": True, "value": {"cleared": was in ("armed", "stopped"), "state_before": was}}
            if act != "stop":
                return {"ok": False, "error": "action must be stop, clear or read"}
            extra = sorted(set(args) - {"action", "at_us", "in_us", "keep_over_reset"})
            if extra:
                return {"ok": False, "error": "unknown argument: %s" % extra[0]}
            trig = [k for k in ("at_us", "in_us") if k in args]
            if len(trig) != 1:
                return {"ok": False, "error": "give one of at_us (emulated us since boot) or in_us (from now)"}
            v = args[trig[0]]
            if not isinstance(v, int) or isinstance(v, bool) or v < 0 or v > (1 << 62):
                return {"ok": False, "error": "%s must be a non-negative integer" % trig[0]}
            keep = args.get("keep_over_reset", False)
            if not isinstance(keep, bool):
                return {"ok": False, "error": "keep_over_reset must be true or false"}
            if trig[0] == "in_us":
                t = agent.ask("time")
                if not t or not t.startswith("time "):
                    return {"ok": False, "error": (t or "emulator not ready").replace("err ", "", 1)}
                v = int(float(t.split()[1])) + v
            r = agent.ask("cyctb stop %d %d" % (v, 1 if keep else 0))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1), "carried_out": False}
            return {"ok": True, "value": {"armed": True, "at_us": int(float(r.split()[1])), "keep_over_reset": keep}}
        if op == "cpu.stall":
            # 2026-12-22, agreed with tb (T-A3-82): {at_us | in_us | on_hp: n (+ delay_us), mode?: thread|handler,
            # exception? (handler), within_us?, release_on?: "pb14_low" (+ release_after_us) | release_at_us? | for_us?}
            # arms one; {read: true} the record; {release: true} ends a stall at once; {clear: true} (CLEAR_OPS)
            if args.get("read"):
                if len(args) != 1 or args["read"] is not True:
                    return {"ok": False, "error": "read must be true and alone"}
                r = agent.ask("stall read") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                return {"ok": True, "value": json.loads(r[3:])}
            sn = getattr(self, "stub_needs", None)
            if not getattr(self, "fault_stub", True) or (sn is not None and "cpu.stall" not in sn):
                return {"ok": False, "error": "cpu.stall not offered in this test: the stub memory it uses is mapped only for a "
                                              "test that needs cpu.stall (the list's needs)", "carried_out": False}
            if "release" in args:
                if len(args) != 1 or args["release"] is not True:
                    return {"ok": False, "error": "release must be true and alone"}
                r = agent.ask("stall release") if agent else None
                if not r or not r.startswith("ok "):
                    return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
                st = r[3:].strip()
                return {"ok": True, "value": {"release": st == "release", "state_before": "stalled" if st == "release" else st}}
            if "duty_us" in args or "period_us" in args:
                return self._cpu_stall_duty(agent, args)
            known = {"at_us", "in_us", "on_hp", "delay_us", "mode", "exception", "within_us", "release_on", "release_after_us",
                     "release_at_us", "for_us"}
            extra = sorted(set(args) - known)
            if extra:
                return {"ok": False, "error": "unknown argument: %s" % extra[0]}

            def nn_int(k, hi):
                v = args.get(k)
                return isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= hi

            trig = [k for k in ("at_us", "in_us", "on_hp") if k in args]
            if len(trig) != 1:
                return {"ok": False, "error": "give one of at_us (emulated us since boot), in_us (from now) or on_hp (the n-th "
                                              "1027 datagram the image reads)"}
            if "delay_us" in args and trig[0] != "on_hp":
                return {"ok": False, "error": "delay_us: only with on_hp"}
            if "delay_us" in args and not nn_int("delay_us", 9999):
                return {"ok": False, "error": "delay_us must be an integer 0 to 9999"}
            mode, exc, within = args.get("mode", "thread"), args.get("exception"), args.get("within_us", 1000000)
            if mode not in ("thread", "handler"):
                return {"ok": False, "error": "mode must be thread or handler"}
            if mode == "handler" and (not isinstance(exc, int) or isinstance(exc, bool) or not 2 <= exc <= 178):
                return {"ok": False, "error": "exception: an exception number 2 to 178, needed with mode handler"}
            if mode == "thread" and exc is not None:
                return {"ok": False, "error": "exception: only with mode handler"}
            if not isinstance(within, int) or isinstance(within, bool) or not 0 <= within <= 60000000:
                return {"ok": False, "error": "within_us must be an integer 0 to 60000000"}
            rel = [k for k in ("release_on", "release_at_us", "for_us") if k in args]
            if len(rel) > 1:
                return {"ok": False, "error": "give at most one of release_on, release_at_us or for_us"}
            if "release_after_us" in args and rel != ["release_on"]:
                return {"ok": False, "error": "release_after_us: only with release_on"}
            if "release_on" in args and args["release_on"] != "pb14_low":
                return {"ok": False, "error": "release_on: only \"pb14_low\""}
            if "release_after_us" in args and not nn_int("release_after_us", 9000):
                return {"ok": False, "error": "release_after_us must be an integer 0 to 9000"}
            for k in ("release_at_us", "for_us", "at_us", "in_us"):
                if k in args and not nn_int(k, 1 << 62):
                    return {"ok": False, "error": "%s must be a non-negative integer" % k}
            if "on_hp" in args and (not isinstance(args["on_hp"], int) or isinstance(args["on_hp"], bool) or args["on_hp"] < 1):
                return {"ok": False, "error": "on_hp must be an integer 1 or more"}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            if trig[0] == "on_hp":
                tw = "hp:%d:%d" % (args["on_hp"], args.get("delay_us", 0))
            else:
                t = args[trig[0]]
                if trig[0] == "in_us":
                    r = agent.ask("time")
                    if not r or not r.startswith("time "):
                        return {"ok": False, "error": "emulator not ready"}
                    t += int(r.split()[1])
                tw = "at:%d" % t
            rw = ("pb14:%d" % args.get("release_after_us", 0) if "release_on" in args else
                  "rat:%d" % args["release_at_us"] if "release_at_us" in args else
                  "for:%d" % args["for_us"] if "for_us" in args else "none")
            r = agent.ask("stall arm %s %d %d %s %s" % (mode, -1 if exc is None else exc, within, tw, rw))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            v = {"state": "armed", "mode": mode, "exception": exc, "within_us": within, "stub": "0x0FFF0800"}
            if trig[0] == "on_hp":
                v.update({"on_hp": args["on_hp"], "delay_us": args.get("delay_us", 0), "armed_at_us": int(r.split()[1])})
            else:
                v["at_us"] = int(r.split()[1])
            for k in rel + (["release_after_us"] if "release_on" in args else []):
                v[k] = args.get(k, 0)
            return {"ok": True, "value": v}
        if op == "eth.frame":
            # a runner self-check fixture (2026-11-29, gate review 11 F1 and F2; not in the format until tb asks):
            # one Ethernet frame on the link to the chip's MACRAW socket 0, placed as arp.peer's frames are (type 11)
            # and in eth.log; dst "own" (the radio's MAC as the endpoint names it), "other" (a unicast MAC not the
            # radio's), "broadcast" or "multicast" (01:00:5e:00:00:fb); ethertype (default 0x88B5); len 60..1514
            kinds = {"own": bytes(int(x, 16) for x in RADIO_MAC.split(":")), "other": bytes([0x02, 0, 0, 0, 0x55, 0x01]),
                     "broadcast": b"\xff" * 6, "multicast": bytes([0x01, 0x00, 0x5E, 0x00, 0x00, 0xFB])}
            dst, et, n = args.get("dst"), args.get("ethertype", 0x88B5), args.get("len", 60)
            if dst not in kinds or not isinstance(et, int) or not 0x0600 <= et <= 0xFFFF or not isinstance(n, int) \
                    or not 60 <= n <= 1514 or set(args) - {"dst", "ethertype", "len"}:
                return {"ok": False, "error": "dst own|other|broadcast|multicast, ethertype 0x0600..0xFFFF, len 60..1514"}
            br = self.bridge_getter() if self.bridge_getter else None
            if not br:
                return {"ok": False, "error": "no bridge"}
            src = bytes([0x02, 0, 0, 0, 0x55, 0x02])
            fr = kinds[dst] + src + struct.pack("!H", et)
            fr += bytes((i & 0xFF) for i in range(n - len(fr)))
            if not br.send_frame(fr):
                return {"ok": False, "error": "emulator not ready (the chip's link is not up)"}
            return {"ok": True, "value": {"dst": ":".join("%02x" % x for x in kinds[dst]), "ethertype": et, "len": n}}
        if op == "macraw.fail":
            # held until {on: false}, kept across power cycles (boot_lines), gone with the test's emulator;
            # every OPEN of socket 0 in MACRAW fails while on (Sn_SR stays 0x00)
            on = args.get("on")
            if not isinstance(on, bool) or len(args) != 1:
                return {"ok": False, "error": "on must be true or false, and alone"}
            r = agent.ask("macrawfail %d" % on) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            was, self.macraw_fail = self.macraw_fail, on
            return {"ok": True, "value": {"on": on, "was": was}}
        if op == "ch394.mac":
            # 0117 (2026-12-06, the format's shape): the CH394's own MAC from the next start on: the chip's SHAR takes
            # it at its next reset (RST#, its soft reset, a power-on), kept across power cycles; any 12 hex digits
            m = args.get("mac")
            if set(args) != {"mac"} or not isinstance(m, str) or len(m) != 12 or any(ch not in "0123456789abcdefABCDEF" for ch in m):
                return {"ok": False, "error": "mac: 12 hex digits, alone"}
            r = agent.ask("ch394mac %s" % m.lower()) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            self.ch394_mac = m.lower()
            return {"ok": True, "value": {}}
        if op == "ch394.silent" and "until_us" in args:
            # 2026-12-06 (B2.3-ae, agreed with tb): no answer until emulated time T, MCU resets included; at T the
            # chip as after its reset. at_power_on: from the next power-on, T on that start's own clock (t_us from 0
            # there). null ends a hold at once. A hold without at_power_on ends at a power cycle.
            T, apo = args["until_us"], args.get("at_power_on", False)
            if "boots" in args:
                return {"ok": False, "error": "boots or until_us, not both"}
            if set(args) - {"until_us", "at_power_on"} or apo not in (True, False) or (apo and T is None):
                return {"ok": False, "error": "until_us must be an integer >= 0 or null, at_power_on true or false"}
            if T is not None and (not isinstance(T, int) or isinstance(T, bool) or T < 0):
                return {"ok": False, "error": "until_us must be an integer >= 0 or null"}
            if apo:
                self.hold_next = T
                return {"ok": True, "value": {"until_us": T, "at_power_on": True}}
            if not agent:
                return {"ok": False, "error": "emulator not ready"}
            r = agent.ask("ch394until %d" % (-1 if T is None else T))
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"until_us": T, "t_us": int(r.split()[2])}}
        if op == "ch394.silent":
            n = args.get("boots", 1)
            if not isinstance(n, int) or n < 0 or set(args) - {"boots"}:
                return {"ok": False, "error": "boots must be a non-negative integer"}
            r = agent.ask("ch394silent %d" % n) if agent else None
            if not r or not r.startswith("ok "):
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"boots": n}}
        if op == "power.cut" and "clear" not in args:
            rec = {"op": op, "boot": self.boot_no, "t_wall": time.time(), "args": args}
            self.local.cut_rec = rec
        if op == "power.cut" and "at_power_on" in args:
            # armed for the next power-on (a power cycle or the start after a cut); a cut armed for
            # this boot stays, and a later plain power.cut does not drop this one
            if args["at_power_on"] is not True:
                return {"ok": False, "error": "at_power_on must be true"}
            if "at_us" in args or "at_address" in args:
                return {"ok": False, "error": "at_power_on takes during_erase or after_flash_words, not at_us or at_address"}
            if ("during_erase" in args) == ("after_flash_words" in args):
                return {"ok": False, "error": "at_power_on takes one of during_erase and after_flash_words"}
            if "after_flash_words" in args:
                k = args["after_flash_words"]
                if not isinstance(k, int) or isinstance(k, bool) or k < 1:
                    return {"ok": False, "error": "after_flash_words must be a positive integer"}
                val = {"after_flash_words": k, "at_power_on": True}
            else:
                f = args["during_erase"]
                if not isinstance(f, (int, float)) or isinstance(f, bool) or not 0 <= f <= 1:
                    return {"ok": False, "error": "during_erase must be within 0..1"}
                val = {"during_erase": f, "at_power_on": True}
            old = self.cut_next_rec
            if old is not None:
                old["fired"] = False
                old["outcome"] = "replaced by a later power.cut at_power_on (boot %d)" % self.boot_no
            self.cut_next_rec = rec
            return {"ok": True, "value": val}
        if op == "power.cut" and agent:
            agent.ask("cutclear")                 # a new power.cut replaces one still armed
            if self.cut_rec is not None:
                self.cut_rec["fired"] = False
                self.cut_rec["outcome"] = "replaced by a later power.cut (boot %d)" % self.boot_no
                self.cut_rec = None
        if op == "power.cut" and any(k in args for k in ("after_flash_words", "during_erase", "at_address")):
            if "after_flash_words" in args:
                k = args["after_flash_words"]
                if not isinstance(k, int) or k < 1:
                    return {"ok": False, "error": "after_flash_words must be a positive integer"}
                cmd = "ft cut-words-notify %d" % k
            elif "during_erase" in args:
                f = args["during_erase"]
                if not isinstance(f, (int, float)) or not 0 <= f <= 1:
                    return {"ok": False, "error": "during_erase must be within 0..1"}
                cmd = "ft cut-erase-notify %s" % repr(float(f))
            else:
                a = args["at_address"]
                a = int(a, 0) if isinstance(a, str) else a
                cmd = "ft cut-address-notify 0x%08X" % a
            self.cut_rec = self.local.cut_rec         # before the arm: the cut can fire at once
            r = agent.ask(cmd) if agent else None
            if not r or not r.startswith("ok"):
                self.cut_rec = None
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True}
        if op == "power.cut":
            at = args.get("at_us")
            if not isinstance(at, int) or at < 0:
                return {"ok": False, "error": "at_us must be a non-negative integer (emulated us since boot)"}
            self.cut_rec = self.local.cut_rec
            r = agent.ask("cut %d" % at) if agent else None
            if not r or not r.startswith("ok"):
                self.cut_rec = None
                return {"ok": False, "error": (r or "emulator not ready").replace("err ", "", 1)}
            return {"ok": True, "value": {"at_us": int(r.split()[1])}}
        if op == "power.cycle":
            self.local.parts = self.on_power_cycle()
            return {"ok": True}
        if op == "vendor.install":
            # (2026-12-06, the format's shape) back as after the vendor path: a power cycle whose new emulator loads
            # the image as at the run's first start (erased flash, the ELF, the preloads), so no secret is stored and
            # a new first-secret window opens; the ECC marks of the old flash go with it
            if args:
                return {"ok": False, "error": "vendor.install takes no arguments"}
            self.local.parts = self.on_power_cycle(fresh=True)
            return {"ok": True, "value": {}}
        if op == "time.advance":
            return {"ok": False, "error": "not offered: time.advance"}
        return {"ok": False, "error": "fixture not offered: %s" % op}

    def close(self):
        self.stop = True
        try:
            self.srv.close()
        except OSError:
            pass
