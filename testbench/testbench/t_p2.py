"""Tests of part B: discovery (B3), record (B4), session (B5), streams (B6), fields (B7),
register map (B8). Each test leaves the radio without a session. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import socket
import struct
import time

from .p2 import scale  # time_scale, read on p2.Host itself
from .p2 import radio_s  # host intervals in radio time (time_scale)
from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .p2 import Elapsed  # host and radio time windows (the host-clock audit, 2 Dec)
from .core import Ctx, Skip, test
from .p2 import *  # noqa: F401,F403


def host(ctx: Ctx) -> Host:
    return Host(ctx.net)


def idle(h: Host):
    h.stop()
    h.drain(0.05)


# ---------------- B3 discovery ----------------
@test("T-B3-01")
def t_b3_01(ctx):
    """B3.2: a request to the limited broadcast 255.255.255.255:1024 is answered with exactly one reply."""
    with host(ctx) as h:
        h.send(PORT_DISC, discovery(), "limited")  # Skip fixture:net.broadcast where the endpoint gives no way
        got = h.recv(1.0, PORT_DISC)
        ctx.eq("one reply to a discovery sent to 255.255.255.255:1024 (datagrams from port 1024 in 1 s)", len(got), 1)


@test("T-B3-03")
def t_b3_03(ctx):
    """B3.2: a request to the directed broadcast address of the radio's subnet is answered with exactly one reply."""
    with host(ctx) as h:
        h.send(PORT_DISC, discovery(), "directed")
        got = h.recv(1.0, PORT_DISC)
        ctx.eq("one reply to a discovery sent to the subnet's directed broadcast address (datagrams from port 1024 "
               "in 1 s)", len(got), 1)


@test("T-B3-02")
def t_b3_02(ctx):
    with host(ctx) as h:
        ctx.eq("one reply to a unicast discovery", len(h.discover(1.0)), 1)


@test("T-B3-04")
def t_b3_04(ctx):
    with host(ctx) as h:
        h.send(PORT_DISC, discovery())
        got = h.recv(0.5)
        ctx.check("reply from port 1024", got and all(p == 1024 for p, _, _ in got), str([p for p, _, _ in got]))


@test("T-B3-05", "T-B3-10", "T-B3-11", "T-B3-13", "T-B3-16", "T-B3-24")
def t_b3_reply_bytes(ctx):
    with host(ctx) as h:
        r = h.discover()
        if not ctx.check("a reply", len(r) == 1, f"{len(r)} replies on port 1024 within 0.5 s"):
            return
        d = r[0]
        ctx.eq("payload 60 bytes (B3.3)", len(d), 60)
        ctx.eq("bytes 0-3 zero", d[0:4], b"\0\0\0\0")
        ctx.eq("byte 11 board type 200", d[11], 200)
        ctx.eq("byte 12 protocol 44", d[12], 44)
        ctx.eq("bytes 14-19 zero", d[14:20], bytes(6))
        ctx.eq("bytes 24-59 zero", d[24:60], bytes(36))
        ctx.eq("byte 22 endian modes 0", d[22], 0)
        ctx.check("byte 4 not 0xFE/0xFF", d[4] in (2, 3), hex(d[4]))
        ctx.check("byte 11 not 254/255", d[11] not in (254, 255), f"byte 11 = {d[11]}")


@test("T-B3-06")
def t_b3_06(ctx):
    with host(ctx) as h:
        r = h.discover()
        ctx.eq("byte 4 idle", r[0][4] if r else None, 2)


@test("T-B3-07", "T-B3-22")
def t_b3_07(ctx):
    with host(ctx) as a, host(ctx) as b:
        a.start()
        radio_pause(0.05)  # host and radio time (the host-clock audit, 2 Dec)
        r = b.discover()
        ctx.eq("byte 4 for another host (port) while running", r[0][4] if r else None, 3)
        a.keepalive()
        r = a.discover()
        ctx.eq("byte 4 for the owner", r[0][4] if r else None, 2)
        idle(a)


@test("T-B3-08")
def t_b3_08(ctx):
    with host(ctx) as a:
        a.start()
        radio_pause(0.05)  # host and radio time (the host-clock audit, 2 Dec)
        r = a.discover()
        ctx.eq("byte 4 for the owner on the same port", r[0][4] if r else None, 2)
        idle(a)


@test("T-B3-12", "T-B3-30")
def t_b3_12(ctx):
    with host(ctx) as h:
        d = need_discovery(ctx, h)
        rec = need_record(ctx, h)
        fw = rec.get(0x08)
        if not ctx.check("record read", fw is not None, "fw_version (0x08) absent" if fw is None else hex(fw)):
            return
        maj, mino = fw >> 24, (fw >> 16) & 0xFF
        ctx.eq("byte 13 = major*10+minor (capped)", d[13], min(maj * 10 + mino, 255))
        ctx.eq("byte 12 = p2_version", d[12], rec.get(0x09))


@test("T-B3-14")
def t_b3_14(ctx):
    with host(ctx) as h:
        d = need_discovery(ctx, h)
        ctx.eq("byte 20: one DDC in this version (0004; Table B3-1)", d[20], 1)
        rec = need_record(ctx, h)
        ctx.eq("byte 20 = record num_ddc (B4.8)", d[20], rec[0x0E])


@test("T-B3-15", whole=True)
def t_b3_15(ctx):
    """B3.8: byte 21 is 1 (phase word), the record's dsp_clock_hz is 122 880 000, and the phase word
    2^32 x 7 100 000 / 122 880 000 in High Priority bytes 9-12 tunes DDC0 to 7.1 MHz within the resolution of
    the hardware clock. On an emulator that offers `fpga.frame` (v1.12), the tuning is judged at the FPGA: a 0x01
    configuration frame written after the session start carries the phase word of 7.1 MHz, within one step (the
    resolution), in a receive NCO word (HIS 80: big-endian words at offsets 1 and 5, both receive-path tuning
    words, f x 2^32 / 122.88 MHz; which of them drives DDC0 is open, F4-Q3, so either one counts). Elsewhere, and
    the frequency on the air, are needs-radio: f_clk is not measured (HIS 80), so that part is not run there and
    the test gives no pass."""
    with host(ctx) as h:
        d = need_discovery(ctx, h)
        ctx.eq("byte 21 = 1, phase word (B3.8; Table B3-1)", d[21], 1)
        rec = need_record(ctx, h)
        ctx.eq("record dsp_clock_hz = 122 880 000 (B3.8; B4.8)", rec.get(0x12), 122_880_000)
        if not ddc0_offered(ctx, h):
            ctx.part("DDC0 tuned to 7.1 MHz: DDC0 not offered (record streams bit 0 = 0; P-RX-2, B6.1)")
            return
        frame = _offered(ctx, "fpga.frame")
        writes0 = ctx.fixture("fpga.frame").get("writes", 0) if frame else 0
        h.start()  # General byte 37 bit [3] = 1, as byte 21; High Priority bytes 9-12 the phase word of 7.1 MHz
        h.recv_alive(0.3)
        ss = _stream_status(h)
        ctx.check("with the phase word of 7.1 MHz and General byte 37 bit [3] = 1: DDC0 not stopped for an "
                  "encoding mismatch (STREAM_STATUS reason not 13; B3.8)", ss is not None and ss & 0x7F != 13,
                  "no STREAM_STATUS" if ss is None else f"reason {ss & 0x7F}")
        if frame:
            want = phase(7.1e6)
            got = _frame_after(ctx, h, writes0)
            words = _nco_words(got)
            ctx.check(f"a 0x01 frame after the start carries the phase word of 7.1 MHz ({want:#010x}, within one step) "
                      "in a receive NCO word (offset 1 or 5; HIS 80; B3.8)",
                      words is not None and any(abs(w - want) <= 1 for w in words),
                      "no 0x01 frame written after the start" if got is None else
                      f"frame {got}: not 24 bytes" if words is None else
                      f"offset 1 {words[0]:#010x}, offset 5 {words[1]:#010x}")
        idle(h)
        if not frame:
            ctx.part("DDC0 tuned to 7.1 MHz within the resolution of the hardware clock: not run, no fixture here "
                     "shows the frequency DDC0 tunes (fpga.frame not offered; needs-radio)")


def _offered(ctx, op: str) -> bool:
    try:
        ctx.need(op)
        return True
    except Skip:
        return False


def _frame_after(ctx, h: Host, writes0: int, within_s: float = 1.0):
    """The hex of the first 0x01 frame written after `writes0` frames, read for up to `within_s` of radio time while
    the owner's socket is read (item 8); None if no new frame came."""
    e = Elapsed(within_s)
    while True:
        r = ctx.fixture("fpga.frame")
        if r.get("frame") and r.get("writes", 0) > writes0:
            return r["frame"]
        if not e.more():
            return None
        h.recv_alive(min(0.1, e.left()))


def _nco_words(frame_hex: str):
    """The two receive NCO words of a 0x01 frame (HIS 80: big-endian at byte offsets 1 and 5); None if not 24 bytes."""
    try:
        b = bytes.fromhex(frame_hex)
    except (TypeError, ValueError):
        return None
    if len(b) != 24:
        return None
    return struct.unpack(">I", b[1:5])[0], struct.unpack(">I", b[5:9])[0]


@test("T-B3-17")
def t_b3_17(ctx):
    with host(ctx) as h:
        h.send(PORT_DISC, general(b39=0x01))
        r = h.discover()
        ctx.check("answered, Big-Endian layout", len(r) == 1 and r[0][11] == 200, f"{len(r)} replies" + (f", byte 11 = {r[0][11]}" if r else ""))


@test("T-B3-18")
def t_b3_18(ctx):
    with host(ctx) as h:
        b = bytearray(b"\x11" * 60)
        b[4] = 2
        h.send(PORT_DISC, bytes(b))
        r = h.recv(0.5, PORT_DISC)
        ctx.eq("answered with non-zero bytes 5-59", len(r), 1)
        h.send(PORT_DISC, bytes(b[:5]))
        ctx.eq("answered with a 5-byte request", len(h.recv(0.5, PORT_DISC)), 1)


@test("T-B3-19")
def t_b3_19(ctx):
    """B3.1, B3.4: a discovery from a host that is not the owner, while the owner streams DDC0, is answered
    (byte 4 = 0x03) and does not interrupt the stream: DDC0's sequence numbers go on by one, without a restart."""
    other = ctx.net.host_index(True, 1)  # a second host inside the subnet; Skip fixture:net.hosts
    with host(ctx) as a, Host(ctx.net, other) as b:
        need_ddc0(ctx, a)
        a.start(192)
        ddc = [d for _, d, _ in a.recv_alive(0.3, PORT_DDC0)]
        if not ctx.check("DDC0 streams to the owner before the discoveries", len(ddc) > 0, f"{len(ddc)} packets in 0.3 s"):
            idle(a)
            return
        replies, n = [], 20
        for _ in range(n):  # one discovery every 100 ms from host B, within B3.2's rate limit (10 per second)
            b.send(PORT_DISC, discovery())
            ddc += [d for _, d, _ in a.recv_alive(0.1, PORT_DDC0)]
            replies += [d for _, d, _ in b.recv(0.01, PORT_DISC)]
        tail = [d for _, d, _ in a.recv_alive(0.3, PORT_DDC0)]
        ddc += tail
        replies += [d for _, d, _ in b.recv(0.2, PORT_DISC)]
        idle(a)
        ctx.eq(f"host B's {n} discoveries while A streams: one reply each", len(replies), n)
        ctx.all_of("byte 4 = 0x03 in each reply to host B (B3.4)", [r[4] for r in replies], lambda x: x == 3)
        seqs = [struct.unpack_from(">I", d)[0] for d in ddc]
        ctx.all_of("DDC0 not interrupted: its sequence numbers go on by one", list(zip(seqs, seqs[1:])),
                   lambda x: x[1] - x[0] == 1)
        ctx.at_least("DDC0 still streams after the discoveries", len(tail), what="DDC0 packets in 0.3 s")


@test("T-B3-20", "T-B11-03")
def t_b3_20(ctx):
    with host(ctx) as h:
        for cmd in (0x04, 0x05, 0x07, 0x7F):
            b = bytearray(264)
            b[4] = cmd
            h.send(PORT_DISC, bytes(b))
        none_for(ctx, h, "no reply to Erase/Program/unknown (datagrams in 0.5 s of radio time)", 0.5)
        ctx.eq("still answers discovery", len(h.discover()), 1)


@test("T-B3-21")
def t_b3_21(ctx):
    """Firmware rule: nothing answers outside Table B2-1 (B11.9). Over UDP we can only check
    that no datagram comes back; ICMP is not visible to an unprivileged socket."""
    closed = [1028, 1030, 1036, 1100, 7249, 7252, 50001]
    if ctx.net.connect:  # v1.3 mapping: only ports the runner maps are reachable
        closed = [p for p in closed if p in ctx.net.connect]
        if not closed:
            raise Skip("radio.connect maps no closed port; to test B11.9 the runner can map "
                       "closed ports too (for example 1028)")
    with host(ctx) as h:
        for p in closed:
            h.send(p, b"\0" * 64)
        got = h.recv(0.5)
        ctx.eq(f"no datagram from closed ports {closed}", [(p, len(d)) for p, d, _ in got], [])


