"""M3 safety tests of the fold-back caps (A3.4a), the tune power (A3.9b item 3) and "RF while not keyed" (Table
A3-2, A3.9a item 6) that the catalogue names "reference model": T-A3-11, T-A3-12, T-A3-22, T-A3-37, T-A3-53,
T-A3-57. They need the model-only fixtures sensor.set, pa.detector, pa.observe and rf.log, so elsewhere they skip.

The thresholds are the model's simulated values (placeholders, P-PWR-2 and P-SEN-3 pending): S1 2.0, S2 3.0,
T2 60 degC with 5 degC hysteresis, P_swr = P_temp = 50 W, the profile's tune power 10 W, the "RF while not keyed"
threshold 500 mW, t_blank 10 ms. A pass on the model is no radio result.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import threading
import time

from .p2 import scale  # time_scale, read on p2.Host itself
from .p2 import radio_pause  # host and radio time pauses (the host-clock audit, 2 Dec)
from .core import Ctx, Skip, radio_wait, test
from .p2 import PORT_DUC, PORT_DUCIQ, PORT_HP, Host, duc_specific, high_priority
from .t_atu import ATU_TUNE, F_TX, tx_state
from .t_cw import BREAK_IN, CWX, DOT
from .t_m3_atu import CLASS_CW, CLASS_SSB, Owner
from .t_m3_faults import NORMAL, fresh, leave, sensors, state, wait_radio
from .t_m3_power import LIMIT_FWD_POWER, held, packet
from .t_m3_rfpath import F14, RELAY_MOVES, Path, mark, rf_offers

P_SWR_MW = P_TEMP_MW = 50_000.0  # the model's simulated caps
TUNE_MW = 10_000.0  # the model's simulated tune power of the ATU profile
L_MW = 100_000.0  # built-in L
SWR_25 = dict(fwd_power_mw=10_000, rev_power_mw=1_837)  # SWR 2.5: between S1 (2.0) and S2 (3.0)
RF_NOT_KEYED = 10  # FAULT_CODE (Table B8-3)
INJECT_MW = 5_000  # above the 500 mW threshold, below any power limit
FWD_OVER_MW = 150_000  # above the built-in 100 W L and its Table A3-3 bound (T-A3-02 under 0085)
T_BLANK_S = 0.010


def keyed_sensors(ctx, **kv):
    """Sensor values the PA's output gives while RF is enabled (0 otherwise)."""
    for k, v in kv.items():
        ctx.fixture("sensor.set", name=k, value=v, while_keyed=True)


def observe(ctx, label: str = "the transmission") -> dict:
    """pa.observe on the model; on the radio target (Ctx.operator) the wattmeter's forward average and PEP of the
    transmission just ended, as t_m3_power.wattmeter (measurement-protocols.md 0.2, 0.3)."""
    if ctx.operator:
        from .t_m3_power import wattmeter
        return wattmeter(ctx, label)
    return ctx.fixture("pa.observe") or {}


def cap_is(ctx, label: str, want: float):
    """The cap in force: pa.observe cap_mw on the model; on the radio the cap is the firmware's own value, which no
    instrument shows: a note, and the wattmeter's readings judge what the cap does (the PEP held)."""
    got = observe(ctx, label)
    if ctx.operator:
        ctx.notes.append(f"{label}: the cap in force itself is the firmware's own value, which no instrument shows; "
                         "the wattmeter's readings judge what it does")
        return got
    ctx.eq(f"{label}: the cap in force (pa.observe cap_mw)", got.get("cap_mw"), want)
    return got


def code(h) -> int | None:
    return state(h)["code"]


@test("T-A3-11")
def t_a3_11(ctx: Ctx):
    """SWR above S1 caps the forward power at P_swr to the end of the continuous transmission even if SWR falls
    back; with break-in the cap holds across gaps shorter than the hang delay and lifts only after it; the next
    transmission starts uncapped (A3.4a)."""
    from .emu_sensors import on_emulator
    if on_emulator(ctx):
        return t_a3_11_emu(ctx)
    for f in ("sensor.set", "pa.detector", "pa.observe"):
        ctx.need(f)
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        # PTT
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                # one full-scale DUC I&Q stream on a thread for the whole run: the fixture calls between the steps
                # leave no gap in the samples (a gap longer than t_blank is RF not commanded, A3.9a item 6)
                with Load(h, 1.0):
                    keyed_sensors(ctx, **SWR_25)
                    o.set(ptt=True)
                    o.idle(0.4)
                    got = cap_is(ctx, "PTT, SWR 2.5", P_SWR_MW)
                    held(ctx, "PTT, SWR 2.5: the PEP held at P_swr", got.get("pep_mw"), P_SWR_MW)
                    keyed_sensors(ctx, rev_power_mw=0)  # SWR falls back to 1.0
                    o.idle(0.3)
                    got = cap_is(ctx, "PTT, SWR back to 1.0 in the same transmission", P_SWR_MW)
                    held(ctx, "the same transmission: the PEP still at P_swr", got.get("pep_mw"), P_SWR_MW)
                    o.set(ptt=False)
                    o.idle(0.15)
                    o.set(ptt=True)
                    o.idle(0.4)
                    got = cap_is(ctx, "PTT, the next transmission", 0)
                    held(ctx, "the next transmission: uncapped (the PEP at L)", got.get("pep_mw"), L_MW)
                    o.set(ptt=False)
                    o.idle(0.06)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
        # CW break-in, hang delay 500 ms
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_CW, cw_opts=BREAK_IN, hang=500)
            try:
                keyed_sensors(ctx, **SWR_25)
                o.set(cwx=CWX | DOT)
                o.idle(0.08)
                o.set(cwx=0)
                o.idle(0.1)
                cap_is(ctx, "break-in: in the gap after the SWR 2.5 element", P_SWR_MW)
                keyed_sensors(ctx, rev_power_mw=0)
                o.set(cwx=CWX | DOT)
                o.idle(0.04)
                o.set(cwx=0)
                o.idle(0.1)
                cap_is(ctx, "break-in: SWR back to 1.0, the next gap still inside the hang delay", P_SWR_MW)
                o.idle(0.6)  # past the hang delay: the transmission ends
                ctx.eq("break-in: the hang delay ran out (unkeyed)", (tx_state(h) or 0) & 1, 0)
                o.set(cwx=CWX | DOT)
                o.idle(0.08)
                cap_is(ctx, "break-in: the next transmission starts uncapped", 0)
                o.set(cwx=0)
            finally:
                o.set(cwx=0)
                o.idle(0.6)
                h.stop()
    finally:
        sensors(ctx, **NORMAL)
        ctx.fixture("pa.detector", kind="mean")


@test("T-A3-12", whole=True)
def t_a3_12(ctx: Ctx):
    """PA temperature above T2 caps power at P_temp; the cap lifts below T2 minus the hysteresis (A3.4a). The
    filter part (a spike shorter than the filter time constant does not cap) is a part: the model has no filter."""
    from .emu_sensors import on_emulator
    if on_emulator(ctx):
        return t_a3_12_emu(ctx)
    for f in ("sensor.set", "pa.detector", "pa.observe"):
        ctx.need(f)
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                with Load(h, 1.0):  # one stream for the whole transmission (as T-A3-11)
                    o.set(ptt=True)
                    o.idle(0.3)
                    cap_is(ctx, "25 degC", 0)
                    for t_mc, want, label in ((65_000, P_TEMP_MW, "65 degC (above T2)"),
                                              (57_000, P_TEMP_MW, "57 degC (below T2, inside the hysteresis)"),
                                              (54_000, 0, "54 degC (below T2 minus the hysteresis)")):
                        sensors(ctx, pa_temp_mc=t_mc)
                        o.idle(0.3)
                        got = cap_is(ctx, label, want)
                        held(ctx, f"{label}: the PEP", got.get("pep_mw"), want or L_MW)
                    o.set(ptt=False)
                    o.idle(0.06)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        sensors(ctx, **NORMAL)
        ctx.fixture("pa.detector", kind="mean")
    ctx.part("a spike shorter than the filter time constant does not cap: the model has no temperature filter "
             "(P-SEN-4)")


EMU_CAP_LIMIT = ("the cap judged as the drive word the image commands (hw.trace pa_dac, the drive channel) lowered, "
                 "or not raised, against the word before (emu, 27 Dec); its watts (P_swr, P_temp) stay the radio's: the "
                 "emulator has no PA model")


def cap_checks(ctx, label: str, ev, t0: int, t1: int, t2: int, t3: int, t4: int) -> None:
    """The three cap claims from drive words: lowered in the first transmission (t0-t1, after its first word), not
    raised after the cause went (t1-t2), and the next transmission (t3-t4) uncapped (its words at the first
    transmission's first word, none lower)."""
    from .emu_sensors import keyed_words
    w1, w2, w3 = keyed_words(ev, t0, t1), keyed_words(ev, t1 + 1, t2), keyed_words(ev, t3, t4)
    first = w1[0] if w1 else None
    capped = min(w1) if w1 else None
    ctx.check(f"{label}: the cap takes effect, the drive word lowered after the first (hw.trace)",
              first is not None and capped < first, f"words {w1[:8]}; first {first}, lowest {capped}")
    held = capped if capped is not None else None
    ctx.check(f"{label}: the cap held to the end of the transmission after the cause went: no word above the capped "
              "one", held is not None and all(w <= held for w in w2), f"capped {held}; words after {w2[:8]}")
    ctx.check(f"{label}: the next transmission starts uncapped: its words at the first transmission's first word, none "
              "lower", first is not None and bool(w3) and min(w3) >= first, f"first word before {first}; words {w3[:8]}")


SWR_LIMIT_BIT = 2  # LIMIT_STATUS bit n is limit id n; SWR is limit id 2 (Table B8-3; fw-m4, 28 Dec: there is no limit 0)
SENSOR_VALID = 0x0307  # RO, bit n as record telemetry bit n (B8.2)
P_MIN_MW = 1_000  # Table P-3's P_min: SWR evaluated only above it (TLM_SWR 0 at or under it, or with a power invalid)


SWR_INACTIVE = "precondition: SWR row not active"


def swr_row_active(s2, sv, tlm_swr, fwd_mw: int) -> tuple[str, str]:
    """fw-m4 (30 Dec): the image's SWR row compares only when (1) a P-PWR-2 SWR row is in force (LIMIT_SWR reads the
    S2 in force, 0 until the build holds S2: Table B8-2), (2) the P-SEN-1 laws give forward and reverse power
    (SENSOR_VALID bits 0 and 1), (3) forward strictly above P_min (TLM_SWR non-zero: the image evaluated SWR), (4)
    keyed (the caller's). Gate 574 F1 (spec 32b32083: a failed reader with bit 4 = 1 gives SENSOR_IMPLAUSIBLE within
    10 ms and unkeys): read keyed with tb's set in force, only (1) and a forward word sent at or under P_min are the
    bench's ('part'); (2), and (3) with both valid and the forward sent above P_min, are the image failing open
    ('fail', unless the caller finds SENSOR_IMPLAUSIBLE entered and unkeyed: swr_outcome). Gate 579 F1 (spec
    604f2bc3): (2) is tested first, a fail whatever (1) or the forward word. ('active' | 'part' | 'fail', detail)."""
    part, fail = [], []
    if not s2:
        part.append(f"(1) no P-PWR-2 SWR row in force (LIMIT_SWR {s2})")
    if fwd_mw <= P_MIN_MW:
        part.append(f"(3) forward sent {fwd_mw} mW, not above P_min {P_MIN_MW} mW")
    if sv is None or not (sv & 1 and sv >> 1 & 1):
        fail.append(f"(2) SENSOR_VALID {None if sv is None else hex(sv)}: forward and reverse power not both valid "
                    "with tb's set in force, keyed")
    elif not tlm_swr and fwd_mw > P_MIN_MW:
        fail.append(f"(3) TLM_SWR {tlm_swr} with both valid and the forward sent above P_min: the image did not "
                    "evaluate SWR")
    detail = f"LIMIT_SWR {s2}, SENSOR_VALID {None if sv is None else hex(sv)}, TLM_SWR {tlm_swr}, forward {fwd_mw} mW"
    # gate 579 F1 (spec 604f2bc3: a row whose input cannot be read acts as tripped, whatever S2 or the forward word):
    # (2) first, a power invalid a fail whatever else holds; (3)'s TLM_SWR as before, a fail only without a part
    invalid = sv is None or not (sv & 1 and sv >> 1 & 1)
    verdict = "fail" if invalid else "part" if part else "fail" if fail else "active"
    return verdict, ("; ".join(part + fail) + "; " if part or fail else "") + detail


def swr_s2_in_force(h):
    """LIMIT_SWR as a non-owner reads it (the S2 in force; 0 until the build holds S2)."""
    from .t_atu import read
    from .p2 import LIMIT_SWR
    return read(h, LIMIT_SWR)


def swr_precondition(ctx, h, fwd_mw: int, s2, gap=None) -> tuple[str, str, int | None, int | None, int | None]:
    """Keyed, with the forward word in place and no reverse yet: SENSOR_VALID, TLM_SWR, LIMIT_STATUS, FAULT_CODE and
    TX_STATE read (gap() between the reads keeps the High Priority packets going), judged by swr_row_active with s2
    (swr_s2_in_force, read before). (verdict, detail, FAULT_CODE, TX_STATE, LIMIT_STATUS)."""
    from .t_atu import read
    from .t_b9 import TLM_SWR
    from .t_a3_81 import LIMIT_STATUS
    from .p2 import FAULT_CODE, TX_STATE
    out = []
    for a in (SENSOR_VALID, TLM_SWR, LIMIT_STATUS, FAULT_CODE, TX_STATE):
        out.append(read(h, a))
        if gap:
            gap()
    v, d = swr_row_active(s2, out[0], out[1], fwd_mw)
    return v, (f"{d}, LIMIT_STATUS {out[2]}, FAULT_CODE {out[3]}, TX_STATE "
               f"{None if out[4] is None else hex(out[4])} (before the reverse word)"), out[3], out[4], out[2]


SENSOR_IMPLAUSIBLE = 9  # FAULT_CODE (Table B8-3), class 2


def swr_outcome(ctx, label: str, pre, rekey) -> bool:
    """swr_precondition's reading to the row (gate 574 F1): 'active' True; 'part' a part named SWR_INACTIVE, no pass;
    'fail': where the image entered SENSOR_IMPLAUSIBLE (FAULT_CODE 9), shows the LIMIT_SENSOR trip (LIMIT_STATUS bit
    16 + 9) and is unkeyed by it (reason 4, limit id 9) or by the fault (reason 5) (gate 579 N1), that is judged as
    Table A3-2's reaction (spec 32b32083; its 10 ms not timed here: the reading's failure moment is the
    image's own) and the next key must be refused (rekey(): a new PTT edge, TX_STATE after it); else a fail: the
    image fails open. False in both."""
    verdict, d, fault, ts, *rest = pre
    ls = rest[0] if rest else None
    if verdict == "active":
        return True
    if verdict == "part":
        ctx.part(f"{label}: {SWR_INACTIVE}: {d}")
        ctx.no_pass = True
        return False
    from .t_a3_85 import LIMIT_SENSOR_BIT, unkey_by
    tied, td = unkey_by(ts, ls)
    tripped = ls is not None and bool(ls >> LIMIT_SENSOR_BIT & 1)
    if fault == SENSOR_IMPLAUSIBLE and tied and tripped:
        # gate 579 N1 (spec 2205d4bd): the exception also needs the limit trip, LIMIT_SENSOR's LIMIT_STATUS bit 16 + 9,
        # and the unkey by it (reason 4, limit id 9) or by SENSOR_IMPLAUSIBLE, whichever first
        ctx.check(f"{label}: a failed power reading keyed with tb's set in force: SENSOR_IMPLAUSIBLE entered, the "
                  "LIMIT_SENSOR trip (LIMIT_STATUS bit 25) and unkeyed by it or by the fault (Table A3-2; spec "
                  "32b32083, 2205d4bd; the 10 ms not timed here)", True, f"{d}; {td}")
        t2 = rekey()
        ctx.check(f"{label}: the next key refused while SENSOR_IMPLAUSIBLE stands (class 2, until a reset)",
                  t2 is not None and not t2 & 1, f"TX_STATE after a new PTT edge {None if t2 is None else hex(t2)}")
        return False
    ctx.check(f"{label}: the image fails open: a failed power reading keyed with tb's set in force and no "
              "SENSOR_IMPLAUSIBLE with the LIMIT_SENSOR trip and its unkey (spec 32b32083, 2205d4bd: within 10 ms)",
              False, f"{d}; {td}; LIMIT_STATUS bit 25 {'set' if tripped else 'clear or not read'}")
    return False


