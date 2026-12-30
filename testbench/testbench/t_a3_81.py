"""T-A3-81 (spec f4b990b6): A3.10 under a DUC stream on the emulator keying build. Keyed by PTT (CW select clear),
the owner's DUC I&Q at 192 ksps on port 1029 the whole time (duc.feed on the radio clock where offered), at least 10 ms
ahead: (a) the High Priority packets stop while the I&Q goes on: RF off (the bench reads RF off from key.log's rf list;
TX_STATE bit 0 clear) KEYED_TIMEOUT to KEYED_TIMEOUT + 10 ms after the last packet, unkey reason 2, the arm kept, at 500 ms and at a
written 100 ms, and SEND released t_rf_off to t_rf_off + 10 ms after RF off (guard time); (b) with forward power above
P_min a reverse-power reading above S2: UNKEY, RF off within 10 ms of the injected sample, reason 4 with limit id
LIMIT_SWR, SEND as in (a); (c) above S1 and below S2: REDUCE, the drive DAC code at the one for P_swr within 10 ms,
TX_STATE bit 2 and LIMIT_STATUS bit 2. Each at least 100 times at a random phase; the latest time judged, not the mean.
The bench reads RF off from each trial's key.log rf list ({t_us, on}, paged by from_rf and count_rf) and SEND from its
key off (f4b990b6: "unkeyed" is RF off, SEND follows once RF is gone), the drive from hw.trace; each trial's key.log goes into result.json
"data". Without key.log's rf list the RF-off timings are a part.

The trials record what the bench did; the judging (judge_*) runs over the trace afterwards, so it is tested on
synthetic traces (unit/test_a3_81.py). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import random
import threading

from .core import Ctx, Skip, test
from .p2 import FAULT_CLEAR, FAULT_CODE, KEYED_TIMEOUT, SAFETY_STATE, TX_ARM_STATE, TX_STATE, Host

FAULT_CLASS = 0x0213  # Table B8-2: 0 none, 1 host-clearable, 2 latched until reset
from .t_atu import F_TX, read

TRIALS = 100  # each case at least 100 times (the row)
TRIALS_PARAM, TRIALS_ENV = "t_a3_81_trials", "G7250_T_A3_81_TRIALS"  # a diagnostic run's count (openg7250, 27 Dec)


def trials_of(ctx) -> int:
    """The trials per case: params t_a3_81_trials, else the environment's G7250_T_A3_81_TRIALS, else TRIALS (100). A
    count below TRIALS is a diagnostic run, not evidence: the row gives a part and no pass (trials_note)."""
    import os
    v = (getattr(ctx, "params", None) or {}).get(TRIALS_PARAM, os.environ.get(TRIALS_ENV))
    try:
        n = int(v) if v not in (None, "") else TRIALS
    except (TypeError, ValueError):
        raise Skip(f"{TRIALS_PARAM} / {TRIALS_ENV} {v!r}: not a whole number") from None
    if n < 1:
        raise Skip(f"{TRIALS_PARAM} / {TRIALS_ENV} {n}: at least 1")
    return n


END_PARAM, END_ENV = "t_a3_81_end", "G7250_T_A3_81_END"  # gate i4, 27 Dec: emu's probe of the early chain A release
END_MODES = ("feed", "run")


def end_mode(ctx) -> str | None:
    """The probe's ending (gate i4): params t_a3_81_end, else G7250_T_A3_81_END: 'feed' or 'run'; none by default."""
    import os
    v = (getattr(ctx, "params", None) or {}).get(END_PARAM, os.environ.get(END_ENV)) or None
    if v is not None and v not in END_MODES:
        raise Skip(f"{END_PARAM} / {END_ENV} {v!r}: 'feed' or 'run'")
    return v


def end_probe(ctx, s, feed, mode: str) -> dict:
    """Gate i4: one (a)-style trial at the end of the row (KEYED_TIMEOUT 500, keyed, keepalives on) that ends with
    one trigger alone, so the trace shows which one releases chain A early (emu: the row's end sent PTT 0 and run 0
    together and stopped the feed): 'feed', duc.feed stop alone, PTT and the keepalives held; 'run', one High
    Priority datagram with run 0 and PTT still 1, the keepalives stopped first. The action's radio time noted for the
    trace; a part, never a pass (a diagnostic, not evidence). The trial is not judged with the row's."""
    from .p2 import PORT_HP, high_priority
    s.o.write([(KEYED_TIMEOUT, 500)])
    s.keepalives(True)
    out = dict(mode=mode, keyed=s.key())
    from .t_m3_caps import DucFeed
    if mode == "feed" and not isinstance(feed, DucFeed):
        out["skipped"] = "needs duc.feed (the radio clock's feed)"
    elif mode == "feed":
        out["t_us"] = radio_us(ctx)
        ctx.fixture("duc.feed", stop=True)
        wait_ms(ctx, AFTER_MS)
        out["ts"] = read(s.h, TX_STATE)
        feed.start()  # the feed again, so the row's end stops it as before
    else:
        s.keepalives(False)
        kw = {k: v for k, v in (getattr(s.o, "hp", None) or {}).items() if k in ("ddc0_hz", "duc0_hz", "drive", "cwx")}
        out["t_us"] = radio_us(ctx)
        s.h.send(PORT_HP, high_priority(run=False, ptt=True, **kw))
        wait_ms(ctx, AFTER_MS)
        out["ts"] = read(s.h, TX_STATE)
    ctx.part(f"diagnostic ending ({END_PARAM} / {END_ENV} = {mode}): one (a)-style trial at the end, keyed "
             f"{out.get('keyed')}, ended by " + ("duc.feed stop alone" if mode == "feed" else
                                                 "one High Priority datagram with run 0 and PTT still 1")
             + (f" at radio time {out['t_us']} us; TX_STATE after it {out.get('ts')}" if "t_us" in out else
                f": not run, {out.get('skipped')}") + "; not evidence, no pass")
    ctx.no_pass = True
    return out


def trials_note(ctx, n: int) -> None:
    """A non-default count named; below TRIALS a part and no pass (a diagnostic run, not evidence of the row)."""
    if n == TRIALS:
        return
    ctx.notes.append(f"T-A3-81: {n} trials per case ({TRIALS_PARAM} / {TRIALS_ENV}), not the row's {TRIALS}")
    if n < TRIALS:
        ctx.part(f"{n} trials per case, below the row's {TRIALS} ({TRIALS_PARAM} / {TRIALS_ENV}): a diagnostic run, "
                 "not evidence; no pass")
        ctx.no_pass = True
