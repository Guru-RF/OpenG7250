"""B6.10 wideband data and B6.11 microphone data, judged from the capability record and from what the radio sends out
of its local ports 1027 (wideband only, Table B2-2) and 1026 (nothing in this version, Table B2-2).

GPL-3.0-or-later, (c) 2026 ON8ST.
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


def judge_wideband(packets: list[tuple[bytes, float]], listen_s: float) -> list[str]:
    """From M2 (B6.10): every packet 1028 bytes; the sequence numbers run 0-7 in every frame; one frame every 50 ms
    (8 packets each). Returns what is wrong."""
    bad = []
    if not packets:
        return ["no wideband packet"]
    lens = sorted({len(d) for d, _ in packets})
    if lens != [WB_LEN]:
        bad.append(f"packet lengths {lens}, want [{WB_LEN}]")
    seqs = [struct.unpack_from(">I", d)[0] for d, _ in packets if len(d) >= 4]
    first = seqs.index(0) if 0 in seqs else len(seqs)
    run = seqs[first:]
    want = [i % WB_FRAME_M2 for i in range(len(run))]
    if run != want:
        at = next(i for i, (a, b) in enumerate(zip(run, want)) if a != b) if any(a != b for a, b in zip(run, want)) else len(want)
        bad.append(f"sequence numbers not 0-7 in every frame: {run[max(0, at - 3):at + 5]} at packet {first + at}")
    if any(s > 7 for s in seqs[:first]):
        bad.append(f"a sequence number above 7 before the first frame: {seqs[:first]}")
    frames = run.count(0)
    rate = frames / listen_s
    if not 18 <= rate <= 22:  # 20 frames per second; 10 % for the window's edges and a host's scheduler
        bad.append(f"{frames} frames in {listen_s:g} s ({rate:.1f} per second), want 20")
    return bad


@test("T-B6-21")
def t_b6_21(ctx: Ctx):
    """Before M2 (record `streams` bit 4 = 0) a wideband enable sends nothing out of port 1027 and `wb_format` =
    `wb_frame` = 0; from M2 (bit 4 = 1) the record says 512 samples, 16 bits, 50 ms and 8 packets, and an ADC0 enable
    with bytes 24-28 at 0 gives 8 packets of 1028 bytes every 50 ms with sequence numbers 0-7 in every frame (B6.10,
    B4.8, B11.2)."""
    with Host(ctx.net) as h:
        rec = need_record(ctx, h)
        m2 = bool(rec[STREAMS] >> 4 & 1)
        h.start()
        h.recv_alive(0.1)
        h.send(PORT_DISC, wideband_general())
        got = [(d, t) for p, d, t in h.recv_alive(LISTEN_S + 0.2, PORT_WB) if p == PORT_WB]
        h.send(PORT_DISC, general())  # wideband off again
        h.stop()
    if not m2:
        ctx.eq("before M2 (streams bit 4 = 0): wb_format and wb_frame 0", (rec[WB_FORMAT], rec[WB_FRAME]), (0, 0))
        ctx.eq("before M2: a wideband enable sends nothing out of port 1027", len(got), 0)
        ctx.part("from M2: 8 packets of 1028 bytes every 50 ms, sequence 0-7 in every frame: streams bit 4 = 0 here")
        return
    ctx.eq("from M2: wb_format 512 samples, 16 bits, 50 ms; wb_frame 8", (rec[WB_FORMAT], rec[WB_FRAME]),
           (WB_FORMAT_M2, WB_FRAME_M2))
    t0 = got[0][1] if got else 0
    window = [(d, t) for d, t in got if t - t0 < LISTEN_S]
    ctx.eq("from M2: the wideband stream as B6.10 (1028 bytes, sequence 0-7 per frame, 20 frames per second)",
           judge_wideband(window, LISTEN_S), [])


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