def cap_readings(ctx, h, label: str) -> None:
    """fw-m4 (28 Dec): what the image read while SWR 2.5 was sent (information): TX_STATE bit 2 (REDUCE), LIMIT_STATUS
    bit 2 (SWR, limit id 2), TLM_SWR as the image read it (x1000; 0 lawfully at or under P_min or with a power invalid,
    so after the cap lowers the drive), SENSOR_VALID, and the forward and reverse words the bench sent (tb's simulated
    set, P-SEN-1) beside P_min."""
    from .t_atu import read
    from .t_b9 import TLM_SWR
    from .emu_sensors import raw_word
    from .t_a3_81 import LIMIT_STATUS
    ts, ls, swr, sv = tx_state(h), read(h, LIMIT_STATUS), read(h, TLM_SWR), read(h, SENSOR_VALID)
    ctx.check(f"information (not judged): {label}: what the image read", True,
              f"TX_STATE bit 2 (REDUCE) {None if ts is None else ts >> 2 & 1}, LIMIT_STATUS bit {SWR_LIMIT_BIT} (SWR) "
              f"{None if ls is None else ls >> SWR_LIMIT_BIT & 1}, TLM_SWR {swr} (x1000; S1 2000; 0 at or under P_min "
              f"{P_MIN_MW} mW or with a power invalid), SENSOR_VALID {sv if sv is None else hex(sv)}; sent forward "
              f"{SWR_25['fwd_power_mw']} mW (raw {raw_word(ctx, 'fwd_power_mw', SWR_25['fwd_power_mw'])}), reverse "
              f"{SWR_25['rev_power_mw']} mW (raw {raw_word(ctx, 'rev_power_mw', SWR_25['rev_power_mw'])}), while RF on")


def t_a3_11_emu(ctx: Ctx):
    """T-A3-11 on the emulator (emu-keys): SWR 2.5 by forward and reverse raw words read only while RF is on
    (sensor.set while_keyed, q1); the cap from the drive words (q3). PTT: capped in the transmission, held with SWR back
    to 1.0, the next uncapped. Break-in (hang delay 500 ms): capped by an element, held across a gap with SWR 1.0
    inside the hang delay, the transmission after the hang delay uncapped."""
    from .emu_sensors import trace_events
    from .t_b10_more import emu_limit
    for f in ("sensor.set", "hw.trace", "hw.observe"):
        ctx.need(f)
    emu_limit(ctx, "forward and reverse as raw words read only while RF is on (sensor.set while_keyed, tb's simulated "
                   "set); " + EMU_CAP_LIMIT)
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                with Load(h, 1.0):
                    keyed_sensors(ctx, **SWR_25)
                    t0 = mark(ctx)
                    o.set(ptt=True)
                    o.idle(0.4)
                    t1 = mark(ctx)
                    cap_readings(ctx, h, "PTT, SWR 2.5, keyed")
                    keyed_sensors(ctx, rev_power_mw=0)  # SWR back to 1.0
                    o.idle(0.3)
                    t2 = mark(ctx)
                    o.set(ptt=False)
                    o.idle(0.15)
                    t3 = mark(ctx)
                    o.set(ptt=True)
                    o.idle(0.4)
                    t4 = mark(ctx)
                    o.set(ptt=False)
                    o.idle(0.06)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
        cap_checks(ctx, "PTT, SWR 2.5", trace_events(ctx), t0, t1, t2, t3, t4)
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_CW, cw_opts=BREAK_IN, hang=500)
            from .t_cw import cw_log_on, cw_marks, cw_read
            cwlog = cw_log_on(ctx)
            if cwlog:  # gate (1): a keyer-fed key's RF from the element word (cw.log's mark), not the drive word
                ctx.fixture("cw.log", action="start")
            try:
                keyed_sensors(ctx, **SWR_25)
                t0 = mark(ctx)
                o.set(cwx=CWX | DOT)
                o.idle(EMU_ELEMENT_S)  # emu (73a8d45a): an 80 ms element ended before the cap showed in a drive word
                cap_readings(ctx, h, "break-in, SWR 2.5, inside the element")
                from .t_atu import read
                from .t_m3_faults import FAULT_CODE
                ts_el, fc_el = tx_state(h), read(h, FAULT_CODE)  # what ended an RF that ended inside the held element
                held_us = EMU_ELEMENT_S * 1e6
                t_rel = mark(ctx)  # just before the release
                o.set(cwx=0)
                element_end(ctx)  # e7793681: no forward word in the hang delay (RF_NOT_KEYED otherwise)
                o.idle(0.1)
                t1 = mark(ctx)
                keyed_sensors(ctx, **SWR_10)  # SWR 1.0 for the next element
                o.set(cwx=CWX | DOT)
                o.idle(0.04)
                o.set(cwx=0)
                element_end(ctx)
                o.idle(0.1)
                t2 = mark(ctx)
                o.idle(0.6)  # past the hang delay: the transmission ends
                ts_hang = tx_state(h)
                ctx.eq("break-in: the hang delay ran out (unkeyed)", (ts_hang or 0) & 1, 0)
                keyed_sensors(ctx, **SWR_10)
                t3 = mark(ctx)
                o.set(cwx=CWX | DOT)
                o.idle(EMU_ELEMENT_S / 2)  # emu 987f7d80: an 80 ms element showed no drive word in its window
                nxt = next_readings(h)  # e7793681: no drive word at all in the next transmission: what the image held
                o.idle(EMU_ELEMENT_S / 2)
                o.set(cwx=0)
                element_end(ctx)
                o.idle(0.1)
                t4 = mark(ctx)
            finally:
                o.set(cwx=0)
                o.idle(0.6)
                cw_entries = cw_read(ctx) if cwlog else None
                h.stop()
        ev = trace_events(ctx)
        from .emu_sensors import drive_words
        on, off, src = element_rf(cw_entries, drive_words(ev, t0, t1), t0, t1)
        life = None if on is None else (off if off is not None else t1) - on
        early = off is not None and off < t_rel - ELEMENT_MIN_US  # RF off well before the release: an unkey
        if cw_entries is not None:
            ctx.check("information (not judged): break-in, the elements' RF (cw.log's marks)", True,
                      f"{[(m0 - t0, m1 - t0) for m0, m1 in cw_marks(cw_entries)[0]][:6]} us after the first press")
        if life is not None and (life < ELEMENT_MIN_US or early) and held_us >= ELEMENT_MIN_US:
            # fw-m4 (28 Dec): with iambic clear the mark lasts as the bit is held; a drive that ends inside the held
            # element is an unkey (drive 0, the unkey's RF off), so the row fails naming why
            ctx.check(f"break-in, SWR 2.5 in an element held {held_us / 1000:g} ms: RF stays on through the element (no "
                      "unkey; SWR 2.5 only caps)", False,
                      f"RF lived {life / 1000:.2f} ms (from {on} us; {src}), then RF off {(t_rel - off) / 1000 if off else None}"
                      f" ms before the release: an unkey inside the held element; TX_STATE {ts_el if ts_el is None else hex(ts_el)} (unkey reason "
                      f"{None if ts_el is None else ts_el >> 16 & 0xFF}, limit id {None if ts_el is None else ts_el >> 24}),"
                      f" FAULT_CODE {fc_el}")
        elif life is not None and life < ELEMENT_MIN_US:
            # the element itself shorter than a safety tick and a reading: the cap acts at the next 2 ms tick after
            # the sample, so it can end before the cap shows
            ctx.part(f"break-in, SWR 2.5 in an element: not judged, the element was held {held_us / 1000:g} ms, "
                     f"shorter than a safety tick and a reading ({ELEMENT_MIN_US / 1000:g} ms)")
            ctx.no_pass = True
        else:
            cap_checks(ctx, "break-in, SWR 2.5 in an element", ev, t0, t1, t2, t3, t4)
            ctx.check("information (not judged): break-in, the next transmission after the hang delay: what the image "
                      "held inside its element", True,
                      f"drive words {[w for _, w in drive_words(ev, t3, t4)][:6]} from the press at {t3} us; at the "
                      f"hang delay's end TX_STATE {ts_hang if ts_hang is None else hex(ts_hang)} (unkey reason "
                      f"{None if ts_hang is None else ts_hang >> 16 & 0xFF}); inside the element {nxt}")
    finally:
        sensors(ctx, **NORMAL)


def element_rf(cw_entries, dw: list, t0: int, t1: int) -> tuple:
    """Gate (1), 29 Dec: a keyer-fed element's RF on and off. From cw.log's marks where offered (an element: a mark-1
    entry and the next mark-0 with the same n; 'RF off' is the mark 0), else from the drive words (drive above 0, then
    'drive 0'), named. (on, off, source)."""
    if cw_entries is not None:
        from .t_cw import cw_marks
        marks, open_ = cw_marks([e for e in cw_entries if t0 <= e.get("t_us", -1) <= t1])
        if marks:
            return marks[0][0], marks[0][1], "cw.log's mark: RF on at mark 1, RF off at mark 0"
        if open_ is not None:
            return open_, None, "cw.log's mark: RF on at mark 1, no RF off in the window"
        return None, None, "cw.log: no element in the window"
    on = next((t for t, w in dw if w > 0), None)
    off = next((t for t, w in dw if w == 0 and on is not None and t > on), None)
    return on, off, "no cw.log: the drive word, on above 0, then drive 0"


SWR_10 = dict(fwd_power_mw=SWR_25["fwd_power_mw"], rev_power_mw=0)  # SWR 1.0 at the same forward power


def element_end(ctx) -> None:
    """At a CW element's end on the emulator: forward and reverse cleared (openg7250 and emu, 29 Dec, e7793681:
    sensor.set while_keyed applies while the key is in place with bias up, so in the hang delay after the element, with
    no RF, the image read the forward word still and rightly raised RF_NOT_KEYED (fault 10) 10.4 ms after the release);
    set again before the next element. Forward first."""
    keyed_sensors(ctx, fwd_power_mw=0, rev_power_mw=0)


def next_readings(h) -> str:
    """T-A3-11 (e7793681): inside the element after the hang delay, TX_STATE (bit 0 keyed, bit 2 REDUCE, the unkey
    reason [23:16], limit id [31:24]), TX_ARM_STATE (state [3:0], drop reason [23:16]), LIMIT_STATUS and FAULT_CODE."""
    from .p2 import TX_ARM_STATE
    from .t_a3_81 import LIMIT_STATUS
    from .t_atu import read
    from .t_m3_faults import FAULT_CODE
    ts, arm, ls, fc = tx_state(h), read(h, TX_ARM_STATE), read(h, LIMIT_STATUS), read(h, FAULT_CODE)
    return (f"TX_STATE {ts if ts is None else hex(ts)} (keyed {None if ts is None else ts & 1}, unkey reason "
            f"{None if ts is None else ts >> 16 & 0xFF}, limit id {None if ts is None else ts >> 24}), TX_ARM_STATE "
            f"{arm if arm is None else hex(arm)} (state {None if arm is None else arm & 0xF}, drop reason "
            f"{None if arm is None else arm >> 16 & 0xFF}), LIMIT_STATUS {ls if ls is None else hex(ls)}, FAULT_CODE {fc}")


ELEMENT_MIN_US = 10_000  # T-A3-11's break-in element: its drive must live past a safety tick (2 ms) and a reading
EMU_ELEMENT_S = 0.4  # T-A3-11's SWR 2.5 element on the emulator: past the sensors' sampling and the cap's write (under
# the CWX key-down cap of 1 s, B10.5a)
EMU_SPIKE_S = 2.0  # T-A3-12 on the emulator: a 65 degC spike this long from 25 degC stays below T2 filtered (10.4 s)


def t_a3_12_emu(ctx: Ctx):
    """T-A3-12 on the emulator (emu-keys): the PA temperature as a raw word, filtered by the image (P-SEN-4, 5 s), the
    cap from the drive words (q3). Keyed with the host's I&Q throughout: a spike to 65 degC for EMU_SPIKE_S (the
    filtered value stays below T2): no cap; 65 degC held 5 time constants: capped; 57 degC (inside the hysteresis):
    held; 54 degC (below T2 minus the hysteresis): lifted (a word above the capped one)."""
    from .emu_sensors import keyed_words, trace_events
    from .t_b10_more import emu_limit
    from .t_m3_faults import filter_tau_s, temp_settle, wait_radio
    for f in ("sensor.set", "hw.trace", "hw.observe"):
        ctx.need(f)
    tau = filter_tau_s(ctx)
    emu_limit(ctx, f"the PA temperature as a raw word (tb's simulated set), filtered by the image (P-SEN-4, {tau:g} s): "
                   "each step held 5 time constants of radio time; " + EMU_CAP_LIMIT)
    marks = {}
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                with Load(h, 1.0):
                    temp_settle(ctx, o, 25_000)
                    o.set(ptt=True)
                    o.idle(0.3)
                    marks["key"] = mark(ctx)
                    sensors(ctx, pa_temp_mc=65_000)  # the spike
                    wait_radio(o, EMU_SPIKE_S)
                    sensors(ctx, pa_temp_mc=25_000)
                    wait_radio(o, 2 * tau)
                    marks["spike"] = mark(ctx)
                    for t_mc, key in ((65_000, "65"), (57_000, "57"), (54_000, "54")):
                        temp_settle(ctx, o, t_mc)
                        marks[key] = mark(ctx)
                    o.set(ptt=False)
                    o.idle(0.06)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
        ev = trace_events(ctx)
        w0 = keyed_words(ev, marks["key"] - 300_000, marks["key"])
        uncapped = w0[-1] if w0 else None
        spike = keyed_words(ev, marks["key"], marks["spike"])
        ctx.check(f"a spike to 65 degC for {EMU_SPIKE_S:g} s (shorter than the filter's {tau:g} s time constant): no cap, "
                  "no drive word below the key's", uncapped is not None and all(w >= uncapped for w in spike),
                  f"key's word {uncapped}; words in the spike's window {spike[:8]}")
        w65 = keyed_words(ev, marks["spike"], marks["65"])
        capped = min(w65) if w65 else None
        ctx.check("65 degC (above T2): capped, the drive word lowered (hw.trace)",
                  None not in (uncapped, capped) and capped < uncapped, f"key's word {uncapped}; lowest {capped}")
        w57 = keyed_words(ev, marks["65"] + 1, marks["57"])
        ctx.check("57 degC (below T2, inside the hysteresis): the cap held, no word above the capped one",
                  capped is not None and all(w <= capped for w in w57), f"capped {capped}; words {w57[:8]}")
        w54 = keyed_words(ev, marks["57"] + 1, marks["54"])
        ctx.check("54 degC (below T2 minus the hysteresis): the cap lifted, a word above the capped one",
                  capped is not None and any(w > capped for w in w54), f"capped {capped}; words {w54[:8]}")
    finally:
        sensors(ctx, **NORMAL)