PHASE_MAX_MS = 100  # the stop or the injection at a random phase: 0 to 100 ms after the key settles
REACT_US = 10_000  # within 10 ms (Table A3-2; B10.5's + 10 ms)
TIMEOUTS_MS = (500, 100)  # KEYED_TIMEOUT after a session start, and a written 100 ms
KEEPALIVE_S = 0.02  # the owner's High Priority packets while keyed: well inside a KEYED_TIMEOUT of 100 ms
SETTLE_MS = 150  # after the key, before the random phase starts (the key sequence over, RF on)
AFTER_MS = 60  # after the injection or past the timeout, before the state is read
REKEY_MS = 300  # from the unkey to the next PTT edge (t_rf_off and t_settle well past; T-A3-72's REKEY_AFTER_S)
LIMIT_STATUS = 0x0220  # Table B8-2: bit n, limit n limiting
LIMIT_SWR_ID = 2  # Table B8-3 limit id
REASON_TIMEOUT, REASON_LIMIT = 2, 4  # TX_STATE [23:16]
FWD_MW = 10_000  # above P_min (1 W, tb's simulated P-PWR-2), inside L
REV_OVER_S2_MW = 3_600  # SWR 4.0 at 10 W forward: above S2 (3.0)
REV_S1_S2_MW = 1_837  # SWR 2.5: above S1 (2.0), below S2 (3.0) (t_emu_a3.SWR_25)
TRIP_WINDOW_US = 10_000_000  # Table A3-2: 3 SWR UNKEY trips within 10 s enter FAULT SWR_REPEATED (A3.5)
TRIP_MARGIN_US = 200_000  # (b): each key this much past the window after the trip before the previous one
# (openg7250, 26 Dec: paced from the trips' own times, so any three trips span more than 10 s, at 2 trips per 10.2 s;
# before, a fixed 5.2 s from each trip's read to the next key, about 5.4 s a trial)
ALIVE_EVERY_US = 5_000_000  # sensors_alive due this long of radio time after the last call, checked at each trial's
# start and inside (b)'s pacing wait (wait_alive), so calls are at most this plus one trial apart (about 1 s); gate
# 341 N2: checked only before the wait, (b)'s calls could be about 10.2 s apart. Before: a call per trial, about
# 5.4 s apart in (b), which held (emu 1594966a's stuck word came only with no call at all)
CLEAR_AFTER_MS = 10_500  # FAULT_CLEAR: 10 s since the latest fault entry (B8 FAULT_CLEAR, A3.5)


def radio_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


def alive_if_due(ctx, now_us: int | None) -> bool:
    """sensors_alive where ALIVE_EVERY_US of radio time has passed since the last call, by the last radio time a
    trial read (now_us; None: the first trial, a call). No fixture call of its own to learn the time."""
    from .t_emu_a3 import sensors_alive
    last = ctx.__dict__.get("_a3_81_alive_us")
    if now_us is not None and last is not None and now_us - last < ALIVE_EVERY_US:
        return False
    sensors_alive(ctx)
    ctx.__dict__["_a3_81_alive_us"] = now_us
    return True


def wait_alive(ctx, now_us: int, left_us: int) -> int:
    """(b)'s pacing wait of left_us from now_us (radio time), in steps no longer than to the next sensors_alive due
    (alive_if_due), so the wait holds no span of more than ALIVE_EVERY_US without a call (gate 341 N2). The radio time
    at its end."""
    end = now_us + max(0, left_us)
    while now_us < end:
        last = ctx.__dict__.get("_a3_81_alive_us")
        step = end - now_us if last is None else min(end - now_us, max(1, last + ALIVE_EVERY_US - now_us))
        wait_ms(ctx, step / 1000)
        now_us += step
        alive_if_due(ctx, now_us)
    return now_us


def wait_ms(ctx, ms: float):
    from .t_a3 import wait_radio
    wait_radio(ctx, ms)


def send_released_at(events: list[dict], since_us: int) -> int | None:
    """SEND's release from since_us on (spec 8686ac46): PC7, PF6, PH11 all back at RX in hw.trace
    (trace.send_line_changes), not chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85), ordered with the relays
    (A3.9a)."""
    from .trace import send_line_changes
    return next((t for t, v in send_line_changes(events) if v == 0 and t >= since_us), None)


def last_hp_before(netlog: list[dict], port: int, t_us: int) -> int | None:
    """net.log: the last High Priority packet (radio port 1027) from the host port that arrived at or before t_us."""
    ts = [e["t_us"] for e in netlog if e.get("dir") == "to_radio" and e.get("radio_port") == 1027
          and str(e.get("peer", "")).endswith(f":{port}") and e.get("t_us", 0) <= t_us]
    return max(ts) if ts else None


def code_at_or_below_after(events: list[dict], cap: int, since_us: int) -> int | None:
    """The first time from since_us on at which the drive code written (hw.trace pa_dac) is above 0 and at most cap."""
    from .t_emu_a3 import DRIVE_CH
    return next((e["t_us"] for e in sorted(events, key=lambda e: e.get("t_us", 0))
                 if e.get("kind") == "pa_dac" and e.get("channel") == DRIVE_CH and e.get("t_us", 0) >= since_us
                 and 0 < int(e.get("value") or 0) <= cap), None)


def latest(ds: list) -> str:
    v = [d for d in ds if d is not None]
    return (f"{len(v)} of {len(ds)} measured; latest {max(v) / 1000:.2f} ms, earliest {min(v) / 1000:.2f} ms"
            if v else f"none of {len(ds)} measured")


LABELS = {"last_hp_us": "last High Priority packet in", "stop_us": "keepalives stopped", "inj_us": "injected",
          "rf_drive0_us": "drive DAC 0",
          "rf_off_us": "RF off", "off_us": "key off", "send_us": "SEND released", "dac_us": "drive code capped",
          "ts_us": "TX_STATE read"}
NAMED_MISSING = 5  # the unmeasured trials named, at most


def trial_at(tr: dict, keys: tuple) -> str:
    """One trial's radio times (us) by name, for finding it in the trace; with (a)'s last packet and stop, the stop
    less the last packet (more than a keepalive period: keepalives that did not arrive, emu 26 Dec: port 1027 full)."""
    out = [f"{LABELS.get(k, k)} {tr[k]}" for k in keys if tr.get(k) is not None]
    if tr.get("stop_us") is not None and tr.get("last_hp_us") is not None and "last_hp_us" in keys:
        out.append(f"stop less last packet {(tr['stop_us'] - tr['last_hp_us']) / 1000:.2f} ms")
    return ", ".join(out) or "no times"


def worst(trials: list[dict], ds: list, keys: tuple, lo: int | None = None, extra: dict | None = None) -> str:
    """latest()'s detail with the worst trial named (openg7250, 26 Dec: emu could not place (a)'s 535.08 ms, a gap
    in its net log): the latest's index (its place in result.json data key.log) and radio times; the earliest's index,
    with its times too where below lo; the unmeasured trials (a missing one can hide a late one). extra: per index,
    times found in the judging (SEND, the drive code)."""
    text = latest(ds)
    idx = [i for i, d in enumerate(ds) if d is not None]
    if not idx:
        return text

    def named(i):  # the trial's own index (idx, its place in result.json data) where the list is a subset
        return f"trial {trials[i].get('idx', i)} ({trial_at({**trials[i], **(extra or {}).get(i, {})}, keys)})"
    hi_i, lo_i = max(idx, key=lambda i: ds[i]), min(idx, key=lambda i: ds[i])
    text += f"; latest in {named(hi_i)}"
    text += (f"; earliest in {named(lo_i)}" if lo is not None and ds[lo_i] < lo
             else f"; earliest in trial {trials[lo_i].get('idx', lo_i)}")
    miss = [trials[i].get("idx", i) for i, d in enumerate(ds) if d is None]
    if miss:
        text += f"; not measured: trials {miss[:NAMED_MISSING]}{' and more' if len(miss) > NAMED_MISSING else ''}"
    return text