@test("T-B3-26")
def t_b3_26(ctx):
    with host(ctx) as h:
        b = bytearray(60)
        b[4] = 0x03
        b[5:11] = bytes.fromhex("0affffffff01")
        b[11:15] = bytes([127, 0, 0, 99])
        h.send(PORT_DISC, bytes(b))
        none_for(ctx, h, "Set IP with another MAC: no reply (datagrams in 0.5 s of radio time)", 0.5)
        ctx.eq("address unchanged", len(h.discover()), 1)


@test("T-B3-31")
def t_b3_31(ctx):
    with host(ctx) as h:
        for _ in range(100):
            h.send(PORT_DISC, discovery())
        got = h.recv(1.0, PORT_DISC)
        ctx.check("at most 10 replies per second per source", 1 <= len(got) <= 10, f"{len(got)} replies")


@test("T-B3-33")
def t_b3_33(ctx):
    try:
        h = Host(ctx.net, port=1024)
    except OSError as e:
        raise Skip(f"cannot bind source port 1024 here: {e}")
    with h:
        h.send(PORT_DISC, discovery())
        none_for(ctx, h, "no reply to a discovery from source port 1024 (datagrams in 0.5 s of radio time)", 0.5)
    with host(ctx) as h2:  # liveness: the same request from another port is answered
        ctx.eq("a discovery from another port is answered", len(h2.discover()), 1)


# ---------------- B4 record ----------------
@test("T-B4-01", "T-B4-02", "T-B4-03", "T-B4-12")
def t_b4_record(ctx):
    with host(ctx) as h:
        pr = h.cap_request()
        if not ctx.check("record answered in one packet", pr is not None, "no answer to CAP_REQUEST (with one retry after 1 s)"):
            return
        rec = record_of(pr[1:])
        ctx.eq("echo first", pr[0], (CAP_REQUEST, 1))
        ctx.eq("cap_magic", rec.get(0), 0x47373235)
        ctx.eq("cap_version 1.2", rec.get(1), 0x00010002)
        ctx.eq("cap_length 208", rec.get(2), 208)
        ctx.eq("cap_length = registers sent", len(rec), rec.get(2))
        ctx.eq("regmap_version 1.0", rec.get(3), 0x00010000)
        name = b"".join(struct.pack(">I", rec.get(i, 0)) for i in range(4, 8)).rstrip(b"\0")
        ctx.eq("product_name", name, b"G7250-P2")
        ctx.eq("mgmt", rec.get(0x52), 0x1C530001)
        ctx.eq("dsp_clock_hz", rec.get(0x12), 122_880_000)
        ctx.eq("link 100", rec.get(0x54) & 0xFFFF, 100)
        # 0142: 0, or 48 only on an image whose run setting it is named (the emulator keying and DDC0 build, Annex P)
        k = rec.get(0xCF)
        ctx.check("ddc0_keyed_max (0xCF) is 0 or 48 (0142)", k in (0, 48), f"{k}")
        if k == 48:
            ctx.check("information (not judged): ddc0_keyed_max 48 needs a named run on the emulator keying and DDC0 "
                      "build (Annex P)", True, "48")


@test("T-B4-04", "T-B4-13")
def t_b4_04(ctx):
    with host(ctx) as h, host(ctx) as other:
        pr = h.cap_request()
        ctx.check("answered to its source", pr is not None, "no answer to CAP_REQUEST at the request's source" if pr is None else "answered")
        d = other.discover()
        ctx.eq("no session started (discovery byte 4)", d[0][4] if d else None, 2)
        h.send(PORT_REG, regs([(KEYED_TIMEOUT, 200)]))
        ws = write_status(sum((parse_regs(x) for _, x, _ in h.recv(0.3, PORT_REG)), []))
        ctx.check("still not the owner", any(r == "NOT_OWNER" for _, _, r in ws), str(ws))


@test("T-B4-06")
def t_b4_06(ctx):
    with host(ctx) as h:
        h.start()
        radio_pause(0.05)  # host and radio time (the host-clock audit, 2 Dec)
        h.drain(0.1)
        ans = h.write([(0x0000, 0x12345678), (0x0020, 0xFFFFFFFF)])
        ctx.eq("magic answered unchanged", value(ans, 0x0000), 0x47373235)
        ws = write_status(ans)
        ctx.check("READ_ONLY for both", [r for _, _, r in ws] == ["READ_ONLY", "READ_ONLY"], str(ws))
        idle(h)


@test("T-B4-07")
def t_b4_07(ctx):
    with host(ctx) as h:
        h.start()
        got = h.recv(0.5, PORT_REG)
        # by register: the record may come in parts (0059), only the first holds register 0
        recs = [d for _, d, _ in got if any(a == 0 and v == 0x47373235 for a, v in parse_regs(d))]
        ctx.eq("unasked record once at session start", len(recs), 1)
        h.send(PORT_DISC, general())
        got = h.recv(0.3, PORT_REG)
        recs = [d for _, d, _ in got if any(a == 0 and v == 0x47373235 for a, v in parse_regs(d))]
        ctx.eq("not again on the next General", len(recs), 0)
        idle(h)


@test("T-B4-10")
def t_b4_10(ctx):
    with host(ctx) as h:
        rec = need_record(ctx, h)
        n_rx = rec[0x13]
        ctx.all_of("unused rx_range pairs zero", [(hex(0x14 + i), rec[0x14 + i]) for i in range(2 * n_rx, 8)], lambda x: x[1] == 0)
        n_tx = rec[0x21]
        ctx.all_of("unused tx_band entries zero", [(hex(0x22 + i), rec[0x22 + i]) for i in range(3 * n_tx, 48)], lambda x: x[1] == 0)
        ctx.eq("ddc_rates bits 4, 5 zero (no 768/1536)", rec[0x10] & 0x30, 0)
        ctx.eq("streams bit 2 DDC audio zero", rec[0x0C] & 0x4, 0)


@test("T-B4-11")
def t_b4_11(ctx):
    with host(ctx) as h:
        ans = h.write([(CAP_REQUEST, 2)], 0.5)
        ctx.check("no record", value(ans, 0x0000) is None, "record register 0x00 in the answer" if value(ans, 0x0000) is not None else "no record")
        ctx.check("BAD_VALUE", any(r == "BAD_VALUE" for _, _, r in write_status(ans)), str(write_status(ans)))


@test("T-B4-17")
def t_b4_17(ctx):
    with host(ctx) as h:
        ctx.check("first answered", h.cap_request(retry=False) is not None, "no answer within 0.5 s")
        radio_pause(0.2)  # host and radio time (the host-clock audit, 2 Dec)
        ctx.check("repeat after 200 ms dropped", h.cap_request(0.3, retry=False) is None, "answered")
        radio_pause(0.6)  # host and radio time (the host-clock audit, 2 Dec)
        ctx.check("repeat after 1 s answered", h.cap_request(retry=False) is not None, "no answer within 0.5 s")


CAP_MAGIC = 0x47373235


def is_record(d: bytes) -> bool:
    """A register packet holding the record's first register (cap_magic): a CAP_REQUEST answer or an unasked record
    (its first part, 0059)."""
    return any(a == 0 and v == CAP_MAGIC for a, v in parse_regs(d))


def is_cap_answer(d: bytes) -> bool:
    """A CAP_REQUEST answer: the echo of the (CAP_REQUEST, 1) pair first (B4.4 item 1)."""
    pr = parse_regs(d)
    return bool(pr) and pr[0] == (CAP_REQUEST, 1)


def record_regs(packets) -> dict:
    """Every record register (address below 0x0100) in the given register packets, parts merged (0059)."""
    return {a: v for d in packets for a, v in parse_regs(d) if a < 0x0100}


def most_in_window(ts: list[float], window: float) -> int:
    """The most of ts in any span shorter than `window` (s)."""
    ts, best, j = sorted(ts), 0, 0
    for i in range(len(ts)):
        while ts[i] - ts[j] >= window:
            j += 1
        best = max(best, i - j + 1)
    return best


@test("T-B4-05")
def t_b4_05(ctx):
    """A CAP_REQUEST from host B while host A runs does not disturb A's session or arm (B4; B4.5: a request-only
    packet is not C&C): B gets the record, A's status packets go on, A stays the owner (its register write is accepted,
    B's gets NOT_OWNER; discovery says busy); A's arm stays where TX is unlocked, else that half is a part."""
    from .t_emu_a3 import arm, up
    with host(ctx) as a, host(ctx) as b:
        pairs = up(a, mode_class=1)  # PA enable and TX_MODE_CLASS 1: an arm needs both (NO_MODE_CLASS otherwise)
        unlocked = bool(record_of(pairs).get(0x20, 0) >> 4 & 1)
        armed = False
        if unlocked:
            st = arm(ctx, a, pairs)
            armed = ctx.check("A armed (TX unlocked here)", st is not None and st[0] == 1, f"{st}")
        else:
            ctx.part("A's arm undisturbed by B's CAP_REQUEST: TX locked here (record tx bit 4 = 0), no arm")
        before = len(a.recv_alive(0.3, PORT_DDC))
        pr = b.cap_request()
        ctx.check("B's CAP_REQUEST answered to B with the record", pr is not None and record_of(pr[1:]).get(0) == CAP_MAGIC,
                  "no answer" if pr is None else f"{len(pr)} pairs")
        after = len(a.recv_alive(0.5, PORT_DDC))
        ctx.check("A's status packets go on across B's request (0.3 s before, 0.5 s after)", before >= 3 and after >= 5,
                  f"{before} before, {after} after")
        d = b.discover()
        ctx.eq("A's session still runs (discovery byte 4 = 3, busy)", d[0][4] if d else None, 3)
        ws_a = write_status(a.write([(KEYED_TIMEOUT, 300)]))
        ctx.check("A is still the owner (its write accepted, no NOT_OWNER)", not any(r == "NOT_OWNER" for _, _, r in ws_a),
                  str(ws_a))
        b.send(PORT_REG, regs([(KEYED_TIMEOUT, 200)]))
        ws_b = write_status(sum((parse_regs(x) for _, x, _ in b.recv(0.3, PORT_REG)), []))
        ctx.check("B is not the owner (NOT_OWNER)", any(r == "NOT_OWNER" for _, _, r in ws_b), str(ws_b))
        if armed:
            st = value(a.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)
            ctx.eq("A's arm stays (TX_ARM_STATE [3:0] = 1)", None if st is None else st & 0xF, 1)
        idle(a)


@test("T-B4-08")
def t_b4_08(ctx):
    """The record does not change during a session (B4.7): the unasked record at the session start (its parts merged)
    equals the owner's CAP_REQUEST answer after a DDC0 retune, a rate change and a register write in the same
    session."""
    with host(ctx) as h:
        h.start()
        first = record_regs(d for _, d, _ in h.recv(0.3, PORT_REG))
        if not ctx.check("the unasked record at the session start", first.get(0) == CAP_MAGIC and len(first) == first.get(2),
                         f"{len(first)} registers, cap_length {first.get(2)}"):
            idle(h)
            return
        h.keepalive(ddc0_hz=7.2e6)
        h.send(PORT_DDC, ddc_specific(96))
        h.write([(KEYED_TIMEOUT, 300)])
        h.recv_alive(0.3)
        pr = h.cap_request()
        later = record_of(pr[1:]) if pr else {}
        ctx.check("the owner's CAP_REQUEST later in the session answered", bool(later), "no answer")
        diff = sorted(a for a in set(first) | set(later) if first.get(a) != later.get(a))
        ctx.check("the record is the same as at the session start", bool(later) and not diff,
                  f"registers that differ: {[hex(a) for a in diff[:8]]}")
        idle(h)


@test("T-B4-14")
def t_b4_14(ctx):
    """CAP_REQUESTs from a non-owner source at 10 per second are answered at most once per second; from 20 sources at
    most 10 answers per second in total (B11.14, B4.4 item 3); requests above that are dropped and counted
    (cap_rate_drop). The answers' times are the radio's send times (net.log) on the emulator."""
    from .t_a2 import floor_of, netlog_start, send_times
    from .t_b5_more import stats_now
    logged = netlog_start(ctx)
    drop0 = stats_now(ctx).get("cap_rate_drop", 0)
    radio_pause(1.1)  # earlier requests' allowance
    with host(ctx) as h:
        got, e = [], Elapsed(3.0)
        while e.more():
            h.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
            got += h.recv(min(0.1, e.left()), PORT_REG)
        ans = [(t, d) for _, d, t in got if is_cap_answer(d)]
        ctx.check("one source at 10 per second for 3 s: answered", bool(ans), f"{len(ans)} answers")
        r = send_times(ctx, "one source: at most once per second", ans, h.port, logged)
        if r:
            ts, basis = r
            gaps = [y - x for x, y in zip(ts, ts[1:])]
            ctx.check("one source: at most one answer per second", all(g >= floor_of(basis, 1.0) for g in gaps),
                      f"{len(ts)} answers, gaps {[round(g, 3) for g in gaps]} s ({basis})")
    radio_pause(1.1)
    hs = []
    try:
        for _ in range(20):
            hs.append(Host(ctx.net))
        got = {h.port: [] for h in hs}
        e = Elapsed(2.0)
        while e.more():
            for h in hs:
                h.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
            for h in hs:
                got[h.port] += [(t, d) for _, d, t in h.recv(0.004, PORT_REG) if is_cap_answer(d)]
        for h in hs:
            got[h.port] += [(t, d) for _, d, t in h.recv(0.05, PORT_REG) if is_cap_answer(d)]
    finally:
        for h in hs:
            h.close()
    all_ts, basis = [], None
    for port, ans in got.items():
        r = send_times(ctx, f"20 sources: the answers to port {port}", ans, port, logged)
        if r is None:
            return
        all_ts += r[0]
        basis = r[1]
    ctx.check("20 sources at 10 per second for 2 s: answered", bool(all_ts), f"{len(all_ts)} answers")
    if basis:
        w = 1.0 - (0.001 if basis.startswith("net.log") else 0.1)
        most = most_in_window(all_ts, w)
        ctx.check("20 sources: at most 10 answers per second in total", most <= 10,
                  f"{most} in the busiest {w:g} s, {len(all_ts)} in all ({basis})")
    ctx.check("the requests above the limit dropped and counted (GET_STATS cap_rate_drop rose)",
              stats_now(ctx).get("cap_rate_drop", 0) > drop0, f"cap_rate_drop from {drop0}")