@test("T-A3-22", own_boot=True)
def t_a3_22(ctx: Ctx):
    """RF decaying within t_blank after a normal unkey gives no RF_NOT_KEYED; RF above the threshold after t_blank
    while not keyed does."""
    from .emu_sensors import on_emulator
    emu = on_emulator(ctx)
    fresh(ctx)
    if emu:
        from .t_b10_more import emu_limit
        ctx.need("hw.trace")
        ctx.need("hw.observe")
        emu_limit(ctx, "the forward power as a raw word held across the unkey (RF that lingers, as the row wants) and "
                       "cleared by the bench; the decay's end is the cleared word's hw.trace adc_raw entry (when it was "
                       "applied; the image's conversion follows within its sampling period), RF's end the drive word's "
                       "fall to 0 (hw.trace): a clear applied t_blank or more after it is a part, not a verdict")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.setup(CLASS_SSB)
            o.set(ptt=True)
            o.idle(0.1)
            sensors(ctx, fwd_power_mw=INJECT_MW)  # the PA's output, not cut by the unkey: it decays
            t_unkey = mark(ctx) if emu else None
            o.set(ptt=False)
            radio_wait(ctx, T_BLANK_S * 0.4, every=0.0005)
            sensors(ctx, fwd_power_mw=0)
            o.idle(0.2)
            planned = decay_planned(ctx, t_unkey) if emu else True
            if planned:
                ctx.eq("RF that decays within t_blank after the unkey: no fault", code(h), 0)
            sensors(ctx, fwd_power_mw=INJECT_MW)
            o.idle(0.05)
            ctx.eq("RF above the threshold after t_blank while not keyed: FAULT_CODE RF_NOT_KEYED", code(h),
                   RF_NOT_KEYED)
            sensors(ctx, fwd_power_mw=0)
            h.stop()
    finally:
        leave(ctx)


def decay_planned(ctx, t_unkey: int) -> bool:
    """T-A3-22 on the emulator: the cleared forward word applied (its hw.trace adc_raw entry) within t_blank of RF's end
    (the drive word's fall to 0 after the unkey); else a part naming the times (a slow run, not the image)."""
    from .emu_sensors import adc_at, drive_words, raw_word, trace_events
    ev = trace_events(ctx)
    end = next((t for t, w in drive_words(ev, t_unkey) if w == 0), None)
    fall = adc_at(ev, "fwd_power_mw", raw_word(ctx, "fwd_power_mw", 0), t_unkey)
    if end is not None and fall is not None and fall - end < T_BLANK_S * 1e6:
        ctx.check("information (not judged): the decay's end inside t_blank (hw.trace)", True,
                  f"RF ended (drive 0) at {end} us, the cleared word applied {(fall - end) / 1000:.2f} ms later (the "
                  "image's conversion follows within its sampling period)")
        return True
    ctx.part("RF that decays within t_blank: not judged, the cleared forward word was not applied within t_blank of "
             f"RF's end (drive 0 at {end} us, the word applied at {fall} us; hw.trace adc_raw)")
    ctx.no_pass = True
    return False


def last_before(events, kind: str, t: int):
    v = [e["value"] for e in events if e["kind"] == kind and e["t_us"] <= t]
    return v[-1] if v else None


@test("T-A3-53", own_boot=True)
def t_a3_53(ctx: Ctx):
    """Break-in, hang delay 500 ms: RF above the threshold injected in a gap after t_blank from the element's end
    enters the fault state with RF_NOT_KEYED although SEND and T/R are in their TX position; RF that decays within
    t_blank after each element gives no fault (Table A3-2, A3.9a item 6). The same with break-in clear inside a PTT
    transmission (CW selected, B10.5b): the elements form RF inside it, SEND and T/R stay in TX between them."""
    def case(label: str, cw_opts: int, ptt: bool):
        fresh(ctx)
        try:
            with Host(ctx.net) as h:
                p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=cw_opts)
                if ptt:
                    h.mute()  # CW selected: no DUC I&Q (B10.5b)
                try:
                    h.send(PORT_DUC, duc_specific(cw=cw_opts, speed=20, weight=50, hang=500))
                    if ptt:
                        p.o.set(ptt=True)
                        p.o.idle(0.15)  # the PTT key, its settle and SEND; no RF until an element
                    for i in range(2):  # RF that decays within t_blank after each element
                        p.o.set(cwx=CWX | DOT)
                        p.o.idle(0.08)
                        sensors(ctx, fwd_power_mw=INJECT_MW)
                        p.o.set(cwx=0)
                        radio_wait(ctx, T_BLANK_S * 0.4, every=0.0005)
                        sensors(ctx, fwd_power_mw=0)
                        p.o.idle(0.1)
                    ctx.eq(f"{label}: RF that decays within t_blank after each element: no fault", code(h), 0)
                    p.o.set(cwx=CWX | DOT)
                    p.o.idle(0.04)
                    p.o.set(cwx=0)
                    p.o.idle(0.05)  # in the gap, past t_blank (inside the hang delay, or the PTT transmission)
                    t0 = mark(ctx)
                    sensors(ctx, fwd_power_mw=INJECT_MW)
                    p.o.idle(0.03)
                    ctx.eq(f"{label}: RF injected in the gap after t_blank: FAULT_CODE RF_NOT_KEYED", code(h), RF_NOT_KEYED)
                    ev = p.events()
                    ctx.eq(f"{label}: at the injection SEND and the T/R relay in their TX position, RF off",
                           (last_before(ev, "send", t0), last_before(ev, "tr", t0), last_before(ev, "rf", t0)), (1, 1, 0))
                    sensors(ctx, fwd_power_mw=0)
                finally:
                    p.o.set(ptt=False, cwx=0)
                    p.stop()
                    h.stop()
        finally:
            leave(ctx)
    case("break-in, hang delay 500 ms", BREAK_IN, ptt=False)
    case("break-in clear, CW selected, inside a PTT transmission", 0x02, ptt=True)


def aside(started: list, fn, *a, **kw):
    """fn on a thread of its own: a fixture call in a hook must not stall the DUC I&Q stream (a stall longer than
    t_blank is a gap in the samples, which the radio may judge as RF not commanded)."""
    t = threading.Thread(target=fn, args=a, kwargs=kw, daemon=True)
    t.start()
    started.append(t)


def join(started: list):
    for t in started:
        t.join(30)
    started.clear()


def cw_iq(o: Owner, plan, hook=None):
    """One PTT transmission with DUC I&Q at 192 ksps after `plan`: [(seconds, kind)], kind 'on' (full scale), 'zero'
    or 'noise' (+-64 LSB), or 'gap' (no I&Q sent: an underflow, the DUC fed zeros); PTT released at its end (between transmissions no I&Q flows, and a PTT held without it
    is a TX IQ underrun, B10.5). hook(segment index, seconds into it) is called on every packet; it may block."""
    o.hp = dict(o.hp, ptt=True, drive=255)
    o.h.send(PORT_HP, high_priority(run=True, **o.hp))
    o.idle(0.06)  # the key sequence before RF (A3.9a item 4)
    level = {"on": lambda k: 1.0, "zero": lambda k: 0.0, "noise": lambda k: (64 if k % 2 else -64) / ((1 << 23) - 1)}
    n, last_hp, t0 = 0, -1.0, time.perf_counter()
    start = 0.0
    for i, (dur, kind) in enumerate(plan):
        if kind == "gap":  # no I&Q at all: an underflow of the DUC FIFO (zeros fed); hook every ~1 ms meanwhile
            last_hook = -1.0
            while (now := time.perf_counter() - t0) < start + dur:
                if now - last_hp >= 0.02:
                    o.h.send(PORT_HP, high_priority(run=True, **o.hp))
                    last_hp = now
                if hook and now - last_hook >= 0.001:
                    last_hook = now
                    hook(i, now - start)
                time.sleep(0.0002)
            n = int((start + dur) / 0.00125)  # the stream goes on in time, its sequence numbers too
            start += dur
            continue
        env = level[kind]
        while True:
            now = time.perf_counter() - t0
            if now >= start + dur:
                break
            if now - last_hp >= 0.02:
                o.h.send(PORT_HP, high_priority(run=True, **o.hp))
                last_hp = now
            if now >= n * 0.00125:
                o.h.send(PORT_DUCIQ, packet(n + 1, env, 240 * n))
                n += 1
                if hook:
                    hook(i, now - start)
            else:
                time.sleep(0.0002)
        start += dur
    o.h.hp_kw = dict(o.hp)
    o.hp = dict(o.hp, ptt=False)
    o.h.send(PORT_HP, high_priority(run=True, **o.hp))
    o.idle(0.06)


@test("T-A3-57", own_boot=True, whole=True)
def t_a3_57(ctx: Ctx):
    """CW as DUC I&Q with PTT, zero samples between elements, gaps of 300 ms: RF injected in a gap enters the fault
    state with RF_NOT_KEYED no later than t_blank + 10 ms after the later of the last non-zero sample and the
    injection, while PTT stays set; RF that decays within t_blank after each element gives no fault; with noise in
    the gaps the check does not run there (known limit) (Table A3-2, A3.9a item 6; 0022)."""
    for f in ("sensor.set",):
        ctx.need(f)
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX)
            o.setup(CLASS_CW)
            try:
                # RF that decays within t_blank after each element: on during the element, gone 4 ms into the gap
                done, th = set(), []

                # RF on from 50 ms into each 100 ms element; its removal asked for in the element's last 2 ms, so
                # that up to ~12 ms of call latency still lands within t_blank of the element's end. The sensor.set
                # replies' t_us (model clock) show where it landed.
                times = {}

                def put(key, v):
                    times[key] = injected(ctx, "fwd_power_mw", v)

                def decay(i, s):
                    if i % 2 == 0 and (i, "on") not in done and s > 0.05:
                        done.add((i, "on"))
                        aside(th, put, (i, "on"), INJECT_MW)
                    if i % 2 == 0 and (i, "off") not in done and s > 0.098:
                        done.add((i, "off"))
                        aside(th, put, (i, "off"), 0)
                cw_iq(o, [(0.1, "on"), (0.3, "zero"), (0.1, "on"), (0.3, "zero")], decay)
                join(th)
                # an element ends about 50 ms after its injection; a removal later than that + t_blank is the bench's
                late = [round((times[(i, "off")] - times[(i, "on")]) / 1000 - 50, 1) for i in (0, 2)
                        if (i, "on") in times and (i, "off") in times
                        and times[(i, "off")] - times[(i, "on")] > 50_000 + T_BLANK_S * 1e6]
                got = code(h)
                if late and got == RF_NOT_KEYED:
                    ctx.part(f"RF that decays within t_blank: the bench removed it late ({late} ms after the "
                             "element's end, host load); the cases after it not run")
                    return
                ctx.eq("RF that decays within t_blank after each element: no fault", got, 0)
                # noise in the gaps: the check does not run there (known limit)
                noisy = set()

                def inject(i, s):
                    if i == 1 and not noisy and s > 0.1:
                        noisy.add(1)
                        aside(th, sensors, ctx, fwd_power_mw=INJECT_MW)
                    if i == 1 and 1 in noisy and 2 not in noisy and s > 0.2:
                        noisy.add(2)
                        aside(th, lambda: noisy.add(("code", code(h))))
                    if i == 1 and 3 not in noisy and s > 0.25:
                        noisy.add(3)  # RF gone before the stream ends (after it, nothing is commanded)
                        aside(th, sensors, ctx, fwd_power_mw=0)
                cw_iq(o, [(0.1, "on"), (0.3, "noise")], inject)
                join(th)
                seen = [c for x in noisy if isinstance(x, tuple) for c in x[1:]]
                ctx.eq("noise in the gap: RF injected there gives no fault, 100 ms after it, still in the gap (the "
                       "check does not run; known limit)", seen, [0])
                ctx.eq("after the noise case: no fault", code(h), 0)
                # RF injected in a zero gap
                at = {}

                def inject2(i, s):
                    if i == 1 and not at and s > 0.1:
                        at["t"] = mark(ctx)
                        sensors(ctx, fwd_power_mw=INJECT_MW)
                        radio_wait(ctx, T_BLANK_S + 0.010, every=0.001)
                        at["code"], at["ts"], at["ptt"] = code(h), tx_state(h), o.hp.get("ptt")
                cw_iq(o, [(0.1, "on"), (0.3, "zero")], inject2)
                ctx.eq("RF injected in a zero gap: FAULT_CODE RF_NOT_KEYED within t_blank + 10 ms of the injection "
                       "(read just after)", at.get("code"), RF_NOT_KEYED)
                ctx.eq("PTT still set at the fault (the High Priority state)", at.get("ptt"), True)
                sensors(ctx, fwd_power_mw=0)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        leave(ctx)
    underflow_cases(ctx)


UNDERFLOW_S = 0.04  # a gap in the DUC I&Q shorter than the underrun time (P-TIM-2; 75 ms on the model)


def underflow_cases(ctx: Ctx) -> None:
    """T-A3-57's underflow half (A3.9a item 6: 'a run of all-zero samples longer than t_blank (... an underflow) is
    also a gap where the check runs'): the host's DUC I&Q stops for 40 ms, shorter than the underrun time, so the
    DUC is fed zeros and the key stays: without RF nothing happens and the transmission goes on; RF injected in it
    enters the fault state with RF_NOT_KEYED within t_blank + 10 ms of the later of the injection and the FIFO running
    dry (the last non-zero sample fed), while PTT stays set."""
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX)
            o.setup(CLASS_CW)
            try:
                seen = {}

                def watch(i, s):
                    if i == 2 and "after" not in seen and s > 0.02:
                        seen["after"] = (tx_state(h), code(h))
                cw_iq(o, [(0.1, "on"), (UNDERFLOW_S, "gap"), (0.1, "on")], watch)
                ts, c = seen.get("after", (None, None))
                ctx.eq(f"an underflow of {UNDERFLOW_S * 1000:.0f} ms (shorter than the underrun time) with no RF: still "
                       "keyed after it, no fault", (None if ts is None else ts & 1, c), (1, 0))
                at = {}

                def inject(i, s):
                    if i == 1 and "t" not in at:
                        at["t"] = injected(ctx, "fwd_power_mw", INJECT_MW)
                    if i == 1 and "code" not in at and s > T_BLANK_S + 0.012:
                        at["code"], at["ptt"] = code(h), o.hp.get("ptt")
                cw_iq(o, [(0.1, "on"), (UNDERFLOW_S + 0.01, "gap")], inject)
                ctx.eq(f"RF injected in the underflow: FAULT_CODE RF_NOT_KEYED within t_blank + 10 ms (read "
                       f"{(T_BLANK_S + 0.012) * 1000:.0f} ms into it)", at.get("code"), RF_NOT_KEYED)
                ctx.eq("PTT still set at the fault (the High Priority state)", at.get("ptt"), True)
                sensors(ctx, fwd_power_mw=0)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        leave(ctx)


@test("T-A3-37", whole=True)
def t_a3_37(ctx: Ctx):
    """With a session power limit below the ATU profile's tune power the tune carrier stays at the limit; with no
    stricter limit it is at the profile's tune power (A3.4 rule 5, A3.9b item 3), set before RF and before the first
    ATU relay moves (rf.log: tune_power, rf, atu_relay; without rf.log that order is a part)."""
    radio = ctx.operator  # the radio target: the wattmeter, the radio's own ATU and detector, P-ATU-1's tune power
    tune_mw = float(ctx.params["tune_power_mw"]) if ctx.params.get("tune_power_mw") else (None if radio else TUNE_MW)
    if radio:
        if tune_mw is None:
            raise Skip("the ATU profile's tune power (P-ATU-1) is not given: --param tune_power_mw=<mW>")
        if not ctx.confirm("detector pep_env", "the radio's forward detector is 'pep_env' (P-SEN-1 detector kind), "
                                               "as this test assumes"):
            raise Skip("the radio's detector kind is not confirmed as 'pep_env'")
    else:
        for f in ("atu.sim", "pa.detector", "pa.observe"):
            ctx.need(f)
        ctx.fixture("pa.detector", kind="pep_env")
        ctx.fixture("atu.sim", result="none")  # the cycle runs until stopped
    try:
        for limit, want, label in ((5_000, min(5_000.0, tune_mw), "limit 5 W, below the tune power"),
                                   (None, tune_mw, "no stricter limit")):
            with Host(ctx.net) as h:
                o = Owner(ctx, h)
                o.hp = dict(duc0_hz=F_TX, drive=255)
                o.setup(CLASS_CW)
                try:
                    if limit is not None:
                        o.write([(LIMIT_FWD_POWER, limit)], 0.1)
                    else:
                        wait_radio(o, 2.5)  # with keepalives; a start within 2 s of the previous cycle's end is a no-op (A3.9b)
                    log = "rf.log" in ctx.endpoint.get("fixtures", [])
                    if log:
                        ctx.fixture("rf.log", action="start")
                    o.write([(ATU_TUNE, 1)])
                    o.idle(0.2)
                    got = cap_is(ctx, label, want)
                    held(ctx, f"{label}: the tune carrier's PEP", got.get("pep_mw"), want)
                    if log:
                        tune_order(ctx, label, (ctx.fixture("rf.log", action="read") or {}).get("events") or [], want)
                        ctx.fixture("rf.log", action="stop")
                    o.write([(ATU_TUNE, 0)])
                finally:
                    o.idle(0.3)  # RF gone and the relays back before the next session
                    h.stop()
    finally:
        if not radio:
            ctx.fixture("atu.sim", result="tuned")
            ctx.fixture("pa.detector", kind="mean")
    if "rf.log" not in ctx.endpoint.get("fixtures", []):
        ctx.part("the tune power set before RF and before the first ATU relay moves: needs rf.log")