A_KEYS = ("last_hp_us", "stop_us", "rf_off_us", "off_us", "ts_us")
B_KEYS = ("inj_us", "rf_drive0_us", "rf_off_us", "off_us", "ts_us")


RF_EMPTY_NOTE = ("key.log's rf list is empty though key.log's key went on (count_rf 0: no RF on, the drive in force "
                 "0): the bench reads no RF off from it, so the RF-off timings fall back as without the list")


def keylog_read(ctx) -> dict:
    """key.log (v1.5) read page by page: {key, hp, rf, dropped, has_rf}. rf (f4b990b6, emu 20 Dec): {t_us, on} at the
    image's RF-off and RF-on moments, paged by from_rf and count_rf; asked for only once a page has carried it, so an
    endpoint without it gets the v1.5 call. has_rf: the endpoint gave the list and it can be read: a list left empty
    while key.log's key went on (count_rf 0: the drive in force was 0, emu-keys with byte 345 at 0; fw-m4, 21 Dec)
    holds no RF off to read, so the rows fall back as without the list, and the test notes it once."""
    key, hp, rf, dropped, has_rf = [], [], [], 0, False
    for _ in range(1000):
        args = dict(action="read", from_key=len(key), from_hp=len(hp))
        if has_rf:
            args["from_rf"] = len(rf)
        r = ctx.fixture("key.log", **args) or {}
        key += r.get("key", [])
        hp += r.get("hp", [])
        if "rf" in r:
            rf += r.get("rf") or []
            has_rf = True
        dropped = r.get("dropped", 0) or dropped
        if len(key) >= r.get("count_key", 0) and len(hp) >= r.get("count_hp", 0) and len(rf) >= r.get("count_rf", 0):
            break
    if has_rf and not rf and any(e.get("on") == 1 for e in key):
        has_rf = False
        if RF_EMPTY_NOTE not in ctx.notes:
            ctx.notes.append(RF_EMPTY_NOTE)
    return dict(key=key, hp=hp, rf=rf, dropped=dropped, has_rf=has_rf)


def first_off(entries: list[dict], since_us: int) -> int | None:
    """The first entry with on 0 at or after since_us (key.log key or rf)."""
    return next((e["t_us"] for e in sorted(entries, key=lambda e: e.get("t_us", 0))
                 if e.get("on") == 0 and e.get("t_us", -1) >= since_us), None)


def rf_off_after_key(log: dict, at_us: int) -> int | None:
    """(b): the trial's RF off, from key.log's rf list: the first RF off after the RF on in force at at_us (the
    injection's time, taken after the call, so RF off may come a little before it)."""
    ons = [e["t_us"] for e in log.get("rf", []) if e.get("on") == 1 and e.get("t_us", 1 << 62) <= at_us]
    return first_off(log.get("rf", []), max(ons) if ons else at_us)


def keep_log(log: dict) -> dict:
    """The trial's key.log as it goes into result.json "data" (openg7250, 20 Dec: a rerun of the judging needs no
    net.log): its key, rf and hp entries and dropped."""
    return {k: log.get(k) for k in ("key", "rf", "hp", "dropped")}


def hp_refused(e: dict) -> bool:
    """A key.log hp entry for a datagram refused at a full socket, which never arrived in port 1027's socket (gate k1;
    emu c2232be0): refused true, or taken / in_socket false."""
    return bool(e.get("refused")) or e.get("taken") is False or e.get("in_socket") is False


def keylog_last_taken(log: dict, stop_us: int) -> dict:
    """Gate j3, k1 (27 Dec; emu on cd323efe-ek: the image read every 1027 datagram within 0.1 to 0.35 ms of delivery,
    but the bench's last keepalives were delivered 41 to 107 ms late, in shifted bursts): (a)'s reference is the last
    High Priority datagram the image took into port 1027 (key.log hp, its arrival on the radio's clock), up to the
    trial's RF off (key.log rf: the first off after the bench's stop; else its key off), not the bench's send. A
    datagram refused at a full socket never arrived: not counted, counted apart. {last_hp_us, refused, lag_us: that
    arrival less the bench's stop (the send-to-delivery lag, information)}."""
    hp = [e for e in log.get("hp", []) if e.get("t_us") is not None]
    refused = sum(1 for e in hp if hp_refused(e))
    anchor = first_off(log.get("rf", []), stop_us) if log.get("has_rf") else None
    if anchor is None:
        anchor = first_off(log.get("key", []), stop_us)
    taken = [e["t_us"] for e in hp if not hp_refused(e) and (anchor is None or e["t_us"] <= anchor)]
    last = max(taken) if taken else None
    return dict(last_hp_us=last, refused=refused, lag_us=None if last is None else last - stop_us)


def keylog_timing(log: dict, stop_us: int) -> tuple[int | None, int | None]:
    """From one trial's key.log: the last High Priority packet received on 1027 at or before stop_us (hp, its time
    entering the CH394 socket buffer) and the first key-off after it (key.log's key with on 0), both on the radio's clock."""
    hps = [e["t_us"] for e in log.get("hp", []) if e.get("t_us") is not None and e["t_us"] <= stop_us]
    last = max(hps) if hps else None
    if last is None:
        return None, None
    off = next((e["t_us"] for e in sorted(log.get("key", []), key=lambda e: e.get("t_us", 0))
                if e.get("on") == 0 and e.get("t_us", -1) >= last), None)
    return last, off


def item4_case(ctx, events, trials: list[dict], start: str, label: str) -> int:
    """A3.9a item 4 at each unkey of one case (gate, 27 Dec, on emu's finding at f3857a77: 83 to 87 of 100 broken, no
    row judging it): item4.item4_unkeys over the releases from the case's first trial's start to its last TX_STATE
    read (ts_us); the unkeys judged."""
    from .item4 import item4_unkeys
    t0 = min((tr[start] for tr in trials if tr.get(start) is not None), default=None)
    t1 = max((tr.get("ts_us") or tr.get(start) or 0 for tr in trials), default=None)
    if t0 is None:
        return 0
    from .item4 import rf_gone_window
    rf_gone_window(ctx, f"T-A3-81 {label}", t0, t1, events)  # gate (h5)
    return item4_unkeys(ctx, f"T-A3-81 {label}", t0, t1, events)


