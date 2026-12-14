#!/usr/bin/env python3
"""The bridge's host-to-chip frames carry the destination IP (type 8), the capture records it, and after
the radio moves address radio.former {ip, connect} names the address before the last move, with a
connect map of its own at B + 300 + P (format v1.10), and radio.formers lists every address held in the run, each
with a map for 1024 and 7251 at B + 1340 + k and B + 1370 + k (2026-12-14); MACRAW frames (types 10 and 11) go to the
capture and to the chip as they are. No emulator: a stand-in chip on the CH394 link.

  python3 tests/baseline/bridge_frames_check.py
"""
import os
import socket
import struct
import sys
import tempfile
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "harness", "g7250emu"))
import benchnet  # noqa: E402

d = tempfile.mkdtemp(prefix="bridgeframes-")
cap = os.path.join(d, "network.pcapng")
b = benchnet.Bridge(cap)
fails = 0


def check(name, ok, detail):
    global fails
    fails += not ok
    print("  %s %s (%s)" % ("ok  " if ok else "FAIL", name, detail))


def addr(s):
    h, p = s.rsplit(":", 1)
    return h, int(p)


chip = socket.create_connection(("127.0.0.1", b.ch_port), timeout=5)
buf = b""


def frame(timeout=3.0):
    """The next host-to-chip frame: (type, payload), or (None, None)."""
    global buf
    chip.settimeout(0.2)
    t0 = time.time()
    while time.time() - t0 < timeout:
        if len(buf) >= 3:
            n = struct.unpack("!H", buf[1:3])[0]
            if len(buf) >= 3 + n:
                t, p, buf = buf[0], buf[3:3 + n], buf[3 + n:]
                return t, p
        try:
            x = chip.recv(65536)
        except socket.timeout:
            continue
        if not x:
            break
        buf += x
    return None, None


def report_address(ip, mask="255.255.255.0"):
    """The chip reports SIPR and SUBR (type 3), as when the image writes them."""
    p = socket.inet_aton(ip) + socket.inet_aton(mask)
    chip.sendall(struct.pack("!BH", 3, len(p)) + p)
    t0 = time.time()
    # a give-up (0.0.0.0) keeps radio_ip; a return to the same address only clears given_up
    while not ((ip == "0.0.0.0" and b.given_up) or (ip != "0.0.0.0" and b.radio_ip == ip and not b.given_up)) \
            and time.time() - t0 < 3:
        time.sleep(0.01)


def parse(p):
    """A type 8 payload: capture time(8) srcIP(4) dstIP(4) srcPort(2) dstPort(2) flags(1) data."""
    src, dst = socket.inet_ntoa(p[8:12]), socket.inet_ntoa(p[12:16])
    sport, dport, flags = struct.unpack("!HHB", p[16:21])
    return src, dst, sport, dport, flags, p[21:]


def captured():
    """(src, dst, dport, data) of every datagram in the capture."""
    out = []
    raw = open(cap, "rb").read()
    i = 0
    while i + 12 <= len(raw):
        btype, n = struct.unpack("<II", raw[i:i + 8])
        if btype == 6:
            fr = raw[i + 28:i + 28 + struct.unpack("<I", raw[i + 20:i + 24])[0]]
            ip = fr[14:34]
            out.append((socket.inet_ntoa(ip[12:16]), socket.inet_ntoa(ip[16:20]), struct.unpack("!H", fr[36:38])[0], fr[42:]))
        i += n
    return out


