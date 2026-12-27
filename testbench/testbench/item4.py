"""A3.9a item 4 at every unkey a row makes on the emulator (gate, 27 Dec, on emu's finding at f3857a77: T-A3-81's
unkeys broke the order in 83 to 87 of 100, and no row judged it there): RF off, RF gone, SEND released (PF6, PC7,
PH11 back at RX), then chain A back at its safe level (PA10 high) before any chain A frame byte, by hw.trace's seq
(trace.unkey_order_item4). Judged only where the SEND lines' gpio events are store-exact: on the emulator ports A, C, F,
H are hooked only while rf.log runs (emu, 27 Dec; Ctx._rf_log_runs); elsewhere a 50 us sampler gives them in a fixed
pin order, so an unkey there is 'not judged: sampled' (information). Where the trace has no seq, information; without hw.trace
(the model: its order is band_change_order's) or with no unkey in range, nothing.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import functools

DRIVE_CH = 1  # hw.trace pa_dac's channel for the drive (t_emu_a3.DRIVE_CH; A3.4, B10.8, 0086)


def item4_unkeys(ctx, label: str, since_us: int = 0, until_us: int | None = None, events=None) -> int:
    """The check over the unkeys whose SEND release lies in [since_us, until_us]; the number judged."""
    if events is None:
        if not getattr(ctx, "trace_file", None):
            return 0
        from .trace import load
        try:
            events = load(ctx.trace_file)
        except OSError:
            return 0
    from .trace import unkey_order_item4
    runs = ctx.__dict__.get("_rf_log_runs") or []
    bad, n, sampled = unkey_order_item4(events, DRIVE_CH, since_us, until_us, lambda t: hooked(runs, t))
    if sampled:  # information, not a part: a part would hold back a whole row's pass for a bench limit
        ctx.check(f"information (not judged): {label}: A3.9a item 4's order at {sampled} unkeys: sampled", True,
                  "the SEND lines' ports are hooked, their writes store-exact, only while rf.log runs (emu, 27 Dec)")
    if not n:
        return 0
    if not any("seq" in e for e in events):
        ctx.check(f"information (not judged): {label}: A3.9a item 4's order at {n} unkeys", True,
                  "hw.trace without seq: the firmware's order of writes within one us unknown")
        return n
    ctx.check(f"{label}: A3.9a item 4 at every unkey (hw.trace, by seq): no chain A write between RF off and SEND's "
              "release (PF6, PC7, PH11 back at RX), then PA10 high (chain A's safe level) before the first chain A "
              "byte", not bad, f"{len(bad)} problems in {n} unkeys" + (f": {bad[:3]}" if bad else ""))
    return n


def rf_gone_window(ctx, label: str, since_us: int = 0, until_us: int | None = None, events=None) -> int:
    """Gate (h5): between RF off and RF gone (the DAC reset, else t_rf_off) no change of chain A's T/R bit 7 and no PA10
    rise (trace.rf_gone_holds), at each unkey with RF on whose RF off lies in [since_us, until_us]; a fail. Chain A's
    bytes are write-logged always; PA10 only while rf.log runs, else that half is a part. The unkeys judged."""
    if events is None:
        if not getattr(ctx, "trace_file", None):
            return 0
        from .trace import load
        try:
            events = load(ctx.trace_file)
        except OSError:
            return 0
    from .t_m3_rfpath import t_rf_off_us
    from .trace import rf_gone_holds
    runs = ctx.__dict__.get("_rf_log_runs") or []
    sub = [e for e in events if (e.get("t_us") is None or e["t_us"] >= since_us)
           and (until_us is None or e.get("t_us") is None or e["t_us"] <= until_us)]
    from .t_reset_rf import guard_time_build
    t_off = t_rf_off_us(ctx) or 30_000
    floor = t_off if guard_time_build(ctx) else 0  # gate 401 N1: a threshold build's RF gone may come before t_rf_off
    bad, n, open_ = rf_gone_holds(sub, DRIVE_CH, t_off, lambda t: hooked(runs, t), floor)
    if not n:
        return 0
    ctx.check(f"{label}: between RF off and RF gone (drive 0 to the DAC reset, PB14 low; t_rf_off where none is "
              "logged) no change of chain A's T/R bit 7 and no PA10 rise (hw.trace write-logged; A3.9a items 1, 4)",
              not bad, f"{len(bad)} problems in {n} unkeys with RF on" + (f": {bad[:3]}" if bad else ""))
    if open_:
        ctx.part(f"{label}: no PA10 rise between RF off and RF gone at {open_} of {n} unkeys: not judged, PA10's port "
                 "is not write-logged there (rf.log not running); chain A's bit 7 judged at all")
    return n


def hooked(runs: list, t: int) -> bool:
    """Whether t (radio us) lies in one of rf.log's runs (Ctx.rf_log_mark): a start of unknown time counts from the
    trace's start, a run not stopped to its end, a stop of unknown time (-1) ends it at once."""
    for t0, t1 in runs:
        if (t0 is None or t >= t0) and (t1 is None or (t1 >= 0 and t <= t1)):
            return True
    return False


def item4_after(label: str):
    """A row decorator: after the row's body has run (not where it skipped or raised), item4_unkeys over the test's
    whole trace."""
    def wrap(fn):
        @functools.wraps(fn)
        def run(ctx, *a, **k):
            out = fn(ctx, *a, **k)
            item4_unkeys(ctx, label)
            rf_gone_window(ctx, label)  # gate (h5)
            return out
        run.__wrapped__ = getattr(fn, "__wrapped__", fn)  # a unit reaching the row's body under its own wrapper
        return run
    return wrap