def judge_send_after_rf_off(ctx, trials: list[dict], rf_off_us: int, label: str, events=None) -> None:
    """SEND released between t_rf_off and t_rf_off + 10 ms after RF off in every trial, guard mode (the build's
    simulated P-RF-3; f4b990b6, B10.5): the earliest and the latest judged. SEND (spec 8686ac46): PC7, PF6, PH11 all
    back at RX after the trial's RF off (hw.trace, send_released_at), not key.log's key off (chain A's T/R bit 7,
    a T/R relay or PA-enable line, HIS 85, ordered with the relays, A3.9a); without hw.trace a part. rf_off_us 0: a
    threshold-mode build, whose SEND waits for a reading below
    P_rf_off: a part here."""
    if not rf_off_us:
        ctx.part(f"{label} SEND after RF off: a threshold-mode build (SEND within 10 ms of the first reading below "
                 "P_rf_off) is not judged here")
        return
    if not events:
        ctx.part(f"{label} SEND after RF off: SEND is PC7, PF6, PH11 until P-SYS-8 (spec 8686ac46), read from hw.trace; "
                 "no hw.trace events for this test")
        return
    ds, extra = [], {}
    for i, tr in enumerate(trials):
        rel = None if tr.get("rf_off_us") is None else send_released_at(events, tr["rf_off_us"])
        ds.append(None if rel is None else rel - tr["rf_off_us"])
        extra[i] = {"send_us": rel}
    v = [d for d in ds if d is not None]
    ctx.check(f"{label} SEND (PC7, PF6, PH11 back at RX) released {rf_off_us // 1000} to {rf_off_us // 1000 + 10} ms "
              f"(t_rf_off to + 10 ms) after RF off in every trial (hw.trace after key.log's rf off; the earliest and "
              "the latest judged)",
              len(v) == len(ds) and bool(v) and min(v) >= rf_off_us and max(v) <= rf_off_us + REACT_US,
              worst(trials, ds, ("rf_off_us", "send_us", "ts_us"), lo=rf_off_us, extra=extra)
              + ("; RF off as in the RF-off check (gate j4: the FPGA write where traced, else the drive DAC 0, a lower "
                 "bound)" if any("rf_drive0_us" in tr for tr in trials) else ""))


def judge_timeout(ctx, events, netlog, port: int, trials: list[dict], kt_ms: int, rf_off_us: int) -> None:
    """(a) (f4b990b6): for each trial RF off (key.log's rf list) between KEYED_TIMEOUT and + 10 ms after the last High
    Priority packet, and SEND (key.log's key off) t_rf_off to t_rf_off + 10 ms after RF off; the latest judged;
    reason 2 and the arm kept in every one. Without key.log's rf list both timings are a part, and SEND from the last
    packet (key.log, else hw.trace's SEND against net.log) is information."""
    tag = f"[KEYED_TIMEOUT {kt_ms} ms]"
    if trials and any(tr.get("has_rf") for tr in trials):
        # openg7250, 27 Dec: a trial whose key.log answer kept no hp list is not judged (a part), not timed from the
        # bench's send; the judged trials named
        for i, tr in enumerate(trials):
            tr.setdefault("idx", i)  # the place in result.json data key.log, kept through the judged subset
        unkept = [i for i, tr in enumerate(trials) if tr.get("hp_kept") is False]
        judged = [tr for tr in trials if tr.get("hp_kept") is not False]
        if unkept:
            ctx.part(f"(a) {tag}: {len(unkept)} of {len(trials)} trials not judged: key.log answers not kept (no hp "
                     f"list), trials {unkept[:5]}{' and more' if len(unkept) > 5 else ''}")
            ctx.no_pass = True  # gate 424 F1: an unjudged trial leaves the row no pass (the timing check can still fail)
        if judged:
            ds = [None if tr.get("rf_off_us") is None or tr.get("last_hp_us") is None
                  else tr["rf_off_us"] - tr["last_hp_us"] for tr in judged]
            v = [d for d in ds if d is not None]
            lo, hi = kt_ms * 1000, kt_ms * 1000 + REACT_US
            ctx.check(f"(a) RF off {kt_ms} to {kt_ms + 10} ms after the last High Priority packet taken into port 1027 "
                      f"(key.log hp, its arrival; refused ones not counted) in every judged trial ({len(judged)} of "
                      f"{len(trials)}; key.log rf; the latest judged) {tag}",
                      len(v) == len(ds) and bool(v) and min(v) >= lo and max(v) <= hi,
                      worst(judged, ds, A_KEYS, lo=lo))
            judge_send_after_rf_off(ctx, judged, rf_off_us, f"(a) {tag}", events)
    else:
        ctx.part(f"(a) RF off and SEND after it {tag}: need key.log's rf list (RF off on the radio's clock; f4b990b6)")
        ds, extra = [], {}
        for i, tr in enumerate(trials):
            last = tr["last_hp_us"] if "last_hp_us" in tr else last_hp_before(netlog, port, tr["stop_us"])
            rel = None if last is None else send_released_at(events, last)
            ds.append(None if rel is None or last is None else rel - last)
            extra[i] = {"last_hp_us": last, "send_us": rel}
        ctx.check(f"information (not judged): (a) SEND released after the last High Priority packet {tag}", True,
                  worst(trials, ds, A_KEYS + ("send_us",), extra=extra))
    lags = sorted(tr["hp_lag_us"] for tr in trials if tr.get("hp_lag_us") is not None)
    if lags or any(tr.get("hp_refused") for tr in trials):
        ref = sum(tr.get("hp_refused") or 0 for tr in trials)
        ctx.check(f"information (not judged): (a) the bench's last keepalive: its arrival in port 1027 less the bench's "
                  f"stop (the send-to-delivery lag; RF off counted from that arrival, gate j3, k1) {tag}", True,
                  (f"{len(lags)} trials, {lags[0] / 1000:.1f} to {lags[-1] / 1000:.1f} ms, median "
                   f"{lags[len(lags) // 2] / 1000:.1f} ms" if lags else "no arrival read")
                  + (f"; {ref} datagrams refused at a full socket, not counted" if ref else
                     "; refused datagrams not counted: key.log lists taken datagrams only (emu: a refusal shows only "
                     "in net.log, 'dropped', 'buffer full')"))
    bad = [(i, tr.get("ts"), tr.get("arm")) for i, tr in enumerate(trials)
           if tr.get("ts") is None or tr["ts"] & 1 or tr["ts"] >> 16 & 0xFF != REASON_TIMEOUT
           or tr.get("arm") is None or tr["arm"] & 0xF != 1]
    ctx.check(f"(a) every trial: unkeyed with reason 2 (TX_STATE [23:16]) and the arm kept (TX_ARM_STATE [3:0] = 1) "
              f"{tag}", bool(trials) and not bad, f"{len(bad)} of {len(trials)} not: {bad[:3]}")