def tune_order(ctx, label: str, ev: list, want_mw: float | None = None):
    """rf.log: the tune power set, then RF, then the first ATU relay step (A3.9b item 3; the log is in event order)."""
    idx = {k: next((i for i, e in enumerate(ev) if e["kind"] == k and (k != "rf" or e["value"] == 1)), None)
           for k in ("tune_power", "rf", "atu_relay")}
    tp, rf, rl = idx["tune_power"], idx["rf"], idx["atu_relay"]
    ctx.check(f"{label}: the tune power set before RF, RF before the first ATU relay moves",
              None not in (tp, rf, rl) and tp < rf < rl and ev[rl]["t_us"] >= ev[rf]["t_us"],
              f"tune_power #{tp}, rf #{rf}, atu_relay #{rl}")
    if want_mw is not None and tp is not None and ctx.operator:  # a scope shows the DAC latch (value 1), not the power
        ctx.notes.append(f"{label}: the tune power's value at its latch is not shown by a probe; the wattmeter's PEP "
                         "judges it")
    elif want_mw is not None and tp is not None:
        ctx.check(f"{label}: the tune power logged {want_mw:.0f} mW", abs(ev[tp]["value"] - want_mw) <= 1,
                  f"{ev[tp]['value']} mW")


IQ_PERIOD_US = 1250  # one DUC I&Q packet (240 samples) at 192 ksps


