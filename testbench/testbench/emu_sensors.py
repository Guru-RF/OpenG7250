"""Group B on the emulator (openg7250, 27 Dec; emu's answers to q1-q3): sensor-driven rows judged from hw.trace. The
moment a raw sensor word is applied is its hw.trace adc_raw entry (emu, 27 Dec: one entry when the word is applied,
t_us that moment; the image's next conversion of the channel reads it, within its sampling period);
a power cap is the drive word the image commands lowered, or not raised, against the word before (the pa_dac entries of
the drive channel); its watts stay the radio's. Forward and reverse power go as sensor.set {raw, while_keyed: true}
(core.sensor_raw_args), so they read only while RF is on and nothing lingers after an unkey.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

DRIVE_CH = 1  # the PA drive DAC channel in hw.trace's pa_dac entries (trace.unkey_order_item4's drive_ch)
SIGNAL = {"fwd_power_mw": "forward", "rev_power_mw": "reverse", "supply_mv": "supply", "pa_temp_mc": "pa_temp",
          "current_ma": "pa_current"}  # sensor.set names to sensor.raw signals
CHANNEL = {"supply_mv": 1, "fwd_power_mw": 2, "rev_power_mw": 3, "current_ma": 4, "pa_temp_mc": 5}  # adc_raw's channel
# numbers (emu, 27 Dec: the runner's SENSOR_RAW_INPUTS; adc_raw {seq, t_us, kind, channel, value}, no signal field)
APPLIED = "the word's adc_raw entry (when it was applied; the image's conversion follows within its sampling period)"


def on_emulator(ctx) -> bool:
    from .core import is_model
    return getattr(ctx, "kind", None) == "emulator" and not is_model(ctx.endpoint)


def trace_events(ctx) -> list[dict]:
    """hw.trace so far (the live file of this test); [] where there is none."""
    if not getattr(ctx, "trace_file", None):
        return []
    from .trace import load
    try:
        return load(ctx.trace_file)
    except OSError:
        return []


def raw_word(ctx, name: str, eng: int) -> int | None:
    """The raw word an engineering value goes as on the emulator (tb's simulated set; t_proposed.raw_of)."""
    from .core import Skip
    from .t_proposed import raw_of
    try:
        return raw_of(ctx, name, eng)
    except Skip:
        return None


def adc_at(events: list[dict], name: str, raw: int | None, since_us: int) -> int | None:
    """The first adc_raw entry at or after since_us with this sensor's raw word: the moment the word was applied (emu,
    27 Dec; the image's next conversion of the channel reads it). Matched by emu's channel number (CHANNEL); an entry
    with a signal field by that instead; a trace with neither by the value alone."""
    if raw is None:
        return None
    ch, sig = CHANNEL.get(name), SIGNAL.get(name)
    adc = [e for e in events if e.get("kind") == "adc_raw"]
    by_ch, by_sig = any("channel" in e for e in adc), any("signal" in e for e in adc)
    for e in adc:
        if (e.get("t_us") or -1) < since_us:
            continue
        if by_ch and e.get("channel") != ch:
            continue
        if not by_ch and by_sig and e.get("signal") != sig:
            continue
        if e.get("value") == raw:
            return int(e["t_us"])
    return None


def drive_words(events: list[dict], t0: int = 0, t1: int | None = None, ch: int = DRIVE_CH) -> list[tuple[int, int]]:
    """(t_us, word) of every drive word the image commanded from t0 to t1 (hw.trace pa_dac, the drive channel)."""
    return [(int(e["t_us"]), int(e.get("value") or 0)) for e in events
            if e.get("kind") == "pa_dac" and e.get("channel") == ch and e.get("t_us") is not None
            and e["t_us"] >= t0 and (t1 is None or e["t_us"] <= t1)]


def word_at(events: list[dict], t: int, ch: int = DRIVE_CH) -> int | None:
    """The drive word in force at t: the last one commanded at or before it."""
    w = drive_words(events, 0, t, ch)
    return w[-1][1] if w else None


def lowered_after(events: list[dict], t: int, ch: int = DRIVE_CH) -> tuple[int, int] | None:
    """(t_us, word) of the first nonzero drive word after t below the word in force at t: a cap taking effect."""
    w0 = word_at(events, t, ch)
    if w0 is None:
        return None
    return next(((u, w) for u, w in drive_words(events, t + 1, None, ch) if 0 < w < w0), None)


def keyed_words(events: list[dict], t0: int, t1: int | None, ch: int = DRIVE_CH) -> list[int]:
    """The nonzero drive words from t0 to t1 (the words of RF on; 0 is the drive's safe level at an unkey)."""
    return [w for _, w in drive_words(events, t0, t1, ch) if w > 0]
