"""T-B10-49 to T-B10-53: the emulator counterparts of radio-only B10 tests (spec analysis/coverage-audit-m1-m5.md,
section 3, e233fc8 on spec/draft), judged through the register answers, hw.observe and key.log, never RF. As in
t_emu_a3: the halves where nothing keys are judged now; each half that asserts SEND or moves a relay or pa_dac is a
named part (M4), and a test made only of such halves is a skip with that reason. fw's host tests cover the rules of
T-B10-49 to -53 meanwhile.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Blocked, Ctx, Skip, test
from .item4 import item4_after
from .p2 import KEYED_TIMEOUT, PORT_DISC, PORT_DUC, TX_ARM_STATE, TX_STATE, Host, general, value
from .t_atu import F_TX, read
from .t_cw import on_route
from .t_emu_a3 import (CONTROL, EMU_KEYS, LOCKED, M4, RX_TR, arm, key_log_on, no_send, positive_control, ptt_edge, release,
                       tr_levels, tx_path, up)

NO_MODE_CLASS = 9  # TX_ARM_STATE reject reason [15:8] (Table B8-3)
SR_RATE, SR_SIZE, SR_TX_NOT_CALIBRATED = 3, 4, 14  # STREAM_STATUS reasons (Table B8-3)


@test("T-B10-49", whole=True)  # the positive control runs where the image keys (emu-keys); elsewhere a part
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
    if positive_control(ctx, "the positive control (TX_MODE_CLASS 1 written)") is None:
        ctx.part(CONTROL)


def keyed_owner(ctx, h: Host, what: str, mode_class: int = 1, cw_opts: int = 0):
    """An armed owner on DUC0 = F_TX (t_m3_atu.Owner: on the measurement-build route the flag is set first). Where no
    arm is possible (TX locked, no route: the emulator before M4) the test is a skip with what it needs, as before."""
    from .t_m3_atu import Owner
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX)
    try:
        o.setup(mode_class, cw_opts=cw_opts)
    except Blocked:
        raise Skip(f"{what}: {EMU_KEYS}{LOCKED}")
    return o


def keyed(h: Host) -> int | None:
    ts = read(h, TX_STATE)
    return None if ts is None else ts & 1


def tr_now(ctx) -> dict:
    return tr_levels(ctx.fixture("hw.observe") or {})


TX_TR = {k: 1 - v for k, v in RX_TR.items()}
WHAT_50 = "SEND released at KEYED_TIMEOUT and after the TX IQ underrun, the arm kept"


def netlog_start(ctx) -> bool:
    from .t_a2 import netlog_start as start
    return start(ctx)


def netlog_entries(ctx) -> list:
    from .t_dhcpmode import netlog_entries as entries
    return entries(ctx)


def release_after_last_hp(rep: dict, net: list) -> tuple[float | None, str]:
    """T-B10-50: ms from the last High Priority packet to SEND released (key.log's first key off after it). The packet's
    radio-time arrival from net.log (to_radio, port 1027) where given: openg7250, 14 Dec (ek32): against key.log's
    hp times the release came 24-32 ms late (534.2 ms at 500, 132.1 ms at 100), the host-time delivery delay, as in
    T-B10-16. Else key.log's hp times. (ms, the source named)."""
    from .p2 import PORT_HP
    hp = [e["t_us"] for e in net if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_HP]
    src = "net.log's arrival" if hp else "key.log"
    if not hp:
        hp = [e["t_us"] for e in rep.get("hp", [])]
    keys = rep.get("key", [])
    on = next((e["t_us"] for e in keys if e.get("on")), None)
    off = next((e["t_us"] for e in keys if not e.get("on") and on is not None and e["t_us"] >= on), None)
    before = [t for t in hp if off is not None and t <= off]
    return ((off - max(before)) / 1000 if before else None), src


@test("T-B10-50")
@item4_after("T-B10-50")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
@on_route
def t_b10_e02(ctx: Ctx):
    """B10.5: keyed with no High Priority packet, SEND is released at KEYED_TIMEOUT (500 ms, then a written 100 ms)
    within the tolerance of B10.5 and the arm is kept; with DUC I&Q stopped, SEND is released after the underrun time.
    Every half needs a key. Judged by key.log (the last High Priority arrival and the key change), the register
    answers and hw.observe; the host's DUC I&Q goes on while the High Priority packets stop, so the underrun does not
    come first."""
    from .t_b10_more import route_kt, underrun_us
    from .t_cw import read_all
    ctx.need("hw.observe")
    ctx.need("key.log")
    for kt in (500, 100):
        label = f"KEYED_TIMEOUT {kt}"
        with Host(ctx.net) as h:
            o = keyed_owner(ctx, h, WHAT_50)
            try:
                if kt != 500:
                    ctx.eq(f"{label} written", value(h.write([(KEYED_TIMEOUT, kt)]), KEYED_TIMEOUT), kt)
                ctx.fixture("key.log", action="start")
                logged = netlog_start(ctx)
                o.set(ptt=True)
                o.idle(0.1)
                ctx.eq(f"{label}: keyed first (TX_STATE bit 0)", keyed(h), 1)
                h.recv(kt / 1000 + 0.25)  # no High Priority packet; the I&Q feed goes on
                rep = read_all(ctx)
                net = netlog_entries(ctx) if logged else []
                d, src = release_after_last_hp(rep, net)
                from .t_reset_rf import rf_off_guard_us
                g = rf_off_guard_us(ctx) / 1000  # openg7250, 15 Dec (ek36): 532.996 and 132.437 ms, the guard late
                if d is not None:
                    d -= g
                ctx.check(f"{label}: the unkey (RF off: key.log's release" + (f" less t_rf_off {g:g} ms" if g else "")
                          + f") {kt} to {kt + 10} ms after the last High Priority packet ({src})",
                          d is not None and kt <= d <= kt + 10, f"{d} ms")
                ctx.eq(f"{label}: unkeyed (TX_STATE bit 0)", keyed(h), 0)
                ctx.eq(f"{label}: the arm kept (TX_ARM_STATE 1)", (read(h, TX_ARM_STATE) or 0) & 0xF, 1)
                ctx.eq(f"{label}: the T/R lines back at their RX levels (hw.observe)", tr_now(ctx), RX_TR)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h, WHAT_50)
        route_kt(ctx, h, "the underrun")
        u = underrun_us(ctx)
        try:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("the underrun: keyed first, with DUC I&Q (TX_STATE bit 0)", keyed(h), 1)
            t0 = (ctx.fixture("key.log", action="start") or {}).get("t_us")
            h.mute()  # the DUC I&Q stops; the High Priority packets go on
            o.idle(u / 1e6 + 0.15)
            rep = read_all(ctx)
            offs = [e["t_us"] for e in rep["key"] if not e.get("on")]
            d = (offs[0] - t0) / 1000 if offs and t0 is not None else None
            # B10.5 counts the underrun from an empty FIFO: what it still holds at the stop (P-TIM-2's capacity, pending;
            # 4800 samples, 25 ms, provisional on the route) comes first. So: not before the underrun time, and within
            # the window waited
            ctx.check(f"DUC I&Q stopped: SEND released after the underrun time ({u / 1000:g} ms), within the "
                      f"{u / 1000 + 150:g} ms waited (key.log, from the stop)",
                      d is not None and u / 1000 <= d <= u / 1000 + 150, f"{d} ms after the stop")
            ts = read(h, TX_STATE)
            ctx.eq("the underrun: unkeyed, reason 3", None if ts is None else (ts & 1, ts >> 16 & 0xFF), (0, 3))
            ctx.eq("the underrun: the arm kept (TX_ARM_STATE 1)", (read(h, TX_ARM_STATE) or 0) & 0xF, 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


class _NoElements(Exception):
    """T-B10-51's break-in half skipped where the build has no element output."""


ITEM3_PRESS_MS = 5  # T-B10-51 (2): released inside A3.9a item 3's wait (a relay switch, then at least t_settle)
F_OTHER = 7.1e6  # T-B10-51 (2): DUC0 in another LPF band than F_TX (14.05 MHz), as T-A3-56's F7 and F14
RESET_KEY_S = 0.1  # a short key on the band the relays must be in, then the hang delay out (fw-m4, 73a8d45a)


def cw_relays_at_f_tx(cw) -> None:
    """T-B10-51 (fw-m4, 73a8d45a): the image never moves the relays unkeyed (until P-RF-1); after a key they stay in
    that TX state. So the relays are put in F_TX's band by a key there: one dot with DUC0 at F_TX (the TX state of
    F_TX), then the hang delay out; the case's press with DUC0 at F_OTHER then needs a move."""
    from .t_cw import DOT, HANG_MS
    cw.play([(0, DOT), (60, 0)], 200, duc0_hz=F_TX)
    cw.idle(HANG_MS / 1000 + 0.1)


def owner_relays_at_rx(o) -> None:
    """The PTT case's set-up (fw-m4, 73a8d45a): a short PTT key with DUC0 at F_OTHER puts the relays in its TX state
    (they stay there unkeyed); the case's PTT edge with DUC0 at F_TX then needs a move."""
    duc = o.hp.get("duc0_hz", F_TX)
    o.set(duc0_hz=F_OTHER, ptt=True)
    o.idle(RESET_KEY_S)
    o.set(ptt=False)
    o.idle(HANG_IDLE_S)
    o.set(duc0_hz=duc)
    o.idle(0.05)


THROUGH_PRESS_MS = 45  # T-B10-51 (4): a dot held through the one settle of a relay move (t_settle 20 ms + margin)
PTT_SETTLE_RELEASE_MS = 5  # T-B10-51 PTT case: the release inside the settle after a relay move (spec 9308a1ad)
SHORT_PRESS_MS = 10  # T-B10-51 (spec 6775dca2): a press released inside the key sequence of A3.9a item 4 (t_settle
# 20 ms in the simulated set; emu-keys' key sequence about 21 ms)


def relay_window(log_rf, press_us, settle_us: int) -> tuple:
    """Spec 9308a1ad (B10.5a): with one settle, an edge that needs an RF-path change waits out the settle from the
    relay command (the band relays and the key's T/R relay commanded together) before key-on. (the first relay move
    after the press, rf.log relay or relay_word; that move + t_settle, key-on's earliest), (None, None) where unseen."""
    if press_us is None:
        return None, None
    rm = next((e["t_us"] for e in (log_rf or []) if e["kind"] in ("relay", "relay_word") and e["t_us"] >= press_us),
              None)
    return rm, (None if rm is None else rm + settle_us)


REPEAT_PARAM, REPEAT_ENV = "t_b10_51_repeat", "G7250_T_B10_51_REPEAT"  # gate 463: case (2) repeated N times
REPEAT_CLAIM = 100  # the repeat claim's count (gate 463: at least 100 on 08e38ede)


def repeat_of(ctx) -> int:
    """Case (2)'s repeats: params t_b10_51_repeat, else G7250_T_B10_51_REPEAT, else 1; a whole number of at least 1."""
    import os
    v = (getattr(ctx, "params", None) or {}).get(REPEAT_PARAM, os.environ.get(REPEAT_ENV))
    try:
        n = int(v) if v not in (None, "") else 1
    except (TypeError, ValueError):
        raise Skip(f"{REPEAT_PARAM} / {REPEAT_ENV} {v!r}: not a whole number") from None
    if n < 1:
        raise Skip(f"{REPEAT_PARAM} / {REPEAT_ENV} {n}: at least 1")
    return n


def case2_repeated(ctx, cw, n: int) -> None:
    """Gate 463, 465 N1: T-B10-51 case (2) repeated n times in one row, each in a new transmission (the hang delay run
    out between). A repeat is planned where rf.log shows the relay move after the press and the release came before
    key-on (the move + t_settle); the others are counted apart, a part (no relay move: the premise unverified; released
    after key-on: a busy run, not the image), not judged. Over the planned repeats: no element, no RF, nothing latched
    over 300 ms in every one, and not transmitting after; 'J of P planned (of N)' and the failing repeats named. Fewer
    than 100 planned repeats: a part and no pass for the repeat claim."""
    from .t_cw import DOT, HANG_MS
    from .t_m3_rfpath import t_settle_us
    late, unverified, elem_bad, ts_bad, planned = [], [], [], [], 0
    for i in range(n):
        cw_relays_at_f_tx(cw)  # the previous repeat left the relays in F_OTHER's band
        log = cw.play([(0, DOT), (ITEM3_PRESS_MS, 0)], 300, after_train=lambda: read(cw.h, TX_STATE),
                      duc0_hz=F_OTHER)
        ts = log.after
        rf_on = [e["t_us"] for e in (log.rf or []) if e["kind"] == "rf" and e["value"] == 1]
        press = log.edges[0][0] if log.edges else None
        rel = log.edges[1][0] if len(log.edges) > 1 else None
        rm, kon = relay_window(log.rf, press, t_settle_us(ctx))
        cw.idle(HANG_MS / 1000 + 0.1)
        if rm is None:
            unverified.append(i)
            continue
        if rel is None or rel >= kon:
            late.append((i, None if rel is None or press is None else round((rel - press) / 1000, 2)))
            continue
        planned += 1
        if log.marks or log.open is not None or rf_on:
            elem_bad.append((i, len(log.marks), log.open is not None, len(rf_on)))
        if ts is None or ts & 1:
            ts_bad.append((i, ts))
    if unverified or late:
        ctx.part(f"(2) x {n}: {len(unverified) + len(late)} repeats not judged: {len(unverified)} with no relay move in "
                 f"rf.log (the premise unverified) {unverified[:5]}, {len(late)} released after key-on (a busy run, not "
                 f"the image; repeat, ms) {late[:5]}")
    if planned:
        ctx.check(f"(2) x {n}: in every planned repeat no element, no RF, nothing latched over 300 ms (a dot pressed "
                  f"with DUC0 moved to {F_OTHER / 1e6:g} MHz and released {ITEM3_PRESS_MS} ms later, in the settle; "
                  "spec 9308a1ad)", not elem_bad,
                  f"{planned - len(elem_bad)} of {planned} planned clean (of {n}); failing (repeat, marks, open, rf on): "
                  f"{elem_bad[:5]}")
        ctx.check(f"(2) x {n}: not transmitting after the train in every planned repeat (TX_STATE bit 0)", not ts_bad,
                  f"{planned - len(ts_bad)} of {planned} planned; failing: {ts_bad[:5]}")
    if planned < REPEAT_CLAIM:
        ctx.part(f"(2): {planned} planned repeats of {n}, below the repeat claim's {REPEAT_CLAIM} planned ({REPEAT_PARAM} "
                 f"/ {REPEAT_ENV}): no pass for that claim")
        ctx.no_pass = True


def first_element(ctx: Ctx, cw) -> None:
    """T-B10-51's first-element cases (B10.5a item 4, "First element of a transmission"; spec 6775dca2), each in a new
    transmission (the hang delay run out before): (1) iambic set, no RF-path change pending, a dot released inside
    the key sequence is sent whole, one mark of full length from RF enabled (DDC0 in DUC0's band, so no RF-path change
    is pending); (3) iambic clear, a press released before
    RF is enabled gives no RF; (2) a dot pressed with a DUC0 change to another RF-path state and released inside
    A3.9a item 3's wait forms no element and no RF, nothing latched (openg7250, 22 Dec: the press packet carries the
    change)."""
    from .t_cw import DOT, HANG_MS, IAMBIC, lengths, tol
    from .t_m3_rfpath import t_settle_us
    dot = lengths(20, 50)[0]
    # DDC0 in DUC0's band, the relays settled: the receive state is the TX state, so the key of (1) and (3) needs no
    # RF-path change (A3.9a item 3 includes the switch to the TX state at the key, A3.1b); (2) brings its own
    rx_was, cw.ddc0_hz = cw.ddc0_hz, F_TX
    cw.idle(0.1)
    cw.duc(IAMBIC, 20)
    log = cw.play([(0, DOT), (SHORT_PRESS_MS, 0)], 300)
    starts = [a for a, _ in log.marks]
    rel = log.edges[1][0] if len(log.edges) > 1 else None
    ctx.check(f"(1) iambic, a {SHORT_PRESS_MS} ms dot: released before RF enabled, inside the key sequence (as planned)",
              bool(starts) and rel is not None and rel < starts[0],
              f"release {rel}, mark start {starts[:1]}" if starts else "no mark")
    got = log.mark_lens()
    ctx.check(f"(1) iambic, a dot released inside the key sequence is sent whole: one mark of {dot / 1000:.0f} ms "
              f"+-{tol(dot) / 1000:.1f} ms from RF enabled (B10.5a item 4)",
              len(got) == 1 and log.open is None and abs(got[0] - dot) <= tol(dot),
              f"{[round(g / 1000, 2) for g in got]} ms" + ("" if log.open is None else ", one still open"))
    cw.idle(HANG_MS / 1000 + 0.1)
    n2 = repeat_of(ctx)
    if n2 > 1:  # gate 463: case (2) repeated, every repeat judged
        case2_repeated(ctx, cw, n2)
    else:
        # (2) the press packet itself carries DUC0 moved to another LPF band, so the key waits in A3.9a item 3 (the relays
        # switch, then t_settle); the dot released ITEM3_PRESS_MS later, inside that wait (openg7250, 22 Dec)
        cw_relays_at_f_tx(cw)
        log = cw.play([(0, DOT), (ITEM3_PRESS_MS, 0)], 300, after_train=lambda: read(cw.h, TX_STATE), duc0_hz=F_OTHER)
        ts = log.after
        rf_on = [e["t_us"] for e in (log.rf or []) if e["kind"] == "rf" and e["value"] == 1]
        from .t_m3_rfpath import t_settle_us
        press2 = log.edges[0][0] if log.edges else None
        rel2 = log.edges[1][0] if len(log.edges) > 1 else None
        rm, kon = relay_window(log.rf, press2, t_settle_us(ctx))
        win = ("relay move not in rf.log" if rm is None else
               f"relay move {(rm - press2) / 1000:.2f} ms after the press, its settle to key-on until "
               f"{(kon - press2) / 1000:.2f} ms, released at {None if rel2 is None else round((rel2 - press2) / 1000, 2)} ms")
        if rm is None:  # gate 459 N1: the premise unverified
            ctx.part("(2) the relay move's settle: rf.log shows no relay move after the press (the premise unverified); "
                     "the no-element judgement below stands on the press packet's DUC0 move alone")
            ctx.no_pass = True  # gate 460 N1
        else:
            ctx.check("(2) released before key-on: inside the settle window from the relay command (spec 9308a1ad; the "
                      "case's plan)", rel2 is not None and rel2 < kon, win)
        ctx.check(f"(2) iambic, a dot pressed with DUC0 moved to {F_OTHER / 1e6:g} MHz (another RF-path state) and released "
                  f"{ITEM3_PRESS_MS} ms later, before key-on (the settle of the relay move, A3.9a item 3's wait; spec "
                  f"9308a1ad): no element, no RF, nothing latched over 300 ms (no mark in "
                  f"{'cw.log' if log.from_cw else 'key.log'}; rf.log no rf 1 where offered; B10.5a)",
                  not log.marks and log.open is None and not rf_on,
                  f"marks {log.marks}, open {log.open}, rf on {rf_on[:3]}; {win}")
        ctx.check("(2) not transmitting after the train (TX_STATE bit 0, read right after it)", ts is not None and ts & 1 == 0,
                  "no TX_STATE answer" if ts is None else f"TX_STATE {ts:#010x}: bit 0 {ts & 1}")
        press = log.edges[0][0] if log.edges else None
        sw = [(e["kind"], round((e["t_us"] - press) / 1000, 2)) for e in (log.rf or [])
              if press is not None and e["kind"] in ("relay", "relay_word") and e["t_us"] >= press]
        rel = round((log.edges[1][0] - press) / 1000, 2) if len(log.edges) > 1 else None
        ctx.check("information (not judged): (2) the relay switch after the press (rf.log, ms from the press) and the "
                  "release", True, f"relay events {sw[:4] if log.rf is not None else 'not offered (no rf.log)'}; released "
                  f"at {rel} ms")
        cw.idle(HANG_MS / 1000 + 0.1)  # the keepalives carry F_TX: DUC0 back before the next case
    # (4) spec 9308a1ad: a dot pressed with the same move and held through the settle: key-on when the settle ends, the
    # element still held then sent whole
    cw_relays_at_f_tx(cw)  # case (2) left the relays in F_OTHER's band (08e38ede: no relay move for (4))
    log = cw.play([(0, DOT), (THROUGH_PRESS_MS, 0)], 300, duc0_hz=F_OTHER)
    press4 = log.edges[0][0] if log.edges else None
    rel4 = log.edges[1][0] if len(log.edges) > 1 else None
    rm4, kon4 = relay_window(log.rf, press4, t_settle_us(ctx))
    got4 = log.mark_lens()
    if rm4 is None or rel4 is None or rel4 <= kon4:  # gate 459 N1: the premise and the plan, else a part
        ctx.part("(4) a dot held through the relay move's settle: not judged, "
                 + ("rf.log shows no relay move after the press (the premise unverified)" if rm4 is None else
                    f"the release ({None if rel4 is None or press4 is None else round((rel4 - press4) / 1000, 2)} ms) "
                    f"not after key-on's earliest ({round((kon4 - press4) / 1000, 2)} ms): a slow run, not the plan"))
        ctx.no_pass = True  # gate 460 N1: a pass means every case judged
    else:
        ctx.check(f"(4) iambic, a dot pressed with DUC0 moved to {F_OTHER / 1e6:g} MHz and held {THROUGH_PRESS_MS} ms, "
                  f"through the relay move's settle: sent whole, one mark of {dot / 1000:.0f} ms "
                  f"+-{tol(dot) / 1000:.1f} ms from RF enabled (spec 9308a1ad; B10.5a item 4)",
                  len(got4) == 1 and log.open is None and abs(got4[0] - dot) <= tol(dot),
                  f"{[round(g / 1000, 2) for g in got4]} ms" + ("" if log.open is None else ", one still open")
                  + f"; relay move {(rm4 - press4) / 1000:.2f} ms after the press, settle until "
                  f"{(kon4 - press4) / 1000:.2f} ms, released at {round((rel4 - press4) / 1000, 2)} ms")
        from .t_emu_a3 import settle_before_rf
        settle_before_rf(ctx, "(4) a dot held through the relay move's settle", log.rf or [], press4)
    cw.idle(HANG_MS / 1000 + 0.1)
    cw.duc(0, 20)  # iambic clear: a straight key
    log = cw.play([(0, DOT), (SHORT_PRESS_MS, 0)], 300)
    rf_on = [e["t_us"] for e in (log.rf or []) if e["kind"] == "rf" and e["value"] == 1]
    ctx.check(f"(3) iambic clear, a {SHORT_PRESS_MS} ms press released before RF is enabled: no RF (no mark in "
              f"{'cw.log' if log.from_cw else 'key.log'}; rf.log no rf 1 where offered; B10.5a item 4)",
              not log.marks and log.open is None and not rf_on,
              f"marks {log.marks}, open {log.open}, rf on {rf_on[:3]}")
    # the plan, as (1)'s: the release inside the key sequence, before RF can be enabled (A3.9a item 4: the T/R
    # switch, then at least t_settle); a press that outlasts it would be a lawful key, so its 'no RF' says nothing
    from .t_m3_rfpath import t_settle_us
    press3 = log.edges[0][0] if log.edges else None
    rel3 = log.edges[1][0] if len(log.edges) > 1 else None
    settle = t_settle_us(ctx)
    ctx.check(f"(3) iambic clear, the {SHORT_PRESS_MS} ms press released inside the key sequence (before press + "
              f"t_settle {settle / 1000:g} ms, as planned)",
              press3 is not None and rel3 is not None and rel3 - press3 < settle,
              f"press {press3}, release {rel3}" + ("" if press3 is None or rel3 is None else
                                                    f" ({(rel3 - press3) / 1000:.2f} ms)"))
    cw.idle(HANG_MS / 1000 + 0.1)
    cw.ddc0_hz = rx_was
    cw.duc(IAMBIC, 20)
    cw.idle(0.1)


WHAT_51 = "the T/R relay and SEND following key.log with break-in, and a PTT edge keying with break-in clear"


def stored_rf2(ctx) -> int | None:
    """P-RF-2's re-command byte in the set the radio holds (GET_CALIBRATION), or None where not readable."""
    from .mgmt import Mgmt, parse_calibration
    try:
        with Mgmt(ctx.net) as c:
            r = c.req("GET_CALIBRATION")
        v = parse_calibration(r["payload"])[3].get("P-RF-2") if r and r.get("status") == 0 else None
        return v[4] if v is not None and len(v) >= 5 else None
    except Exception:  # noqa: BLE001 - a read-back's failure is named, never the row's error
        return None


def tr_back_check(ctx, ev: list, t_press: int) -> None:
    """T-B10-51's PTT case (openg7250, 28 Dec; HIS-07): a key given up inside the settle moves T and R back only after
    t_settle from T and R's own command, where re-command before settled is not allowed (P-RF-2 byte 4 = 0: the row's
    p_rf2_recommand 0, the stored set read back). T and R: rf.log tr (all four lines), else chain A's T and R bit
    (rf.log key on the emulator). Judged with the param at 0 and the set's byte read back 0; information otherwise."""
    from .t_m3_rfpath import t_settle_us
    from .t_mgmt import rf2_recommand
    from .emu_sensors import on_emulator, trace_events
    on = off = None
    if on_emulator(ctx) and getattr(ctx, "trace_file", None):
        # the T and R write itself by seq (987f7d80: rf.log's tr is the four lines' last change, 19.989 ms read)
        from .trace import tr_command_and_back
        on, off = tr_command_and_back(trace_events(ctx), t_press)
        kind = "trace"
    if on is None:
        kind = "tr" if any(e.get("kind") == "tr" for e in ev) else "key"
        on = next((e["t_us"] for e in ev if e["kind"] == kind and e["value"] == 1 and e["t_us"] >= t_press), None)
        off = next((e["t_us"] for e in ev if e["kind"] == kind and e["value"] == 0 and on is not None
                    and e["t_us"] > on), None)
    d = None if None in (on, off) else off - on
    ts = t_settle_us(ctx)
    src = {"trace": "the T/R lines' writes in hw.trace by seq: the first off RX, then the first back",
           "tr": "rf.log tr", "key": "chain A T and R bit, rf.log key"}[kind]
    detail = (f"T and R ({src}) commanded at "
              f"{None if on is None else (on - t_press) / 1000} ms after the edge, back "
              f"{None if d is None else d / 1000} ms after its command (t_settle {ts / 1000:g} ms)")
    want = rf2_recommand(ctx)
    if want != 0:
        ctx.check("information (not judged): T and R back after a key given up inside the settle (P-RF-2 re-command "
                  "allowed: the row's p_rf2_recommand 1)", True, detail)
        return
    got = stored_rf2(ctx)
    if got != 0:
        ctx.part(f"T and R back only after t_settle (P-RF-2 re-command not allowed): not judged, the stored set's byte "
                 f"reads {got}, not 0 (the variant did not take); {detail}")
        ctx.no_pass = True
        return
    if on is None:
        ctx.check("information (not judged): T and R not commanded after the edge (the key given up before it)", True,
                  detail)
        return
    ctx.check("with re-command before settled not allowed (P-RF-2 byte 4 = 0, read back): T and R moved back only "
              "after t_settle from its own command (HIS-07)", d is not None and d >= ts, detail)


def send_line_info(ctx, t0: int) -> None:
    """The image's Send step on the emulator: its 'SEND asserted' console line (emu-keys logs it when taken; fw-m4, 28
    Dec), as information; where the console is not offered, named."""
    from .t_emu_measure import console_all
    out = console_all(ctx)
    if out is None:
        ctx.check("information (not judged): the image's Send step (its console line)", True, "no console.log here")
        return
    hits = [e for e in out if "SEND asserted" in str(e.get("line", "")) and (e.get("t_us") or 0) >= t0]
    ctx.check("information (not judged): the image's Send step after the edge (console 'SEND asserted')", True,
              f"{len(hits)} lines" + (f", first at {hits[0].get('t_us')} us" if hits else ""))


PTT_INJECT_US = 20_000  # the PTT case on the emulator: the press placed this far ahead of its net.inject call


def ptt_released_in_settle(ctx, h, o) -> None:
    """T-B10-51's PTT case (spec 9308a1ad, 2ba134a1): a PTT edge whose key needs a relay move, released
    PTT_SETTLE_RELEASE_MS later, inside the relay move's settle (before the key of A3.1a, the settle's end). Inside the
    settle bias, chain A and the T and R relay may move (2ba134a1), so chain A's T and R bit (rf.log key 1) is not the
    key. Judged: no element and no RF (no SEND asserted, no rf 1, no nonzero drive word after the edge over 300 ms),
    nothing latched and the unkey after the release (TX_STATE unkeyed). The release's moment: its arrival at port 1027
    (key.log) where offered. On the emulator the press and the release are placed by net.inject on the radio's clock
    (emu 73a8d45a: the host's release arrived at +18.8 ms, not 5)."""
    from .core import radio_wait
    from .t_emu_a3 import now_us
    from .t_m3_rfpath import t_settle_us
    from .t_b10_more import rf_events
    if "rf.log" not in ctx.endpoint.get("fixtures", []):
        ctx.part("break-in clear: a PTT edge with a relay move released inside its settle: needs rf.log")
        ctx.no_pass = True  # gate 460 N1
        return
    o.set(ptt=False)
    o.idle(HANG_IDLE_S)  # unkeyed, the hang delay out
    owner_relays_at_rx(o)  # the relays in F_OTHER's TX state (a key there): the PTT edge at F_TX needs a move
    ctx.fixture("rf.log", action="start")
    klog = "key.log" in ctx.endpoint.get("fixtures", [])
    if klog:  # the release's arrival at port 1027 (key.log hp), the radio's own moment, not the bench's mark
        ctx.fixture("key.log", action="start")
    from .core import is_model
    inject = not is_model(ctx.endpoint) and "net.inject" in ctx.endpoint.get("fixtures", [])
    if inject:  # placed on the radio's clock: press, and the release PTT_SETTLE_RELEASE_MS after it
        from .p2 import PORT_HP, high_priority
        hp = dict(o.hp)
        pk = [high_priority(run=True, **dict(hp, ptt=True)), high_priority(run=True, **dict(hp, ptt=False))]
        r = ctx.fixture("net.inject", host=0, from_port=h.port, to_port=PORT_HP,
                        at_us=[PTT_INJECT_US, PTT_INJECT_US + PTT_SETTLE_RELEASE_MS * 1000],
                        payloads=[x.hex() for x in pk]) or {}
        placed = r.get("t_us") or []
        o.hp = dict(o.hp, ptt=False)
        h.hp_kw = dict(o.hp)
        radio_wait(ctx, (PTT_INJECT_US + PTT_SETTLE_RELEASE_MS * 1000 + 30_000) / 1e6)  # no keepalive in between
        t_press, t_rel = (placed + [None, None])[:2] if len(placed) == 2 else (now_us(ctx), now_us(ctx))
    else:
        t_press = now_us(ctx)
        o.set(ptt=True)  # DUC0 at F_TX: the key moves the relays
        radio_wait(ctx, PTT_SETTLE_RELEASE_MS / 1000, every=0.001)
        o.set(ptt=False)
        t_rel = now_us(ctx)
    o.idle(0.3)
    ts = read(h, TX_STATE)
    ev = (ctx.fixture("rf.log", action="stop") or {}).get("events") or []
    arr = None
    if klog:
        from .t_a3_81 import keylog_read
        hp_ = sorted((e["t_us"], int(e.get("b4") or 0)) for e in (keylog_read(ctx).get("hp") or [])
                     if e.get("t_us") is not None and e["t_us"] >= t_press - 1000)
        on_at = next((t for t, b in hp_ if b & 0b10), None)  # PTT is byte 4 bit 1 (as T-B11-13 reads key.log)
        arr = next((t for t, b in hp_ if on_at is not None and t > on_at and not b & 0b10), None)
        ctx.fixture("key.log", action="stop")
    rm, kon = relay_window(ev, t_press, t_settle_us(ctx))
    win = ("relay move not in rf.log" if rm is None else
           f"relay move {(rm - t_press) / 1000:.2f} ms after the edge, its settle to the key (A3.1a) until "
           f"{(kon - t_press) / 1000:.2f} ms, released at {(t_rel - t_press) / 1000:.2f} ms "
           + ("(placed by net.inject)" if inject else "(the bench's mark)")
           + (f", the release's arrival at port 1027 {(arr - t_press) / 1000:.2f} ms (key.log)" if arr is not None
              else (", the release's arrival not in key.log" if klog else "")))
    if rm is None:  # gate 459 N1: without a relay move the key needed no settle: the premise unverified, a part
        ctx.part("break-in clear: a PTT edge released inside a relay move's settle: not judged, rf.log shows no relay "
                 "move after the edge (the premise unverified)")
        ctx.no_pass = True  # gate 460 N1
        return
    rel = arr if arr is not None else t_rel  # the radio's arrival where key.log has it, else the placed or marked time
    ctx.check("break-in clear: the PTT release before the key (the settle's end, A3.1a), inside the relay move's "
              "settle (spec 9308a1ad, 2ba134a1; the case's plan)", rel < kon, win)
    # SEND: rf.log's send on the model; on the emulator the image's Send step has no pin (fw-m4, 28 Dec: the three
    # hw.trace lines are the key sequence's T and R lines, moving inside the settle, spec 2ba134a1), so not judged
    # there: its 'SEND asserted' console line as information
    emu_ = not is_model(ctx.endpoint)
    send = [] if emu_ else [t for t, v in rf_events(ctx, "send", t_press) if v == 1]
    rf1 = [e["t_us"] for e in ev if e["kind"] == "rf" and e["value"] == 1 and e["t_us"] >= t_press]
    drive = []
    if emu_:
        from .emu_sensors import keyed_words, trace_events
        drive = keyed_words(trace_events(ctx), t_press, t_press + 300_000)
        send_line_info(ctx, t_press)
    tr_back_check(ctx, ev, t_press)
    ctx.check(f"break-in clear: a PTT edge whose key moves the relays (DUC0 {F_TX / 1e6:g} MHz), released inside the "
              "relay move's settle: no element and no RF (no rf 1, the FPGA transmit enable with a drive above 0; no "
              "nonzero drive word over 300 ms; " + ("no SEND asserted; " if not emu_ else "SEND: the console line, "
              "information; ") + "chain A's T and R bit and the T and R lines not read as the key or SEND inside the "
              "settle, spec 2ba134a1), nothing latched and the unkey after the release (TX_STATE unkeyed)",
              not send and not rf1 and not drive and ts is not None and ts & 1 == 0,
              f"SEND at {send[:3]}, rf 1 at {rf1[:3]}, drive words {drive[:3]}, TX_STATE "
              f"{ts if ts is None else hex(ts)}; {win}")


HANG_IDLE_S = 0.6  # the T/R relay back at RX and the relays settled before the PTT settle case


@test("T-B10-51")
@item4_after("T-B10-51")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
@on_route
def t_b10_e03(ctx: Ctx):
    """B10.5b: with CW and break-in, the T/R relay and SEND follow key.log (asserted before the first element, held
    through the hang delay, released after it); with break-in clear, a PTT edge keys. Every half needs a key. Judged
    by key.log, the register answers and hw.observe's T/R lines."""
    from .t_cw import DOT, HANG_MS, IAMBIC, Cw, lengths, tol
    ctx.need("hw.observe")
    ctx.need("key.log")
    with Host(ctx.net) as h:
        cw = Cw(ctx, h)
        try:
            cw.setup(IAMBIC, 20)
        except Blocked:
            raise Skip(f"{WHAT_51}: {EMU_KEYS}{LOCKED}")
        except Skip as e:  # no element output (emu-keys): the break-in half a part, the PTT half below judged
            ctx.part(f"break-in: the T/R relay and SEND following the elements: {e}")
            cw = None
        try:
            if cw is None:
                raise _NoElements
            # one dot; the train ends inside the 500 ms hang delay, and TX_STATE and the T/R lines are read right
            # after it, before the logs (openg7250, 21 Dec: the reads take radio time on the emulator)
            log = cw.play([(0, DOT), (30, 0)], 200, after_train=lambda: (read(h, TX_STATE), tr_now(ctx)))
            ts, tr_hang = log.after
            ctx.check("break-in: the dot keyed (key.log: a key-on, the T/R lines out of RX and the bias up before it)",
                      bool(log.marks) or log.open is not None, f"{log.key}")
            # the first element of a transmission is delayed whole, its mark from RF enabled (B10.5a items 4, 6;
            # spec, 21 Dec): one full dot
            dot = lengths(20, 50)[0]
            got = [b - a for a, b in log.marks[:1]]
            ctx.check(f"break-in: the dot a full mark from RF enabled, {dot / 1000:.0f} ms +-{tol(dot) / 1000:.1f} ms "
                      "(B10.5a items 4, 6)", bool(got) and abs(got[0] - dot) <= tol(dot),
                      f"{got[0] / 1000:.2f} ms" if got else f"no mark ({'cw.log' if log.from_cw else 'key.log'})")
            ctx.check("in the hang delay: still transmitting (TX_STATE bit 0, read right after the dot)",
                      ts is not None and ts & 1 == 1,
                      "no TX_STATE answer" if ts is None else f"TX_STATE {ts:#010x}: bit 0 {ts & 1}, unkey reason {ts >> 16 & 0xFF}")
            if log.rf is not None:
                # the reference model: its hw.observe T/R lines follow RF on (a notional picture), so the relay is
                # judged from its rf.log "tr" events, which follow the relay itself (A3.9a, A3.4d)
                tr = [e["value"] for e in log.rf if e["kind"] == "tr"]
                ctx.check("in the hang delay: the T/R relay held at TX since the dot (rf.log tr: 1, no 0 after it)",
                          bool(tr) and tr[-1] == 1 and 0 not in tr[tr.index(1):], f"tr events {tr}")
            else:
                ctx.eq("in the hang delay: the T/R lines held at their TX levels (hw.observe, read right after the "
                       "dot)", tr_hang, TX_TR)
            cw.idle(HANG_MS / 1000 + 0.1)
            ctx.eq("after the hang delay: not transmitting (TX_STATE bit 0)", keyed(h), 0)
            ctx.eq("after the hang delay: the T/R lines back at their RX levels (hw.observe)", tr_now(ctx), RX_TR)
            first_element(ctx, cw)
        except _NoElements:
            pass
        finally:
            h.stop()
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h, WHAT_51, mode_class=2, cw_opts=0)  # CW, break-in clear
        try:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("break-in clear: a PTT edge keys (TX_STATE bit 0)", keyed(h), 1)
            ctx.eq("break-in clear: the T/R lines at their TX levels (hw.observe)", tr_now(ctx), TX_TR)
            ptt_released_in_settle(ctx, h, o)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