@test("T-B4-15")
def t_b4_15(ctx):
    """General packets from a source without a session get no record (B4.4 item 2: the set-up phase); under a
    takeover ping-pong between two hosts (a General packet from each in turn every 200 ms for 3 s) the unasked record
    reaches each destination at most once per second (B11.14), and at least once."""
    from .t_a2 import floor_of, netlog_start, send_times
    with host(ctx) as x:
        got = []
        for _ in range(5):
            x.send(PORT_DISC, general())
            got += x.recv(0.2, PORT_REG)
        ctx.eq("General packets while no session runs: no record", sum(1 for _, d, _ in got if is_record(d)), 0)
    radio_pause(1.1)
    logged = netlog_start(ctx)
    with host(ctx) as a, host(ctx) as b:
        a.start()
        recs = {a.port: [], b.port: []}
        e, turn = Elapsed(3.0), 0
        while e.more():
            (b if turn % 2 == 0 else a).send(PORT_DISC, general())
            turn += 1
            for h in (a, b):
                recs[h.port] += [(t, d) for _, d, t in h.recv(0.1, PORT_REG) if is_record(d)]
        for h in (a, b):
            recs[h.port] += [(t, d) for _, d, t in h.recv(0.1, PORT_REG) if is_record(d)]
        for name, h in (("A", a), ("B", b)):
            ans = recs[h.port]
            ctx.check(f"ping-pong: the unasked record reaches {name}", bool(ans), f"{len(ans)} records")
            r = send_times(ctx, f"ping-pong: the records to {name}", ans, h.port, logged)
            if r:
                ts, basis = r
                gaps = [y - x for x, y in zip(ts, ts[1:])]
                ctx.check(f"ping-pong: the records to {name} at most once per second",
                          all(g >= floor_of(basis, 1.0) for g in gaps), f"gaps {[round(g, 3) for g in gaps]} s ({basis})")
        a.stop()
        b.stop()


# ---------------- B5 session ----------------
CC_PORTS = (1024, 1025, 1026, 1027)  # C&C to the radio: General, DDC-, DUC-specific, High Priority


def netlog_on(ctx) -> bool:
    if "net.log" in ctx.endpoint.get("fixtures", []):
        ctx.fixture("net.log", action="start")
        return True
    return False


def netlog_entries(ctx) -> list:
    """Every net.log entry since net.log start (v1.6)."""
    entries: list = []
    for _ in range(1000):
        r = ctx.fixture("net.log", action="read", **{"from": len(entries)}) or {}
        entries += r.get("entries", [])
        if len(entries) >= r.get("count", 0):
            break
    return entries


def status_after_last_cc(entries: list, port: int, window_us: int = 200_000) -> int:
    """From net.log: the status packets (1025) the radio sent to the host port within window_us
    of radio time after the last C&C packet it received from that port."""
    mine = lambda x: str(x.get("peer", "")).endswith(f":{port}")
    cc = [x["t_us"] for x in entries if x.get("dir") == "to_radio" and x.get("radio_port") in CC_PORTS and mine(x)]
    if not cc:
        return 0
    t = max(cc)
    return len([x for x in entries if x.get("dir") == "from_radio" and x.get("radio_port") == 1025 and mine(x)
                and t < x["t_us"] <= t + window_us])