try:
    time.sleep(0.2)
    report_address("0.0.0.0", "0.0.0.0")
    check("SIPR 0.0.0.0 before any address: nothing published (the runner waits for the first real one)",
          b.radio_ip is None and not b.held, (b.radio_ip, b.held))
    report_address("192.168.73.10")
    ep = b.endpoint(0, [])
    check("before any move: no radio.former", "former" not in ep["radio"], sorted(ep["radio"]))
    h = ep["hosts"][0]
    sk = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sk.bind((h["bind"], h["ports"][0] + 3))
    sk.sendto(b"to-current", addr(ep["radio"]["connect"]["1024"]))
    t, p = frame()
    f = parse(p) if t == 8 else None
    check("a datagram to connect[1024]: frame type 8 with source host 0, destination the radio's address, port 1024",
          f is not None and f[0] == h["ip"] and f[1] == "192.168.73.10" and f[3] == 1024 and f[4] == 0 and f[5] == b"to-current",
          (t, f))
    sk.sendto(b"to-limited", addr(ep["broadcast"]["send_to"]["limited"]["1024"]))
    t, p = frame()
    f = parse(p) if t == 8 else None
    check("a limited broadcast: destination 255.255.255.255, flags bit 0", f is not None and f[1] == "255.255.255.255" and f[4] == 1, (t, f))

    report_address("192.168.73.50")
    ep2 = b.endpoint(0, [])
    fo = ep2["radio"].get("former") or {}
    fc = fo.get("connect") or {}
    others = set(ep2["radio"]["connect"].values()) | set(ep2["broadcast"]["send_to"]["limited"].values()) \
        | set(ep2["broadcast"]["send_to"]["directed"].values())
    lo, hi = h["ports"]
    check("after a move (.10 to .50): radio.ip .50, radio.former.ip .10", ep2["radio"]["ip"] == "192.168.73.50" and fo.get("ip") == "192.168.73.10",
          (ep2["radio"]["ip"], fo.get("ip")))
    check("former.connect: every spec port at B + 300 + P, none a connect, send_to or host port",
          sorted(fc) == sorted(ep2["radio"]["connect"]) and all(addr(v)[1] == b.base + 300 + int(k) for k, v in fc.items())
          and not set(fc.values()) & others and not any(b.base + 8000 <= addr(v)[1] < b.base + 8300 for v in fc.values()), fc)
    sk.sendto(b"to-former", addr(fc["1024"]))
    t, p = frame()
    f = parse(p) if t == 8 else None
    check("a datagram to former.connect[1024]: destination the old address .10, port 1024, unicast",
          f is not None and f[1] == "192.168.73.10" and f[3] == 1024 and f[4] == 0 and f[5] == b"to-former", (t, f))
    sk.sendto(b"to-new", addr(ep2["radio"]["connect"]["1024"]))
    t, p = frame()
    f = parse(p) if t == 8 else None
    check("a datagram to connect[1024] after the move: destination the new address .50", f is not None and f[1] == "192.168.73.50", (t, f))
    report_address("192.168.73.50", "255.255.0.0")
    check("a SUBR change with the same SIPR is no move: former stays .10", (b.endpoint(0, []).get("radio", {}).get("former") or {}).get("ip") == "192.168.73.10",
          b.former_ip)
    report_address("192.168.73.60")
    check("a second move (.50 to .60): radio.former.ip .50", (b.endpoint(0, []).get("radio", {}).get("former") or {}).get("ip") == "192.168.73.50",
          b.former_ip)
    fs = b.endpoint(0, [])["radio"].get("formers") or []
    check("radio.formers: .10, .50, .60 in the order held, only .60 current",
          [(x.get("ip"), x.get("current")) for x in fs] == [("192.168.73.10", False), ("192.168.73.50", False), ("192.168.73.60", True)], fs)
    check("radio.formers connect: 1024 at B + 1340 + k, 7251 at B + 1370 + k, slots 0, 1, 2",
          [(addr(x["connect"]["1024"])[1] - b.base, addr(x["connect"]["7251"])[1] - b.base) for x in fs] == [(1340, 1370), (1341, 1371), (1342, 1372)], fs)
    for ip, port in (("192.168.73.10", "1024"), ("192.168.73.50", "7251")):
        m = [x for x in fs if x.get("ip") == ip]
        if m:
            sk.sendto(b"fs-" + port.encode(), addr(m[0]["connect"][port]))
            t, p = frame()
            f = parse(p) if t == 8 else None
            check("a datagram to formers[%s].connect[%s]: destination %s, port %s, unicast" % (ip, port, ip, port),
                  f is not None and f[1] == ip and f[3] == int(port) and f[4] == 0, (t, f))
    hosts60 = b.endpoint(0, [])["hosts"]
    report_address("0.0.0.0")
    check("0.0.0.0 is no held address: radio.formers unchanged",
          [x.get("ip") for x in b.endpoint(0, [])["radio"].get("formers") or []] == ["192.168.73.10", "192.168.73.50", "192.168.73.60"], b.held)
    # the image gives its address up (2026-12-14, after ek29): SIPR 0.0.0.0 is reported; radio.ip keeps .60 (the
    # bench's routing over a restart, after the 5a33f2a7 count at 99c7e81c), radio.former and current false record it
    ep0 = b.endpoint(0, [])["radio"]
    check("SIPR 0.0.0.0 after .60: radio.ip stays .60, radio.former .60, .60 no longer current, the hosts as before",
          ep0.get("ip") == "192.168.73.60" and (ep0.get("former") or {}).get("ip") == "192.168.73.60"
          and [(x.get("ip"), x.get("current")) for x in ep0.get("formers") or []] == [("192.168.73.10", False), ("192.168.73.50", False), ("192.168.73.60", False)]
          and b.endpoint(0, [])["hosts"] == hosts60, (ep0.get("ip"), ep0.get("former"), ep0.get("formers")))
    m = [x for x in ep0.get("formers") or [] if x.get("ip") == "192.168.73.60"]
    if m:
        sk.sendto(b"fs-60", addr(m[0]["connect"]["1024"]))
        t, p = frame()
        f = parse(p) if t == 8 else None
        check("a datagram to formers[.60].connect[1024] after the 0.0.0.0: destination .60, port 1024",
              f is not None and f[1] == "192.168.73.60" and f[3] == 1024, (t, f))
    sk.sendto(b"gu-60", addr(ep0["connect"]["1024"]))
    t, p = frame()
    f = parse(p) if t == 8 else None
    check("a datagram to connect[1024] while given up: destination .60 (radio.ip), as before 99c7e81c",
          f is not None and f[1] == "192.168.73.60" and f[3] == 1024, (t, f))
    report_address("192.168.73.60")
    ep6 = b.endpoint(0, [])["radio"]
    # a reply after the return (the bench's discovery after a RESTART): from connect[1024], to the bench's socket
    rp = struct.pack("!H", 1024) + socket.inet_aton(hosts60[0]["ip"]) + struct.pack("!H", sk.getsockname()[1]) + b"reply-60"
    chip.sendall(struct.pack("!BH", 1, len(rp)) + rp)
    sk.settimeout(2.0)
    try:
        rd, rsrc = sk.recvfrom(2048)
    except socket.timeout:
        rd, rsrc = None, None
    sk.settimeout(None)
    check("after the return to .60 a reply of the radio reaches the bench from connect[1024]",
          rd == b"reply-60" and rsrc is not None and "%s:%d" % rsrc == ep6["connect"]["1024"], (rd, rsrc))
    check("back to .60 after the 0.0.0.0: no move, radio.former .50 again, .60 current",
          (ep6.get("former") or {}).get("ip") == "192.168.73.50" and [x.get("current") for x in ep6.get("formers") or []] == [False, False, True],
          (ep6.get("former"), ep6.get("formers")))
    time.sleep(0.2)
    caps = [(s, dd, dp, x) for s, dd, dp, x in captured() if x.startswith(b"to-")]
    check("the capture records each datagram's destination as the frame gives it",
          [(dd, x) for _, dd, _, x in caps] == [("192.168.73.10", b"to-current"), ("255.255.255.255", b"to-limited"),
                                               ("192.168.73.10", b"to-former"), ("192.168.73.50", b"to-new")], caps)
    # MACRAW socket 0 (format v1.6): a frame the image sends (type 10) goes to the capture only; a frame
    # the bridge sends to the chip (type 11) carries the capture time and the frame as it is
    arp = bytes.fromhex("ffffffffffff" "020000007250" "0806" "0001080006040001" "020000007250" "00000000"
                        "000000000000" "a9fe0102")
    sk.settimeout(0.5)
    p = struct.pack("!Q", 1234) + arp
    chip.sendall(struct.pack("!BH", 10, len(p)) + p)
    t0 = time.time()
    while b.stats["frames_from_radio"] < 1 and time.time() - t0 < 3:
        time.sleep(0.01)
    try:
        leaked = sk.recv(2048)
    except socket.timeout:
        leaked = None
    time.sleep(0.2)
    raw = open(cap, "rb").read()
    check("a frame from MACRAW (type 10): in the capture as it is, onto no host socket",
          b.stats["frames_from_radio"] == 1 and arp in raw and leaked is None, (b.stats["frames_from_radio"], leaked))
    ok = b.send_frame(arp)
    t, p = frame()
    check("send_frame: type 11, the capture time then the frame as it is", ok and t == 11 and p[8:] == arp and len(p) == 8 + len(arp), (ok, t, p[8:20] if p else None))
finally:
    try:
        chip.close()
    except OSError:
        pass
    b.close()
print("bridge frames check: %s" % ("ALL PASS" if not fails else "FAILURES"))
sys.exit(1 if fails else 0)