@test("T-B10-52", whole=True)  # the keyed half is an M4 part: no pass until it lights up
@item4_after("T-B10-52")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_b10_e04(ctx: Ctx):
    """B10.6: a DUC rate other than 192 ksps or bits other than 24 refuse TX IQ with the reason of B10.6, and no SEND
    follows a PTT edge. All of it is a refusal: judged now. TX locked (record tx bit 4 = 0) gives reason 14 first
    (Table B8-3's order, as T-B10-10), so there the rate and bits reasons are a part; the no-SEND halves run."""
    from .t_b10_more import duc0_status, duc_raw
    ctx.need("hw.observe")
    # the set first, on a host of its own (openg7250, 14 Dec, ek32: 'armed first' got 0; tx_path's management writes
    # inside the case's session, with no keepalive, could outlast its 1 s watchdog on an emulator at 0.6 of host time)
    with Host(ctx.net) as h:
        locked = not tx_path(ctx, h)
        h.stop()
    for label, duc, reason in (("DUC0 rate 384", duc_raw(384, 24), SR_RATE), ("DUC0 bits 16", duc_raw(192, 16), SR_SIZE)):
        with Host(ctx.net) as h:
            pairs = up(h, mode_class=1)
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
    if positive_control(ctx, "the positive control (DUC0 at 192 ksps, 24 bits)") is None:
        ctx.part(CONTROL)