def standby_gap_ms(ctx, h: Host) -> float | None:
    """From net.log (emulated time): the last C&C packet the radio received from h to the last
    stream packet (status 1025, DDC0 1035) it sent to h."""
    entries = netlog_entries(ctx)
    mine = lambda e: str(e.get("peer", "")).endswith(f":{h.port}")
    cc = [e["t_us"] for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") in CC_PORTS and mine(e)]
    st = [e["t_us"] for e in entries if e.get("dir") == "from_radio" and e.get("radio_port") in (1025, 1035) and mine(e)]
    if not cc or not st:
        return None
    return (max(st) - max(cc)) / 1000


def judge_standby(ctx, h: Host, label: str, host_gap_s: float | None, netlog: bool):
    """Standby within 1100 ms of the last C&C (B5.6): in emulated time from net.log where
    offered, else on the host clock with the emulated/wall ratio noted."""
    if netlog:
        g = standby_gap_ms(ctx, h)
        ctx.check(f"{label}: the last stream packet within 1100 ms of the last C&C (net.log, emulated)",
                  g is not None and g <= 1100, f"{g:.0f} ms" if g is not None else "no C&C or stream entry in net.log")
        return
    ts = ctx.endpoint.get("time_scale")
    ctx.check(f"{label}: within 1100 ms of the last C&C (host clock" + (f", emulated/wall {ts}" if ts else "") + ")",
              host_gap_s is not None and radio_s(host_gap_s) <= 1.15, f"{host_gap_s} s"
              + (f" host, {radio_s(host_gap_s):.3f} s at time_scale {scale():g}" if scale() != 1 else ""))


@test("T-B5-01")
def t_b5_01(ctx):
    with host(ctx) as h:
        netlog = netlog_on(ctx)
        h.start()
        radio_pause(0.2)  # host and radio time (the host-clock audit, 2 Dec)
        h.drain(0.01)
        got = h.recv(1.6)
        last = max((t for p, _, t in got if p in (PORT_DDC0, PORT_DDC)), default=None)
        first = min((t for p, _, t in got), default=None)
        judge_standby(ctx, h, "streams stop after the watchdog", None if last is None else round(last - first, 3), netlog)
        d = h.discover()
        ctx.eq("standby: discovery byte 4", d[0][4] if d else None, 2)


WATCHDOG_MS, WD_MARGIN_MS = 1000, 100  # B5.6; the margin as the standby check (1100 ms)


def judge_b5_02(entries: list, port: int) -> tuple[int | None, float | None]:
    """From net.log (radio time): the status packets (1025) sent to the host port later than the last
    C&C it received from that port + 1100 ms, and how far (ms) the register packets (7250) from that
    port reach past that point. (None, None) without a C&C entry."""
    mine = lambda x: str(x.get("peer", "")).endswith(f":{port}")
    cc = [x["t_us"] for x in entries if x.get("dir") == "to_radio" and x.get("radio_port") in CC_PORTS and mine(x)]
    if not cc:
        return None, None
    edge = max(cc) + (WATCHDOG_MS + WD_MARGIN_MS) * 1000
    regs_ = [x["t_us"] for x in entries if x.get("dir") == "to_radio" and x.get("radio_port") == PORT_REG and mine(x)]
    late = len([x for x in entries if x.get("dir") == "from_radio" and x.get("radio_port") == PORT_DDC and mine(x) and x["t_us"] > edge])
    return late, ((max(regs_) - edge) / 1000 if regs_ else None)


@test("T-B5-02")
def t_b5_02(ctx):
    """B5.6: memory-mapped packets do not feed the watchdog. Judged in radio time: from net.log where
    offered, else after 1.5 s of radio time (time.wait), else on the host clock."""
    from .t_a3 import wait_radio
    with host(ctx) as h:
        netlog = netlog_on(ctx)
        h.start()
        # liveness first: a radio that answers nothing would pass the negative check below
        if not ctx.at_least("session started (status packets)", len(h.recv(0.2, PORT_DDC)), what="status packets in 0.2 s"):
            return
        write = lambda: h.send(PORT_REG, regs([(KEYED_TIMEOUT, 500)]))
        if netlog:
            # register packets every 100 ms of radio time until they reach 300 ms past the last C&C + 1100 ms
            reach = None
            for _ in range(200):
                wait_radio(ctx, 100)
                write()
                late, reach = judge_b5_02(netlog_entries(ctx), h.port)
                if reach is not None and reach >= 300:
                    break
            h.drain(0.05)
            late, reach = judge_b5_02(netlog_entries(ctx), h.port)
            if not ctx.check("the register packets reach 300 ms past the watchdog window (net.log, radio time)",
                             reach is not None and reach >= 300, f"{reach} ms past the last C&C + 1100 ms"):
                return
            ctx.eq("memory-mapped packets alone do not keep the session: no status packet later than 1100 ms after the last "
                   "C&C (net.log, radio time)", late, 0)
            return
        for _ in range(15):
            wait_radio(ctx, 100)  # radio time where time.wait is offered
            write()
        h.drain(0.05)
        got = h.recv(0.3, PORT_DDC)
        if "time.wait" not in ctx.endpoint.get("fixtures", []) and ctx.kind == "emulator":
            ctx.notes.append("T-B5-02 on the host clock: no net.log and no time.wait (the emulator may run slower than the host)")
        ctx.eq("memory-mapped packets alone do not keep the session (status packets after 1.5 s)", len(got), 0)


@test("T-B5-05")
def t_b5_05(ctx):
    with host(ctx) as a, host(ctx) as a2:
        a.start()
        radio_pause(0.05)  # host and radio time (the host-clock audit, 2 Dec)
        a2.keepalive()
        radio_pause(0.05)  # host and radio time (the host-clock audit, 2 Dec)
        d = a.discover()
        ctx.eq("old port is no longer the owner", d[0][4] if d else None, 3)
        idle(a2)


@test("T-B5-10")
def t_b5_10(ctx):
    from .t_a3 import wait_radio
    with host(ctx) as h:
        netlog = netlog_on(ctx)
        h.start()
        for _ in range(3):
            wait_radio(ctx, 900)  # 900 ms of radio time (time.wait), else of host time
            h.keepalive()
        if netlog:
            # in radio time: status packets (1025) the radio sent to h within 200 ms after the
            # last C&C it received from h (net.log); host time only as the fallback
            wait_radio(ctx, 250)
            n = status_after_last_cc(netlog_entries(ctx), h.port)
            ctx.at_least("session kept with C&C every 900 ms (net.log, radio time)", n,
                         what="status packets within 200 ms of radio time after the last C&C")
        else:
            h.drain(0.01)
            ctx.at_least("session kept with C&C every 900 ms", len(h.recv(0.2, PORT_DDC)), what="status packets in 0.2 s")
        t0 = time.monotonic()
        got = h.recv(1.5 if not netlog else 3.0, PORT_DDC)
        last = max((t for _, _, t in got), default=t0)
        judge_standby(ctx, h, "standby", round(last - t0, 3), netlog)


@test("T-B5-11")
def t_b5_11(ctx):
    with host(ctx) as h:
        need_ddc0(ctx, h)
        h.send(PORT_DDC, ddc_specific(192))
        h.keepalive()
        got = h.recv(0.3, PORT_DDC0)
        ctx.check("DDC0 to the sender without a discovery", len(got) > 0, f"{len(got)} packets")
        idle(h)


# ---------------- B6 streams ----------------
@test("T-B6-01")
def t_b6_01(ctx):
    with host(ctx) as h:
        h.send(PORT_DISC, general())
        h.send(PORT_DDC, ddc_specific(192))
        ctx.eq("no DDC0 before run (packets in 0.3 s)", len(h.recv(0.3, PORT_DDC0)), 0)
        h.keepalive()  # liveness: the same set-up with run starts the session
        if ddc0_offered(ctx, h):
            ctx.at_least("DDC0 after run", len(h.recv(0.3, PORT_DDC0)), what="DDC0 packets in 0.3 s")
        else:  # before P-RX-2 the session runs without DDC0 (B6.1)
            ss = _stream_status(h)
            ctx.eq("after run, before P-RX-2: DDC0 reason 2 (not offered)", None if ss is None else ss & 0x7F, 2)
        idle(h)


@test("T-B6-02", "T-B6-03", "T-B6-04", "T-B6-05", "T-B6-25")
def t_b6_stream(ctx):
    with host(ctx) as h, host(ctx) as disc:
        need_ddc0(ctx, h)
        disc.discover()
        h.start(192)
        got = h.recv(0.6)
        ddc = [(d, t) for p, d, t in got if p == PORT_DDC0]
        if not ctx.check("DDC0 packets from port 1035 to the session socket", len(ddc) > 50, f"{len(ddc)}"):
            idle(h)
            return
        ctx.all_of("every payload 1444 bytes", [len(d) for d, _ in ddc], lambda n: n == 1444)
        ctx.all_of("bytes 12-13 = 24, 14-15 = 238", [struct.unpack_from(">HH", d, 12) for d, _ in ddc],
                   lambda x: x == (24, 238))
        seqs = [struct.unpack_from(">I", d)[0] for d, _ in ddc]
        ctx.eq("sequence starts at 0", seqs[0], 0)
        ctx.all_of("increments by one", list(zip(seqs, seqs[1:])), lambda x: x[1] - x[0] == 1)
        ports = {p for p, _, _ in got}
        ctx.check("only ports of B2.4a", ports <= {1025, 1035, 7250}, str(sorted(ports)))
        idle(h)


@test("T-B6-06")
def t_b6_06(ctx):
    with host(ctx) as h:
        need_ddc0(ctx, h)
        h.start()
        h.recv(0.2)
        h.stop()
        h.drain(0.1)
        h.start()
        got = h.recv(0.2, PORT_DDC0)
        ctx.eq("sequence 0 after stop and run", struct.unpack_from(">I", got[0][1])[0] if got else None, 0)
        idle(h)


@test("T-B6-08")
def t_b6_08(ctx):
    with host(ctx) as h:
        need_ddc0(ctx, h)
        h.start(48)
        h.recv_alive(0.2)
        got = h.recv_alive(1.0, PORT_DDC0)
        want = 48000 / 238
        ctx.check("packet rate = rate/238 (±10 %)", abs(len(got) - want) < 0.1 * want, f"{len(got)} in 1 s, want {want:.0f}")
        idle(h)


def _stream_status(h: Host, timeout=0.3):
    """Read STREAM_STATUS: a push comes only on change, so read it by writing it (B8.4a)."""
    h.recv(0.05)
    return value(h.write([(STREAM_STATUS, 0)], timeout), STREAM_STATUS)


@test("T-B6-10")
def t_b6_10(ctx):
    with host(ctx) as h:
        h.start(192)
        h.recv(0.1)
        rec = need_record(ctx, h)
        offered = bool(rec[0x0C] & 1)
        want = 3 if offered else 2  # before P-RX-2 reason 2 comes before 3 (Table B8-3 order; 0042)
        mask = rec.get(0x10, 0)
        bits = {48: 0, 96: 1, 192: 2, 384: 3}
        rates = [r for r, b in bits.items() if not mask >> b & 1] + [768, 1536, 100]
        for rate in rates:
            h.send(PORT_DDC, ddc_specific(rate))
            ss = _stream_status(h)
            h.drain(0.05)
            none_for(ctx, h, f"rate {rate}: DDC0 stops (no packets in 0.15 s of radio time)", 0.15, PORT_DDC0)
            ctx.eq(f"rate {rate}: reason {want}", None if ss is None else ss & 0x7F, want)
            h.keepalive()
        if offered:
            h.send(PORT_DDC, ddc_specific(96))
            h.drain(0.05)
            ctx.at_least("valid rate resumes", len(h.recv(0.2, PORT_DDC0)), what="DDC0 packets in 0.2 s")
        else:
            ctx.notes.append("before P-RX-2: reason 2 checked; the resume part needs P-RX-2")
        idle(h)


@test("T-B6-13")
def t_b6_13(ctx):
    with host(ctx) as h:
        need_ddc0(ctx, h)
        h.start(192)
        h.recv(0.1)
        h.send(PORT_DDC, ddc_specific(192, enable=False))
        h.drain(0.05)
        none_for(ctx, h, "enable bit clear stops DDC0 (no packets in 0.2 s of radio time)", 0.2, PORT_DDC0)
        h.send(PORT_DDC, ddc_specific(192))
        ctx.at_least("set resumes", len(h.recv(0.2, PORT_DDC0)), what="DDC0 packets in 0.2 s")
        idle(h)


def ddc0_seqs(got) -> list[int]:
    """The sequence numbers of the DDC0 packets among recv() tuples, in the order received."""
    return [struct.unpack_from(">I", d)[0] for p, d, _ in got if p == PORT_DDC0]


def resumes_after(before: list[int], after: list[int]) -> tuple[bool, str]:
    """B2.7, B11.7 (spec 5c48f8e): the first packet after a resume carries the number after the last one sent, no skip
    and no restart."""
    if not before or not after:
        return False, f"{len(before)} packets before, {len(after)} after"
    return after[0] == (before[-1] + 1) % 2**32, f"last {before[-1]}, first after {after[0]}"


@test("T-B6-24")
def t_b6_24(ctx):
    """The DDC0 counter does not restart on a rate change, nor on a resume after a refusal or after DDC-specific byte 7
    bit [0] was cleared; on such a resume (also with the rate changed during the stop) and on a restart by the same
    host after a watchdog standby the first packet carries the number after the last one sent, no skip (B6, B2.7,
    B11.7; spec 5c48f8e). A rate change while running may skip (T-B11-17): only no restart is judged there."""
    with host(ctx) as h:
        need_ddc0(ctx, h)
        mask = need_record(ctx, h).get(0x10, 0)
        rates = [r for r, b in ((48, 0), (96, 1), (192, 2), (384, 3)) if mask >> b & 1]
        start = 192 if 192 in rates else rates[0]
        other = next((r for r in rates if r != start), None)
        h.start(start)
        s0 = ddc0_seqs(h.recv_alive(0.3, PORT_DDC0))
        if other is not None:
            h.send(PORT_DDC, ddc_specific(other))
            s1 = ddc0_seqs(h.recv_alive(0.3, PORT_DDC0))
            ctx.check("a rate change while running: the counter does not restart (later numbers only)",
                      bool(s0 and s1) and s1[0] > s0[-1], f"last {s0[-1:]}, first after {s1[:1]}")
            h.send(PORT_DDC, ddc_specific(start))
            h.recv_alive(0.2)
        else:
            ctx.part(f"a rate change: fewer than two offered rates ({rates})")

        def stop_resume(label, stop, resume):
            before = ddc0_seqs(h.recv_alive(0.2, PORT_DDC0))
            stop()
            before += ddc0_seqs(h.recv_alive(0.2, PORT_DDC0))  # the packets in flight at the stop
            none = ddc0_seqs(h.recv_alive(0.2, PORT_DDC0))
            ctx.eq(f"{label}: DDC0 stopped", none, [])
            resume()
            ok, why = resumes_after(before, ddc0_seqs(h.recv_alive(0.3, PORT_DDC0)))
            ctx.check(f"{label}: the first packet after the resume carries the number after the last one, no skip", ok, why)

        stop_resume("a refusal (an unoffered rate, 768 ksps)", lambda: h.send(PORT_DDC, ddc_specific(768)),
                    lambda: h.send(PORT_DDC, ddc_specific(start)))
        stop_resume("DDC-specific byte 7 bit [0] cleared", lambda: h.send(PORT_DDC, ddc_specific(start, enable=False)),
                    lambda: h.send(PORT_DDC, ddc_specific(start)))
        if other is not None:
            stop_resume("byte 7 bit [0] cleared, resumed at another rate",
                        lambda: h.send(PORT_DDC, ddc_specific(start, enable=False)),
                        lambda: h.send(PORT_DDC, ddc_specific(other)))
        # the same host's restart after a watchdog standby (B5.4: the session's settings and counters kept)
        before = ddc0_seqs(h.recv_alive(0.2, PORT_DDC0))
        h.running = False
        before += ddc0_seqs(h.recv(0.2, PORT_DDC0))
        radio_pause(1.3)  # no C&C: the watchdog's standby
        before += ddc0_seqs(h.recv(0.2, PORT_DDC0))  # the packets sent before the standby, held in the socket meanwhile
        ctx.eq("no C&C for 1.3 s: DDC0 stopped (watchdog standby)", ddc0_seqs(h.recv(0.2, PORT_DDC0)), [])
        h.send(PORT_HP, high_priority(run=True))
        h.running = True
        ok, why = resumes_after(before, ddc0_seqs(h.recv_alive(0.3, PORT_DDC0)))
        ctx.check("the same host's restart after the standby: the first packet carries the number after the last one",
                  ok, why)
        idle(h)


@test("T-B6-18", "T-B6-19", "T-B6-20", "T-B7-04")
def t_b6_refusals(ctx):
    # before P-RX-2 the sample size gives reason 2 (2 before 4), the General-packet refusals keep
    # their reasons (they come before 2; Table B8-3 order, 0042)
    with host(ctx) as h0:
        size_reason = 4 if ddc0_offered(ctx, h0) else 2
    cases = [("sample size 16", lambda h: h.send(PORT_DDC, ddc_specific(192, size=16)), size_reason),
             ("byte 39 little-endian", lambda h: h.send(PORT_DISC, general(b39=0x02)), 5),
             ("byte 37 time stamp", lambda h: h.send(PORT_DISC, general(b37=0x09)), 6),
             ("byte 37 VNA", lambda h: h.send(PORT_DISC, general(b37=0x0C)), 11)]
    for name, act, reason in cases:
        with host(ctx) as h:
            h.start(192)
            h.recv(0.1)
            act(h)
            ss = _stream_status(h)
            h.drain(0.05)
            none_for(ctx, h, f"{name}: DDC0 stops (no packets in 0.15 s of radio time)", 0.15, PORT_DDC0)
            ctx.eq(f"{name}: reason", None if ss is None else ss & 0x7F, reason)
            idle(h)


@test("T-B6-26")
def t_b6_26(ctx):
    with host(ctx) as h:
        h.send(PORT_DISC, general())
        h.keepalive()
        got = h.recv(0.3)
        ctx.at_least("status packets run", sum(p == PORT_DDC for p, _, _ in got), what="status packets in 0.3 s")
        ctx.check("no DDC0 without a DDC-specific packet", not any(p == PORT_DDC0 for p, _, _ in got), f"{sum(p == PORT_DDC0 for p, _, _ in got)} DDC0 packets")
        ss = _stream_status(h)
        ctx.eq("run without a DDC-specific packet: DDC0 reason 1", None if ss is None else ss & 0x7F, 1)
        h.send(PORT_DDC, ddc_specific(192))
        if ddc0_offered(ctx, h):
            ctx.at_least("DDC-specific starts DDC0", len(h.recv(0.2, PORT_DDC0)), what="DDC0 packets in 0.2 s")
        else:
            ctx.notes.append("before P-RX-2: the start of DDC0 needs P-RX-2 (B6.1)")
        idle(h)


@test("T-B7-03")
def t_b7_03(ctx):
    with host(ctx) as h:
        h.send(PORT_DISC, general(ports={17: 2000}))
        h.send(PORT_DDC, ddc_specific(192))
        h.keepalive()
        got = h.recv(0.4)
        if ddc0_offered(ctx, h):
            ctx.at_least("DDC0 still from 1035", sum(p == PORT_DDC0 for p, _, _ in got), what="DDC0 packets from 1035 in 0.4 s")
        else:
            ctx.notes.append("before P-RX-2: the DDC0 port part needs P-RX-2 (B6.1)")
        ls = None
        for p, d, _ in got:
            if p == PORT_REG:
                ls = value(parse_regs(d), LINK_STATUS) or ls
        ans = h.write([(LINK_STATUS, 0)])
        ls = value(ans, LINK_STATUS)
        ctx.check("LINK_STATUS bit 17 set", ls is not None and ls & (1 << 17), hex(ls or 0))
        idle(h)


# ---------------- B8 register map ----------------
@test("T-B8-04")
def t_b8_04(ctx):
    with host(ctx) as h:
        h.start()
        h.drain(0.2)
        t0 = time.monotonic()
        h.send(PORT_REG, regs([(KEYED_TIMEOUT, 300), (TX_MODE_CLASS, 2), (KEYED_TIMEOUT, 200)]))
        got = h.recv(0.3, PORT_REG)
        pairs = sum((parse_regs(d) for _, d, _ in got), [])
        ctx.eq("answered in write order", [p for p in pairs if p[0] in (KEYED_TIMEOUT, TX_MODE_CLASS)],
               [(KEYED_TIMEOUT, 300), (TX_MODE_CLASS, 2), (KEYED_TIMEOUT, 200)])
        ctx.check("within 5 ms (+ host jitter)", got and radio_s(got[0][2] - t0) < 0.02,
                  f"{radio_s(got[0][2] - t0) * 1000:.1f} ms" if got else "")
        idle(h)


@test("T-B8-05")
def t_b8_05(ctx):
    with host(ctx) as h:
        h.start()
        h.drain(0.2)
        ans = h.write([(0x0F00, 1), (TX_STATE, 1), (KEYED_TIMEOUT, 50), (LIMIT_TX_TIME, 999_999)])
        ws = [(a, r) for a, _, r in write_status(ans)]
        ctx.eq("reasons", ws, [(0x0F00, "UNKNOWN_ADDRESS"), (TX_STATE, "READ_ONLY"),
                               (KEYED_TIMEOUT, "BAD_VALUE"), (LIMIT_TX_TIME, "LOOSER_LIMIT")])
        ctx.eq("value in force for KEYED_TIMEOUT", value(ans, KEYED_TIMEOUT), 500)
        cnt = [c for _, c, _ in write_status(ans)]
        ctx.check("rejection counter increments", all((b - a) % 256 == 1 for a, b in zip(cnt, cnt[1:])), str(cnt))
        idle(h)


@test("T-B8-06", "T-B8-11")
def t_b8_06(ctx):
    with host(ctx) as a, host(ctx) as b:
        a.start()
        a.drain(0.2)
        b.send(PORT_REG, regs([(KEYED_TIMEOUT, 200)]))
        b.send(PORT_REG, regs([(KEYED_TIMEOUT, 200)]))
        got = b.recv(0.08, PORT_REG)
        ans = sum((parse_regs(d) for _, d, _ in got), [])
        ctx.check("NOT_OWNER to the writer", any(r == "NOT_OWNER" for _, _, r in write_status(ans)), f"WRITE_STATUS seen: {write_status(ans)}")
        ctx.eq("one answer for two writes within 100 ms", len(got), 1)
        d = b.discover()
        ctx.eq("no takeover", d[0][4] if d else None, 3)
        a.keepalive()
        ans = a.write([(KEYED_TIMEOUT, 300)])
        ctx.eq("owner's value unaffected", value(ans, KEYED_TIMEOUT), 300)
        idle(a)


@test("T-B8-07")
def t_b8_07(ctx):
    with host(ctx) as h:
        h.start()
        h.drain(0.2)
        h.send(PORT_REG, regs([(0xFFFF, 5), (0x0000, 0)]) + b"\x02\x05\x00")
        # an answer names the pairs it answers; the owner's register snapshot (every 1 s, fw-m2) and pushes on change
        # (token, arm state, link, watchdog) name none of these addresses, so they are no answer
        sent = (0xFFFF, 0x0000, KEYED_TIMEOUT)
        none_for(ctx, h, "padding and a trailing incomplete pair not answered (register packets naming 0xFFFF, 0x0000 "
                 "or 0x0205 in 0.2 s of radio time)", 0.2, PORT_REG,
                 keep=lambda g: any(a in sent for a, _ in parse_regs(g[1])))
        # liveness: a real pair in the same session is answered
        ctx.eq("a real write is answered", value(h.write([(KEYED_TIMEOUT, 400)]), KEYED_TIMEOUT), 400)
        idle(h)


@test("T-B8-08")
def t_b8_08(ctx):
    with host(ctx) as h, host(ctx) as dest:
        h.start(reg_dest=dest.port)
        got_dest = dest.recv(0.4, PORT_REG)
        ctx.check("register packets go to General bytes 31-32", len(got_dest) > 0, f"{len(got_dest)} register packets at port {dest.port} within 0.4 s")
        idle(h)


def ws_for(pairs, addr: int) -> list[str]:
    """The WRITE_STATUS reasons that name addr."""
    return [r for a, _, r in write_status(pairs) if a == addr]


def arm_state(h: Host):
    """TX_ARM_STATE read by a write (B8.4a: answered with the value in force and READ_ONLY)."""
    return value(h.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)


def token_ok(t) -> bool:
    """B8 Table B8-2: never 0, 0xFFFFFFFF or ARM_MAGIC."""
    return t is not None and t not in (0, 0xFFFFFFFF, ARM_MAGIC)


@test("T-B8-02")
def t_b8_02(ctx):
    """TX_ARM from a non-owner is rejected (NOT_OWNER, to the writer, no other effect: B8.5); CAP_REQUEST from any host
    is answered: the owner and a non-owner (B4.4, B8.5)."""
    from .t_emu_a3 import up
    with host(ctx) as a, host(ctx) as b:
        pairs = up(a, mode_class=1)
        tok = need_token(ctx, a, pairs)
        st0 = arm_state(a)
        b.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)]))
        ans = sum((parse_regs(d) for _, d, _ in b.recv(0.3, PORT_REG)), [])
        ctx.eq("a non-owner's TX_ARM: NOT_OWNER to the writer", ws_for(ans, TX_ARM), ["NOT_OWNER"])
        ctx.eq("and no effect: the owner's TX_ARM_STATE unchanged", arm_state(a), st0)
        pb = b.cap_request()
        ctx.check("a non-owner's CAP_REQUEST answered", pb is not None and record_of(pb[1:]).get(0) == CAP_MAGIC,
                  "no answer" if pb is None else "answered")
        pa = a.cap_request()
        ctx.check("the owner's CAP_REQUEST answered", pa is not None and record_of(pa[1:]).get(0) == CAP_MAGIC,
                  "no answer" if pa is None else "answered")
        idle(a)


