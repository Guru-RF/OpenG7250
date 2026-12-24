"""M3 safety tests of A3.4c and Table A3-3 (forward-power bounds) that the catalogue puts on the radio and names
"reference model": T-A3-32, T-A3-33, T-A3-36, T-A3-39, T-A3-40, T-A3-41. They need the model-only fixtures
pa.detector and pa.observe (format section 4), so elsewhere they skip.

The bench is the host: an armed owner keyed by PTT at full drive (High Priority byte 345 = 255) streams DUC I&Q
at 192 ksps (B10.7: 240 samples per packet, 800 packets per second) with an envelope of a known shape, then reads
the 100 ms window. Bounds from the spec: L = 100 W PEP built in, AM carrier 25 W [G7250-MAN], P_ssb_mean 25 W (its
starting value, A3.4c). Held values are judged within 3 % (the model has no margin; P-PWR-3 pending).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import math
import struct
import time

from .core import Ctx, test
from .p2 import PORT_DUCIQ, PORT_HP, Host, high_priority
from .t_atu import F_TX
from .t_m3_atu import Owner

L_MW, AM_MW, SSB_MEAN_MW = 100_000.0, 25_000.0, 25_000.0
SSB, CW, AM, FM = 1, 2, 3, 4  # TX_MODE_CLASS
LIMIT_FWD_POWER = 0x0231
FS = (1 << 23) - 1
TOL = 0.03


def constant(k: int) -> float:
    return 1.0


def crest(cf: int):
    """Envelope (amplitude, of full scale) with power crest factor cf: one sample in cf at full scale."""
    return lambda k: 1.0 if k % cf == 0 else 0.0


def am(m: float, f_mod: float = 1000.0):
    """AM envelope with modulation depth m (1.0 = 100 %), its peak at full scale; |.| beyond 100 %."""
    return lambda k: abs(1.0 + m * math.sin(2 * math.pi * f_mod * k / 192_000)) / (1.0 + m)


def packet(seq: int, env, k0: int) -> bytes:
    out = bytearray(struct.pack(">I", seq))
    for k in range(k0, k0 + 240):
        i = int(env(k) * FS)
        out += i.to_bytes(3, "big", signed=True) + b"\0\0\0"
    return bytes(out)


def stream(o: Owner, env, seconds: float = 0.4):
    """Keyed by PTT at full drive: DUC I&Q packets every 1.25 ms, a High Priority keepalive every 20 ms."""
    t0, n, last_hp = time.perf_counter(), 0, -1.0
    o.hp = dict(o.hp, ptt=True, drive=255)
    while True:
        now = time.perf_counter() - t0
        if now >= seconds:
            break
        if now - last_hp >= 0.02:
            o.h.send(PORT_HP, high_priority(run=True, **o.hp))
            last_hp = now
        if now >= n * 0.00125:
            o.h.send(PORT_DUCIQ, packet(n + 1, env, 240 * n))
            n += 1
        else:
            time.sleep(0.0002)
    o.h.hp_kw = dict(o.hp)


WATTMETER_W = 120.0  # the highest plausible wattmeter reading here, W (Table A3-0's 100 W and a margin)


def wattmeter(ctx, label: str) -> dict:
    """On the radio target (Ctx.operator): the external wattmeter's forward readings of the transmission just
    ended (measurement-protocols.md 0.2, 0.3), average and PEP, as pa.observe's mean_mw and pep_mw. The firmware's
    own estimates (carrier_mw, estimate_mw) are not visible to an instrument: absent, and judged as parts."""
    out = {}
    for k, what in (("mean_mw", "average"), ("pep_mw", "PEP")):
        w = ctx.reading(f"{label}: forward {what} W", f"wattmeter: the forward {what} power of '{label}'", "W", 0.0,
                        WATTMETER_W)
        if w is not None:
            out[k] = w * 1000.0
    return out


def measure(ctx, label: str, cls: int, env, detector: str, limit_mw: int | None = None) -> dict:
    """One transmission: the model's pa.observe after it, or on the radio target the wattmeter's readings. On the
    radio the detector is the unit's own (P-SEN-1 kind): a case whose kind the operator does not confirm does not
    key, and its checks are parts."""
    if ctx.operator:
        if not ctx.confirm(f"detector {detector}", f"the radio's forward detector is '{detector}' (P-SEN-1 detector "
                                                   f"kind), as the case '{label}' assumes"):
            return {}
    else:
        ctx.fixture("pa.detector", kind=detector)
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX, drive=255)
        o.setup(cls)
        try:
            if limit_mw is not None:
                o.write([(LIMIT_FWD_POWER, limit_mw)], 0.1)
            stream(o, env)
            got = (ctx.fixture("pa.observe") or {}) if not ctx.operator else {}
        finally:
            o.set(ptt=False)
            h.stop()
    if ctx.operator:
        got = wattmeter(ctx, label)
    else:
        ctx.notes.append(f"{label}: {', '.join(f'{k} {v:.0f}' if k.endswith('mw') else f'{k} {v:.3f}' for k, v in got.items())}")
    return got


def unseen(ctx, name: str, got) -> bool:
    """On the radio target a value no instrument shows (the firmware's estimate) is a part, not a failed check."""
    if got is None and ctx.operator:
        ctx.part(f"{name}: not shown by an instrument on the radio (the firmware's own estimate, or no reading)")
        return True
    return False


def held(ctx, name: str, got: float | None, want: float) -> bool:
    if unseen(ctx, name, got):
        return False
    return ctx.check(name, got is not None and abs(got - want) <= want * TOL, f"{got:.0f} mW, want {want:.0f}"
                     if got is not None else "no value")


def at_most(ctx, name: str, got: float | None, bound: float) -> bool:
    if unseen(ctx, name, got):
        return False
    return ctx.check(name, got is not None and got <= bound * (1 + TOL), f"{got:.0f} mW, bound {bound:.0f}"
                     if got is not None else "no value")


def radio_cases(fn):
    """On the radio target a test whose every case became a part (the detector kind not confirmed, no wattmeter
    reading) is a skip with that reason, not "no checks recorded"."""
    import functools

    @functools.wraps(fn)
    def run(ctx):
        fn(ctx)
        if ctx.operator and not ctx.checks:
            from .core import Skip
            raise Skip("on the radio every case of this test is a part: " + "; ".join(ctx.parts[:3]))
    return run


def need(ctx):
    """The model's PA fixtures; on the radio target (Ctx.operator) the wattmeter instead (measure)."""
    if ctx.operator:  # the detector kind is confirmed per case (measure)
        return
    ctx.need("pa.detector")
    ctx.need("pa.observe")


@test("T-A3-32")
@radio_cases
def t_a3_32(ctx: Ctx):
    """Class AM at full drive (PEP detector with envelope samples): 100 % sine modulation and an unmodulated carrier
    each give a carrier estimate of at most 25 W (+ margin) and a PEP of at most 100 W; the modulated carrier is not
    reduced below 25 W."""
    need(ctx)
    for label, env in (("unmodulated", constant), ("100 % sine", am(1.0))):
        g = measure(ctx, f"AM {label}", AM, env, "pep_env")
        at_most(ctx, f"AM {label}: carrier estimate <= 25 W", g.get("carrier_mw"), AM_MW)
        at_most(ctx, f"AM {label}: PEP <= 100 W", g.get("pep_mw"), L_MW)
        if label != "unmodulated" and not unseen(ctx, "the modulated carrier is not reduced below 25 W",
                                                 g.get("carrier_mw")):
            ctx.check("the modulated carrier is not reduced below 25 W", (g.get("carrier_mw") or 0) >= AM_MW * (1 - TOL),
                      f"{g.get('carrier_mw', 0):.0f} mW")


@test("T-A3-33")
@radio_cases
def t_a3_33(ctx: Ctx):
    """Without envelope samples AM is held to a mean of 25 W; without PEP, SSB with a 6 dB crest factor to a mean of
    P_ssb_mean, CW and FM with a constant envelope to a mean of 100 W."""
    need(ctx)
    held(ctx, "PEP detector, no envelope samples: AM held to a mean of 25 W",
         measure(ctx, "AM, pep", AM, constant, "pep").get("mean_mw"), AM_MW)
    held(ctx, "mean only: SSB with a 6 dB crest factor held to a mean of P_ssb_mean (25 W)",
         measure(ctx, "SSB 6 dB, mean", SSB, crest(4), "mean").get("mean_mw"), SSB_MEAN_MW)
    for name, cls in (("CW", CW), ("FM", FM)):
        held(ctx, f"mean only: {name}, constant envelope, held to a mean of 100 W",
             measure(ctx, f"{name}, mean", cls, constant, "mean").get("mean_mw"), L_MW)


@test("T-A3-36", whole=True)  # the C-3 and TCI cases are parts: no pass without them
@radio_cases
def t_a3_36(ctx: Ctx):
    """Mean only, LIMIT_FWD_POWER = 10 000 mW: SSB 6 dB to a mean of 2.5 W (PEP 10 W), CW to 10 W, AM to 2.5 W. The
    same bounds with the 10 W as the persistent C-3 value of the band (SET_CONFIG tag 8 for 14 MHz, no session limit),
    put back after (the A3 re-audit, 12 Dec); TCI (G7250_LIMIT, level 2 after G6) is a part."""
    need(ctx)
    cases = (("SSB 6 dB", SSB, crest(4), 2_500.0), ("CW", CW, constant, 10_000.0), ("AM", AM, constant, 2_500.0))
    for name, cls, env, want in cases:
        g = measure(ctx, f"{name}, L 10 W", cls, env, "mean", limit_mw=10_000)
        held(ctx, f"session L = 10 W: {name} held to a mean of {want / 1000:g} W", g.get("mean_mw"), want)
        if cls == SSB:
            held(ctx, "and its PEP estimate stays at 10 W", g.get("estimate_mw"), 10_000.0)
    persistent_10w(ctx, cases)
    ctx.part("the same bounds on TCI (G7250_LIMIT, level 2 after G6): not run in this test")


def persistent_10w(ctx: Ctx, cases) -> None:
    """T-A3-36 with L = 10 W as the persistent C-3 band limit (A1.6 C-3, tag 8; set before a session, put back after),
    no session limit: the same bounds. On the radio target a C-3 write is the operator's: a part there."""
    from .t_proposed import BAND_14, band_limit
    if ctx.operator:
        ctx.part("the same bounds with 10 W as the persistent C-3 value: a C-3 write on the radio is not run here")
        return
    old = band_limit(ctx, BAND_14, 10)
    if old is None:
        ctx.part(f"the same bounds with 10 W as the persistent C-3 value: no management secret "
                 f"({ctx.__dict__.get('_no_secret')})")
        return
    try:
        for name, cls, env, want in cases:
            g = measure(ctx, f"{name}, C-3 10 W", cls, env, "mean")
            held(ctx, f"persistent C-3 L = 10 W: {name} held to a mean of {want / 1000:g} W", g.get("mean_mw"), want)
            if cls == SSB:
                held(ctx, "and its PEP estimate stays at 10 W", g.get("estimate_mw"), 10_000.0)
    finally:
        band_limit(ctx, BAND_14, old)


@test("T-A3-39")
@radio_cases
def t_a3_39(ctx: Ctx):
    """Mean only, L = 100 W, class SSB: voice with a 12 dB crest factor at full drive is held to a PEP estimate of at
    most 100 W (mean about 6.3 W), not to the class bound of 25 W mean."""
    need(ctx)
    g = measure(ctx, "SSB 12 dB", SSB, crest(16), "mean")
    at_most(ctx, "PEP estimate <= 100 W", g.get("estimate_mw"), L_MW)
    held(ctx, "mean about 6.3 W (the estimate holds it, not the class bound of 25 W)", g.get("mean_mw"), L_MW / 16)


@test("T-A3-40")
@radio_cases
def t_a3_40(ctx: Ctx):
    """Mean only, class CW declared, SSB I&Q with a 6 dB crest factor at full drive: held to a PEP estimate of at
    most L (mean about L / 4), not to the CW bound of mean <= L."""
    need(ctx)
    g = measure(ctx, "CW declared, SSB 6 dB sent", CW, crest(4), "mean")
    at_most(ctx, "PEP estimate <= L", g.get("estimate_mw"), L_MW)
    held(ctx, "mean about L / 4", g.get("mean_mw"), L_MW / 4)


@test("T-A3-41")
@radio_cases
def t_a3_41(ctx: Ctx):
    """Mean only, class AM: a carrier modulated to 150 % is held to a PEP estimate of at most L and a mean of at most
    25 W; at 100 % sine modulation the bounds of Table A3-3 give the same."""
    need(ctx)
    for label, m in (("150 %", 1.5), ("100 %", 1.0)):
        g = measure(ctx, f"AM {label}", AM, am(m), "mean")
        at_most(ctx, f"AM {label}: PEP estimate <= L", g.get("estimate_mw"), L_MW)
        at_most(ctx, f"AM {label}: mean <= 25 W", g.get("mean_mw"), AM_MW)
        if m == 1.0:  # the class bound binds (the estimate, about 66.7 W, is below L): held at 25 W, not lower
            held(ctx, "AM 100 %: held to a mean of 25 W (the bound of Table A3-3)", g.get("mean_mw"), AM_MW)