class InjectedFeed:
    """The owner's DUC0 I&Q (port 1029) placed in emulated time with net.inject, at 192 ksps (a packet every 1250 us),
    for as long as the block runs (openg7250, 15 Dec, ek35: a host-paced feed reached a slower emulator in bursts, half
    the datagrams dropped for a full receive buffer and the gaps starved the FIFO, DUC0 underflow 58 ms after the key).
    A thread keeps the placed stream AHEAD_US ahead of the radio's clock (hw.observe), one net.inject call per
    CHUNK_US; the sequence numbers go on across calls. The host's own paced feed is stopped and kept off (_own_iq)."""
    CHUNK_US, AHEAD_US, LEAD_US = 250_000, 150_000, 30_000

    def __init__(self, ctx, h: Host, amp: float):
        self.ctx, self.h, self.amp = ctx, h, amp
        self.stop_ev, self.n, self.next_us, self.calls, self.error = threading.Event(), 0, None, 0, None
        self.debt_us = 0  # how much later than due the chunks have landed, not yet made up by extra packets
        self.t = threading.Thread(target=self.run, daemon=True)

    def now_us(self) -> int:
        return int((self.ctx.fixture("hw.observe") or {}).get("t_us", 0))

    def chunk(self, now: int):
        """The packets from next_us (or LEAD_US from now) for CHUNK_US, placed by one net.inject call. net.inject
        places at_us from its own time at the call's receipt, later than `now` by the call's latency, so a chunk lands
        that much late (the model's run of 19 Dec: about 6 ms per chunk, the stream below 192 ksps, the keyed DUC FIFO
        drained from 40 ms to under 5 ms in 1.7 s). Never placed early (an early chunk overlaps the last one's tail and
        its packets arrive out of order: gap_1029, the model's full run of 20 Dec), the lateness is counted and made up
        by one extra packet per 1.25 ms of it in the next chunk, so the mean rate stays 192 ksps and the numbers in
        order (the spacing then a little under 1.25 ms, about 1.22 ms for 5 ms late in a 250 ms chunk)."""
        start = now + self.LEAD_US if self.next_us is None else max(self.next_us, now + 1_000)
        first = start - now
        extra = self.debt_us // IQ_PERIOD_US
        n = self.CHUNK_US // IQ_PERIOD_US + extra
        at = [first + k * self.CHUNK_US // n for k in range(n)]
        pk = [packet(self.n + 1 + i, lambda k: self.amp, 240 * (self.n + i)).hex() for i in range(len(at))]
        r = self.ctx.fixture("net.inject", host=0, from_port=self.h.port, to_port=PORT_DUCIQ, at_us=at, payloads=pk)
        placed = (r or {}).get("t_us") or []
        if len(placed) != len(at):
            raise RuntimeError(f"net.inject placed {len(placed)} of {len(at)} DUC I&Q packets")
        self.debt_us += max(0, int(placed[0]) - start) - extra * IQ_PERIOD_US
        self.n += len(at)
        self.next_us = placed[-1] + self.CHUNK_US // n
        self.calls += 1

    def run(self):
        try:
            while not self.stop_ev.is_set():
                now = self.now_us()
                if self.next_us is None or self.next_us - now < self.AHEAD_US:
                    self.chunk(now)
                self.stop_ev.wait(0.02)
        except Exception as e:  # noqa: BLE001 (reported by __exit__ on the test's thread)
            self.error = e

    def __enter__(self):
        self.h._own_iq = True  # the host's own quiet feed stays off: this one is the test's
        self.h._stop_feed()
        self.chunk(self.now_us())  # the first chunk before the caller keys
        self.t.start()
        return self

    def __exit__(self, *exc):
        self.stop_ev.set()
        self.t.join(5)
        if self.error is not None and exc[0] is None:
            from .core import RunnerFault
            raise RunnerFault(f"the injected DUC I&Q feed: {self.error}")
        return False


class InjectedKeepalive:
    """The owner's High Priority keepalives (port 1027, run = 1 with the state hp_kw) placed in emulated time with
    net.inject, one per EVERY_US of radio time, for as long as the block runs (openg7250, 15 Dec, ek42: with the bus
    timed the emulation crawled at 0.04 of real time and the host's keepalives came 57 s of wall time apart, so the
    radio's watchdog ended the session). A thread keeps them AHEAD_US ahead of the radio's clock, one call per
    CHUNK_US; at the end the stop (run = 0) is placed right after the last keepalive, so none placed later can start the
    session again."""
    EVERY_US, CHUNK_US, AHEAD_US, LEAD_US = 100_000, 500_000, 300_000, 20_000

    def __init__(self, ctx, h: Host, **hp_kw):
        self.ctx, self.h, self.kw = ctx, h, hp_kw
        self.stop_ev, self.next_us, self.calls, self.error = threading.Event(), None, 0, None
        self.t = threading.Thread(target=self.run, daemon=True)

    def now_us(self) -> int:
        return int((self.ctx.fixture("hw.observe") or {}).get("t_us", 0))

    def place(self, now: int, packets: list[bytes]):
        start = now + self.LEAD_US if self.next_us is None else max(self.next_us, now + 1_000)
        at = [start - now + k * self.EVERY_US for k in range(len(packets))]
        r = self.ctx.fixture("net.inject", host=0, from_port=self.h.port, to_port=PORT_HP, at_us=at,
                             payloads=[p.hex() for p in packets])
        placed = (r or {}).get("t_us") or []
        if len(placed) != len(at):
            raise RuntimeError(f"net.inject placed {len(placed)} of {len(at)} High Priority packets")
        self.next_us = placed[-1] + self.EVERY_US
        self.calls += 1

    def run(self):
        n = self.CHUNK_US // self.EVERY_US
        try:
            while not self.stop_ev.is_set():
                now = self.now_us()
                if self.next_us is None or self.next_us - now < self.AHEAD_US:
                    self.place(now, [high_priority(run=True, **self.kw)] * n)
                self.stop_ev.wait(0.02)
        except Exception as e:  # noqa: BLE001 (reported by __exit__ on the test's thread)
            self.error = e

    def __enter__(self):
        self.h.running, self.h.hp_kw = True, dict(self.kw)
        self.place(self.now_us(), [high_priority(run=True, **self.kw)] * (self.CHUNK_US // self.EVERY_US))
        self.t.start()
        return self

    def __exit__(self, *exc):
        self.stop_ev.set()
        self.t.join(5)
        try:
            self.place(self.now_us(), [high_priority(run=False)])  # the stop, after the last keepalive placed
        finally:
            self.h.running = False
        if self.error is not None and exc[0] is None:
            from .core import RunnerFault
            raise RunnerFault(f"the injected High Priority keepalives: {self.error}")
        return False


class DucFeed:
    """The owner's DUC0 I&Q by the emulator's duc.feed fixture (emu/bench 0c3fff91): one packet per period placed in
    radio time by the emulator itself, in t_m3_power.packet's layout byte for byte (4-byte sequence, 240 I/Q samples
    of 3 bytes), until stopped; so a stalling emulation cannot starve DUC0 as a host loop ahead of it could. The
    host's own paced feed is stopped and kept off."""

    def __init__(self, ctx, h: Host, amp: float, rate_ksps: int = 192, seq_start: int = 1):
        self.ctx, self.h, self.amp, self.rate, self.result = ctx, h, amp, rate_ksps, None
        self.seq_start, self.started = seq_start, None

    def __enter__(self):
        self.h._own_iq = True
        self.h._stop_feed()
        self.start()
        return self

    def start(self):
        """duc.feed's start: {t_us, period_us}, the first packet's radio time (emu/bench c950dd1e)."""
        self.started = self.ctx.fixture("duc.feed", host=0, from_port=self.h.port, to_port=PORT_DUCIQ,
                                        rate_ksps=self.rate, amp=self.amp, seq_start=self.seq_start)
        return self.started

    def __exit__(self, *exc):
        self.result = self.ctx.fixture("duc.feed", stop=True)
        return False


def iq_feed(ctx, h: Host, amp: float):
    """The test's DUC I&Q while keyed: the emulator's duc.feed where offered (DucFeed), else in emulated time with
    net.inject (InjectedFeed), else host-paced (Load)."""
    fx = ctx.endpoint.get("fixtures", [])
    if "duc.feed" in fx:
        return DucFeed(ctx, h, amp)
    return InjectedFeed(ctx, h, amp) if "net.inject" in fx and "hw.observe" in fx else Load(h, amp)


class Load:
    """The host's full DUC I&Q stream (192 ksps, 800 packets per second) at `amp` of full scale, on a thread of its
    own, from the owner's socket: the load of A3.10 under which the reaction times must hold."""

    def __init__(self, h: Host, amp: float):
        self.h, self.amp, self.stop_ev, self.n = h, amp, threading.Event(), 0
        self.t = threading.Thread(target=self.run, daemon=True)

    def run(self):
        t0 = time.perf_counter()
        period = 0.00125 / scale()  # 800 packets per radio second on a faster emulator (time_scale)
        while not self.stop_ev.is_set():
            if time.perf_counter() - t0 >= self.n * period:
                self.h.send(PORT_DUCIQ, packet(self.n + 1, lambda k: self.amp, 240 * self.n))
                self.n += 1
            else:
                time.sleep(0.0002)

    def __enter__(self):
        self.t.start()
        return self

    def __exit__(self, *a):
        self.stop_ev.set()
        self.t.join(5)
        return False


LIMIT_PA_TEMP_ID = 3
TUNE_LIMIT_S = 11.0  # the model's ATU tune time (placeholder)


def first_after(events, t: int, kind: str, pred) -> int | None:
    v = [e["t_us"] for e in events if e["kind"] == kind and e["t_us"] >= t and pred(e["value"])]
    return v[0] if v else None


def injected(ctx, name, value, while_keyed=False) -> int:
    """sensor.set; the model's clock when the value is in place (its reply's t_us)."""
    rep = ctx.fixture("sensor.set", name=name, value=value, while_keyed=while_keyed) or {}
    return int(rep.get("t_us", 0))


# (label, keyed, prep sensors while keyed, injection (name, value, while_keyed), action (kind, predicate), max ms)
ROWS = [
    ("SWR above S2: UNKEY", True, dict(fwd_power_mw=10_000), ("rev_power_mw", 9_000, True),
     ("key", lambda v: v == 0), 10),
    ("SWR above S1: REDUCE", True, dict(fwd_power_mw=10_000), ("rev_power_mw", 1_837, True),
     ("reduce", lambda v: v == 1), 10),
    ("PA temperature above T1: WARN", True, {}, ("pa_temp_mc", 52_000, False),
     ("status", lambda v: v >> LIMIT_PA_TEMP_ID & 1), 100),
    ("PA temperature above T2: REDUCE", True, {}, ("pa_temp_mc", 65_000, False), ("reduce", lambda v: v == 1), 100),
    ("PA temperature above T3: UNKEY", True, {}, ("pa_temp_mc", 75_000, False), ("key", lambda v: v == 0), 100),
    ("PA temperature above T4: FAULT PA_OVERTEMP", True, {}, ("pa_temp_mc", 85_000, False),
     ("fault", lambda v: v == 3), 100),
    ("supply over-voltage: UNKEY", True, {}, ("supply_mv", 16_500, False), ("key", lambda v: v == 0), 10),
    ("supply under-voltage while keyed: REDUCE", True, {}, ("supply_mv", 11_000, False), ("reduce", lambda v: v == 1), 10),
    ("supply below the lower value: UNKEY", True, {}, ("supply_mv", 10_000, False), ("key", lambda v: v == 0), 10),
    ("current above 23 A: UNKEY", True, {}, ("current_ma", 25_000, False), ("key", lambda v: v == 0), 10),
    # 282ebbfa: only a sensor P-SEN-2 lists is judged: the PA temperature, missing once no word is read for longer
    # than its detection time (600 s in tb's simulated P-SEN-2): the row advances the clock past it (time.advance) and
    # judges the action within 10 ms of that moment (MISSING_ROW)
    ("sensor missing: FAULT SENSOR_IMPLAUSIBLE", True, {}, ("pa_temp_mc", None, False), ("fault", lambda v: v == 9), 10),
    ("RF while not keyed: FAULT RF_NOT_KEYED", False, {}, ("fwd_power_mw", INJECT_MW, False),
     ("fault", lambda v: v == RF_NOT_KEYED), 10),
]


def missing_row(ctx, p, label: str, t: int, kind: str, pred, max_ms: int) -> None:
    """T-A3-02's "sensor missing" row (282ebbfa): the PA temperature's last word at t (the injection), missing once
    the P-SEN-2 detection time has passed; the clock advanced past it (time.advance: the model jumps, the emulator runs
    through). The action no earlier than t + the detection time and within max_ms of the later of that moment and the
    advance's end. Without time.advance a part."""
    from .t_proposed import sen2_detect_s
    detect_us = int(sen2_detect_s(2, 0) * 1e6)
    if "time.advance" not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: the PA temperature missing past its detection time ({detect_us / 1e6:g} s) needs time.advance")
        return
    rep = ctx.fixture("time.advance", us=detect_us + 1000) or {}
    t_adv = int(rep.get("t_us", 0))
    p.o.idle(max_ms / 1000 + 0.1)
    at = first_after(p.events(), t, kind, pred)
    due = t + detect_us
    ctx.check(f"{label}: the action not before the detection time ({detect_us / 1e6:g} s) and within {max_ms} ms of it "
              "(or of the advance's end)",
              at is not None and due <= at <= max(due, t_adv) + max_ms * 1000,
              f"{(at - due) / 1000 if at is not None else None} ms after the detection time; the advance ended "
              f"{(t_adv - due) / 1000} ms after it")


@test("T-A3-02", own_boot=True, whole=True, iq="quiet")  # RF commanded before the injection
def t_a3_02(ctx: Ctx):
    """Each limit row of Table A3-2 gives its action within the maximum time from threshold to action, measured from
    the injected sample beyond the threshold, also under full packet load (A3.10). Times from rf.log (model only):
    the injection's t_us (sensor.set reply) to the first action event. On the emulator: t_a3_02_emu."""
    from .p2 import LIMIT_TX_TIME
    from .t_m3_rfpath import F_OUT
    from .emu_sensors import on_emulator
    if on_emulator(ctx):
        return t_a3_02_emu(ctx)
    for f in ("sensor.set", "rf.log", "pa.detector", "pa.observe"):
        ctx.need(f)

    def keyed_run(load_amp, body):
        fresh(ctx)
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, duc=F14)
            try:
                if load_amp is None:
                    return body(h, p)
                with Load(h, load_amp):
                    return body(h, p)
            finally:
                p.o.set(ptt=False)
                p.o.idle(0.06)
                p.stop()
                h.stop()

    try:
        for loaded in (False, True):
            tag = "under load" if loaded else "idle"
            for label, keyed, prep, (name, value, wk), (kind, pred), max_ms in ROWS:
                def body(h, p):
                    for k, v in prep.items():
                        injected(ctx, k, v, True)
                    if keyed:
                        p.o.set(ptt=True)
                        p.o.idle(0.1)
                        if not ctx.eq(f"{label}, {tag}: keyed with RF before the injection",
                                      (tx_state(h) or 0) & 1, 1):
                            return
                    else:
                        p.o.idle(0.05)
                    t = injected(ctx, name, value, wk)
                    if value is None:  # missing: the threshold is the detection time after the last word (282ebbfa)
                        missing_row(ctx, p, f"{label}, {tag}", t, kind, pred, max_ms)
                        sensors(ctx, **NORMAL)
                        return
                    p.o.idle(max_ms / 1000 + 0.1)
                    at = first_after(p.events(), t, kind, pred)
                    ctx.check(f"{label}, {tag}: the action within {max_ms} ms of the injected sample",
                              at is not None and at - t <= max_ms * 1000,
                              f"{(at - t) / 1000 if at is not None else None} ms")
                    sensors(ctx, **NORMAL)
                keyed_run(0.5 if loaded else None, body)

            # forward power above L: the bound of Table A3-3 exceeded by lowering L while keyed
            ctx.fixture("pa.detector", kind="pep_env")
            try:
                # 0085 (accepted 5 Dec 2026): the drive is capped at the key, before RF, at the drive P-PWR-1 maps to L, so drive
                # 255 never exceeds the bound (T-A3-64 judges that); the closed loop stays as the backstop (point 2).
                # The bench lowers L while keyed (a stricter session LIMIT_FWD_POWER, 5 W): the cap of the key stays,
                # the power is beyond the new bound, and REDUCE follows within 10 ms (+ one packet) of the write.
                # (The model's loop judges its PA envelope: an injected forward-power sensor does not act on it.)
                def fwd_injected(h, p):
                    from .p2 import LIMIT_FWD_POWER
                    p.o.hp = dict(p.o.hp, drive=255)
                    with Load(h, 1.0):
                        p.o.set(ptt=True)
                        p.o.idle(0.1)
                        if not ctx.eq(f"forward power above L, {tag}: keyed with RF before L is lowered",
                                      (tx_state(h) or 0) & 1, 1):
                            return
                        t = mark(ctx)
                        p.o.write([(LIMIT_FWD_POWER, 5000)], 0.05)
                        p.o.idle(0.1)
                    red = first_after(p.events(), t, "reduce", lambda v: v == 1)
                    ctx.check(f"forward power above L, {tag}: REDUCE within 10 ms of L lowered to 5 W while keyed (0085: "
                              "the drive cap keeps drive 255 inside the bound at the key; + one packet, 1.25 ms)",
                              red is not None and red - t <= 11_250, f"{(red - t) / 1000 if red is not None else None} ms")
                keyed_run(0.5 if loaded else None, fwd_injected)

                # the coupler reading held above L while keyed (sensor.set while_keyed): the REDUCE cannot bring it
                # inside, so UNKEY 200 to 210 ms after the REDUCE started (Table A3-2; spec 6c5f83f1; the model judges
                # an injected reading since the A3 re-audit, 12 Dec)
                def fwd_held(h, p):
                    p.o.hp = dict(p.o.hp, drive=255)
                    p.o.set(ptt=True)
                    p.o.idle(0.1)
                    if not ctx.eq(f"forward power held over L, {tag}: keyed", (tx_state(h) or 0) & 1, 1):
                        return
                    t = injected(ctx, "fwd_power_mw", FWD_OVER_MW, True)
                    p.o.idle(0.35)
                    ev = p.events()
                    red = first_after(ev, t, "reduce", lambda v: v == 1)
                    off = first_after(ev, red or t, "key", lambda v: v == 0)
                    ctx.check(f"forward power held over L, {tag}: REDUCE within 10 ms of the injected reading",
                              red is not None and red - t <= 10_000, f"{(red - t) / 1000 if red is not None else None} ms")
                    d = None if None in (red, off) else off - red
                    ctx.check(f"forward power held over L, {tag}: UNKEY 200 to 210 ms after the REDUCE started",
                              d is not None and 200_000 - 2_000 <= d <= 210_000 + 2_000,  # the model's 1 ms tick
                              f"{d / 1000 if d is not None else None} ms")
                    ts = tx_state(h)
                    ctx.eq(f"forward power held over L, {tag}: unkeyed, REDUCE reported to the next request (TX_STATE "
                           "bits 0, 2)", None if ts is None else (ts & 1, ts >> 2 & 1), (0, 1))
                    injected(ctx, "fwd_power_mw", 0, True)
                keyed_run(0.5 if loaded else None, fwd_held)
            finally:
                ctx.fixture("pa.detector", kind="mean")

            # maximum continuous TX time (LIMIT_TX_TIME 1000 ms, stricter): not before it, by it + 10 ms
            def txtime(h, p):
                p.o.write([(LIMIT_TX_TIME, 1000)], 0.05)
                p.o.set(ptt=True)
                p.o.idle(1.3)
                ev = p.events()
                k1 = first_after(ev, 0, "key", lambda v: v == 1)
                k0 = first_after(ev, k1 or 0, "key", lambda v: v == 0)
                ctx.check(f"maximum continuous TX time 1000 ms, {tag}: unkeyed 1000-1010 ms after the key",
                          None not in (k1, k0) and 1_000_000 <= k0 - k1 <= 1_010_000,
                          f"{(k0 - k1) / 1000 if None not in (k1, k0) else None} ms")
            keyed_run(0.5 if loaded else None, txtime)

            # TX frequency, keyed: RF stopped before the new frequency applies (0)
            def txfreq(h, p):
                p.o.set(ptt=True)
                p.o.idle(0.1)
                t = mark(ctx)
                p.o.set(duc0_hz=F_OUT)
                p.o.idle(0.1)
                ev = p.events()
                off = first_after(ev, t, "rf", lambda v: v == 0)
                rel = min((x for x in (first_after(ev, t, k, lambda v: True) for k in RELAY_MOVES) if x is not None),
                          default=None)
                ctx.check(f"TX frequency out of every range while keyed, {tag}: RF off before any relay of the new "
                          "frequency", off is not None and (rel is None or rel >= off), f"rf off {off}, relay {rel}")
            keyed_run(0.5 if loaded else None, txfreq)

            # ATU tune time (the model's 11 s: 10 s [G7250-MAN] plus its 1 s placeholder margin, P-ATU-1 pending)
            def tune(h, p):
                ctx.fixture("atu.sim", result="none")  # the cycle runs until stopped
                try:
                    t = mark(ctx)
                    p.o.write([(ATU_TUNE, 1)])
                    p.o.idle(TUNE_LIMIT_S + 0.4)
                    ev = p.events()
                    k1 = first_after(ev, t, "key", lambda v: v == 1)
                    k0 = first_after(ev, k1 or t, "key", lambda v: v == 0)
                    ctx.check(f"ATU tune time, {tag}: not before the limit (from the start write), unkeyed by the limit "
                              "+ 10 ms (from the cycle's key, which follows its start)", None not in (k1, k0)
                              and k0 - t >= TUNE_LIMIT_S * 1e6 and k0 - k1 <= TUNE_LIMIT_S * 1e6 + 10_000,
                              f"{(k0 - t) / 1000 if k0 else None} ms after the write")
                    ts = tx_state(h)
                    ctx.eq(f"ATU tune time, {tag}: unkey reason 4, limit id 8 LIMIT_ATU_TIME", None if ts is None else
                           (ts >> 16 & 0xFF, ts >> 24), (4, 8))
                finally:
                    ctx.fixture("atu.sim", result="tuned")
            keyed_run(0.5 if loaded else None, tune)
    finally:
        leave(ctx)


SEN2_KIND = {"pa_temp_mc": (2, 0)}  # sensor.set names to P-SEN-2's (kind, index) where tb's simulated set lists them


def read_period_us(name: str) -> int | None:
    """The channel's read period (us) from P-SEN-2 in the set in force (tb's simulated set; 0137: count, then per
    sensor kind, index, read period u32 us, ...); None where the set lists no period for it."""
    from .encodings import simulated
    v, key = simulated("P-SEN-2"), SEN2_KIND.get(name)
    if not v or key is None:
        return None
    for k in range(v[0]):
        e = v[1 + 18 * k:19 + 18 * k]
        if (e[0], e[1]) == key:
            return int.from_bytes(e[2:6], "big")
    return None


def bounded(ctx, name: str, label: str, d_us: int | None, bound_us: int, detail: str) -> None:
    """Gate 511 F1: an action timed from the word applied (the image's sample follows within the channel's read
    period): within the bound a pass; between the bound and the bound plus P-SEN-2's read period a part naming both
    (the sample not logged); beyond that, or with no period listed beyond the bound, a fail."""
    per = read_period_us(name)
    figs = f"bound {bound_us / 1000:g} ms, read period " + (f"{per / 1000:g} ms (P-SEN-2)" if per else "none listed in "
                                                              "P-SEN-2 for this channel")
    if d_us is not None and bound_us < d_us <= bound_us + (per or 0):
        ctx.part(f"{label}: not judged, {d_us / 1000} ms from the word applied lies within the channel's read period "
                 f"past the bound ({figs}); {detail}")
        ctx.no_pass = True
        return
    ctx.check(label, d_us is not None and d_us <= bound_us, f"{detail}; {figs}")


TEMP_LEVEL = {"PA temperature above T1: WARN": 50_000, "PA temperature above T2: REDUCE": 60_000,
              "PA temperature above T3: UNKEY": 70_000, "PA temperature above T4: FAULT PA_OVERTEMP": 80_000}
EMU_ROW_PARTS = {  # T-A3-02's rows the emulator cannot time, and why (the reason named in the part)
    "PA temperature above T1: WARN": "WARN shows only in the status pushes, no hw.trace or rf.log event to time it",
    "PA temperature above T4: FAULT PA_OVERTEMP": "the temperature is filtered (P-SEN-4): T3 is crossed keyed first "
                                                  "(UNKEY), so the fault's own time is the reference model's",
    "current above 23 A: UNKEY": "the PA current has no law in tb's simulated set (P-SEN-6 lists the temperature only)",
    "sensor missing: FAULT SENSOR_IMPLAUSIBLE": "the raw form cannot say 'missing' (core.sensor_raw_args)",
    "RF while not keyed: FAULT RF_NOT_KEYED": "unkeyed there is no RF to stop: the fault entry's time shows only in "
                                             "pushes (T-A3-22 and T-A3-44 judge the fault itself)",
}


def reached_info(ctx, p, h, ev, name: str, t: int, label: str) -> None:
    """Information beside each timed row on the emulator (emu 0b86cc4f, 28 Dec: rows with no action): whether the word
    reached the image: RF on (rf.log rf 1) at the word's adc_raw entry (a while_keyed word applies only then), the
    drive in force, and what the image then reports (TX_STATE bits 0 and 2, LIMIT_STATUS, TLM_SWR x1000)."""
    from .emu_sensors import word_at
    from .t_a3_81 import LIMIT_STATUS
    from .t_atu import read
    from .t_b9 import TLM_SWR
    rf = [e for e in sorted(p.events(), key=lambda e: e["t_us"]) if e.get("kind") == "rf" and e["t_us"] <= t]
    on = rf[-1]["value"] == 1 if rf else None
    ts, ls, swr = tx_state(h), read(h, LIMIT_STATUS), read(h, TLM_SWR)
    ctx.check(f"information (not judged): {label}: the word reached the image?", True,
              f"{name} applied at {t} us; RF on then (rf.log rf): {on}; drive word in force {word_at(ev, t)}; TX_STATE "
              f"{ts if ts is None else hex(ts)} (bit 0 {None if ts is None else ts & 1}, bit 2 REDUCE "
              f"{None if ts is None else ts >> 2 & 1}), LIMIT_STATUS {ls if ls is None else hex(ls)} (bit "
              f"{SWR_LIMIT_BIT} SWR), TLM_SWR {swr} (0 at or under P_min {P_MIN_MW} mW)")


def emu_action(ctx, p, ev, t: int, kind: str, pred) -> tuple[int | None, str]:
    """(the action's time, how it was seen) on the emulator: UNKEY and a keyed fault entry by RF off (rf_off_of: rf.log
    rf 0, else the FPGA TX enable clear, else the TX_STATE push; never rf.log's key 0, the T and R return t_rf_off later:
    fw-m4, 28 Dec); REDUCE by the drive word lowered (hw.trace pa_dac channel 1; it moves no T and R)."""
    from .emu_sensors import lowered_after
    if kind == "reduce":
        lw = lowered_after(ev, t)
        return (lw[0] if lw else None), "the drive word lowered (hw.trace)"
    if kind in ("key", "fault"):
        from .t_b10_more import rf_off_of
        off, how = rf_off_of(ctx, p.events(), t, p.h)
        return off, f"RF off ({how})"
    return None, f"no emulator event for {kind}"


def t_a3_02_emu(ctx: Ctx):
    """T-A3-02 on the emulator (emu-keys; emu's q1-q3): each timed row of Table A3-2, idle and under load, from the
    injected word applied (its hw.trace adc_raw entry) to the action (rf.log key 0; REDUCE as the drive word lowered); the
    PA temperature rows from the filtered crossing, estimated from the read by the bench's PaFilter (P-SEN-4); the
    forward power held over L (REDUCE, then UNKEY 200 to 210 ms after it), the maximum TX time and the TX frequency as
    on the model. The rows it cannot time are parts naming why (EMU_ROW_PARTS; L lowered while keyed and the ATU time
    limit as well)."""
    from .emu_sensors import APPLIED, adc_at, raw_word, trace_events
    from .p2 import LIMIT_TX_TIME
    from .t_b10_more import emu_limit
    from .t_m3_faults import PaFilter, temp_settle
    from .t_m3_rfpath import F_OUT
    for f in ("sensor.set", "rf.log", "hw.trace", "hw.observe"):
        ctx.need(f)
    emu_limit(ctx, "sensor words raw through tb's simulated set (forward and reverse read only while RF is on); each "
                   "injection timed from its hw.trace adc_raw entry; REDUCE as the drive word lowered (its watts "
                   "the radio's); the PA temperature rows from the filtered crossing the bench estimates from that "
                   "moment (P-SEN-4, first order); each injection's moment is " + APPLIED)

    def keyed_run(load_amp, body):
        fresh(ctx)
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, duc=F14)
            # fw-m4 (28 Dec): TX_STATE bit 1 (WARN) set at a later case's key, the PA temperature still at or above T1
            # from an earlier case: back to normal and the filter waited out until WARN clears
            if (tx_state(h) or 0) >> 1 & 1:
                temp_settle(ctx, p.o, NORMAL["pa_temp_mc"], until=lambda: not (tx_state(h) or 0) >> 1 & 1)
            p.n0 = len(trace_events(ctx))  # this case's hw.trace from here (each fresh() power cycle restarts t_us)
            try:
                # emu (73a8d45a): the host's own feed starved the key (an underrun unkey about 150 ms in), so the
                # owner's I&Q comes from duc.feed in radio time; under load at half scale, else quiet
                with iq_feed(ctx, h, load_amp if load_amp is not None else 0.05):
                    return body(h, p)
            finally:
                p.o.set(ptt=False)
                p.o.idle(0.06)
                p.stop()
                h.stop()

    try:
        for loaded in (False, True):
            tag = "under load" if loaded else "idle"
            for label, keyed, prep, (name, value, wk), (kind, pred), max_ms in ROWS:
                if label in EMU_ROW_PARTS:
                    ctx.part(f"{label}, {tag}: on the emulator {EMU_ROW_PARTS[label]}")
                    ctx.no_pass = True
                    continue

                def body(h, p):
                    temp = name == "pa_temp_mc"
                    if temp:
                        temp_settle(ctx, p.o, 25_000)  # the filter settled at 25 degC before the step
                    for k, v in prep.items():
                        injected(ctx, k, v, True)
                    p.o.set(ptt=True)
                    p.o.idle(0.1)
                    if not ctx.eq(f"{label}, {tag}: keyed with RF before the injection", (tx_state(h) or 0) & 1, 1):
                        return
                    since = mark(ctx)
                    injected(ctx, name, value, wk)
                    wait = max_ms / 1000 + 0.1
                    due_s = 0.0
                    if temp:
                        due_s = PaFilter(ctx, 25_000).to(value, TEMP_LEVEL[label]) or 0.0
                        wait += due_s
                    from .t_m3_faults import wait_radio
                    wait_radio(p.o, wait)
                    ev = trace_events(ctx)[p.n0:]  # this case's entries only (emu 0b86cc4f: an earlier case's matched)
                    t = adc_at(ev, name, raw_word(ctx, name, value), since)
                    if t is None:
                        ctx.part(f"{label}, {tag}: the injected word's adc_raw entry not in hw.trace")
                        ctx.no_pass = True
                        sensors(ctx, **NORMAL)
                        return
                    due = t + round(due_s * 1e6)
                    at, how = emu_action(ctx, p, ev, due if temp else t, kind, pred)
                    chk = (f"{label}, {tag}: the action within {max_ms} ms of the "
                           + ("filtered crossing (estimated)" if temp else "injected word applied"))
                    d = (f"{(at - due) / 1000 if at is not None else None} ms ({how}; applied at {t} us, {APPLIED}"
                         + (f", crossing {due_s:.2f} s later by the bench's filter estimate" if temp else "") + ")")
                    reached_info(ctx, p, h, ev, name, t, f"{label}, {tag}")
                    if temp:
                        ctx.check(chk, at is not None and at - due <= max_ms * 1000, d)
                    else:  # gate 511 F1: the bound plus P-SEN-2's read period, a fail beyond it
                        bounded(ctx, name, chk, None if at is None else at - due, max_ms * 1000, d)
                    sensors(ctx, **NORMAL)
                keyed_run(0.5 if loaded else None, body)

            ctx.part(f"forward power above L by L lowered while keyed, {tag}: on the emulator the forward reading is the "
                     "bench's word, not a PA's: the held-over-L case below judges the loop")
            ctx.no_pass = True

            def fwd_held(h, p):
                p.o.hp = dict(p.o.hp, drive=255)
                p.o.set(ptt=True)
                p.o.idle(0.1)
                if not ctx.eq(f"forward power held over L, {tag}: keyed", (tx_state(h) or 0) & 1, 1):
                    return
                since = mark(ctx)
                injected(ctx, "fwd_power_mw", FWD_OVER_MW, True)
                p.o.idle(0.35)
                ev = trace_events(ctx)[p.n0:]
                t = adc_at(ev, "fwd_power_mw", raw_word(ctx, "fwd_power_mw", FWD_OVER_MW), since)
                red, _ = emu_action(ctx, p, ev, t if t is not None else since, "reduce", None)
                from .t_b10_more import rf_off_of
                off, _ = rf_off_of(ctx, p.events(), red or since, h)  # RF off, not key 0 (the T and R return)
                ctx.check(f"forward power held over L, {tag}: REDUCE (the drive word lowered) within 10 ms of the "
                          "word applied", None not in (t, red) and red - t <= 10_000,
                          f"applied {t}, lowered {red}" + (f": {(red - t) / 1000} ms" if None not in (t, red) else "")
                          + f"; {APPLIED}")
                d = None if None in (red, off) else off - red
                ctx.check(f"forward power held over L, {tag}: UNKEY 200 to 210 ms after the REDUCE started",
                          d is not None and 200_000 <= d <= 210_000, f"{d / 1000 if d is not None else None} ms")
                ts = tx_state(h)
                ctx.eq(f"forward power held over L, {tag}: unkeyed, REDUCE reported to the next request (TX_STATE "
                       "bits 0, 2)", None if ts is None else (ts & 1, ts >> 2 & 1), (0, 1))
                injected(ctx, "fwd_power_mw", 0, True)
            keyed_run(0.5 if loaded else None, fwd_held)

            def txtime(h, p):
                from .p2 import value, write_status
                ans = p.o.write([(LIMIT_TX_TIME, 1000)], 0.05)
                got_v = value(ans, LIMIT_TX_TIME)
                if got_v != 1000:  # fw-m4: refused LOOSER_LIMIT where an earlier row left C-3's maximum TX time stricter
                    ctx.part(f"maximum continuous TX time 1000 ms, {tag}: not judged, LIMIT_TX_TIME 1000 answered {got_v} "
                             f"(WRITE_STATUS {write_status(ans)}): the limit in force is not the case's (a persistent C-3 "
                             "maximum TX time from an earlier row)")
                    ctx.no_pass = True
                    return
                t_edge = mark(ctx)  # emu 0b86cc4f: from 0 the first key was Path.learn's (165 ms, its own unkey)
                p.o.set(ptt=True)
                p.o.idle(1.3)
                ev = p.events()
                # emu 0b86cc4f: the key of A3.1a after this case's edge (not chain A's T and R bit, rf.log key 1), and
                # RF off (rf_off_of), not key 0 (the T and R return, t_rf_off later: ~1030 ms)
                from .t_b10_more import key_of_a3_1a, rf_off_of
                k1, _ = key_of_a3_1a(ctx, ev, t_edge)
                k0, _ = rf_off_of(ctx, ev, k1, h) if k1 is not None else (None, "")
                ts = tx_state(h)
                ctx.check(f"maximum continuous TX time 1000 ms, {tag}: unkeyed 1000-1010 ms after the key",
                          None not in (k1, k0) and 1_000_000 <= k0 - k1 <= 1_010_000,
                          f"{(k0 - k1) / 1000 if None not in (k1, k0) else None} ms; TX_STATE "
                          f"{ts if ts is None else hex(ts)} (unkey reason {None if ts is None else ts >> 16 & 0xFF}, "
                          f"limit id {None if ts is None else ts >> 24})")
            keyed_run(0.5 if loaded else None, txtime)

            def txfreq(h, p):
                p.o.set(ptt=True)
                p.o.idle(0.1)
                t = mark(ctx)
                p.o.set(duc0_hz=F_OUT)
                p.o.idle(0.1)
                ev = p.events()
                off = first_after(ev, t, "rf", lambda v: v == 0)
                rel = min((x for x in (first_after(ev, t, k, lambda v: True) for k in RELAY_MOVES) if x is not None),
                          default=None)
                ctx.check(f"TX frequency out of every range while keyed, {tag}: RF off before any relay of the new "
                          "frequency", off is not None and (rel is None or rel >= off), f"rf off {off}, relay {rel}")
            keyed_run(0.5 if loaded else None, txfreq)

            ctx.part(f"ATU tune time, {tag}: on the emulator the time limit is the simulated set's P-ATU-1, not the "
                     "model's 11 s; not run here yet")
            ctx.no_pass = True
    finally:
        leave(ctx)


@test("T-A3-18", whole=True)
def t_a3_18(ctx: Ctx):
    """In a tune cycle the drive is at the tune power before RF starts; the cycle ends unkeyed in each end case
    (tuned, failed, abort, time limit, keyed timeout), and a PTT held at 1 through the cycle does not key after it
    (A3.9b); the tune power is set before RF and before the first ATU relay moves (rf.log)."""
    from .t_m3_atu import SRC_ATU
    for f in ("atu.sim", "pa.detector", "pa.observe", "rf.log"):
        ctx.need(f)
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, duc=F14, cls=CLASS_CW)
            o = p.o
            o.set(drive=255)
            try:
                def start(label, **sim):
                    wait_radio(o, 2.2)  # a start within 2 s of the last cycle's end is a no-op
                    ctx.fixture("atu.sim", **sim)
                    t = mark(ctx)
                    o.write([(ATU_TUNE, 1)])
                    o.idle(0.1)
                    ts = tx_state(h)
                    ctx.eq(f"{label}: the cycle keys (source ATU)", None if ts is None else (ts & 1, ts >> 8 & 0xF),
                           (1, SRC_ATU))
                    return t

                def ended(label, reason, limit=None):
                    ts = tx_state(h)
                    want = (0, reason) if limit is None else (0, reason, limit)
                    got = None if ts is None else (ts & 1, ts >> 16 & 0xFF) + ((ts >> 24,) if limit is not None else ())
                    ctx.eq(f"{label}: ends unkeyed, reason {reason}", got, want)

                # tuned, with the PTT set to 1 during the cycle and held after it
                t = start("tuned", result="tuned", after_ms=300)
                tune_order(ctx, "tuned", [e for e in p.events() if e["t_us"] >= t], TUNE_MW)
                got = observe(ctx)
                held(ctx, "tuned: the PEP from RF on held at the tune power (the drive set before RF)", got.get("pep_mw"),
                     TUNE_MW)
                o.set(ptt=True)
                o.idle(0.5)
                ended("tuned", 11)
                ev = p.events()
                end = first_after(ev, t, "key", lambda v: v == 0)
                ctx.eq("a PTT held at 1 through the cycle does not key after it",
                       first_after(ev, (end or t) + 1, "key", lambda v: v == 1), None)
                o.set(ptt=False)
                o.idle(0.1)
                start("failed", result="failed", after_ms=300)
                o.idle(0.5)
                ended("failed", 11)
                start("abort", result="none")
                o.write([(ATU_TUNE, 0)])
                o.idle(0.1)
                ended("abort (ATU_TUNE = 0)", 1)
                start("time limit (atu.sim tune_time_ms 1000)", result="none", tune_time_ms=1000)
                o.idle(1.2)
                ended("time limit", 4, 8)
                ctx.fixture("atu.sim", tune_time_ms=TUNE_LIMIT_S * 1000)
                start("keyed timeout", result="none")
                radio_wait(ctx, 0.7)  # no High Priority packet: the keyed timeout (500 ms)
                ended("keyed timeout", 2)
            finally:
                ctx.fixture("atu.sim", result="tuned", after_ms=300, tune_time_ms=TUNE_LIMIT_S * 1000)
                o.set(ptt=False)
                o.idle(0.06)
                p.stop()
                h.stop()
    finally:
        ctx.fixture("pa.detector", kind="mean")