@test("T-B8-03", whole=True)
def t_b8_03(ctx):
    """TX_ARM_TOKEN is never 0, 0xFFFFFFFF or ARM_MAGIC and changes on every drop and every new session (B8 Table
    B8-2, B10.2 item 1): five sessions in turn; where TX is unlocked also three arms each dropped by a disarm (TX_ARM
    0), the token pushed after each drop; where TX is locked the drops are a part (no arm)."""
    from .t_emu_a3 import arm, up
    from .t_emu_a3 import tx_path
    tokens = []
    with host(ctx) as h:  # before the sessions: on the emulator tb's simulated set written first
        unlocked = tx_path(ctx, h)
    for _ in range(5):
        with host(ctx) as h:
            pairs = up(h, mode_class=1)
            tokens.append(need_token(ctx, h, pairs))
            idle(h)
    ctx.check("the token of each new session never 0, 0xFFFFFFFF or ARM_MAGIC", all(token_ok(t) for t in tokens),
              f"{[hex(t) for t in tokens]}")
    ctx.check("and different from the session before", all(x != y for x, y in zip(tokens, tokens[1:])),
              f"{[hex(t) for t in tokens]}")
    if not unlocked:
        ctx.part("the token changes on every drop: an arm needs TX unlocked (record tx bit 4 = 1), locked here")
        return
    with host(ctx) as h:
        pairs = up(h, mode_class=1)
        seen = [need_token(ctx, h, pairs)]
        for i in range(3):
            st = arm(ctx, h, pairs if i == 0 else [(TX_ARM_TOKEN, seen[-1])])
            if not ctx.check(f"arm {i + 1} accepted", st is not None and st[0] == 1, f"{st}"):
                break
            ans = h.write([(TX_ARM, 0)])  # the disarm: a drop
            pushed = value(ans + sum((parse_regs(d) for _, d, _ in h.recv(0.2, PORT_REG)), []), TX_ARM_TOKEN)
            seen.append(pushed if pushed is not None else need_token(ctx, h))
        ctx.check("after every drop a new token, never 0, 0xFFFFFFFF or ARM_MAGIC",
                  all(token_ok(t) for t in seen) and all(x != y for x, y in zip(seen, seen[1:])), f"{[hex(t) for t in seen]}")
        idle(h)


@test("T-B8-09")
def t_b8_09(ctx):
    """A non-owner's TX_ARM gets WRITE_STATUS NOT_OWNER to the writer and leaves the owner's TX_ARM_STATE (last reject
    reason included) unchanged; an owner's failed arm precondition is reported in TX_ARM_STATE only, no WRITE_STATUS
    (B8; B10.2 item 3). The owner's failed precondition: no TX_MODE_CLASS declared (NO_MODE_CLASS, 9)."""
    from .t_emu_a3 import up
    with host(ctx) as a, host(ctx) as b:
        pairs = up(a)  # no TX_MODE_CLASS: an arm fails with NO_MODE_CLASS
        tok = need_token(ctx, a, pairs)
        ans = a.write([(TX_ARM, tok ^ ARM_MAGIC)])
        st = value(ans, TX_ARM_STATE)
        ctx.eq("the owner's arm without a mode class: TX_ARM_STATE not armed, reason NO_MODE_CLASS (9)",
               None if st is None else (st & 0xF, st >> 8 & 0xFF), (0, 9))
        ctx.eq("and no WRITE_STATUS for it (TX_ARM_STATE only)", ws_for(ans, TX_ARM), [])
        b.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)]))
        bans = sum((parse_regs(d) for _, d, _ in b.recv(0.3, PORT_REG)), [])
        ctx.eq("a non-owner's TX_ARM: NOT_OWNER to the writer", ws_for(bans, TX_ARM), ["NOT_OWNER"])
        ctx.eq("the owner's TX_ARM_STATE unchanged, its last reject reason included", arm_state(a), st)
        idle(a)


@test("T-B8-15")
def t_b8_15(ctx):
    """A non-owner's write to TX_ARM_TOKEN is answered with the current token and NOT_OWNER; the owner's write with
    the token and READ_ONLY; neither changes it (B8.4a, B8.5)."""
    from .t_emu_a3 import up
    with host(ctx) as a, host(ctx) as b:
        pairs = up(a, mode_class=1)
        tok = need_token(ctx, a, pairs)
        b.send(PORT_REG, regs([(TX_ARM_TOKEN, 0x12345678)]))
        bans = sum((parse_regs(d) for _, d, _ in b.recv(0.3, PORT_REG)), [])
        ctx.eq("a non-owner's write: answered with the current token", value(bans, TX_ARM_TOKEN), tok)
        ctx.eq("and NOT_OWNER", ws_for(bans, TX_ARM_TOKEN), ["NOT_OWNER"])
        ans = a.write([(TX_ARM_TOKEN, 0x0BADF00D)])
        ctx.eq("the owner's write: answered with the token", value(ans, TX_ARM_TOKEN), tok)
        ctx.eq("and READ_ONLY", ws_for(ans, TX_ARM_TOKEN), ["READ_ONLY"])
        ctx.eq("neither changed it (read again)", value(a.write([(TX_ARM_TOKEN, 0)]), TX_ARM_TOKEN), tok)
        idle(a)


PUSH_US = 5_000  # B8.2, T-B8-01: within 5 ms of a change
# The "on change" and "event" registers of Table B8-2 the bench cannot change with a plain packet where TX is locked:
PUSH_PARTS = ("LINK_STATUS (a link change is a fixture's moment, not a datagram's)", "SAFETY_STATE", "FAULT_CODE",
              "FAULT_FLAGS", "FAULT_CLASS", "TRIP_COUNT", "LIMIT_STATUS", "LIMIT_INHIBIT", "SENSOR_VALID",
              "FRONTEND_STATE", "ATU_STATE", "ANT_STATE")


def push_latency_us(entries: list[dict], host_port: int, cause_port: int, push: bytes) -> int | None:
    """net.log: the push's send time (from radio port 7250 to the host port, found by its sequence number) minus the
    arrival of the host's last datagram to cause_port before it (the change's cause); None if either is missing."""
    from .t_a2 import reg_send_us
    sent = reg_send_us(entries, host_port, [push])[0]
    if sent is None:
        return None
    arr = [e["t_us"] for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") == cause_port
           and str(e.get("peer", "")).endswith(f":{host_port}") and e["t_us"] <= sent]
    return sent - max(arr) if arr else None


SUPPLY_LOW_MV = 10_000  # below the lower UNKEY value: while unkeyed the inhibit is held (Table A3-2 supply row; 0091)
SUPPLY_OK_MV = 13_800  # back inside the range (11.73 to 15.87 V)
LIMIT_SUPPLY_VOLTAGE_ID = 5  # Table B8-3 limit id
INHIBIT_LIFT_S = 2.5  # the supply inhibit lifts 2 s inside the range (Table A3-2); waited with a margin
SENSOR_DETECT_US = 10_000  # Table A3-2's supply row: 10 ms (design value), the firmware's detection after the sample


def supply_inhibit_push(ctx, h) -> tuple:
    """T-B8-01 and T-B9-04 with sensor.set (openg7250's go, 27 Dec; B1 emu-keys, the model): the supply set below the
    lower UNKEY value while unkeyed holds LIMIT_INHIBIT bit 5 (LIMIT_SUPPLY_VOLTAGE; Table A3-2, 0091), an event
    register pushed on its change. (the injection's radio time, the push datagram or None, the datagrams received);
    the supply put back inside the range after, and the inhibit's 2 s inside the range waited out (Table A3-2: each
    inhibit lifts once the supply has been inside the range for 2 s), so no later case or row meets it (the model
    check: T-B9-04's arm after T-B8-01 was refused while it held)."""
    from .t_proposed import LIMIT_INHIBIT
    try:
        r = ctx.fixture("sensor.set", name="supply_mv", value=SUPPLY_LOW_MV) or {}
        got = h.recv(0.3)
        push = next((d for p, d, _ in got if p == PORT_REG and (v := value(parse_regs(d), LIMIT_INHIBIT)) is not None
                     and v >> LIMIT_SUPPLY_VOLTAGE_ID & 1), None)
        return r.get("t_us"), push, got
    finally:
        ctx.fixture("sensor.set", name="supply_mv", value=SUPPLY_OK_MV)
        h.recv_alive(INHIBIT_LIFT_S)  # the session kept while the inhibit lifts