def timing_info(ctx, events, trials: list[dict], tag: str) -> None:
    """Information (not judged): where the (a) timing came from and what was missing (emu run on e69e873d, 20 Dec:
    none of 100 measured): trials without a last High Priority packet, without a release after it, entries dropped;
    and what the trace holds (SEND frames decoded, the bytes by event kind, the latch line's events and rising
    edges). emu run a381f: 0 frames, no "spi" event, the bytes all "spi_byte" (now read too)."""
    from .trace import CHAIN_A_LATCH, chain_a_frames, latch_edges, spi1_bytes_of
    no_last = sum(1 for tr in trials if tr.get("ts") is not None and tr.get("last_hp_us") is None)
    no_off = sum(1 for tr in trials if tr.get("last_hp_us") is not None and tr.get("off_us", 0) is None)
    dropped = sum(tr.get("keylog_dropped", 0) or 0 for tr in trials)
    by_kind = {k: sum(len(spi1_bytes_of(e)) for e in events if e.get("kind") == k) for k in ("spi", "spi_byte")}
    latch = sum(1 for e in events if e.get("kind") == "gpio" and e.get("pin") == CHAIN_A_LATCH)
    ctx.check(f"information (not judged): the (a) timing's sources {tag}", True,
              f"{no_last} trials with no last High Priority packet, {no_off} with no key-off after it in key.log, "
              f"{dropped} key.log entries dropped; trace: {len(events)} events, {len(chain_a_frames(events))} SEND "
              f"frames, bytes {by_kind['spi']} in spi and {by_kind['spi_byte']} in spi_byte events, {latch} "
              f"latch events ({len(latch_edges(events, CHAIN_A_LATCH))} rising edges)")


def rf_off_reference(trials: list[dict], events) -> str:
    """Gate (j4): A3.9a's RF off is the FPGA write that turns RF off; key.log's rf off on the emulator is the drive
    DAC's 0, which comes before it, a lower bound. Each trial's rf_off_us becomes the FPGA TX-off write after the
    drive's 0 where hw.trace has one (trace.rf_off_ref; the drive's 0 kept as rf_drive0_us), else stays the drive's
    0. The note naming the reference, for the detail."""
    from .trace import RF_OFF_DRIVE_NOTE, RF_OFF_FPGA_NOTE, fpga_tx_off, rf_off_ref
    offs = fpga_tx_off(events or [])
    used = set()
    for tr in trials:
        if tr.get("rf_off_us") is None:
            continue
        tr.setdefault("rf_drive0_us", tr["rf_off_us"])
        tr["rf_off_us"], how = rf_off_ref(offs, tr["rf_drive0_us"])
        used.add(how)
    if used == {RF_OFF_FPGA_NOTE}:
        return RF_OFF_FPGA_NOTE
    if RF_OFF_FPGA_NOTE in used:
        return f"{RF_OFF_FPGA_NOTE} where traced, else {RF_OFF_DRIVE_NOTE}"
    return RF_OFF_DRIVE_NOTE


def judge_unkey(ctx, events, trials: list[dict], rf_off_us: int) -> None:
    """(b) (f4b990b6): RF off (key.log's rf list) within 10 ms of the injected sample, SEND t_rf_off to t_rf_off + 10
    ms after it, the latest judged; reason 4 with limit id LIMIT_SWR in every trial. Without the rf list the timings
    are a part and SEND from the sample (hw.trace's SEND) is information."""
    if trials and any(tr.get("has_rf") for tr in trials):
        note = rf_off_reference(trials, events)  # gate j4: the FPGA RF-off write where traced, else the drive's 0
        ds = [None if tr.get("rf_off_us") is None else tr["rf_off_us"] - tr["inj_us"] for tr in trials]
        v = [d for d in ds if d is not None]
        ctx.check("(b) reverse power above S2: RF off within 10 ms of the injected sample in every trial (key.log rf; "
                  "the latest judged)", len(v) == len(ds) and bool(v) and max(v) <= REACT_US,
                  worst(trials, ds, B_KEYS) + f"; RF off {note}")
        judge_send_after_rf_off(ctx, trials, rf_off_us, "(b)", events)
    else:
        ctx.part("(b) RF off and SEND after it: need key.log's rf list (RF off on the radio's clock; f4b990b6)")
        ds, extra = [], {}
        for i, tr in enumerate(trials):
            rel = send_released_at(events, tr["inj_us"])
            ds.append(None if rel is None else rel - tr["inj_us"])
            extra[i] = {"send_us": rel}
        ctx.check("information (not judged): (b) SEND released after the injected sample (hw.trace's SEND)",
                  True, worst(trials, ds, B_KEYS + ("send_us",), extra=extra))
    bad = [(i, tr.get("ts")) for i, tr in enumerate(trials) if tr.get("ts") is None or tr["ts"] & 1
           or tr["ts"] >> 16 & 0xFF != REASON_LIMIT or tr["ts"] >> 24 != LIMIT_SWR_ID]
    ctx.check("(b) every trial: unkeyed with reason 4 and limit id LIMIT_SWR (TX_STATE [23:16], [31:24])",
              bool(trials) and not bad, f"{len(bad)} of {len(trials)} not: {bad[:3]}")


def judge_reduce(ctx, events, trials: list[dict], cap: int) -> None:
    """(c): the drive DAC code at the one for P_swr (at most cap) within 10 ms of the injected sample, the latest
    judged; TX_STATE bit 2 and LIMIT_STATUS bit 2 in every trial, still keyed."""
    ds, extra = [], {}
    for i, tr in enumerate(trials):
        t = code_at_or_below_after(events, cap, tr["inj_us"])
        ds.append(None if t is None else t - tr["inj_us"])
        extra[i] = {"dac_us": t}
    v = [d for d in ds if d is not None]
    ctx.check(f"(c) reverse power above S1, below S2: the drive DAC code at the one for P_swr ({cap}) within 10 ms of "
              f"the injected sample in every trial (hw.trace pa_dac; the latest judged)",
              len(v) == len(ds) and bool(v) and max(v) <= REACT_US,
              worst(trials, ds, ("inj_us", "dac_us", "ts_us"), extra=extra))
    bad = [(i, tr.get("ts"), tr.get("ls")) for i, tr in enumerate(trials)
           if tr.get("ts") is None or not tr["ts"] & 1 or not tr["ts"] >> 2 & 1
           or tr.get("ls") is None or not tr["ls"] >> LIMIT_SWR_ID & 1]
    ctx.check("(c) every trial: still keyed, REDUCE reported (TX_STATE bit 2) and LIMIT_STATUS bit 2 (LIMIT_SWR)",
              bool(trials) and not bad, f"{len(bad)} of {len(trials)} not: {bad[:3]}")


class WallKeepalive:
    """The owner's High Priority keepalive (run = 1 with h.hp_kw) every KEEPALIVE_S of host time (a faster emulator:
    of radio time, by Host.time_scale), from a thread that calls no fixture. t_0142.RadioKeepalive paces by hw.observe,
    and on the emulator that call waits while a time.wait runs: the keepalive stood still through the key sequence's
    waits and the image ended keys by the keyed timeout (emu run a381 on 2a89969e: 72 unkeys with reason 2, the keys
    unconfirmed in 97 to 100 of 100 trials of (b) and (c)). The emulation runs at or below real time, so 20 ms of host
    time is at most 20 ms of radio time."""

    def __init__(self, h: Host, every: float = KEEPALIVE_S):
        from .p2 import scale
        self.h, self.every = h, every / max(1.0, scale())
        self.stop_ev, self.sent = threading.Event(), 0
        self.t = threading.Thread(target=self.run, daemon=True)

    def run(self):
        from .p2 import PORT_HP, high_priority
        while not self.stop_ev.is_set():
            try:
                self.h.send(PORT_HP, high_priority(run=True, **getattr(self.h, "hp_kw", {})))
                self.sent += 1
            except OSError:
                return
            self.stop_ev.wait(self.every)

    def __enter__(self):
        self.t.start()
        return self

    def __exit__(self, *a):
        self.stop_ev.set()
        self.t.join(2)
        return False