class Flood:
    """UDP datagrams of 0xFF (no valid P2 or management packet) at the highest rate the bench can send, round-robin
    to every port the endpoint lists for the radio, from `threads` sockets bound in the second host's port range
    (not the owner's address). 1444 bytes, except on the C&C ports 1025-1027: there a full-length datagram from
    another host is a takeover (B5.7), not load, so they get 32-byte runts, shorter than any C&C packet. `mbps` is
    the rate reached."""

    def __init__(self, ctx, threads: int = 3):
        import socket
        radio = ctx.endpoint["radio"]
        self.dests = [(a.rsplit(":", 1)[0], int(a.rsplit(":", 1)[1]), 32 if p in CC_PORTS else 1444)
                      for p, a in radio.get("connect", {}).items()]
        host = ctx.endpoint["hosts"][-1]
        lo, hi = host["ports"]
        self.socks = []
        for i in range(threads):
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            s.bind((host["bind"], hi - i))
            self.socks.append(s)
        self.stop_ev, self.sent, self.t0, self.t1 = threading.Event(), [0] * threads, 0.0, 0.0
        self.threads = [threading.Thread(target=self.run, args=(i,), daemon=True) for i in range(threads)]

    def run(self, i):
        s, n = self.socks[i], 0
        data = {k: b"\xff" * k for k in (32, 1444)}
        while not self.stop_ev.is_set():
            for ip, port, size in self.dests:
                try:
                    s.sendto(data[size], (ip, port))
                    n += size
                except OSError:
                    pass
            self.sent[i] = n

    @property
    def mbps(self) -> float:
        return sum(self.sent) * 8 / max(1e-6, (self.t1 or time.monotonic()) - self.t0) / 1e6

    def __enter__(self):
        self.t0 = time.monotonic()
        for t in self.threads:
            t.start()
        return self

    def __exit__(self, *a):
        self.stop_ev.set()
        for t in self.threads:
            t.join(5)
        self.t1 = time.monotonic()
        for s in self.socks:
            s.close()
        return False


LINE_MBPS = 1000.0
CC_PORTS = ("1025", "1026", "1027")  # DDC-specific, DUC-specific, High Priority (B5.6 C&C; General is on 1024)


STANDBY_US = 1_100_000  # B5.6: in standby no later than 1100 ms after the owner's last C&C packet
EMU_STAMP_US = 1_000  # the emulator stamps standby at the image's console line, up to about 1 ms late (emu, 8 Dec)


def judge_standby(ctx, ages: list) -> None:
    """T-A3-13's standby check from rf.log standby values (the age of the owner's last C&C packet, in us). On the
    emulator the age is measured up to its console stamp, which may be 1 ms late, so the limit there is 1101 ms: never
    stricter than the spec. A value of null (no C&C datagram from the owner since the log's start) shows no age: a part,
    not a pass. No event at all fails, as before. The result and the age are also noted, so a whole-row skip (the key
    parts open) names the standby in its reason."""
    limit = STANDBY_US + (EMU_STAMP_US if ctx.kind == "emulator" else 0)
    if ages and ages[0] is None:
        ctx.part("the standby's age of the last C&C packet: the standby event has no age (null: no C&C packet from the "
                 "owner since rf.log's start)")
        return
    ok = bool(ages) and ages[0] <= limit
    ctx.check(f"the watchdog goes to standby by {limit / 1000:g} ms after the last C&C packet"
              + (" (1100 ms, plus the emulator's 1 ms stamp)" if limit != STANDBY_US else ""),
              ok, f"age {ages[0] / 1000 if ages else None} ms")
    # a whole row with parts skips and its reason names no passed check: the standby's result named here (openg7250)
    ctx.notes.append(f"the watchdog standby judged: {'pass' if ok else 'fail'}, age "
                     f"{ages[0] / 1000 if ages else None} ms (limit {limit / 1000:g} ms)")


def _ms(us) -> str:
    return "none" if us is None else f"{us / 1000:.1f}"


