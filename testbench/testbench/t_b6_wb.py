"""B6.10 wideband data and B6.11 microphone data, judged from the capability record and from what the radio sends out
of its local ports 1027 (wideband only, Table B2-2) and 1026 (nothing in this version, Table B2-2).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import struct

from .core import Ctx, test
from .p2 import PORT_DISC, Host, general, need_record

PORT_WB, PORT_MIC = 1027, 1026  # the radio's local ports of these streams (Table B2-2)
STREAMS, WB_FORMAT, WB_FRAME = 0x0C, 0x55, 0x56
WB_FORMAT_M2, WB_FRAME_M2, WB_LEN = 0x02001032, 8, 1028  # 512 samples, 16 bits, 50 ms; 8 packets (B4.8, B6.10)
LISTEN_S = 1.0


def wideband_general(params: bytes = b"\x00" * 5) -> bytes:
    """A General packet with the ADC0 wideband enable (byte 23 bit [0]) and bytes 24-28 as given (0: the fixed
    values, B6.10)."""
    b = bytearray(general())
    b[23] = 0x01
    b[24:29] = params
    return bytes(b)


# B6.10's frame tolerance (0140 items 3 and 4, spec 86825544), on the wire at the radio's port: (period us, gaps per
# mean window, mean tolerance, cap per frame gap us), measured at each frame's first packet (sequence number 0)
WB_RULE = (50_000, 20, 0.02, 55_000)
FIRST_FRAME_US = 55_000  # the first frame after the enable takes effect within 55 ms of it
WB_LISTEN_S = 1.3  # 21 frames and more at 50 ms: one window of 20 frame gaps at least
CITE_WB = ("B6.10, 0140 item 3", "B6.10, 0140 item 3")
DROP_FLAG_US = 55_000  # a B11.7 drop flag (status byte 30 bit [0]) counts for a gap up to the unkeyed status cap after it


def wb_frames(pk: list[tuple[int, int]]) -> tuple[list[dict], list[str]]:
    """The frames of a wideband stream from (sequence number, send time us) in send order (B6.10, 0140 item 3): a
    frame starts at sequence number 0, or at a number not above the last one where that comes half a period or more
    after the frame's start (its first packets dropped, B11.7); a frame's numbers rise (gaps in them are packets
    dropped, counted); a number that falls sooner is out of order, as is one above 7. Returns ([{t0, first, n, last}],
    faults)."""
    frames, bad = [], []
    for seq, t in pk:
        if seq > 7:
            bad.append(f"sequence number {seq} above 7 at {t} us")
            continue
        cur = frames[-1] if frames else None
        if cur is None or seq == 0 or (seq <= cur["last"] and t - cur["t0"] >= WB_RULE[0] // 2):
            frames.append({"t0": t, "first": seq, "n": 1, "last": seq})
        elif seq <= cur["last"]:
            bad.append(f"sequence number {seq} after {cur['last']} in the frame of {cur['t0']} us (out of order)")
        else:
            cur["n"] += 1
            cur["last"] = seq
    return frames, bad


def frame_gaps(frames: list[dict], flags_us: list[int] = ()) -> tuple[list[int], set, int]:
    """(the frame gaps in us, measured at each frame's first packet; the indices of those that span a counted loss,
    0140 item 4; the packets dropped). A gap spans a loss where either of its frames lacks a packet (the missing
    sequence numbers; the last frame counted only up to its last packet, as the window may end in it), where the
    later frame's first packet is not number 0 (its start unknown), or where a status packet with byte 30 bit [0]
    (B11.7) was sent from the gap's start to DROP_FLAG_US after its end (a whole frame dropped shows no missing
    number)."""
    def lost(i):
        f = frames[i]
        return (f["last"] + 1 if i == len(frames) - 1 else 8) - f["n"]
    drops = sum(lost(i) for i in range(len(frames)))
    gaps = [b["t0"] - a["t0"] for a, b in zip(frames, frames[1:])]
    ex = {i for i in range(len(gaps)) if lost(i) or lost(i + 1) or frames[i + 1]["first"] or frames[i]["first"]
          or any(frames[i]["t0"] <= x <= frames[i + 1]["t0"] + DROP_FLAG_US for x in flags_us)}
    return gaps, ex, drops


def judge_frames(ctx, label: str, pk: list[tuple[int, int]], enable_us: int | None, flags_us: list[int],
                 slack_us: int) -> None:
    """0140 items 3 and 4 over a wideband stream ((sequence number, send time us)): in order, the first frame within
    55 ms of the enable, every frame gap at most 55 ms and any 20 summing to 1 s +- 2 %, gaps over a drop excused."""
    from .t_b9 import judge_rates
    frames, bad = wb_frames(pk)
    ctx.eq(f"{label}: a frame's packets in order, its last before the next frame's first (B6.10, 0140 item 3)", bad, [])
    if not frames:
        ctx.check(f"{label}: wideband frames", False, "no frame")
        return
    if enable_us is None:
        ctx.part(f"{label}: the first frame within 55 ms of the enable (0140 item 3) not judged: no enable time")
        ctx.no_pass = True
    else:
        d = frames[0]["t0"] - enable_us
        ctx.check(f"{label}: the first frame within {FIRST_FRAME_US / 1000:g} ms of the enable (B6.10, 0140 item 3)",
                  0 <= d <= FIRST_FRAME_US + slack_us, f"{d / 1000:.3f} ms (first number {frames[0]['first']})")
    gaps, ex, drops = frame_gaps(frames, flags_us)
    if drops or ex:
        ctx.notes.append(f"{label}: {drops} packets dropped (B11.7, counted losses), {len(ex)} frame gaps spanning a "
                         "loss not judged (0140 item 4)")
    judge_rates(ctx, f"{label}: frame period at sequence number 0", gaps, WB_RULE, slack_us, ex, CITE_WB)


def wb_lengths(packets: list[bytes]) -> list[int]:
    """The distinct lengths of the wideband packets received: [WB_LEN] alone from M2 (B6.10: 1028 bytes each); [] for
    none, which fails it too."""
    return sorted({len(d) for d in packets})


def seq_of(d: bytes) -> int:
    return struct.unpack_from(">I", d)[0] if len(d) >= 4 else -1


@test("T-B6-21")  # not whole: before M2 the row is judged and the from-M2 half a part (catalogue note)
def t_b6_21(ctx: Ctx):
    """Before M2 (record `streams` bit 4 = 0) a wideband enable sends nothing out of port 1027 and `wb_format` =
    `wb_frame` = 0; from M2 (bit 4 = 1) the record says 512 samples, 16 bits, 50 ms and 8 packets, and an ADC0 enable
    with bytes 24-28 at 0 gives packets of 1028 bytes with sequence numbers 0-7 in every frame, judged by B6.10's
    frame tolerance (0140, spec 86825544) on the wire: where net.log is offered every send it shows to the host's port
    (the enable: the General packet's arrival; two 1 us stamp ticks on the emulator, + 10 ms on the model), elsewhere
    the receive times (+ 10 ms for the host): the first frame within 55 ms of the enable, every frame gap at most 55 ms and any 20
    summing to 1 s +- 2 %, measured at sequence number 0, the packets of a frame in order and before the next frame's
    first; a gap that spans a drop under B11.7 (a missing number, or status byte 30 bit [0]) not judged (B6.10, B4.8,
    B11.2, B11.7)."""
    import time
    from .p2 import PORT_DDC
    from .t_a2 import netlog_read, netlog_start
    from .t_b9 import HOST_SLACK_US, STAMP_TICKS, STAMP_US, sent_us
    logged = netlog_start(ctx)  # wherever offered (the emulator, the model)
    emu = ctx.kind == "emulator"
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
        m2 = bool(rec[STREAMS] >> 4 & 1)
        h.start()
        h.recv_alive(0.1)
        t_en = time.monotonic()  # the receive times' clock (Host._recv_host)
        h.send(PORT_DISC, wideband_general())
        got = h.recv_alive(WB_LISTEN_S + (0 if m2 else -0.3))
        h.send(PORT_DISC, general())  # wideband off again
        h.stop()
    wb = [(d, t) for p, d, t in got if p == PORT_WB]
    if not m2:
        ctx.eq("before M2 (streams bit 4 = 0): wb_format and wb_frame 0", (rec[WB_FORMAT], rec[WB_FRAME]), (0, 0))
        ctx.eq("before M2: a wideband enable sends nothing out of port 1027", len(wb), 0)
        ctx.part("from M2: 8 packets of 1028 bytes every 50 ms, sequence 0-7 in every frame: streams bit 4 = 0 here")
        return
    ctx.eq("from M2: wb_format 512 samples, 16 bits, 50 ms; wb_frame 8", (rec[WB_FORMAT], rec[WB_FRAME]),
           (WB_FORMAT_M2, WB_FRAME_M2))
    ctx.eq(f"from M2: every wideband packet {WB_LEN} bytes (B6.10)", wb_lengths([d for d, _ in wb]), [WB_LEN])
    status = [(d, t) for p, d, t in got if p == PORT_DDC and len(d) > 30]
    if logged:
        ent = netlog_read(ctx)
        mine = [e for e in ent if str(e.get("peer", "")).endswith(f":{h.port}")]
        disc = [e["t_us"] for e in mine if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_DISC]
        sends = [e for e in mine if e.get("dir") == "from_radio" and e.get("radio_port") == PORT_WB]
        first = min((e["t_us"] for e in sends), default=None)
        enable = max((t for t in disc if first is None or t <= first), default=None)
        off = min((t for t in disc if enable is not None and t > enable), default=None)
        pk = [(seq_of(bytes.fromhex(e.get("head", ""))), e["t_us"]) for e in sends
              if enable is not None and e["t_us"] >= enable and (off is None or e["t_us"] <= off)]
        flagged = [d for d, _ in status if d[30] & 1]
        flags = [u for u in sent_us(ent, PORT_DDC, h.port, flagged) if u is not None]
        judge_frames(ctx, "from M2 (net.log)", pk, enable, flags, STAMP_TICKS * STAMP_US if emu else HOST_SLACK_US)
    else:
        pk = [(seq_of(d), round(t * 1e6)) for d, t in wb]
        flags = [round(t * 1e6) for d, t in status if d[30] & 1]
        judge_frames(ctx, "from M2 (receive times)", pk, round(t_en * 1e6), flags, HOST_SLACK_US)


@test("T-B6-23")
def t_b6_23(ctx: Ctx):
    """No microphone packets unless `streams` bit 3 is set; in this version bit 3 is 0 and nothing at all comes out
    of port 1026, while a session runs with DDC0 enabled and a wideband enable sent (B6.11, B4.8, Table B2-2)."""
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
        ctx.eq("record streams bit 3 (microphone data): 0 in this version", rec[STREAMS] >> 3 & 1, 0)
        h.start()
        h.send(PORT_DISC, wideband_general())
        got = [p for p, _, _ in h.recv_alive(LISTEN_S, PORT_MIC) if p == PORT_MIC]
        h.send(PORT_DISC, general())
        h.stop()
    ctx.eq(f"no datagram out of port 1026 in {LISTEN_S:g} s of a running session", len(got), 0)