class Session:
    """The owner keyed by PTT, SSB, drive 255, L 100 W, the DUC stream running (duc.feed, else iq_feed) and its High
    Priority packets every KEEPALIVE_S of radio time (t_0142.RadioKeepalive), which a trial of (a) stops."""

    def __init__(self, ctx, h: Host):
        from .t_emu_a3 import LIMIT_FWD_POWER, LIMITS_MW
        from .t_m3_atu import CLASS_SSB, Owner
        self.ctx, self.h = ctx, h
        self.o = Owner(ctx, h)
        self.o.hp = dict(duc0_hz=F_TX, drive=255)
        self.o.setup(CLASS_SSB)
        self.o.write([(LIMIT_FWD_POWER, LIMITS_MW[0])])
        self.ka, self.key_fails, self.ka_sent = None, [], 0

    def keepalives(self, on: bool):
        if on and self.ka is None:
            self.h.hp_kw = dict(self.o.hp)
            self.ka = WallKeepalive(self.h).__enter__()
        elif not on and self.ka is not None:
            self.ka.__exit__(None, None, None)
            self.ka_sent += self.ka.sent
            self.ka = None

    def ptt(self, on: bool):
        self.o.hp = dict(self.o.hp, ptt=on)
        self.h.hp_kw = dict(self.o.hp)
        self.h.keepalive(**self.o.hp)

    def key(self) -> bool:
        """A new PTT edge, then TX_STATE bit 0 after the key sequence (read once more if the first read has no
        answer). Each key that is not confirmed is kept with what was read (key_fails)."""
        self.ptt(False)
        wait_ms(self.ctx, REKEY_MS)
        self.ptt(True)
        wait_ms(self.ctx, SETTLE_MS)
        ts = read(self.h, TX_STATE)
        if ts is None:
            ts = read(self.h, TX_STATE)
        if ts is None or not ts & 1:
            self.key_fails.append(dict(ts=ts, safety=read(self.h, SAFETY_STATE), code=read(self.h, FAULT_CODE)))
            return False
        return True

    def latched_fault(self) -> int | None:
        """The fault code if the radio is in a class 2 fault (FAULT_CLASS 2, latched until reset; FAULT_CLEAR does
        not lift it, A3.5), else None. Once one is seen it is kept (self.latched): no later key can be confirmed."""
        if getattr(self, "latched", None) is not None:
            return self.latched
        if read(self.h, SAFETY_STATE) == 1 and read(self.h, FAULT_CLASS) == 2:
            self.latched = read(self.h, FAULT_CODE)
            self.ctx.notes.append(f"T-A3-81: SAFETY_STATE 1, FAULT_CLASS 2 (latched until reset), FAULT_CODE "
                                  f"{self.latched}: the trials after it not run")
            return self.latched
        return None

    def recover(self, where: str) -> None:
        """Noted, not judged: where the radio is in FAULT (SAFETY_STATE 1; (b)'s third trip within 10 s would be
        SWR_REPEATED), the key released, 10 s of radio time waited, FAULT_CLEAR with the current code, then the arm
        again (a clear does not re-arm, A3.5). A class 2 fault is not cleared (latched_fault); the sensor words are
        moved during the wait (sensors_alive)."""
        from .p2 import ARM_MAGIC, TX_ARM, need_token, value
        from .p2 import write_status
        from .t_emu_a3 import sensors_alive
        sensors_alive(self.ctx)
        if read(self.h, SAFETY_STATE) != 1 or self.latched_fault() is not None:
            return
        code = read(self.h, FAULT_CODE)
        self.ptt(False)
        wait_ms(self.ctx, CLEAR_AFTER_MS)
        rej = [r for _, _, r in write_status(self.o.write([(FAULT_CLEAR, code or 0)], 0.1))]
        st = value(self.o.write([(TX_ARM, need_token(self.ctx, self.h) ^ ARM_MAGIC)]), TX_ARM_STATE)
        self.ctx.notes.append(f"T-A3-81 {where}: SAFETY_STATE 1, FAULT_CODE {code}; FAULT_CLEAR "
                              f"{'accepted' if not rej else rej}, SAFETY_STATE then {read(self.h, SAFETY_STATE)}; "
                              f"re-armed: TX_ARM_STATE {st}")


def sensors(ctx, **kv):
    for k, v in kv.items():
        ctx.fixture("sensor.set", name=k, value=v, while_keyed=True, follow_drive=False)


def trial_last_hp(ctx, port: int, stop_us: int) -> tuple[int | None, int]:
    """The trial's last High Priority packet from its own net.log (started just before the trial) and the entries
    read. net.log keeps at most 100000 entries from its start, about a minute with the DUC feed's 1029 datagrams
    (emu, 20 Dec: run a381 lost most trials so); one trial makes a few thousand."""
    from .t_p2 import netlog_entries
    nl = netlog_entries(ctx)
    return last_hp_before(nl, port, stop_us), len(nl)


def run_timeout(ctx, s: Session, rng, kt_ms: int, keylog: bool = False) -> list[dict]:
    """(a)'s trials. Each trial's own log, started before it and read after it: key.log where offered (both the last
    High Priority packet and the key-off on the radio's clock), else net.log (the last packet; SEND from hw.trace)."""
    out = []
    s.o.write([(KEYED_TIMEOUT, kt_ms)])
    for _ in range(trials_of(ctx)):
        alive_if_due(ctx, out[-1].get("ts_us", out[-1]["stop_us"]) if out else None)  # no PA word stuck (Table A3-2)
        s.keepalives(True)
        ctx.fixture("key.log" if keylog else "net.log", action="start")  # this trial's log only, far below the cap
        if not s.key():
            out.append(dict(stop_us=radio_us(ctx), ts=None, arm=None, last_hp_us=None))
            continue
        wait_ms(ctx, rng.uniform(0, PHASE_MAX_MS))
        s.keepalives(False)  # the High Priority packets stop; the DUC I&Q goes on
        stop = radio_us(ctx)
        wait_ms(ctx, kt_ms + AFTER_MS)
        tr = dict(stop_us=stop, ts=read(s.h, TX_STATE), arm=read(s.h, TX_ARM_STATE))
        tr["ts_us"] = radio_us(ctx)  # at or after the TX_STATE read: the worst trial's place in the trace
        if keylog:
            log = keylog_read(ctx)
            lt = keylog_last_taken(log, stop)  # gate j3, k1: the last datagram taken into 1027, not the bench's send
            tr["hp_kept"] = bool(log.get("hp"))  # no hp list: the runner kept no key.log answer (not judged)
            tr["last_hp_us"], tr["hp_refused"], tr["hp_lag_us"] = lt["last_hp_us"], lt["refused"], lt["lag_us"]
            tr["off_us"] = None if tr["last_hp_us"] is None else first_off(log["key"], tr["last_hp_us"])
            tr["keylog_dropped"] = log["dropped"]
            tr["has_rf"] = log["has_rf"]
            tr["rf_off_us"] = None if tr["last_hp_us"] is None else first_off(log["rf"], tr["last_hp_us"])
            if tr["rf_off_us"] is not None:  # SEND: key.log's key off after RF off (f4b990b6)
                tr["off_us"] = first_off(log["key"], tr["rf_off_us"])
            tr["keylog"] = keep_log(log)
        else:
            tr["last_hp_us"], tr["netlog_n"] = trial_last_hp(ctx, s.h.port, stop)
        out.append(tr)
    if keylog:
        ctx.fixture("key.log", action="stop")
    s.keepalives(True)
    return out