@test("T-B8-01", whole=True)
def t_b8_01(ctx):
    """Every register of Table B8-2 marked "on change" or "event" is pushed within 5 ms of a change (B8.2). Judged
    where a plain packet changes it: TX_ARM_STATE (an arm without a mode class: NO_MODE_CLASS), TX_STATE (PA enable set,
    bit 4), WATCHDOG_STATE (General byte 38 bit [0] cleared), STREAM_STATUS (General byte 37 time stamp: reason 6), and
    where TX is unlocked TX_ARM_TOKEN (a drop). On the emulator from net.log (the cause's arrival to the push's send);
    on the model from the host's clock (send to receipt, 20 ms for the host); the rest are parts."""
    from .t_a2 import netlog_read, netlog_start, same_clock
    logged = netlog_start(ctx)
    host_ok = same_clock(ctx)
    if not logged and not host_ok:
        raise Skip("needs net.log (the radio's own times) or the model (its clock is the host's)")

    def case(h, label, cause_port, send, reg, pred):
        t0 = time.monotonic()
        send()
        got = h.recv(0.3, PORT_REG)
        push = next(((t, d) for _, d, t in got if (v := value(parse_regs(d), reg)) is not None and pred(v)), None)
        if not ctx.check(f"{label}: pushed", push is not None, f"{len(got)} register packets in 0.3 s"):
            return
        if logged:
            lat = push_latency_us(netlog_read(ctx), h.port, cause_port, push[1])
            ctx.check(f"{label}: within 5 ms of the change (net.log, emulated time)", lat is not None and lat <= PUSH_US,
                      "not found in net.log" if lat is None else f"{lat / 1000:.3f} ms")
        else:
            ms = radio_s(push[0] - t0) * 1000
            ctx.check(f"{label}: within 5 ms of the change (host clock, + 15 ms for the host)", ms < 20, f"{ms:.1f} ms")

    from .t_emu_a3 import arm, tx_path
    with host(ctx) as h:  # before the session: on the emulator tb's simulated set written first
        unlocked = tx_path(ctx, h)
    with host(ctx) as h:
        h.start()  # PA enable clear, watchdog bit set
        pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
        tok = need_token(ctx, h, pairs)
        case(h, "TX_ARM_STATE (an arm without a mode class: NO_MODE_CLASS)", PORT_REG,
             lambda: h.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)])), TX_ARM_STATE, lambda v: v >> 8 & 0xFF == 9)
        case(h, "TX_STATE (PA enable set: bit 4 to 0)", PORT_DISC,
             lambda: h.send(PORT_DISC, general(pa=True)), TX_STATE, lambda v: v >> 4 & 1 == 0)
        wd0 = value(h.write([(WATCHDOG_STATE, 0)]), WATCHDOG_STATE)
        case(h, "WATCHDOG_STATE (General byte 38 bit [0] cleared)", PORT_DISC,
             lambda: h.send(PORT_DISC, general(wd=False, pa=True)), WATCHDOG_STATE, lambda v: v != wd0)
        case(h, "STREAM_STATUS (General byte 37 time stamp: reason 6)", PORT_DISC,
             lambda: h.send(PORT_DISC, general(pa=True, b37=0x09)), STREAM_STATUS, lambda v: v & 0x7F == 6)
        h.send(PORT_DISC, general(pa=True))
        h.recv(0.1)
        if unlocked:
            h.write([(TX_MODE_CLASS, 1)])
            st = arm(ctx, h, [(TX_ARM_TOKEN, need_token(ctx, h))])
            if ctx.check("armed for the token's drop", st is not None and st[0] == 1, f"{st}"):
                tok1 = need_token(ctx, h)
                case(h, "TX_ARM_TOKEN (a drop: TX_ARM 0)", PORT_REG,
                     lambda: h.send(PORT_REG, regs([(TX_ARM, 0)])), TX_ARM_TOKEN, lambda v: v != tok1)
        else:
            ctx.part("TX_ARM_TOKEN on a drop: needs an arm, TX locked here (record tx bit 4 = 0)")
        sensed = "sensor.set" in ctx.endpoint.get("fixtures", []) and unlocked  # the limits act with TX open
        if sensed:  # an event register a sensor changes: LIMIT_INHIBIT by the supply below the lower UNKEY value
            t_inj, push, got = supply_inhibit_push(ctx, h)
            label = "LIMIT_INHIBIT (supply below the lower UNKEY value while unkeyed: bit 5, sensor.set)"
            if ctx.check(f"{label}: pushed", push is not None, f"{len(got)} datagrams in 0.3 s"):
                if logged and t_inj is not None:
                    from .t_a2 import reg_send_us
                    sent = reg_send_us(netlog_read(ctx), h.port, [push])[0]
                    lat = None if sent is None else sent - t_inj
                    ctx.check(f"{label}: within 5 ms of the change, the change within the supply row's 10 ms of the "
                              "sample (net.log against sensor.set's time: at most 15 ms)",
                              lat is not None and lat <= SENSOR_DETECT_US + PUSH_US,
                              "not found in net.log" if lat is None else f"{lat / 1000:.3f} ms")
        idle(h)
    rest = [x for x in PUSH_PARTS if not (sensed and x == "LIMIT_INHIBIT")]
    ctx.part("pushed within 5 ms, not changed by a plain packet here: " + ", ".join(rest))


@test("T-B8-19")
def t_b8_19(ctx):
    try:
        h7 = Host(ctx.net, port=7250)
    except OSError as e:
        raise Skip(f"cannot bind source port 7250 here: {e}")
    with h7:
        h7.send(PORT_REG, regs([(KEYED_TIMEOUT, 200)]))
        h7.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
        ctx.eq("no answer to a non-owner from port 7250", h7.recv(0.3), [])


@test("T-B6-27")
def t_b6_27(ctx):
    """Before P-RX-2: streams bit 0 = 0, DDC0 enable gets reason 2 and no packets, the rest answers;
    with P-RX-2 set DDC0 runs (B6.1; 0042)."""
    with host(ctx) as h:
        streams = need_record(ctx, h)[0x0C]
        offered = bool(streams & 1)
        ctx.notes.append(f"record streams = {streams:#x}")
        if running_seen_by(h) == 2:  # no session runs (B3.3): the radio-wide reason 9 comes first (Table B8-3 order)
            s0 = _stream_status(h)
            ctx.eq("STREAM_STATUS before any session: all four bytes reason 9 (run bit clear)", s0, 0x09090909)
        else:
            ctx.notes.append("a session ran at the start: STREAM_STATUS before any session not read")
        h.start(192)
        got = h.recv(0.4)
        ss = _stream_status(h)
        n = sum(p == PORT_DDC0 for p, _, _ in got)
        if not offered:
            ctx.eq("DDC0 enabled: STREAM_STATUS DDC0 reason 2, not running", None if ss is None else ss & 0xFF, 2)
            ctx.eq("no DDC0 packets", n, 0)
            ctx.eq("discovery answered", len(h.discover()), 1)
        else:
            ctx.notes.append("P-RX-2 set here: checked that DDC0 runs")
            ctx.at_least("with P-RX-2 set, DDC0 runs", n, what="DDC0 packets in 0.4 s")
            ctx.check("STREAM_STATUS DDC0 running", ss is not None and ss & 0x80, hex(ss or 0))
        with host(ctx) as b:  # a takeover by a High Priority packet alone keeps A's RX settings (A2.4 step 4)
            b.keepalive()
            if not offered:
                # the negative held for 0.3 s of radio time, not host time (group N, as d8c45cc)
                none_for(ctx, b, "and no DDC0 packets to the new owner (0.3 s of radio time)", 0.3, PORT_DDC0)
                ss_b = _stream_status(b)
                ctx.eq("takeover by a High Priority packet alone: DDC0 reason 2, not running", None if ss_b is None
                       else ss_b & 0xFF, 2)
            else:
                got_b = b.recv_alive(0.3)
                n_b = sum(p == PORT_DDC0 for p, _, _ in got_b)
                ctx.at_least("takeover by a High Priority packet alone: DDC0 runs to the new owner", n_b,
                             what="DDC0 packets in 0.3 s")
            idle(b)
    from .mgmt import Mgmt, identify
    with Mgmt(ctx.net) as c:
        ctx.eq("management channel answers (IDENTIFY model)", identify(ctx, c).get(1), b"G7250")


def running_seen_by(obs: Host, timeout: float = 0.3) -> int | None:
    """Discovery byte 4 as another host sees it: 3 while a session runs, 2 idle (B3.3)."""
    r = obs.discover(timeout)
    return r[0][4] if r else None


def status_seqs(h: Host, t: float):
    return [struct.unpack_from(">I", d, 0)[0] for p, d, _ in h.recv(t) if p == PORT_DDC]


def restarted(last_before: int, after: list[int]) -> bool:
    """The status sequence restarts (drops to 0 or 1) at some point after last_before; a packet
    sent before the stop may still come first (the 20 packets take about 22 ms)."""
    prev = last_before
    for x in after:
        if x < prev and x <= 1:
            return True
        prev = x
    return False


def time_scale(ctx) -> float:
    """Emulated seconds per wall second, from the endpoint (1.0 if not given): the bench's waits
    and host spacing are stretched by 1 / time_scale so that they hold in the radio's time."""
    ts = float(ctx.endpoint.get("time_scale", 1.0) or 1.0)
    return ts if 0 < ts <= 1.0 else 1.0


class Burst:
    """A named burst: its id and host wall-clock window (epoch seconds) go into the detail of
    every timing check that judges it, so a runner can line it up with its own capture."""

    def __init__(self, name: str):
        self.name, self.t0, self.t1 = name, None, None

    def sent(self):
        now = time.time()
        self.t0 = now if self.t0 is None else self.t0
        self.t1 = now

    emu = None  # emulated placing times (net.inject)

    def tag(self) -> str:
        e = f", emulated {self.emu[0]}-{self.emu[-1]} us" if self.emu else ""
        return f"[burst {self.name}, host wall {self.t0:.6f}-{self.t1:.6f}{e}]"


WIRE_US = 121  # a 1444-byte High Priority packet on 100 Mbit/s with its Ethernet framing