WHAT_53 = "PA enable cleared while keyed releases SEND (reason 7), and nothing until a new edge after it is set again"


@test("T-B10-53")
@item4_after("T-B10-53")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
@on_route
def t_b10_e05(ctx: Ctx):
    """B10.10: clearing General byte 58 bit 0 while keyed releases SEND (TX_STATE reason 7, the arm kept); setting it
    again asserts nothing until a new 0 -> 1 request. Every half starts from a key. Judged by key.log, the register
    answers and hw.observe."""
    from .t_cw import read_all
    ctx.need("hw.observe")
    ctx.need("key.log")
    with Host(ctx.net) as h:
        o = keyed_owner(ctx, h, WHAT_53)
        try:
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("keyed first (TX_STATE bit 0)", keyed(h), 1)
            ctx.fixture("key.log", action="start")
            h.send(PORT_DISC, general(pa=False))
            o.idle(0.1)
            ts = read(h, TX_STATE)
            ctx.eq("PA enable cleared while keyed: unkeyed, reason 7", None if ts is None else (ts & 1, ts >> 16 & 0xFF),
                   (0, 7))
            ctx.eq("the arm kept (TX_ARM_STATE 1)", (read(h, TX_ARM_STATE) or 0) & 0xF, 1)
            ctx.eq("the T/R lines at their RX levels (hw.observe)", tr_now(ctx), RX_TR)
            h.send(PORT_DISC, general(pa=True))
            o.idle(0.15)
            ctx.eq("PA enable set again, PTT still 1: not keyed (TX_STATE bit 0)", keyed(h), 0)
            rep = read_all(ctx)
            ctx.eq("key.log: SEND released once and nothing asserted since", [bool(e.get("on")) for e in rep["key"]],
                   [False])
            o.set(ptt=False)
            o.idle(0.05)
            o.set(ptt=True)
            o.idle(0.1)
            ctx.eq("a new 0 -> 1 edge: keyed (TX_STATE bit 0)", keyed(h), 1)
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