def key_info(ctx, s: Session, case: str, trials: list[dict]) -> None:
    """Information (not judged): keys confirmed, the reads of the ones that were not, the keepalives sent."""
    fails = s.key_fails

    def h(v):
        return None if v is None else hex(v)
    ctx.check(f"information (not judged): keys confirmed {case}", True,
              f"{len(trials) - len(fails)} of {len(trials)}; not confirmed, TX_STATE, SAFETY_STATE, FAULT_CODE read: "
              f"{[(h(f['ts']), f['safety'], f['code']) for f in fails[:8]]}; keepalives sent "
              f"{s.ka_sent + getattr(s.ka, 'sent', 0)}")
    s.key_fails = []
    s.ka_sent = -getattr(s.ka, "sent", 0)  # the case's own count from here


def clear_swr(ctx) -> None:
    """The trial's injections cleared: each reading set to 0 that holds keyed or not (no while_keyed), the form the
    run's own end uses. emu run a381e (e69e873d, tb 4e13d259): the reverse reading still read above S2 at each new
    key, so the radio tripped the SWR limit at once (TX_STATE 0x02040000) before the injection moment and the key
    was not confirmed; the image does not latch the limit."""
    for k in ("rev_power_mw", "fwd_power_mw"):
        ctx.fixture("sensor.set", name=k, value=0)


def rf_gone_mode(ctx) -> str:
    """The RF-gone mode (P-RF-3) the radio reports, for (a)'s information line (openg7250, 20 Dec): the reference
    model's from its endpoint; elsewhere the log line of a measurement build ("measurement build: P-RF-2 .. P-RF-3
    ..", Annex P, 0105) through READ_LOG; else not reported. P-RF-3 is a board value, not in the stored set."""
    from .core import is_model
    if is_model(ctx.endpoint):
        ms = (ctx.endpoint.get("model") or {}).get("t_rf_off_ms") or 30
        return f"the model's build: guard time, t_rf_off {ms} ms"
    try:
        from .mgmt import Mgmt, read_log
        with Mgmt(ctx.net) as c:
            lines = [e[2] for e in read_log(c) if "P-RF-3" in e[2]]
    except Exception as e:  # information only: a log that cannot be read is named
        return f"not reported (READ_LOG: {type(e).__name__}: {e})"
    return f"the log: {lines[-1]!r}" if lines else "not reported (no P-RF-3 line in the radio's log; not a measurement build)"


def trip_wait_us(trips: list[int], now_us: int) -> int:
    """(b): radio us still to wait before the next key, so that it, and so its trip, comes more than TRIP_WINDOW_US
    after the trip before the previous one (trips: read times, each at or after its trip): any three trips span more
    than 10 s (Table A3-2)."""
    return trips[-2] + TRIP_WINDOW_US + TRIP_MARGIN_US - now_us if len(trips) >= 2 else 0


def swr_probe(ctx, s: Session) -> bool:
    """Before (b) and (c) (fw-m4, 30 Dec; gate 574 F1): the SWR row's preconditions (t_m3_caps.swr_row_active):
    LIMIT_SWR read unkeyed, then keyed with the forward word FWD_MW and no reverse, SENSOR_VALID, TLM_SWR,
    LIMIT_STATUS, FAULT_CODE and TX_STATE, to the row by swr_outcome (a part, the image failing open, or
    SENSOR_IMPLAUSIBLE judged with the next key refused); the injections cleared and unkeyed after. A key not
    confirmed: a part. True where active."""
    from .t_atu import read
    from .p2 import TX_STATE
    from .t_m3_caps import SWR_INACTIVE, swr_outcome, swr_precondition, swr_s2_in_force
    s.ptt(False)
    s2 = swr_s2_in_force(s.h)
    s.keepalives(True)
    clear_swr(ctx)

    def rekey():
        s.ptt(False)
        wait_ms(ctx, 100)
        s.ptt(True)
        wait_ms(ctx, 100)
        return read(s.h, TX_STATE)
    try:
        if not s.key():
            ctx.part(f"(b) and (c): {SWR_INACTIVE}: (4) the probe's key not confirmed; LIMIT_SWR {s2}")
            ctx.no_pass = True
            return False
        sensors(ctx, fwd_power_mw=FWD_MW)
        wait_ms(ctx, 30)
        return swr_outcome(ctx, "(b) and (c): the SWR row", swr_precondition(ctx, s.h, FWD_MW, s2), rekey)
    finally:
        clear_swr(ctx)
        s.ptt(False)


def run_swr(ctx, s: Session, rng, rev_mw: int, paced: bool = False, keylog: bool = False) -> list[dict]:
    """(b)'s or (c)'s trials: no reverse power at the key; after the key is confirmed the forward power, then at a
    random phase the reverse power (the emulator applies a sensor.set at once: the injection time is the call's radio
    time), the states read, and both cleared right after, before the next key. `paced` ((b), a trip each trial): each
    key at least TRIP_WINDOW_US + TRIP_MARGIN_US of radio time after the read of the trial before the previous one
    (trip_wait_us), each read after its trip, so no 3 trips fall within 10 s (emu run a38194-T-A3-81-t1, 94faaf5f: the third trip entered SWR_REPEATED and no later key in
    (b) or (c) was confirmed, 3 of 100 and 0 of 100). `keylog` ((b), f4b990b6): each trial's own key.log, started
    before its key and read after the states, for RF off (its rf list) and SEND after it (its key off)."""
    out = []
    s.keepalives(True)
    clear_swr(ctx)  # nothing left from (a) or the case before
    trips = []  # (b): each paced trial's read time, at or after its trip
    for _ in range(trials_of(ctx)):
        if getattr(s, "latched", None) is not None:
            break  # a class 2 fault: no key can be confirmed until a reset
        alive_if_due(ctx, out[-1].get("ts_us", out[-1]["inj_us"]) if out else None)  # no PA word stuck (Table A3-2)
        if paced and trips:
            s.ptt(False)
            if len(trips) >= 2:
                now = radio_us(ctx)
                left = trip_wait_us(trips, now)
                if left > 0:
                    wait_alive(ctx, now, left)  # sensors_alive inside the wait (gate 341 N2)
        if keylog:
            ctx.fixture("key.log", action="start")  # this trial's log only
        if not s.key():
            if s.latched_fault() is not None:
                break
            out.append(dict(inj_us=radio_us(ctx), ts=None, ls=None))
            continue
        sensors(ctx, fwd_power_mw=FWD_MW)  # each trial's own injections, at its own phase
        wait_ms(ctx, rng.uniform(0, PHASE_MAX_MS))
        sensors(ctx, rev_power_mw=rev_mw)
        inj = radio_us(ctx)  # after the call: at or after the sample (never stricter than the row)
        wait_ms(ctx, AFTER_MS)
        tr = dict(inj_us=inj, ts=read(s.h, TX_STATE), ls=read(s.h, LIMIT_STATUS))
        tr["ts_us"] = radio_us(ctx)  # at or after the TX_STATE read: the worst trial's place in the trace
        if paced:
            trips.append(tr["ts_us"])  # at or after the trip
        if keylog:
            log = keylog_read(ctx)
            tr["has_rf"] = log["has_rf"]
            tr["rf_off_us"] = rf_off_after_key(log, inj)
            tr["off_us"] = None if tr["rf_off_us"] is None else first_off(log["key"], tr["rf_off_us"])
            tr["keylog"] = keep_log(log)
        clear_swr(ctx)  # right after the trip (or the REDUCE), before the next key
        out.append(tr)
    return out