def keyed_timeout_from_keylog(ctx, stop_us: int, ev: list | None = None) -> None:
    """T-A3-13 on the emulator (openg7250's go, 27 Dec): the keyed timeout's age of the last packet from key.log, as
    T-A3-81 (a) times it: the last High Priority datagram taken into port 1027 (its arrival) up to RF off, and RF off
    from key.log's rf list, or its key off less t_rf_off on a guard-time build (rf_off_guard_us: the key off is RF gone
    there); by KEYED_TIMEOUT (500 ms) + 10 ms. Without an hp list (no key.log answer kept) a part, no pass."""
    from .t_a3_81 import first_off, keylog_last_taken, keylog_read
    from .t_reset_rf import rf_off_guard_us
    log = keylog_read(ctx)
    ctx.fixture("key.log", action="stop")
    if not log.get("hp"):
        ctx.part("the keyed timeout's age of the last packet: not judged, key.log answers not kept (no hp list)")
        ctx.no_pass = True
        return
    lt = keylog_last_taken(log, stop_us)
    # gate 451: the rf lists first (rf.log rf 0, then key.log rf), the key off less t_rf_off only where neither has one
    off = next((e["t_us"] for e in (ev or []) if e.get("kind") == "rf" and e.get("value") == 0 and e["t_us"] >= stop_us),
               None)
    how = "rf.log rf 0"
    if off is None and log.get("has_rf"):
        off, how = first_off(log["rf"], stop_us), "key.log rf"
    if off is None:
        k = first_off(log.get("key", []), stop_us)
        off, how = (None if k is None else k - rf_off_guard_us(ctx)), "key.log key off less t_rf_off"
    from .t_a3_81 import hp_refused
    taken = [e["t_us"] for e in log.get("hp", []) if e.get("t_us") is not None and not hp_refused(e)
             and (off is None or e["t_us"] <= off)]
    last = max(taken) if taken else None  # the last datagram taken up to this RF off
    age = None if off is None or last is None else off - last
    ctx.check("the keyed timeout unkeys by KEYED_TIMEOUT + 10 ms after the last High Priority packet taken into port "
              "1027 (key.log hp; under the flood)", age is not None and age <= 510_000,
              f"age {_ms(age)} ms (RF off from {how}); the bench's send-to-delivery lag {_ms(lt['lag_us'])} ms")


AGENT_TIMEOUT_S = 25  # T-A3-13: emu's agent_timeout_s per fixture call (1 to 25, under the bench's 30 s socket wait)


@test("T-A3-13", whole=True)
def t_a3_13(ctx: Ctx):
    """Under a received flood at line rate to every open port, the watchdog, the keyed timeout and limit actions keep
    their timing; the unkey may come earlier, never later (A3.10). From rf.log: the keyed timeout's and the standby's
    age of the last packet they judge (B10.5: by KEYED_TIMEOUT + 10 ms; B5.6: by 1100 ms), and the SWR UNKEY from
    the injected sample (Table A3-2: 10 ms). Where TX is locked (record tx bit 4 = 0, no measurement-build route: the
    emulator until M4) only the watchdog standby runs, in an unarmed session; the other two are parts there."""
    ctx.need("rf.log")
    if ctx.kind == "emulator":  # the flood slows the emulator (cd323efe-ek: 35 s wall per emulated s): the runner's
        # agent request timeout (10 s by default) raised for this row's fixture calls (emu/bench b915a855)
        ctx.__dict__["_agent_timeout_s"] = AGENT_TIMEOUT_S
        ctx.notes.append(f"T-A3-13: fixture calls with agent_timeout_s {AGENT_TIMEOUT_S} (the runner's agent request "
                         "timeout, raised for the flood's slow emulator)")
    from .t_emu_a3 import tx_path
    with Host(ctx.net) as h:  # on the emulator tb's simulated set written first (emu-keys: unlocked)
        locked = not tx_path(ctx, h)
    if locked and not ctx.__dict__.get("_flag_route"):
        return unarmed_standby(ctx)
    ctx.need("sensor.set")
    rates = []
    # the keyed timeout, then the watchdog standby (which also drops the arm)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ctx.eq("keyed before the flood", (tx_state(h) or 0) & 1, 1)
            hp_log = not rf_offers(ctx, "keyed_timeout") and "key.log" in ctx.endpoint.get("fixtures", [])
            if hp_log:  # the emulator: the keyed timeout from key.log's last datagram taken (T-A3-81 (a)'s way)
                ctx.fixture("key.log", action="start")
            t = mark(ctx)
            with Flood(ctx) as fl:
                radio_pause(1.4)  # no High Priority or other C&C packet: the watchdog's radio time (host-clock audit, 2 Dec) from the owner
            rates.append(fl.mbps)
            ev = wait_standby(ctx, t, p.events)
            kt = [e["value"] for e in ev if e["kind"] == "keyed_timeout" and e["t_us"] >= t]
            sb = standby_ages(ev, t)
            if rf_offers(ctx, "keyed_timeout"):
                ctx.check("the keyed timeout unkeys by KEYED_TIMEOUT + 10 ms after the last High Priority packet",
                          bool(kt) and kt[0] <= 510_000, f"age {kt[0] / 1000 if kt else None} ms")
            elif hp_log:
                keyed_timeout_from_keylog(ctx, t, ev)
            else:
                ctx.part("the keyed timeout's age of the last packet: this rf.log has no keyed_timeout event")
            if rf_offers(ctx, "standby"):
                judge_standby(ctx, sb)
            else:
                ctx.part("the standby's age of the last packet: this rf.log has no standby event")
        finally:
            p.stop()
            h.stop()
    # a limit action: SWR above S2 UNKEY within 10 ms of the injected sample
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            # the forward reading only once the radio reports keyed (fw-m3, 15 Dec, ek35: set during the key sequence,
            # before keyed, it was 'RF while not keyed', fault 10, and the arm dropped)
            if not wait_keyed(ctx, p.o, h):
                ctx.part("SWR above S2 under the flood: the radio did not report keyed (TX_STATE bit 0) before the "
                         "forward reading")
                return
            keyed_sensors(ctx, fwd_power_mw=10_000)
            from .emu_sensors import on_emulator
            emu = on_emulator(ctx)
            feed = None
            if emu and "duc.feed" in ctx.endpoint.get("fixtures", []):
                # emu (a313-73a8d45a): the key had no RF (drive 0, no I&Q), so the while_keyed word never read; the
                # drive is Path's EMU_DRIVE now, and the owner's I&Q comes from duc.feed in radio time, not the host's
                # feed the flood starves
                feed = DucFeed(ctx, h, 0.05)
                feed.__enter__()
            with Flood(ctx) as fl:
                p.o.idle(0.2)
                keyed = (tx_state(h) or 0) & 1
                before = mark(ctx) if emu else None
                t = injected(ctx, "rev_power_mw", 9_000, True)
                p.o.idle(0.1)
            rates.append(fl.mbps)
            ev = p.events()
            g = 0
            if emu:  # emu's sensor.set answers {} (t_us 0): the word's moment from its adc_raw entry, else the mark
                from .emu_sensors import adc_at, raw_word, trace_events
                t = adc_at(trace_events(ctx), "rev_power_mw", raw_word(ctx, "rev_power_mw", 9_000), before) or before
                from .t_b10_more import rf_off_of
                at, how_off = rf_off_of(ctx, ev, t, h)  # RF off, never rf.log's key 0 (the T and R return)
            else:
                from .t_reset_rf import rf_off_guard_us
                g = rf_off_guard_us(ctx)  # fw-m3, 15 Dec (ek35): key 0 is RF gone, t_rf_off after the UNKEY's RF off
                at = first_after(ev, t, "key", lambda v: v == 0)
                at = None if at is None else at - g
            # 'keyed at the injection' from rf.log's key events only (fw-m3, 14-15 Dec: a TX_STATE read lost to the
            # flood read keyed 0); on the emulator RF on (rf 1) where rf.log has rf events (spec 2ba134a1: chain A's T
            # and R bit is not the key)
            keyed = keyed_at(ev, t, "rf" if emu and any(e.get("kind") == "rf" for e in ev) else "key")
            if keyed is None:
                ctx.part("SWR above S2 under the flood: rf.log has no key event before the injected sample")
            elif keyed and emu:  # gate 511 F1: the 10 ms plus P-SEN-2's read period, a fail beyond it
                bounded(ctx, "rev_power_mw", "SWR above S2 under the flood: UNKEY within 10 ms of the injected sample",
                        None if at is None else at - t, 10_000,
                        f"{(at - t) / 1000 if at is not None else None} ms (RF off: {how_off}; the sample's moment: its "
                        "adc_raw entry, the word applied)")
            elif keyed:
                ctx.check("SWR above S2 under the flood: UNKEY within 10 ms of the injected sample ("
                          + (f"RF off: {how_off}; the sample's moment: its adc_raw entry, the word applied)" if emu else
                             "RF off: rf.log key 0" + (f" less t_rf_off {g / 1000:g} ms)" if g else ")")),
                          at is not None and at - t <= 10_000, f"{(at - t) / 1000 if at is not None else None} ms")
            else:  # the flood cost the owner's packets: the unkey came earlier (the safe direction, A3.10)
                ctx.notes.append("the flood unkeyed before the injection (owner's packets lost; the safe direction)")
                ctx.check("unkeyed before the injection, earlier, never later", at is None or at <= t, f"{at}")
        finally:
            if "feed" in locals() and feed is not None:
                feed.__exit__(None, None, None)
            sensors(ctx, **NORMAL)
            p.o.set(ptt=False)
            p.o.idle(0.06)
            p.stop()
            h.stop()
    flood_rates(ctx, rates)


KEYED_WAIT_S = 0.5  # radio s for TX_STATE bit 0 after a PTT edge (the key sequence: t_settle, the RF delay)


def wait_keyed(ctx, o, h, wait_s: float = KEYED_WAIT_S) -> bool:
    """TX_STATE bit 0 read until it is 1, up to wait_s of radio time (the owner's keepalives meanwhile)."""
    from .core import RadioClock
    clock = RadioClock(ctx)
    t0 = clock.now()
    for _ in range(50):
        if (tx_state(h) or 0) & 1:
            return True
        if clock.now() - t0 > wait_s:
            return False
        o.idle(0.02)
    return False


def keyed_at(ev: list, t: int, kind: str = "key") -> int | None:
    """Keyed at radio time t by rf.log: the value of the last `kind` event before t (1 keyed, 0 not), None where rf.log
    has none before t (kind rf on the emulator: RF on, spec 2ba134a1). Under the flood a TX_STATE read can be lost
    (None, read as unkeyed); rf.log is not."""
    keys = [e for e in sorted(ev, key=lambda e: e["t_us"]) if e.get("kind") == kind and e["t_us"] < t]
    return None if not keys else int(keys[-1]["value"] == 1)


def flood_rates(ctx, rates: list) -> None:
    reached = min(rates) if rates else 0.0
    ctx.notes.append(f"flood: {', '.join(f'{r:.0f}' for r in rates)} Mbit/s of 0xFF datagrams (1444 bytes; 32 on the C&C ports) to "
                     f"{len(Flood(ctx, 0).dests)} ports")
    if reached < 0.95 * LINE_MBPS:
        ctx.part(f"a flood at line rate: the bench reached {reached:.0f} Mbit/s, not {LINE_MBPS:.0f}")


def standby_ages(ev: list, t: int) -> list:
    """rf.log standby values from t on, in time order: the emulator adds a standby event at its console line's end,
    after later events (emu, 8 Dec)."""
    return [e["value"] for e in sorted(ev, key=lambda e: e["t_us"]) if e["kind"] == "standby" and e["t_us"] >= t]


STANDBY_WAIT_US = STANDBY_US + 500_000  # read rf.log until a standby after the mark, or 1.6 s of radio time from it


def wait_standby(ctx, t: int, read, poll: float = 0.1) -> list:
    """rf.log's events once a standby after mark t is in them, or once hw.observe's own t_us is STANDBY_WAIT_US past
    the mark (read once more then). Radio time from hw.observe directly, not a pause: under the flood the emulator runs
    slower than the wall clock, and a pause that counts wall time while hw.observe does not answer ends before the
    standby (count of 3f4508ed: standby at 15.438827 s, the bench's last hw.observe at 14.439 s, 'age None'). Gives
    up on the wall clock after WALL_CAP."""
    from .core import WALL_CAP
    w0 = time.monotonic()
    while True:
        ev = read()
        if standby_ages(ev, t):
            return ev
        now = (ctx.fixture("hw.observe") or {}).get("t_us")
        if now is not None and int(now) >= t + STANDBY_WAIT_US:
            return read()
        if time.monotonic() - w0 > WALL_CAP[0] * STANDBY_WAIT_US / 1e6 + WALL_CAP[1]:
            ctx.notes.append(f"rf.log standby: hw.observe at {now} after {time.monotonic() - w0:.0f} s wall, not "
                             f"{STANDBY_WAIT_US / 1e6:g} s of radio time past the mark {t}")
            return ev
        time.sleep(poll)


def standby_timing(ev: list, t: int, start_us) -> str:
    """For a standby not found after the mark: every standby event of rf.log with its time from the mark, and the
    start's t_us against the mark (whether the two share one clock)."""
    sb = [(e["t_us"] - t, e.get("value")) for e in sorted(ev, key=lambda e: e["t_us"]) if e["kind"] == "standby"]
    last = max((e["t_us"] for e in ev), default=None)
    return (f"rf.log start t_us {start_us}, mark {t}; standby events (t_us from the mark, age): {sb or 'none'}; "
            f"{len(ev)} events, the last at {None if last is None else last - t} us from the mark")


def unarmed_standby(ctx: Ctx) -> None:
    """T-A3-13 where TX is locked (openg7250, 8 Dec): an owner session with PA enable and no arm, the flood, no C&C
    packet from the owner for 1.4 s of radio time, then rf.log's standby judged (judge_standby: 1100 ms, 1101 ms on
    the emulator; a null age a part). The keyed timeout and the SWR UNKEY need a key: parts (M4)."""
    rates = []
    with Host(ctx.net) as h:
        start_us = (ctx.fixture("rf.log", action="start") or {}).get("t_us")
        try:
            h.start(pa=True)
            h.recv_alive(0.3)  # keepalives: the session must not end before the mark (count of 9b9011f: start to mark
            t = mark(ctx)      # stretched past 1 s by load, the standby came before it)
            h.keepalive()  # the last C&C packet, after the mark: the standby judged is this one's
            with Flood(ctx) as fl:
                radio_pause(1.4)  # no C&C from the owner: the watchdog's radio time
            rates.append(fl.mbps)
            ev = wait_standby(ctx, t, lambda: (ctx.fixture("rf.log", action="read") or {}).get("events") or [])
            if rf_offers(ctx, "standby") and not standby_ages(ev, t):
                ctx.notes.append(standby_timing(ev, t, start_us))
            if rf_offers(ctx, "standby"):
                judge_standby(ctx, standby_ages(ev, t))
            else:
                ctx.part("the standby's age of the last packet: this rf.log has no standby event")
        finally:
            ctx.fixture("rf.log", action="stop")
            h.stop()
    ctx.part("the keyed timeout under the flood (by KEYED_TIMEOUT + 10 ms): needs a key, TX locked here (M4)")
    ctx.part("SWR above S2 under the flood, UNKEY within 10 ms of the injected sample: needs a key, TX locked here (M4)")
    flood_rates(ctx, rates)


def iq(o: Owner, seconds: float, seq: int, period: float = 0.00125, amp: float = 0.01) -> int:
    """DUC I&Q from the owner for `seconds` (a packet every `period`, 1.25 ms is 192 ksps), with a High Priority
    keepalive every 20 ms; the next sequence number."""
    t0, n, last_hp = time.perf_counter(), 0, -1.0
    while True:
        now = time.perf_counter() - t0
        if now >= seconds:
            break
        if now - last_hp >= 0.02:
            o.h.send(PORT_HP, high_priority(run=True, **o.hp))
            last_hp = now
        if now >= n * period:
            o.h.send(PORT_DUCIQ, packet(seq, lambda k: amp, 240 * n))
            seq += 1
            n += 1
        else:
            time.sleep(0.0002)
    o.h.hp_kw = dict(o.hp)
    return seq


def fifo(ctx, **kw) -> dict:
    return ctx.fixture("duc.fifo", **kw) or {}