@test("T-B5-20")
def t_b5_20(ctx):
    """B2.3 "High Priority bursts" (0053, 0054): two packets back to back at wire speed with no
    third within 2 ms, and a sequence of 20 packets 1 ms apart, are all processed. Precondition
    (0055): no management write, store compaction or update in progress; the test sends none.
    Where the runner offers net.inject and time.wait (v1.7) the bursts are placed and the waits
    counted in emulated time, exactly; else the host paces them, stretched by 1 / time_scale.
    Loss: GET_STATS hp_rx (0058) rises by the number sent, and no net.log "dropped" entry.
    0142 (spec 750e4817): with no DUC I&Q stream (beside one: T-B5-25); checked before the bursts: GET_STATS gap_1029
    and duc_not_tx flat over the first 0.3 s of the session; bus.load's share reported where offered."""
    fx = ctx.endpoint.get("fixtures", [])
    inject = "net.inject" in fx and "time.wait" in fx
    ts = 1.0 if inject else time_scale(ctx)
    netlog = "net.log" in fx

    def W(sec: float) -> float:
        return sec / ts

    def wait(sec: float):
        """Radio time passes: time.wait where offered, else a host wait."""
        if inject:
            ctx.fixture("time.wait", _timeout=sec + 60, us=int(sec * 1e6))  # radio time + 60 s
        else:
            radio_pause(W(sec))  # host and radio time (the host-clock audit, 2 Dec)

    def collect(h: Host, sec: float):
        """Status packets of the next `sec` seconds of radio time."""
        if inject:
            wait(sec)
            return status_seqs(h, 0.05)
        return status_seqs(h, W(sec))

    def seen(obs: Host) -> int | None:
        obs.send(PORT_DISC, discovery())
        r = obs.recv(5.0 if inject else W(0.3), PORT_DISC, until=lambda g: bool(g))
        return r[0][1][4] if r else None

    def eq(name: str, got, want, b: Burst):
        return ctx.check(f"{name} [burst {b.name}]", got == want, f"got {got!r}, want {want!r} {b.tag()}")

    ctx.notes.append("bursts placed in emulated time (net.inject, time.wait)" if inject else
                     "bursts paced by the host" + (f", stretched by {1 / ts:.1f} (time_scale {ts})" if ts < 1.0 else ""))
    if not netlog:
        ctx.notes.append("'no loss in the burst' from net.log not judged: no net.log (v1.6)")
    from .mgmt import Mgmt, stats
    mg = Mgmt(ctx.net)
    hp_before = {}

    def hp_rx():
        """The counter; before a first packet a radio may leave it out of the list (0)."""
        st = stats(mg)
        ctx.got(st, "GET_STATS")
        return st.get("hp_rx")

    def burst(b: Burst, h: Host, pkts: list[bytes], offsets_us: list[int]):
        """Send a judged burst: GET_STATS before, net.log restarted, then the packets at their
        offsets (emulated where injected; host-paced otherwise)."""
        hp_before["n"] = hp_rx()  # GET_STATS on port 7251: not a High Priority packet
        if netlog:
            ctx.fixture("net.log", action="start")
        if inject:
            r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=offsets_us,
                            payloads=[x.hex() for x in pkts]) or {}
            b.emu = r.get("t_us")
            b.sent()
            wait(max(offsets_us) / 1e6 + 0.001)
            b.sent()
            return
        last = None
        for pkt, off in zip(pkts, offsets_us):
            if last is not None and off > 0:
                while time.monotonic() - last < W(off / 1e6 * 1.1) / scale():  # a faster emulator: x scale
                    pass  # busy wait: the planned spacing (plus 10 %) in the radio's time
            h.s.sendto(pkt, ctx.net.dest(PORT_HP))
            b.sent()
            if last is None or off > 0:
                last = time.monotonic()

    def no_loss(b: Burst, n_sent: int):
        a, z = hp_before.get("n"), hp_rx()
        name = f"no loss in the burst: GET_STATS hp_rx +{n_sent} (0058) [burst {b.name}]"
        if z is None:  # packets were read by now: B2.3 says they MUST be counted under this name
            ctx.check(name, False, f"GET_STATS lists no hp_rx after the burst {b.tag()}")
        else:
            a = a or 0
            ctx.check(name, z - a == n_sent, f"hp_rx {a} -> {z} (+{z - a}), sent {n_sent} {b.tag()}")
        if not netlog:
            return
        entries = []
        for _ in range(1000):
            r = ctx.fixture("net.log", action="read", **{"from": len(entries)}) or {}
            entries += r.get("entries", [])
            if len(entries) >= r.get("count", 0):
                break
        drops = [e for e in entries if e.get("dir") == "dropped" and e.get("radio_port") == PORT_HP]
        ctx.check(f"no loss in the burst: no High Priority datagram dropped (0054) [burst {b.name}]", not drops,
                  (f"{len(drops)} dropped, first {drops[0]}" if drops else "none dropped") + f" {b.tag()}")

    pair = [0, WIRE_US]
    load = "bus.load" in fx
    with Host(ctx.net) as h, Host(ctx.net) as obs:
        h.feed_iq = h.ask_iq = False  # no DUC I&Q stream from the bench (0142)
        h.start()
        quiet0 = stats(mg) or {}
        e = Elapsed(W(0.3))  # host and radio time (the host-clock audit, 2 Dec)
        while e.more():
            h.keepalive()
            h.recv(min(W(0.05), e.left()))
        quiet1 = stats(mg) or {}
        flat = {k: (quiet0.get(k), quiet1.get(k)) for k in ("gap_1029", "duc_not_tx")}
        ctx.check("no DUC I&Q stream to port 1029 before the bursts: GET_STATS gap_1029 and duc_not_tx flat (0142)",
                  all(a == b for a, b in flat.values()), ", ".join(f"{k} {a} -> {b}" for k, (a, b) in flat.items()))
        if load:
            ctx.fixture("bus.load", action="start")
        wait(0.005)  # no packet within 2 ms before the pair either
        # running, run = 1 then run = 0 back to back: the session ends
        b1 = Burst("pair-1 run1-run0")
        burst(b1, h, [high_priority(run=True), high_priority(run=False)], pair)
        h.running = False
        wait(0.2)  # nothing sent for 200 ms: no third packet within 2 ms
        h.drain(0.02)  # status packets sent before the stop took effect, still in the socket
        eq("run = 1 then run = 0 back to back: the session ends (discovery byte 4 for another host)", seen(obs), 2, b1)
        eq("and no High Priority status packet follows", len(collect(h, 0.3)), 0, b1)
        no_loss(b1, 2)
        # idle, run = 0 then run = 1 back to back: a session starts
        b2 = Burst("pair-2 run0-run1 idle")
        burst(b2, h, [high_priority(run=False), high_priority(run=True)], pair)
        h.running = True
        wait(0.1)
        eq("run = 0 then run = 1 back to back: a session runs", seen(obs), 3, b2)
        no_loss(b2, 2)
        before = collect(h, 0.3)
        h.keepalive()
        before += collect(h, 0.2)
        # running, run = 0 then run = 1 back to back (0054 item 1): the stop resets the counters
        # (B2.7), so the status sequence restarts; this separates a lost stop in the 20 below
        # from counters that a stop with a run right after does not reset
        wait(0.005)
        b3 = Burst("pair-3 run0-run1 running")
        burst(b3, h, [high_priority(run=False), high_priority(run=True)], pair)
        pair_after = collect(h, 0.2)
        no_loss(b3, 2)
        ctx.check(f"running, run = 0 then run = 1 back to back: the status sequence restarts (B2.7) [burst {b3.name}]",
                  bool(before) and bool(pair_after) and restarted(before[-1], pair_after),
                  f"before {before[-3:]}, after {pair_after[:3]} {b3.tag()}")
        h.keepalive()
        before = collect(h, 0.3)
        h.keepalive()
        before += collect(h, 0.2)
        # 20 packets 1 ms apart: nine run, a stop, ten run
        seq_ = [high_priority(run=True)] * 9 + [high_priority(run=False)] + [high_priority(run=True)] * 10
        b4 = Burst("seq20 1ms")
        burst(b4, h, seq_, [k * 1000 for k in range(20)])
        if inject and b4.emu:
            gaps = [b4.emu[i + 1] - b4.emu[i] for i in range(len(b4.emu) - 1)]
            ctx.check(f"20 packets placed 1 ms apart (emulated, net.inject) [burst {b4.name}]", min(gaps) >= 1000,
                      f"gaps {min(gaps)}-{max(gaps)} us {b4.tag()}")
        after = collect(h, 0.25)
        no_loss(b4, 20)
        h.keepalive()
        eq("20 packets 1 ms apart: the session runs at the end (the last packet processed)", seen(obs), 3, b4)
        ctx.check(f"20 packets 1 ms apart: the stop inside them was processed (status sequence restarted, B2.7) [burst {b4.name}]",
                  bool(after) and bool(before) and restarted(before[-1], after),
                  f"status sequence before {before[-3:]}, after {after[:3]} {b4.tag()}")
        bl = ctx.fixture("bus.load", action="read") if load else None
        h.stop()
    ctx.check("information (not judged): bus.load over the bursts (window_us, net_bus_busy_us, share)", True,
              f"{bl.get('window_us')}, {bl.get('net_bus_busy_us')}, {bl.get('share')}" if bl else "no bus.load")
    # information, not judged (the spec sets no figure)
    with mg as c:
        st = stats(c)
    # the firmware's own names are its choice (Table M-6 names come first, 0074): every one with "busy" in it
    busy = {k: v for k, v in (st or {}).items() if "busy" in k}
    ctx.check("information (not judged): GET_STATS names with 'busy' after the bursts", True,
              ", ".join(f"{k}={v}" for k, v in sorted(busy.items())) if busy else ("none" if st is not None else "no GET_STATS answer"))
    ctx.check("information (not judged): GET_STATS after the last burst, all counters", True,
              ", ".join(f"{k}={st[k]}" for k in sorted(st)) if st else "no GET_STATS answer")


@test("T-B4-19")
def t_b4_19(ctx):
    """B4.4 items 1, 2 (0059): the unasked record in one to three parts, collected by register
    address; the CAP_REQUEST answer in one packet."""
    win = 0.05 / time_scale(ctx)
    with host(ctx) as h:
        h.start()
        got = h.recv(0.4, PORT_REG)
        parts = []  # (t, seq, pairs) of the packets that carry record registers
        for _, d, t in got:
            pairs = parse_regs(d)
            rec_pairs = [(a, v) for a, v in pairs if a < 0x0100]
            if rec_pairs:
                parts.append((t, struct.unpack_from(">I", d, 0)[0], rec_pairs, len(rec_pairs) == len(pairs)))
        if not ctx.check("the unasked record arrives at the session start", bool(parts), f"{len(got)} register packets"):
            return
        ctx.check("in one to three packets (B4.4 item 2)", 1 <= len(parts) <= 3, f"{len(parts)} parts")
        ctx.check("each part holds record registers only", all(p[3] for p in parts), str([len(p[2]) for p in parts]))
        addrs = [a for p in parts for a, _ in p[2]]
        ctx.check("ascending register address order, within and across the parts", addrs == sorted(addrs) and len(set(addrs)) == len(addrs),
                  f"{len(addrs)} registers, first {addrs[:3]}, last {addrs[-3:]}")
        # increasing numbers of the session counter; a gap only where the bench saw another
        # register push to this destination take the number in between (0059 as clarified)
        seqs = [p[1] for p in parts]
        others = {struct.unpack_from(">I", d, 0)[0] for _, d, _ in got} - set(seqs)
        gaps_ok = all(seqs[i + 1] > seqs[i] and all(n in others for n in range(seqs[i] + 1, seqs[i + 1]))
                      for i in range(len(seqs) - 1))
        ctx.check("increasing port 7250 sequence numbers, gaps only for other pushes seen in between (B2.7, 0051, 0059)",
                  gaps_ok, f"parts {seqs}, other register packets {sorted(others)[:8]}")
        span = parts[-1][0] - parts[0][0]
        ctx.check(f"all parts within 50 ms of the first ({win * 1000:.0f} ms on the host clock)", span <= win, f"{span * 1000:.1f} ms")
        unasked = dict(p for part in parts for p in part[2])
        n = unasked.get(2)
        ctx.check("together every record register exactly once (cap_length registers, 0 to cap_length - 1)",
                  n is not None and sorted(unasked) == list(range(n)), f"cap_length {n}, {len(unasked)} registers")
        # the CAP_REQUEST answer in the same session: one packet, the same values
        h.send(PORT_REG, regs([(CAP_REQUEST, 1)]))
        ans = [d for _, d, _ in h.recv(0.3, PORT_REG) if any(a == 0 for a, _ in parse_regs(d))]
        ctx.eq("the CAP_REQUEST answer is one packet (B4.4 item 1)", len(ans), 1)
        if ans:
            answer = {a: v for a, v in parse_regs(ans[0]) if a < 0x0100}
            diff = [a for a in set(answer) | set(unasked) if answer.get(a) != unasked.get(a)]
            ctx.check("the unasked record has the values of the CAP_REQUEST answer", not diff,
                      f"differ at {sorted(diff)[:5]}" if diff else f"{len(answer)} registers equal")
        idle(h)


RENEW_LEASE_S = 20  # T-B5-23's lease: the image renews at T1 = 10 s (RFC 2131 4.4.5), a borrow of the management socket
# T-B5-23's renewal rule per case: (what makes the borrow cover the burst, the burst's first packet from the renewal's
# expected time R). Spec's reading of "while a renewal borrows the management socket" (21 Dec), for both cases: at
# least one of the case's packets arrives while a borrow holds the radio's DHCPREQUEST, from that request until the
# socket is back on 7251; otherwise a part. emu's b523 (21 Dec): borrows of 18.4 and 2.0 ms. The other rules are kept
# so that a case's rule is one line to change.
RENEW_PACKET_HELD = "at least one packet from the DHCPREQUEST until the socket is back on 7251"
RENEW_PACKET_IN_BORROW = "at least one packet inside the borrow"
RENEW_BURST_IN_BORROW = "the whole burst inside the borrow"
RENEW_A = (RENEW_PACKET_HELD, 1_000)  # (a) 20 packets 1 ms apart: R + 1 to R + 20 ms
RENEW_B = (RENEW_PACKET_HELD, 1_000)  # (b) 20 packets 10 ms apart: R + 1 to R + 191 ms, the DUC stream through
RENEW_TRIES = 7  # bursts at most, one per renewal (every T1), until one meets the rule
RENEW_STEP_US = 1_500  # each further burst's first packet this much later from R: 7 steps sweep a 10 ms train's phase
RENEW_MARGIN_US = 1_000_000  # a renewal nearer than this to now is passed over for the next (the hp_rx read before it)
RENEW_FIXTURES = ("dhcp.server", "power.cycle", "net.inject", "time.wait", "sock.log", "hw.observe", "net.endpoint")
B5_23_BUDGET_S = 300  # T-B5-23's catalogue timeout_s (catalogue/build.py TIMEOUTS), radio s
B5_23_MARGIN_S = 5.0  # kept free of the budget for the row's end (dhcp.stop, the closes)
B5_23_CASE_S = 3.0  # one case's bursts and their GET_STATS reads, radio s (about 2), with the DUC stream's start


def b5_23_fits(used_s: float, cost_s: float, budget_s: float = B5_23_BUDGET_S,
               margin_s: float = B5_23_MARGIN_S) -> bool:
    """Whether a step of about cost_s radio s still fits T-B5-23's budget after used_s (as T-B6-09's budget_left)."""
    return used_s + cost_s + margin_s <= budget_s


def b5_23_guard(ctx, clock, r0: float):
    """fits(what, cost_s): True where the step fits the row's radio-time budget; else a part naming it, no pass (a
    bench limit, no verdict on the image: openg7250, 26 Dec, as T-B6-09), and False."""
    def fits(what: str, cost_s: float) -> bool:
        used = clock.now() - r0
        if b5_23_fits(used, cost_s):
            return True
        ctx.part(f"{what}: not run, the row's budget of {B5_23_BUDGET_S} s of radio time (timeout_s) cannot hold it "
                 f"({used:.1f} s used, about {cost_s:.1f} s needed): a bench limit, no verdict on the image")
        ctx.no_pass = True
        return False
    return fits


def radio_requests(msgs: list[dict]) -> list[int]:
    """t_us of the radio's DHCPREQUESTs in dhcp.log, exact stamps only (a server reply is approximate; only a client
    sends REQUEST, RFC 2131 Table 2), in time order."""
    return sorted(int(m["t_us"]) for m in msgs if str(m.get("type", "")).upper().replace("DHCP", "") == "REQUEST"
                  and not m.get("t_us_approx") and m.get("t_us") is not None)