@test("T-A3-81")
def t_a3_81(ctx: Ctx):
    """A3.10 under a DUC stream (spec ab24d9bf); see the module text. Needs an image that keys (the emu-keys build),
    hw.observe, hw.trace, sensor.set with follow_drive (a reading that holds while keyed whatever the drive, emu/bench
    eaf2e287: forward and reverse after a REDUCE) and time.wait; net.log for (a)'s last packet."""
    from .t_emu_a3 import CAP_MW, EMU_KEYS, LOCKED, capped_drive, drive_code, holds_while_keyed, tx_path
    for f in ("hw.observe", "sensor.set", "hw.trace", "time.wait"):
        ctx.need(f)
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Skip("A3.10 under a DUC stream: " + EMU_KEYS + LOCKED)
    if not ctx.trace_file:
        raise Skip("fixture:hw.trace (the times come from the trace of the test)")
    from .t_m3_caps import iq_feed
    from .t_m3_rfpath import t_rf_off_us
    from .t_reset_rf import guard_time_build
    from .trace import load
    seed = random.randrange(1 << 30)
    rng = random.Random(seed)
    n_trials = trials_of(ctx)
    ctx.notes.append(f"T-A3-81: random phases from seed {seed}; {n_trials} trials per case")
    trials_note(ctx, n_trials)
    netlog = "net.log" in ctx.endpoint.get("fixtures", [])  # started before each trial of (a) (run_timeout)
    keylog = "key.log" in ctx.endpoint.get("fixtures", [])  # preferred for (a): both times on the radio's clock
    timeouts, unkeys, reduces, port = {}, [], [], None
    try:
        with Host(ctx.net) as h:
            port = h.port
            s = Session(ctx, h)
            clear_swr(ctx)  # (a): no forward or reverse reading left by an earlier row (a threshold-mode RF-gone
            # wait would wait for forward power below P_rf_off; openg7250, 20 Dec)
            rflog = "rf.log" in ctx.endpoint.get("fixtures", [])
            if rflog:  # the SEND lines' ports hooked, their writes store-exact, for item 4's order (emu, 27 Dec)
                ctx.fixture("rf.log", action="start")
            probe = end_mode(ctx)  # gate i4's diagnostic ending, none by default
            with iq_feed(ctx, h, 0.05) as feed:  # duc.feed where offered (the radio clock), else net.inject, else host
                for kt in TIMEOUTS_MS:
                    if keylog or netlog:
                        timeouts[kt] = run_timeout(ctx, s, rng, kt, keylog=keylog)
                        key_info(ctx, s, f"[KEYED_TIMEOUT {kt} ms]", timeouts[kt])
                if not (keylog or netlog):
                    ctx.part("(a) the keyed timeout's time from the last packet: needs key.log or net.log (the "
                             "packet's arrival)")
                s.o.write([(KEYED_TIMEOUT, 500)])
                swr_ok = swr_probe(ctx, s) if holds_while_keyed(ctx) else True
                if not swr_ok:  # fw-m4, gate 574 F1: a part, the image failing open, or SENSOR_IMPLAUSIBLE judged
                    pass
                elif holds_while_keyed(ctx):
                    unkeys = run_swr(ctx, s, rng, REV_OVER_S2_MW, paced=True, keylog=keylog)
                    key_info(ctx, s, "[(b) above S2]", unkeys)
                    s.recover("before (c)")
                    if getattr(s, "latched", None) is None:
                        reduces = run_swr(ctx, s, rng, REV_S1_S2_MW)
                        key_info(ctx, s, "[(c) above S1, below S2]", reduces)
                        s.recover("at the end")
                    if getattr(s, "latched", None) is not None:
                        ctx.part(f"(b) and (c): FAULT_CLASS 2 (FAULT_CODE {s.latched}, latched until reset) after "
                                 f"{len(unkeys)} trials of (b) and {len(reduces)} of (c): the rest not run")
                else:
                    ctx.part("(b) and (c): need a reading that holds while keyed whatever the drive (sensor.set "
                             "follow_drive false, emu/bench eaf2e287)")
                if probe and getattr(s, "latched", None) is None:
                    ctx.data["end_probe"] = end_probe(ctx, s, feed, probe)
                s.keepalives(False)
                s.ptt(False)
            if rflog:
                ctx.fixture("rf.log", action="stop")
            h.stop()
    finally:
        clear_swr(ctx)
    if keylog and unkeys:
        ctx.fixture("key.log", action="stop")  # (b)'s last trial's log
    events = load(ctx.trace_file)
    guard = t_rf_off_us(ctx) if guard_time_build(ctx) else 0  # t_rf_off on a guard-time build, else 0 (a part)
    data = {f"a_{kt}ms": [tr.get("keylog") for tr in trials] for kt, trials in timeouts.items()}
    if unkeys:
        data["b"] = [tr.get("keylog") for tr in unkeys]
    if any(any(v) for v in data.values()):
        ctx.data["key.log"] = data  # result.json "data": each trial's key.log, the judging's inputs
    if timeouts:
        ctx.check("information (not judged): (a) the RF-gone mode (P-RF-3) the radio reports", True, rf_gone_mode(ctx))
    for kt, trials in timeouts.items():
        judge_timeout(ctx, events, [], port, trials, kt, guard)
        timing_info(ctx, events, trials, f"[KEYED_TIMEOUT {kt} ms]")
        item4_case(ctx, events, trials, "stop_us", f"(a) [KEYED_TIMEOUT {kt} ms]")
    if unkeys:
        judge_unkey(ctx, events, unkeys, guard)
        item4_case(ctx, events, unkeys, "inj_us", "(b) [above S2]")
    if reduces:
        judge_reduce(ctx, events, reduces, drive_code(capped_drive(CAP_MW)))