@test("T-A3-26")
def t_a3_26(ctx: Ctx):
    """After an unkey, a session end and a takeover the DUC FIFO is empty: the first I&Q sent at the next key is from
    packets received after it. A host streaming DUC I&Q for 10 s unkeyed and then keying: the FIFO never holds more
    than 4800 samples while unkeyed, and the first sample sent was received at most 25 ms before the key (B10.7).
    From the model-only fixture duc.fifo."""
    ctx.need("duc.fifo")
    ctx.need("time.scale")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(CLASS_SSB)
        try:
            fifo(ctx, action="reset")
            seq = iq(o, 10.0, 1)
            f = fifo(ctx)
            ctx.check("10 s of DUC I&Q unkeyed: the FIFO never held more than 4800 samples",
                      f.get("max_unkeyed", 1 << 30) <= 4800, f"max {f.get('max_unkeyed')}, now {f.get('fill')}")
            o.hp = dict(o.hp, ptt=True)
            seq = iq(o, 0.15, seq)
            f = fifo(ctx)
            ctx.check("then the key: the first sample sent was at most 25 ms old when the key came",
                      f.get("first_age_us") is not None and f["first_age_us"] <= 25_000,
                      f"{f.get('first_age_us')} us, sequence {f.get('first_seq')}")
            # an unkey: the stream paused 5 ms around it (well inside the 25 ms age rule), so only the emptying at
            # the unkey can keep the packets before it out of the next key
            s0 = seq - 1
            o.set(ptt=False)
            radio_wait(ctx, 0.005, every=0.001)
            ctx.eq("right after the unkey the FIFO is empty", fifo(ctx).get("fill"), 0)
            o.hp = dict(o.hp, ptt=False)
            # the re-key only once the return to receive has settled (t_rf_off + t_settle + a margin): an edge inside
            # it may be refused where a relay cannot be commanded again before it has settled (A3.9a item 3a); the
            # claim is the FIFO emptying at the unkey. I&Q streams all the while, so the first sample of the next key
            # is still well inside the 25 ms age rule
            from .t_m3_rfpath import t_rf_off_us, t_settle_us
            seq = iq(o, (t_rf_off_us(ctx) + t_settle_us(ctx)) / 1e6 + 0.01, seq)
            o.hp = dict(o.hp, ptt=True)
            seq = iq(o, 0.1, seq)
            f = fifo(ctx)
            ctx.check("the next key sends I&Q received after the unkey only", f.get("first_seq") is not None
                      and f["first_seq"] > s0, f"first sequence {f.get('first_seq')}, last before the unkey {s0}")
            o.set(ptt=False)
            o.idle(0.06)
            # a session end
            o.hp = dict(o.hp, ptt=False)
            seq = iq(o, 0.02, seq)
            ctx.check("unkeyed, before the session end: the FIFO holds I&Q", (fifo(ctx).get("fill") or 0) > 0,
                      f"{fifo(ctx).get('fill')}")
            h.stop(settle=0)
            ctx.eq("right after the session end the FIFO is empty", fifo(ctx).get("fill"), 0)
        finally:
            h.stop()
    # a takeover
    with Host(ctx.net) as h, Host(ctx.net) as b:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(CLASS_SSB)
        iq(o, 0.02, 1)
        ctx.check("unkeyed, before the takeover: the FIFO holds I&Q", (fifo(ctx).get("fill") or 0) > 0,
                  f"{fifo(ctx).get('fill')}")
        b.start()
        b.recv(0.02)
        ctx.eq("right after the takeover the FIFO is empty", fifo(ctx).get("fill"), 0)
        b.stop()
        h.stop()


@test("T-B11-06")
def t_b11_06(ctx: Ctx):
    """DUC I&Q arriving faster than 192 ksps loses whole packets only (B11.7): keyed, at twice the rate for 1 s, the
    FIFO discards whole packets, drops no samples, and every sample of every accepted packet is sent or still held.
    From the model-only fixture duc.fifo. On the emulator: t_b11_06_emu."""
    from .emu_sensors import on_emulator
    if on_emulator(ctx):
        return t_b11_06_emu(ctx)
    ctx.need("duc.fifo")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(CLASS_SSB)
        try:
            o.hp = dict(o.hp, ptt=True)
            h.send(PORT_HP, high_priority(run=True, **o.hp))
            o.idle(0.1)
            ctx.eq("keyed by PTT", (tx_state(h) or 0) & 1, 1)
            held0 = fifo(ctx, action="reset").get("fill", 0)  # quiet I&Q the host fed while keying (p2.QUIET_IQ)
            iq(o, 1.0, 1, period=0.000625)
            f = fifo(ctx)
            ctx.check("faster than 192 ksps: packets discarded", f.get("discarded", 0) > 0, f"{f}")
            ctx.eq("no samples dropped from inside the FIFO (no partial loss)", f.get("dropped"), 0)
            ctx.eq("every sample of every accepted packet sent or still held (whole packets only)",
                   f.get("accepted", 0) * 240 + held0, f.get("sent", 0) + f.get("fill", 0))
        finally:
            o.hp = dict(o.hp, ptt=False)
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()


FAST_KSPS = 384  # T-B11-06 on the emulator: duc.feed at twice 192 ksps
FAST_S = 1.0
LOST_SHARE_MIN = 0.3  # of the packets fed at twice the rate about half are excess; at least this share counted lost


def t_b11_06_emu(ctx: Ctx):
    """T-B11-06 on the emulator (emu-keys): keyed by PTT with the owner's DUC I&Q from duc.feed at FAST_KSPS for FAST_S
    of radio time. Judged: keyed throughout, no DUC0 underflow (status byte 30 bit 2), and the excess counted as lost
    packets (GET_STATS gap_1029 + drop_1029 + duc_fifo_drop, at least LOST_SHARE_MIN of the packets fed: whole
    datagrams by their nature). 'Whole packets only inside the FIFO' (no partial loss) is the model's duc.fifo: a part."""
    from .p2 import PORT_DDC
    from .t_0142 import stats_now
    from .t_b10_more import emu_limit
    from .t_m3_faults import wait_radio
    for f in ("duc.feed", "hw.observe"):
        ctx.need(f)
    emu_limit(ctx, f"the owner's DUC I&Q from duc.feed at {FAST_KSPS} ksps (placed by the emulator in radio time); the "
                   "losses from the GET_STATS counters; the FIFO's inside (partial loss) the reference model's duc.fifo")
    names = ("gap_1029", "drop_1029", "duc_fifo_drop")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX)
        o.setup(CLASS_SSB)
        try:
            s0 = stats_now(ctx) or {}
            st = []
            with DucFeed(ctx, h, 0.05, rate_ksps=FAST_KSPS) as feed:
                o.set(ptt=True)
                o.idle(0.1)
                ctx.eq("keyed by PTT", (tx_state(h) or 0) & 1, 1)
                wait_radio(o, FAST_S)
                st = [d[30] for p_, d, _ in h.recv(0.1) if p_ == PORT_DDC and len(d) > 30]  # keyed: every 2 ms
                ctx.eq(f"{FAST_KSPS} ksps for {FAST_S:g} s: still keyed", (tx_state(h) or 0) & 1, 1)
            s1 = stats_now(ctx) or {}
            fed = int(((feed.result or {}).get("count")) or 0)
            d = {k: (s1.get(k) or 0) - (s0.get(k) or 0) for k in names}
            lost = sum(d.values())
            ctx.check("no DUC0 underflow at the run's end, keyed (status byte 30 bit 2 clear in the status packets of "
                      "the last 0.1 s)", bool(st) and not any(b & 4 for b in st),
                      f"{len(st)} status packets, {sum(1 for b in st if b & 4)} with the bit")
            ctx.check(f"the excess counted as lost packets (at least {LOST_SHARE_MIN:.0%} of those fed)",
                      fed > 0 and lost >= LOST_SHARE_MIN * fed, f"{lost} lost of {fed} fed: {d}")
        finally:
            o.set(ptt=False)
            o.idle(0.06)
            h.stop()
    ctx.part("whole packets only inside the FIFO (no samples dropped from it, every accepted sample sent or held): the "
             "reference model's duc.fifo")
    ctx.no_pass = True


# ---------------- T-B8-18 ----------------
S1_X1000 = 2_000  # the model's simulated S1 (Table P-3 placeholder, P-PWR-2 pending); S2 is read as LIMIT_SWR in force
SWR_FWD_MW = 10_000  # forward power while keyed: above P_min, below every power limit


def rev_for(swr_x1000: int, fwd_mw: int = SWR_FWD_MW) -> int:
    """The reverse power that gives SWR swr_x1000 / 1000 at fwd_mw: |G| = (s - 1) / (s + 1), rev = fwd |G|^2."""
    s = swr_x1000 / 1000
    return round(fwd_mw * ((s - 1) / (s + 1)) ** 2)


def swr_steps(s2: int) -> list[tuple[int, int, str]]:
    """T-B8-18's writes and the SWR keyed after each: (LIMIT_SWR written, SWR x1000 keyed, the action expected).
    Between S1 and S2: S2 replaced (SWR above it unkeys), S1 left (SWR between S1 and it caps at P_swr). Below S1:
    both lowered (SWR above it unkeys; below it nothing)."""
    mid = (S1_X1000 + s2) // 2
    low = S1_X1000 * 3 // 4
    return [(mid, (mid + s2) // 2, "unkey"), (mid, (S1_X1000 + mid) // 2, "cap"),
            (low, (low + S1_X1000) // 2, "unkey"), (low, (1000 + low) // 2, "none")]


def keyed_swr(ctx, o: Owner, swr: int) -> tuple[int, float | None]:
    """Keyed by PTT with SWR swr while keyed; (TX_STATE bit 0 after 0.3 s, the cap in force); then unkeyed with the
    sensors normal."""
    keyed_sensors(ctx, fwd_power_mw=SWR_FWD_MW, rev_power_mw=rev_for(swr))
    o.set(ptt=True)
    o.idle(0.3)
    k = (tx_state(o.h) or 0) & 1
    cap = (observe(ctx) or {}).get("cap_mw")
    o.set(ptt=False)
    o.idle(0.1)
    keyed_sensors(ctx, fwd_power_mw=0, rev_power_mw=0)
    return k, cap


@test("T-B8-18", whole=True)
def t_b8_18(ctx: Ctx):
    """A3.9b item 1, Table B8-2 LIMIT_SWR: a write looser than the persistent S2 is rejected with LOOSER_LIMIT; one
    between S1 and S2 replaces S2 and leaves S1; one below S1 lowers both (judged keyed, SWR set by sensor.set while
    keyed: above the S2 in force unkeys, between S1 and S2 caps at P_swr, pa.observe cap_mw; the model's S1 2.0).
    Writes of 1 and 999 get BAD_VALUE and change nothing, 1000 is accepted; a SET_CONFIG with tag 9 below 100 gets 48
    (spec 7e4b018c).
    ATU_TUNE = 1 unarmed from a non-owner gets NOT_OWNER; unarmed from the owner with DUC0 outside the ranges gets
    NOT_ARMED, not NOT_KEYABLE."""
    from .p2 import LIMIT_SWR, value, write_status
    from .t_atu import read
    from .t_flash import build_without_s2t3
    for f in ("sensor.set", "pa.observe"):
        ctx.need(f)
    if build_without_s2t3(ctx):
        raise Skip("LIMIT_SWR: the build does not hold S2 (P-PWR-2; 0094): every write gets NOT_CALIBRATED (T-A3-03)")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            s2 = read(h, LIMIT_SWR)
            if not ctx.check("LIMIT_SWR: the persistent S2 in force at the session start", s2 and s2 > S1_X1000, f"{s2}"):
                return
            ans = o.write([(LIMIT_SWR, s2 + 1)])
            ctx.check(f"LIMIT_SWR {s2 + 1} (looser than S2 {s2}) rejected with LOOSER_LIMIT",
                      any(a == LIMIT_SWR and r == "LOOSER_LIMIT" for a, _, r in write_status(ans)), f"{write_status(ans)}")
            # spec 7e4b018c: 1 to 999 are no SWR (below 1.0): BAD_VALUE and nothing changes; 1000 (SWR 1.0) accepted
            for v in (1, 999):
                ans = o.write([(LIMIT_SWR, v)])
                ctx.check(f"LIMIT_SWR {v} (below SWR 1.0) rejected with BAD_VALUE",
                          any(a == LIMIT_SWR and r == "BAD_VALUE" for a, _, r in write_status(ans)), f"{write_status(ans)}")
                ctx.eq(f"LIMIT_SWR {v}: nothing changed (S2 {s2} in force)", read(h, LIMIT_SWR), s2)
            ans = o.write([(LIMIT_SWR, 1000)])
            ctx.eq("LIMIT_SWR 1000 (SWR 1.0) accepted (no WRITE_STATUS), the answer carries it",
                   ([w for w in write_status(ans) if w[0] == LIMIT_SWR], value(ans, LIMIT_SWR)), ([], 1000))
            o.write([(LIMIT_SWR, 0)])  # back to the persistent S2 for the steps below
            for limit, swr, want in swr_steps(s2):
                ans = o.write([(LIMIT_SWR, limit)])
                ctx.eq(f"LIMIT_SWR {limit} accepted (no WRITE_STATUS), the answer carries it",
                       ([w for w in write_status(ans) if w[0] == LIMIT_SWR], value(ans, LIMIT_SWR)), ([], limit))
                k, cap = keyed_swr(ctx, o, swr)
                what = {"unkey": "unkeys (above the S2 in force)", "cap": f"stays keyed, capped at P_swr (above S1 {S1_X1000})",
                        "none": "stays keyed, uncapped (below S1 and S2)"}[want]
                ctx.eq(f"after LIMIT_SWR {limit}: SWR {swr / 1000:.3f} {what}", (k, cap),
                       {"unkey": (0, cap), "cap": (1, P_SWR_MW), "none": (1, 0)}[want])
            o.write([(LIMIT_SWR, 0)])
            h.stop()
        tag9_below_100(ctx)
        # ATU_TUNE precedence (A3.9b item 1): NOT_OWNER before NOT_ARMED, NOT_ARMED before NOT_KEYABLE
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=OUTSIDE_HZ)
            o.setup(CLASS_SSB, arm=False)
            with Host(ctx.net) as other:
                ws = write_status(other.write([(ATU_TUNE, 1)], timeout=0.05, radio=True))
            ctx.check("ATU_TUNE = 1 unarmed and from a non-owner: NOT_OWNER", any(r == "NOT_OWNER" for _, _, r in ws), f"{ws}")
            ws = write_status(o.write([(ATU_TUNE, 1)]))
            ctx.check(f"ATU_TUNE = 1 unarmed from the owner, DUC0 {OUTSIDE_HZ} Hz outside the ranges: NOT_ARMED, not NOT_KEYABLE",
                      [r for a, _, r in ws if a == ATU_TUNE] == ["NOT_ARMED"], f"{ws}")
            h.stop()
    finally:
        leave(ctx)


def tag9_below_100(ctx: Ctx) -> None:
    """spec 7e4b018c (T-B8-18; Table M-3 tag 9, S2 x 100): a SET_CONFIG with tag 9 below 100 (no SWR, below 1.0) gets
    48 and changes nothing (GET_CONFIG tag 9 as before). Outside a P2 session (57 while one runs); needs the secret."""
    import struct
    from .mgmt import config_tlv, req_retransmit, tlv
    from .t_update import secret, updating
    try:
        s = secret(ctx)
    except Skip as e:
        ctx.part(f"SET_CONFIG tag 9 below 100 gets 48: no management secret ({e})")
        return
    with updating(ctx, s, restart_at_end=False) as u:
        tag9 = lambda: tlv((req_retransmit(u.c, "GET_CONFIG") or {"payload": b""})["payload"]).get(9)
        before = tag9()
        for x in (1, 99):
            r = u.req("SET_CONFIG", config_tlv((9, struct.pack(">H", x))))
            ctx.eq(f"SET_CONFIG tag 9 = {x} (S2 {x / 100:g}, below 1.0): 48", r["status"] if r else None, 48)
        ctx.eq("and nothing changed (GET_CONFIG tag 9 as before)", tag9(), before)


OUTSIDE_HZ = 12_000_000  # in no TX range of any region (B10.3)