def next_renewal_us(reqs: list[int], now_us: int, lease_s: float = RENEW_LEASE_S,
                    margin_us: int = RENEW_MARGIN_US) -> int | None:
    """The radio's next renewal, R: its last DHCPREQUEST plus T1 (lease_s / 2), one T1 on while R is less than
    margin_us after now. None without a REQUEST. The image renews every T1 from the lease, but each REQUEST comes 1 to
    18 ms after it (emu's b523, 21 Dec), so R takes the earliest phase of the REQUESTs one T1 step apart (within
    100 ms) rather than the last one alone: a stable R for the phase steps of renewal_burst."""
    if not reqs:
        return None
    t1 = int(lease_s * 1e6 / 2)
    base = reqs[-1]
    for q in reqs:
        d = reqs[-1] - q
        k = round(d / t1)
        if k >= 0 and abs(d - k * t1) <= 100_000:
            base = min(base, q + k * t1)
    r = base + t1
    while r - now_us < margin_us:
        r += int(lease_s * 1e6 / 2)
    return r


def renewal_cover(borrows: list[tuple[int, int]], placed: list[int], reqs: list[int],
                  rule: str = RENEW_PACKET_HELD) -> tuple[bool, str]:
    """(a management socket borrow that holds a radio DHCPREQUEST covers the burst by `rule`, detail): the packets'
    emulated placing times (net.inject) against sock.log's borrows and dhcp.log's REQUESTs."""
    first, last = min(placed), max(placed)
    times = f"burst placed {first / 1e6:.6f} to {last / 1e6:.6f} s"
    no_req = ""
    for b0, b1 in borrows:
        inside = [r for r in reqs if b0 <= r <= b1]
        w0 = inside[0] if inside and rule == RENEW_PACKET_HELD else b0  # spec: from the request
        n = sum(1 for t in placed if w0 <= t <= b1)
        covers = {RENEW_PACKET_HELD: n >= 1, RENEW_PACKET_IN_BORROW: n >= 1,
                  RENEW_BURST_IN_BORROW: b0 <= first and last <= b1}[rule]
        if covers:
            where = (f"the borrow {b0 / 1e6:.6f} to {b1 / 1e6:.6f} s ({(b1 - b0) / 1000:.1f} ms), {n} of {len(placed)} "
                     f"packets from {w0 / 1e6:.6f} s to its end ({rule})")
            if inside:
                return True, f"{times}, {where}, with the renewal DHCPREQUEST at {inside[0] / 1e6:.6f} s"
            no_req = no_req or f"{times}, {where}, but no DHCPREQUEST in it"  # gate 217: try the other borrows
    if no_req:
        return False, no_req
    near = [f"{b0 / 1e6:.6f} to {b1 / 1e6:.6f}" for b0, b1 in borrows]
    return False, (f"{times}; no borrow meets the rule ({rule}); borrows {', '.join(near) or 'none'} s; DHCPREQUESTs "
                   f"{', '.join(f'{r / 1e6:.6f}' for r in reqs) or 'none'} s")


def renewal_lease(ctx) -> bool:
    """T-B5-23's DHCP case set up: dhcp.start with RENEW_LEASE_S, a power cycle in DHCP mode, the address followed
    (t_dhcp_keyed.leased; the lease is an A1.11a address change, so before any session). False, with a part, where
    the endpoint lacks a fixture or no lease came."""
    fx = ctx.endpoint.get("fixtures", [])
    missing = [f for f in RENEW_FIXTURES if f not in fx]
    if missing:
        ctx.part(f"a DHCP renewal during the bursts: needs {', '.join(missing)}")
        return False
    from . import t_dhcp_keyed
    old = t_dhcp_keyed.LEASE_S
    t_dhcp_keyed.LEASE_S = RENEW_LEASE_S
    try:
        ip = t_dhcp_keyed.leased(ctx)
    finally:
        t_dhcp_keyed.LEASE_S = old
    if ip is None:
        ctx.part(f"a DHCP renewal during the bursts: no lease from the bench's server (lease_s {RENEW_LEASE_S}) after "
                 "a power cycle")
        return False
    ctx.notes.append(f"leased {ip} for {RENEW_LEASE_S} s (renewals every {RENEW_LEASE_S / 2:g} s, T1)")
    return True


def renewal_burst(ctx, port: int, hp_rx, tag: str, spacing_us: int, rule: tuple[str, int] = RENEW_A,
                  fits=None) -> None:
    """20 High Priority packets spacing_us apart placed (net.inject) from the radio's next renewal R (next_renewal_us
    from dhcp.log) plus rule[1], hp_rx read before and after the burst (management retransmitted through the borrow,
    A1.4), hp_rx +20 judged for each burst. Where sock.log shows no borrow covering it by rule[0] (renewal_cover),
    another burst at each following renewal, its first packet RENEW_STEP_US later each time, at most RENEW_TRIES
    (openg7250, 21 Dec: the image's REQUEST comes 1 to 18 ms after R, and a 10 ms train meets a 2 ms window by
    chance); a part naming the times only if every burst missed. fits(what, cost_s) (b5_23_guard): each burst
    only where the wait for its renewal and the burst still fit the row's budget; else a part, no pass."""
    cover, lead = rule
    from .t_mgmt import borrows_of, dhcp_messages, sock_log_read
    label = f"{tag} 20 packets {spacing_us // 1000} ms apart during a DHCP renewal's borrow of the management socket"
    obs = lambda: int((ctx.fixture("hw.observe") or {}).get("t_us", 0))  # noqa: E731
    misses = []
    ctx.fixture("sock.log", action="start")
    try:
        for k in range(RENEW_TRIES):
            step = lead + k * RENEW_STEP_US
            r = next_renewal_us(radio_requests(dhcp_messages(ctx)), obs())
            if r is None:
                ctx.part(f"{label}: dhcp.log shows no DHCPREQUEST from the radio, so the renewal could not be placed")
                return
            a = hp_rx()
            now = obs()
            while r + step - now < 50_000:  # the read took us past it: the next renewal
                r += int(RENEW_LEASE_S * 1e6 / 2)
            offs = [r + step - now + n * spacing_us for n in range(20)]
            if fits and not fits(f"{label}, burst {k + 1}", offs[-1] / 1e6 + 1.0):
                return
            rep = ctx.fixture("net.inject", host=0, from_port=port, to_port=PORT_HP, at_us=offs,
                              payloads=[high_priority(run=True).hex() for _ in offs]) or {}
            placed = rep.get("t_us") or []
            if len(placed) != len(offs):
                from .core import RunnerFault
                raise RunnerFault(f"net.inject placed {len(placed)} of the {len(offs)} renewal burst packets: {rep}")
            ctx.fixture("time.wait", _timeout=60 + offs[-1] * 1e-5, us=offs[-1] + 5_000)
            z = hp_rx()
            ok, detail = renewal_cover([b for b in borrows_of(sock_log_read(ctx, judge=False)) if b[1] >= now],
                                       placed, [q for q in radio_requests(dhcp_messages(ctx)) if q >= now], cover)
            tr = f"burst {k + 1} (R + {step / 1000:g} ms)"
            ctx.eq(f"{label}, {tr}: hp_rx +20", None if a is None or z is None else z - a, 20)
            if ok:
                ctx.notes.append(f"{label}: {tr}: {detail}" + (f"; earlier bursts missed: {'; '.join(misses)}"
                                                                 if misses else ""))
                return
            misses.append(f"{tr}: {detail}")
    finally:
        ctx.fixture("sock.log", action="stop")
    ctx.part(f"{label}: the renewal's borrow did not cover any of {len(misses)} bursts ({'; '.join(misses)}): "
             "not judged")


@test("T-B5-23")
def t_b5_23(ctx):
    """The cases of T-B5-20 under load (spec 173e47f4): while management reads (GET_STATS, IDENTIFY) are answered on
    port 7251, (a) with no DUC I&Q stream both back-to-back pairs (run 1 then 0, and 0 then 1) are processed and none of
    20 packets 1 ms apart is lost; (b) while the owner also streams DUC I&Q to port 1029 at 192 ksps, the pairs and 20
    packets 10 ms apart (B2.3 "Beside a DUC stream"; 0142). In each case GET_STATS hp_rx rises by the number sent (B2.3
    "High Priority bursts" and "Flash work"; A3.10; 0054, 0055, 0058). A third packet within 2 ms of a pair is outside
    B2.3's figures: reported, not judged. Only Table M-6's hp_rx is read. Where net.inject and time.wait are offered
    the bursts are placed in emulated time; else the host paces them. The DUC stream: duc.feed where offered, else
    net.inject, else the host (t_m3_caps.iq_feed). The DHCP case (fw-m4; openg7250, 21 Dec): where dhcp.server,
    power.cycle, net.inject, time.wait, sock.log, hw.observe and net.endpoint are offered, a lease of RENEW_LEASE_S
    first (a power cycle in DHCP mode), and in each case 20 more packets placed from the image's renewal (its
    DHCPREQUEST while bound borrows the management socket) at R + 1 ms, judged where at least one arrives from that
    DHCPREQUEST until sock.log shows the socket back on 7251 (spec, 21 Dec; RENEW_A, RENEW_B);
    elsewhere a part."""
    import threading
    from contextlib import nullcontext
    from .mgmt import Mgmt, stats
    from .t_m3_caps import iq_feed
    fx = ctx.endpoint.get("fixtures", [])
    inject = "net.inject" in fx and "time.wait" in fx
    from .core import RadioClock
    clock = RadioClock(ctx)
    fits = b5_23_guard(ctx, clock, clock.now())  # from the row's start: the lease's power cycle counts
    renew = renewal_lease(ctx)  # before any session and before the management socket: the address may change
    mg = Mgmt(ctx.net)

    def hp_rx():
        st = stats(mg)
        ctx.got(st, "GET_STATS")
        return st.get("hp_rx")

    def case(tag: str, duc: bool, spacing_us: int, rule: tuple[str, int]):
        stop = threading.Event()
        with Host(ctx.net) as h:
            h.feed_iq = h.ask_iq = False  # no automatic feed: the DUC stream is case (b)'s own
            h.start()

            def mgmt_reads():  # management reads, paced (A1.10 S4): GET_STATS and IDENTIFY
                from .mgmt import req_retransmit
                with Mgmt(ctx.net) as m2:
                    # host time only, no fixture: the main thread's time.wait blocks the runner, and an hw.observe from
                    # here waited 19.5 s wall for it (count of dedd9601); these answers are load, not judged
                    m2.pace, m2.host_time = 10, True
                    while not stop.is_set():
                        stats(m2)
                        req_retransmit(m2, "IDENTIFY")

            load = threading.Thread(target=mgmt_reads, daemon=True)
            load.start()
            try:
                with (iq_feed(ctx, h, 0.05) if duc else nullcontext()):
                    for _ in range(5):
                        h.keepalive()
                        h.recv(0.05)

                    def burst(offsets_us, runs=None):
                        time.sleep(0.01)  # no High Priority packet within 2 ms before it
                        a = hp_rx()
                        pkts = [high_priority(run=r) for r in (runs or [True] * len(offsets_us))]
                        if inject:
                            ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP, at_us=offsets_us,
                                        payloads=[x.hex() for x in pkts])
                            ctx.fixture("time.wait", _timeout=60, us=max(offsets_us) + 5_000)
                        else:
                            t0 = time.perf_counter()
                            for pkt, off in zip(pkts, offsets_us):
                                while time.perf_counter() - t0 < off / 1e6:
                                    pass
                                h.s.sendto(pkt, ctx.net.dest(PORT_HP))
                            time.sleep(0.01)
                        z = hp_rx()
                        return None if a is None or z is None else z - a

                    got = burst([0, WIRE_US], [True, False])
                    h.running = False
                    ctx.eq(f"{tag} run 1 then run 0 back to back, no third within 2 ms: hp_rx +2", got, 2)
                    radio_pause(0.2)  # host and radio time (the host-clock audit, 2 Dec)
                    got = burst([0, WIRE_US], [False, True])
                    h.running = True
                    ctx.eq(f"{tag} run 0 then run 1 back to back: hp_rx +2", got, 2)
                    for _ in range(3):
                        h.keepalive()
                        h.recv(0.05)
                    got = burst([k * spacing_us for k in range(20)])
                    ctx.eq(f"{tag} 20 packets {spacing_us // 1000} ms apart: hp_rx +20", got, 20)
                    got = burst([0, WIRE_US, 1000])
                    ctx.notes.append(f"{tag} a third packet 1 ms after a pair (outside B2.3's figures): hp_rx +{got} "
                                     "of 3, not judged")
                    if renew:  # inside the DUC stream of (b), as the other bursts
                        renewal_burst(ctx, h.port, hp_rx, tag, spacing_us, rule, fits)
            finally:
                stop.set()
                load.join(2)
                h.stop()

    first = B5_23_CASE_S + (RENEW_LEASE_S / 2 + 1.0 if renew else 0.0)  # the bursts, and one renewal's wait
    try:
        for args in (("(a) under management load, no DUC stream:", False, 1000, RENEW_A),
                     ("(b) under management load beside the owner's DUC stream at 192 ksps:", True, 10_000, RENEW_B)):
            if not fits(f"case {args[0].split(' ')[0]}", first):
                break
            case(*args)
    finally:
        if renew:
            ctx.fixture("dhcp.stop")
        mg.close()
    ctx.notes.append("bursts placed in emulated time (net.inject, time.wait)" if inject else "bursts paced by the host")
