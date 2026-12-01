"""T-B10-E01 to T-B10-E05: the emulator counterparts of radio-only B10 tests (spec analysis/coverage-audit-m1-m5.md,
section 3, e233fc8 on spec/draft), judged through the register answers, hw.observe and key.log, never RF. As in
t_emu_a3: the halves where nothing keys are judged now; each half that asserts SEND or moves a relay or pa_dac is a
named part (M4), and a test made only of such halves is a skip with that reason. fw's host tests cover the rules of
B10-E01 to -E05 meanwhile.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

from .core import Ctx, Skip, test
from .p2 import PORT_DUC, Host
from .t_emu_a3 import CONTROL, M4, arm, key_log_on, no_send, ptt_edge, release, tx_path, up

NO_MODE_CLASS = 9  # TX_ARM_STATE reject reason [15:8] (Table B8-3)
SR_RATE, SR_SIZE, SR_TX_NOT_CALIBRATED = 3, 4, 14  # STREAM_STATUS reasons (Table B8-3)


@test("T-B10-E01", whole=True)  # the positive control is an M4 part: no pass until it lights up
def t_b10_e01(ctx: Ctx):
    """B10.3: an arm without TX_MODE_CLASS is rejected with NO_MODE_CLASS, and no SEND follows a PTT edge (register
    answers, hw.observe, key.log). All of it is a refusal: judged now."""
    ctx.need("hw.observe")
    with Host(ctx.net) as h:
        pairs = up(h)  # no TX_MODE_CLASS write
        st = arm(ctx, h, pairs)
        ctx.eq("no TX_MODE_CLASS: the arm rejected with NO_MODE_CLASS (TX_ARM_STATE [3:0] 0, [15:8] 9)", st,
               (0, NO_MODE_CLASS))
        log = key_log_on(ctx)
        ptt_edge(ctx, h)
        no_send(ctx, h, "a PTT edge after the rejected arm", log)
        release(h)
        h.stop()
    ctx.part(CONTROL)


@test("T-B10-E02")
def t_b10_e02(ctx: Ctx):
    """B10.5: keyed with no High Priority packet, SEND is released at KEYED_TIMEOUT (500 ms, then a written 100 ms)
    within the tolerance of B10.5 and the arm is kept; with DUC I&Q stopped, SEND is released after the underrun time.
    Every half needs a key."""
    raise Skip("SEND released at KEYED_TIMEOUT and after the TX IQ underrun, the arm kept: " + M4)


@test("T-B10-E03")
def t_b10_e03(ctx: Ctx):
    """B10.5b: with CW and break-in, the T/R relay and SEND follow key.log (asserted before the first element, held
    through the hang delay, released after it); with break-in clear, a PTT edge keys. Every half needs a key."""
    raise Skip("the T/R relay and SEND following key.log with break-in, and a PTT edge keying with break-in clear: "
               + M4)


@test("T-B10-E04", whole=True)  # the keyed half is an M4 part: no pass until it lights up
def t_b10_e04(ctx: Ctx):
    """B10.6: a DUC rate other than 192 ksps or bits other than 24 refuse TX IQ with the reason of B10.6, and no SEND
    follows a PTT edge. All of it is a refusal: judged now. TX locked (record tx bit 4 = 0) gives reason 14 first
    (Table B8-3's order, as T-B10-10), so there the rate and bits reasons are a part; the no-SEND halves run."""
    from .t_b10_more import duc0_status, duc_raw
    ctx.need("hw.observe")
    locked = None
    for label, duc, reason in (("DUC0 rate 384", duc_raw(384, 24), SR_RATE), ("DUC0 bits 16", duc_raw(192, 16), SR_SIZE)):
        with Host(ctx.net) as h:
            pairs = up(h, mode_class=1)
            locked = not tx_path(ctx, h)
            if not locked:
                st = arm(ctx, h, pairs)
                ctx.eq(f"{label}: armed first (TX_ARM_STATE [3:0] = 1)", None if st is None else st[0], 1)
            h.send(PORT_DUC, duc)
            h.recv(0.1)
            ctx.eq(f"{label}: DUC0 not running, reason {SR_TX_NOT_CALIBRATED if locked else reason}"
                   + (" (TX locked: 14 first)" if locked else ""), duc0_status(h),
                   (0, SR_TX_NOT_CALIBRATED if locked else reason))
            log = key_log_on(ctx)
            ptt_edge(ctx, h)
            no_send(ctx, h, f"{label}: a PTT edge", log)
            release(h)
            h.stop()
    if locked:
        ctx.part("the rate and bits reasons 3 and 4 themselves: need TX unlocked (an arm), " + M4)
    ctx.part(CONTROL)


@test("T-B10-E05")
def t_b10_e05(ctx: Ctx):
    """B10.10: clearing General byte 58 bit 0 while keyed releases SEND (TX_STATE reason 7, the arm kept); setting it
    again asserts nothing until a new 0 -> 1 request. Every half starts from a key."""
    raise Skip("PA enable cleared while keyed releases SEND (reason 7), and nothing until a new edge after it is set "
               "again: " + M4)
