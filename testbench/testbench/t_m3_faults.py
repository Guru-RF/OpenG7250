"""M3 safety tests of the fault state (A3.5) that the catalogue puts on the radio: T-A3-04, T-A3-05, T-A3-14,
T-A3-23, T-A3-24. Faults are caused through sensor.set (format section 4), with values beyond any threshold of
Table A3-2 (the bench does not know the thresholds, pending P-PWR-2): a PA at 150 degC (above T4), a reflected power
near the forward power (SWR far above S2), a sensor set to null (missing). Each test starts with a power cycle, since
the escalation of A3.5 counts entries since power-on. The 10 s hold-off is radio time. Checked first on the reference
model with TX unlocked (its simulated values, placeholders).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

from .core import Ctx, RadioClock, test
from .item4 import item4_after
from .p2 import Host, wait_reachable, write_status
from .t_atu import read, tx_state
from .t_m3_atu import CLASS_SSB, Owner
from .t_emu_a3 import EMU_KEYS, LOCKED

SAFETY_STATE, FAULT_CODE, FAULT_FLAGS, FAULT_CLASS, TRIP_COUNT, FAULT_CLEAR = (0x0210, 0x0211, 0x0212, 0x0213, 0x0214,
                                                                             0x0215)
TX_ARM_STATE = 0x0202
SWR_REPEATED, PA_OVERTEMP, SENSOR_IMPLAUSIBLE = 2, 3, 9  # Table B8-3
HOT_MC, NORMAL_MC = 150_000, 25_000
HOLD_OFF_S = 10.0  # A3.5 "Clearing"
NORMAL = dict(pa_temp_mc=NORMAL_MC, supply_mv=13_800, fwd_power_mw=0, rev_power_mw=0, current_ma=0)


def on_emulator(ctx) -> bool:
    """The emulator (not the model): sensors by raw words through tb's simulated set, the PA temperature filtered by the
    image (P-SEN-4's time constant)."""
    from .core import is_model
    return getattr(ctx, "kind", None) == "emulator" and not is_model(ctx.endpoint)


SETTLE_TAUS = 5  # a step held this many time constants: the filtered value within 0.7 % of the step
SENSOR_SETTLE_EMU_S = 0.15  # an unfiltered sensor (supply) on the emulator: a few conversions after the raw word


def temp_settle(ctx, o, mc: int, until=None) -> float | None:
    """The PA temperature set to mc. On the model at once (o.idle 50 ms, as before). On the emulator the image filters
    it (P-SEN-4): held, with keepalives, until `until()` holds or SETTLE_TAUS time constants of radio time have passed
    (no until: the whole time); returns the radio seconds waited (None on the model)."""
    sensors(ctx, pa_temp_mc=mc)
    if not on_emulator(ctx):
        o.idle(0.05)
        return None
    bound, waited, step = SETTLE_TAUS * filter_tau_s(ctx), 0.0, 0.2
    while waited < bound:
        o.idle(step)
        waited += step
        if until is not None and until():
            break
    return waited


def sensor_settle(ctx, o) -> None:
    """After an unfiltered sensor's change (supply): 50 ms on the model, SENSOR_SETTLE_EMU_S on the emulator."""
    o.idle(SENSOR_SETTLE_EMU_S if on_emulator(ctx) else 0.05)


def sensors(ctx, **kv):
    for k, v in kv.items():
        ctx.fixture("sensor.set", name=k, value=v)


def fresh(ctx):
    """Normal sensors and a power cycle: no fault, the counters since power-on at 0."""
    ctx.need("sensor.set")
    ctx.need("power.cycle")
    sensors(ctx, **NORMAL)
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle at the start of the fault test", 40)


def leave(ctx):
    """Normal sensors and a power cycle at the test end: no fault, no inhibit and no escalation count carried into
    the next test (a class-1 fault left flagged refuses every later arm with IN_FAULT)."""
    sensors(ctx, **NORMAL)
    ctx.fixture("power.cycle")
    wait_reachable(ctx, "a power cycle at the end of the fault test", 40)


def state(h: Host) -> dict:
    return {k: read(h, a) for k, a in (("safety", SAFETY_STATE), ("code", FAULT_CODE), ("flags", FAULT_FLAGS),
                                       ("class", FAULT_CLASS))}


def clear(o: Owner, code=None):
    """FAULT_CLEAR with the current code (or `code`); the write reject reason names, [] where accepted."""
    c = read(o.h, FAULT_CODE) if code is None else code
    return [r for _, _, r in write_status(o.write([(FAULT_CLEAR, c or 0)], 0.1))]


def wait_radio(o: Owner, s: float):
    """s of radio time with the owner's keepalives (the hold-off counts in radio time)."""
    clock = RadioClock(o.ctx)
    t0 = clock.now()
    while clock.now() - t0 < s:
        o.idle(0.1)


FILTER_MARGIN_S = 1.0  # radio s past the computed crossing of the filtered PA temperature


def filter_tau_s(ctx) -> float:
    """The time constant the radio filters the PA temperature with before T1-T4 act (Table A3-2, A3.4a; P-SEN-4): on
    the emulator the stored set's, tb's simulated set (5 s; tx_path writes it); 0 on the reference model, which takes
    the raw value as the filtered one (refmodel safety.rs: the filter is not modelled)."""
    if getattr(ctx, "kind", None) != "emulator":
        return 0.0
    from .encodings import simulated
    return int.from_bytes(simulated("P-SEN-4")[:4], "big") / 1000


class PaFilter:
    """The bench's estimate of the filtered PA temperature (m degC), first order with filter_tau_s (fw-m3, 14 Dec, ek32:
    from 25 degC T3 is crossed after about 15.8 s, the bench read after 0.05-0.3 s). to(target, level): the radio s
    from now until the filtered value, heading for target, reaches level (0 where the filter is off or it is there
    already; None where it never does); move(target, s): the estimate after s of radio time."""

    def __init__(self, ctx, v0: int):
        self.tau, self.v = filter_tau_s(ctx), float(v0)

    def to(self, target: int, level: int) -> float | None:
        import math
        if self.tau <= 0 or (target - self.v) * (level - self.v) <= 0:
            return 0.0
        frac = (level - self.v) / (target - self.v)
        return None if frac >= 1 else -self.tau * math.log(1 - frac)

    def move(self, target: int, s: float):
        import math
        self.v = target if self.tau <= 0 else target + (self.v - target) * math.exp(-s / self.tau)

    def wait(self, o, target: int, level: int, short_s: float = 0.05) -> float:
        """Wait (radio time, keepalives) until the filtered value has crossed level on its way to target, with
        FILTER_MARGIN_S; short_s where the filter is off. The seconds waited."""
        s = self.to(target, level)
        s = short_s if not s else s + FILTER_MARGIN_S
        wait_radio(o, s) if self.tau > 0 else o.idle(s)
        self.move(target, s)
        return s


COOL_EMU_S = 1.5  # T-A3-23 on the emulator: from the fault entry (the filtered value at T4) cooled below T4 less the
# hysteresis (5 degC) in about 0.5 s at a 5 s time constant toward 25 degC; read well inside the 10 s hold-off


def cool(ctx, o) -> None:
    """The PA temperature back at normal with the condition gone: at once on the model (50 ms, as before); on the
    emulator held SETTLE_TAUS time constants (the filter falls from above T4)."""
    if on_emulator(ctx):
        temp_settle(ctx, o, NORMAL_MC)
        return
    sensors(ctx, pa_temp_mc=NORMAL_MC)
    o.idle(0.05)


def missing_sensor_fault(ctx, label: str) -> bool:
    """A class 2 cause, SENSOR_IMPLAUSIBLE: the PA temperature, the sensor tb's simulated P-SEN-2 lists, missing for
    longer than its detection time (600 s): sensor.set null, then time.advance past it. Since 282ebbfa a sensor P-SEN-2
    does not list (the supply, the PA current) is not judged, so it can no longer be the cause. The owner session ends
    by its watchdog across the advance: the caller opens a new one. False, with a part, where time.advance is not
    offered."""
    from .t_proposed import sen2_detect_s
    detect_s = sen2_detect_s(2, 0)
    if on_emulator(ctx):
        ctx.part(f"{label}: the PA temperature missing (no word read past its P-SEN-2 detection time, {detect_s:g} s): "
                 "on the emulator the raw form cannot say 'missing' (core.sensor_raw_args) and no fixture stops a "
                 "channel's words")
        ctx.no_pass = True
        return False
    if "time.advance" not in ctx.endpoint.get("fixtures", []):
        ctx.part(f"{label}: the PA temperature missing past its P-SEN-2 detection time ({detect_s:g} s; 0137, 282ebbfa) "
                 "needs time.advance")
        ctx.no_pass = True
        return False
    sensors(ctx, pa_temp_mc=None)
    ctx.fixture("time.advance", s=detect_s + 1)
    return True


HOT_EMU_MC = 90_000  # T4 + 10 degC: on the emulator HOT_MC's raw word (4000) is P-SEN-2's upper edge, a plausibility case


def hot(ctx, o: Owner):
    """The PA temperature above T4 (FAULT, PA_OVERTEMP). On the emulator T4 + 10 degC, held until FAULT_CODE reads
    PA_OVERTEMP (armed or not) or SETTLE_TAUS time constants (the filter, P-SEN-4)."""
    if on_emulator(ctx):
        temp_settle(ctx, o, HOT_EMU_MC, until=lambda: read(o.h, FAULT_CODE) == PA_OVERTEMP)
        return
    sensors(ctx, pa_temp_mc=HOT_MC)
    o.idle(0.05)


def swr_repeated(ctx, o: Owner, label: str) -> bool:
    """Three SWR UNKEY trips within 10 s (A3.5 entry): key, then a reflected power near the forward power, both read
    only while keyed (sensor.set while_keyed), so the unkey ends the RF at once and is no RF while not keyed."""
    from .p2 import ARM_MAGIC, TX_ARM, need_token, value
    for i in range(3):
        if (read(o.h, TX_ARM_STATE) or 0) & 0xF != 1:
            tok = need_token(ctx, o.h)
            value(o.write([(TX_ARM, tok ^ ARM_MAGIC)], 0.3), TX_ARM_STATE)
        o.set(ptt=False)
        sensors(ctx, fwd_power_mw=0, rev_power_mw=0)  # the last trip's powers would trip the next key at once
        o.idle(0.06)  # RF gone after the unkey (A3.9a item 1)
        o.set(ptt=True)
        o.idle(0.05)
        k = tx_state(o.h)
        if not ctx.check(f"{label}: trip {i + 1}: keyed before the SWR rises", k is not None and k & 1, f"{k}"):
            return False
        for name, v in (("fwd_power_mw", 10_000), ("rev_power_mw", 9_000)):  # the PA's output follows the key
            ctx.fixture("sensor.set", name=name, value=v, while_keyed=True)
        o.idle(0.05)
        ts = tx_state(o.h)
        o.set(ptt=False)
        if not ctx.check(f"{label}: trip {i + 1} unkeyed (SWR far above S2)", ts is not None and ts & 1 == 0, f"{ts}"):
            return False
    return True


def owner(ctx, h: Host, arm: bool = True) -> Owner:
    o = Owner(ctx, h)
    if on_emulator(ctx):  # emu (73a8d45a, group B): drive 0 gives no RF on, so no while_keyed reading applies
        from .t_m3_rfpath import EMU_DRIVE
        o.hp = dict(o.hp, drive=EMU_DRIVE)
    o.setup(CLASS_SSB, arm=arm)
    return o


@test("T-A3-04", own_boot=True)
def t_a3_04(ctx: Ctx):
    """A class 1 fault clears only with the current code and only when the condition is gone; a clear does not
    re-arm."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the PA temperature as a raw word through tb's simulated set, filtered by the image (P-SEN-4): above T4 at T4 + 10 degC held until FAULT_CODE reads PA_OVERTEMP, cooled held 5 time constants; a missing sensor (class 2) not producible here (a part)")
    fresh(ctx)
    with Host(ctx.net) as h:
        try:
            o = owner(ctx, h)
            hot(ctx, o)
            st = state(h)
            ctx.eq("PA above T4: fault PA_OVERTEMP, class 1", (st["safety"], st["code"], st["class"]), (1, PA_OVERTEMP, 1))
            arm = read(h, TX_ARM_STATE)
            ctx.eq("the arm dropped with reason 6 FAULT", None if arm is None else (arm & 0xF, arm >> 16 & 0xFF), (0, 6))
            wait_radio(o, HOLD_OFF_S + 0.5)
            ctx.eq("past the hold-off, still hot: FAULT_CLEAR NOT_CLEARABLE (condition not gone)", clear(o),
                   ["NOT_CLEARABLE"])
            cool(ctx, o)
            ctx.eq("cooled, another code: BAD_VALUE, nothing cleared", (clear(o, PA_OVERTEMP + 1), read(h, SAFETY_STATE)),
                   (["BAD_VALUE"], 1))
            ctx.eq("cooled, the current code: accepted", clear(o), [])
            st = state(h)
            ctx.eq("cleared: SAFETY_STATE 0, FAULT_FLAGS 0, FAULT_CODE 0", (st["safety"], st["flags"], st["code"]),
                   (0, 0, 0))
            arm = read(h, TX_ARM_STATE)
            ctx.eq("a clear does not re-arm (disarmed)", None if arm is None else arm & 0xF, 0)
        finally:
            h.stop()
            leave(ctx)


@test("T-A3-23", own_boot=True)
def t_a3_23(ctx: Ctx):
    """FAULT_CLEAR less than 10 s after the latest fault entry: NOT_CLEARABLE even with the condition gone; after 10 s
    it clears."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the PA temperature as a raw word through tb's simulated set, filtered by the image (P-SEN-4): above T4 at T4 + 10 degC held until FAULT_CODE reads PA_OVERTEMP, cooled held 5 time constants; a missing sensor (class 2) not producible here (a part)")
    fresh(ctx)
    with Host(ctx.net) as h:
        try:
            o = owner(ctx, h, arm=False)
            hot(ctx, o)
            ctx.eq("fault PA_OVERTEMP", read(h, FAULT_CODE), PA_OVERTEMP)
            sensors(ctx, pa_temp_mc=NORMAL_MC)
            if on_emulator(ctx):  # the filter falls below T4 less the hysteresis, well inside the 10 s
                wait_radio(o, COOL_EMU_S)
            else:
                o.idle(0.1)
            ctx.eq("condition gone, within 10 s of the entry: NOT_CLEARABLE", clear(o), ["NOT_CLEARABLE"])
            ctx.eq("nothing cleared", read(h, SAFETY_STATE), 1)
            wait_radio(o, HOLD_OFF_S)
            ctx.eq("after 10 s: accepted, SAFETY_STATE 0", (clear(o), read(h, SAFETY_STATE)), ([], 0))
        finally:
            h.stop()
            leave(ctx)


@test("T-A3-05", own_boot=True)
def t_a3_05(ctx: Ctx):
    """A class 2 fault clears only by a reset and is detected again at start-up if the cause persists."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the PA temperature as a raw word through tb's simulated set, filtered by the image (P-SEN-4): above T4 at T4 + 10 degC held until FAULT_CODE reads PA_OVERTEMP, cooled held 5 time constants; a missing sensor (class 2) not producible here (a part)")
    fresh(ctx)
    try:
        if not missing_sensor_fault(ctx, "the class 2 cause"):
            return
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            o.idle(0.05)
            st = state(h)
            ctx.eq("a missing sensor: SENSOR_IMPLAUSIBLE, class 2", (st["code"], st["class"]), (SENSOR_IMPLAUSIBLE, 2))
            wait_radio(o, HOLD_OFF_S + 0.5)
            ctx.eq("past the hold-off: FAULT_CLEAR NOT_CLEARABLE (class 2)", clear(o), ["NOT_CLEARABLE"])
            h.stop()
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a power cycle with the sensor still missing", 40)
        if not missing_sensor_fault(ctx, "after the reset"):  # missing counts from the first read after the start
            return
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            o.idle(0.1)
            ctx.eq("after the reset, the cause persisting: detected again (SAFETY_STATE 1, SENSOR_IMPLAUSIBLE)",
                   (read(h, SAFETY_STATE), read(h, FAULT_CODE)), (1, SENSOR_IMPLAUSIBLE))
            h.stop()
        sensors(ctx, pa_temp_mc=NORMAL_MC)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a power cycle with the sensor back", 40)
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            o.idle(0.1)
            ctx.eq("after a reset with the cause gone: no fault", read(h, SAFETY_STATE), 0)
            h.stop()
    finally:
        leave(ctx)


@test("T-A3-14", own_boot=True, iq="quiet")  # the second SWR trip needs RF commanded
def t_a3_14(ctx: Ctx):
    """A class 1 and a class 2 code flagged: FAULT_CLASS 2, FAULT_CLEAR NOT_CLEARABLE, nothing cleared; only class 1
    codes whose conditions are gone: all flags clear."""
    from .t_b10_more import emu_limit
    emu_limit(ctx, "the PA temperature as a raw word through tb's simulated set, filtered by the image (P-SEN-4): above T4 at T4 + 10 degC held until FAULT_CODE reads PA_OVERTEMP, cooled held 5 time constants; a missing sensor (class 2) not producible here (a part)")
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            hot(ctx, o)
            h.stop()
        if not missing_sensor_fault(ctx, "the class 2 code"):  # a second cause, class 2
            return
        sensors(ctx, pa_temp_mc=NORMAL_MC)
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            o.idle(0.05)
            st = state(h)
            want_flags = 1 << PA_OVERTEMP | 1 << SENSOR_IMPLAUSIBLE
            ctx.eq("PA_OVERTEMP (class 1) and SENSOR_IMPLAUSIBLE (class 2) flagged: FAULT_CLASS 2",
                   (st["flags"], st["class"]), (want_flags, 2))
            wait_radio(o, HOLD_OFF_S + 0.5)
            ctx.eq("FAULT_CLEAR: NOT_CLEARABLE", clear(o), ["NOT_CLEARABLE"])
            ctx.eq("nothing cleared (FAULT_FLAGS as before)", read(h, FAULT_FLAGS), want_flags)
            h.stop()
        sensors(ctx, **NORMAL)
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a power cycle between the two cases", 40)
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            if not swr_repeated(ctx, o, "SWR_REPEATED"):
                return
            hot(ctx, o)
            sensors(ctx, pa_temp_mc=NORMAL_MC)
            o.idle(0.05)
            st = state(h)
            ctx.eq("SWR_REPEATED and PA_OVERTEMP flagged, both class 1", (st["flags"], st["class"]),
                   (1 << SWR_REPEATED | 1 << PA_OVERTEMP, 1))
            wait_radio(o, HOLD_OFF_S + 0.5)
            ctx.eq("unkeyed and cooled, past the hold-off: FAULT_CLEAR accepted", clear(o), [])
            ctx.eq("all flags clear", (read(h, FAULT_FLAGS), read(h, SAFETY_STATE)), (0, 0))
            h.stop()
    finally:
        leave(ctx)


@test("T-A3-24", own_boot=True, iq="quiet")  # as T-A3-14
def t_a3_24(ctx: Ctx):
    """The third SWR_REPEATED entry since power-on: FAULT_CLASS 2, not clearable; after RESTART the counters are kept
    and a further entry is class 2 again; after a power cycle the count starts at 0."""
    from .mgmt import Mgmt, stats
    from .t_stored import restart_cmd
    from .t_update import secret
    fresh(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, "forward and reverse as raw words read only while RF is on (sensor.set while_keyed, tb's simulated "
                   "set), so each SWR trip ends the RF at its unkey; the hold-off waited in radio time")
    s = secret(ctx)
    try:
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            for n in (1, 2, 3):
                if not swr_repeated(ctx, o, f"entry {n}"):
                    return
                ctx.eq(f"entry {n} of SWR_REPEATED: FAULT_CLASS {1 if n < 3 else 2}", read(h, FAULT_CLASS),
                       1 if n < 3 else 2)
                wait_radio(o, HOLD_OFF_S + 0.5)
                ctx.eq(f"entry {n}: FAULT_CLEAR " + ("accepted" if n < 3 else "NOT_CLEARABLE (escalated)"), clear(o),
                       [] if n < 3 else ["NOT_CLEARABLE"])
            h.stop()
        with Mgmt(ctx.net) as c:
            before = (stats(c) or {}).get("fault_2")
        ctx.eq("GET_STATS fault_2 = 3", before, 3)
        if not restart_cmd(ctx, s):
            return
        wait_reachable(ctx, "RESTART", 40)
        with Mgmt(ctx.net) as c:
            ctx.eq("after RESTART the counter is kept (fault_2 = 3)", (stats(c) or {}).get("fault_2"), 3)
        with Host(ctx.net) as h:
            o = owner(ctx, h, arm=False)
            ctx.eq("after RESTART the class 2 fault is gone (A3.5: not stored across a reset): SAFETY_STATE 0",
                   read(h, SAFETY_STATE), 0)
            h.stop()
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            if swr_repeated(ctx, o, "after RESTART"):
                ctx.eq("a further entry after RESTART: FAULT_CLASS 2", read(h, FAULT_CLASS), 2)
            h.stop()
        ctx.fixture("power.cycle")
        wait_reachable(ctx, "a power cycle", 40)
        with Host(ctx.net) as h:
            o = owner(ctx, h)
            if swr_repeated(ctx, o, "after a power cycle"):
                ctx.eq("after a power cycle the count starts at 0: FAULT_CLASS 1", read(h, FAULT_CLASS), 1)
            h.stop()
    finally:
        leave(ctx)


@test("T-A3-31", own_boot=True)
def t_a3_31(ctx: Ctx):
    """A limit trip with action FAULT (PA temperature above T4) drops the arm with drop reason 6 FAULT and FAULT_CODE
    PA_OVERTEMP, never with 0x40 + limit id (Table A3-1)."""
    fresh(ctx)
    from .t_b10_more import emu_limit
    emu_limit(ctx, f"the PA temperature as a raw word through tb's simulated set at T4 + 10 degC (not {HOT_MC // 1000} "
                   "degC: that word is P-SEN-2's upper edge), the image's filter (P-SEN-4) waited out in radio time")
    with Host(ctx.net) as h:
        try:
            o = owner(ctx, h)
            o.set(ptt=True)
            o.idle(0.05)
            ctx.eq("armed and keyed before", (tx_state(h) or 0) & 1, 1)
            hot(ctx, o)
            arm = read(h, TX_ARM_STATE)
            reason = None if arm is None else arm >> 16 & 0xFF
            ctx.eq("disarmed with drop reason 6 FAULT", None if arm is None else (arm & 0xF, reason), (0, 6))
            ctx.check("never 0x40 + limit id (0x43 for LIMIT_PA_TEMP)", reason is not None and reason < 0x40, f"{reason}")
            ctx.eq("FAULT_CODE PA_OVERTEMP", read(h, FAULT_CODE), PA_OVERTEMP)
            o.set(ptt=False)
        finally:
            h.stop()
            leave(ctx)


INTERNAL_ERROR = 19  # Table B8-3 code 19, class 2
UNKEY_FAULT, DROP_FAULT = 5, 6  # TX_STATE unkey reason [23:16] 5 fault; TX_ARM_STATE drop reason [23:16] 6 FAULT
DAC_KEY_DRIVE, DAC_CHANGE_DRIVE = 255, 128  # T-A3-79 (spec 258129ae): keyed at drive level 255, then 128 while keyed
# dac_fail_case's outcomes: the drive write failed (judged); keyed (TX_STATE bit 0) with no drive DAC write; neither
DAC_FIRED, DAC_KEYED_NO_WRITE, DAC_NOT_JUDGED = "fired", "keyed, no drive write", "not judged"


def lower_drive(in_force: int | None) -> int | None:
    """T-A3-79's drive change (spec 258129ae): drive level 128 where it lies below the drive in force after the cap of
    A3.4 rule 4 under the simulated values, else a level below that (half of it); None where no level is below."""
    if in_force is None or in_force < 1:
        return None
    return DAC_CHANGE_DRIVE if DAC_CHANGE_DRIVE < in_force else in_force // 2


def drive_in_force(limit_mw: int | None, host_drive: int = DAC_KEY_DRIVE) -> int | None:
    """The drive in force after the key's cap (A3.4 rule 4): the lower of the host's drive level and the drive tb's
    simulated P-PWR-1 maps the limit in force to (t_emu_a3.capped_drive); None where the limit is not known."""
    from .t_emu_a3 import capped_drive
    return None if limit_mw is None else min(host_drive, capped_drive(limit_mw))


def dac_fail_case(ctx: Ctx, s: bytes, when: str, label: str, key_case: str = DAC_FIRED) -> str:
    """One run of T-A3-79: an armed owner keyed by PTT at drive level 255; the drive DAC write failing (pa_dac.fail)
    at the key or at a drive change while keyed (spec 258129ae: a High Priority packet with a lower drive level, 128
    below the capped drive in force, B10.8; a lower LIMIT_FWD_POWER caps only at the next key, 0085); then the fault
    state and what follows it. Returns DAC_FIRED where the drive write failed (the case judged), DAC_KEYED_NO_WRITE
    where the radio keyed (TX_STATE bit 0) with no drive DAC write, else DAC_NOT_JUDGED. key_case: the key case's
    outcome; only where that key reached keyed with no drive write (gate 326 N1: a key that never came is no evidence)
    does the build write no drive DAC (it acts by scaling the samples alone, 0086), and the drive change's case is
    then recorded not applicable (a note), not a part."""
    from .mgmt import Mgmt, read_log
    from .p2 import ARM_MAGIC, PORT_DDC, PORT_REG, TX_ARM, TX_STATE, need_token, parse_regs, value
    from .t_atu import F_TX
    from .t_emu_a3 import RX_TR, tr_levels
    from .t_atu import read_limit
    from .t_m3_power import LIMIT_FWD_POWER
    from .t_mgmt import last_seq
    from .t_proposed import bias_now
    from .t_update import updating
    with Mgmt(ctx.net) as c:
        n0 = last_seq(c)
    rflog = "rf.log" in ctx.endpoint.get("fixtures", [])
    if rflog:
        ctx.fixture("rf.log", action="start")

    def stop_rf():
        if rflog:
            ctx.fixture("rf.log", action="stop")
    with Host(ctx.net) as h:
        o = Owner(ctx, h)
        o.hp = dict(duc0_hz=F_TX, drive=DAC_KEY_DRIVE)  # both cases keyed at drive level 255 (spec 258129ae)
        o.setup(CLASS_SSB)  # armed (Blocked where TX is locked and no measurement-build route)
        lower = None
        if when == "next":
            limit = read_limit(h, LIMIT_FWD_POWER)  # the limit in force for DUC0's band (0118)
            in_force = drive_in_force(limit)
            lower = lower_drive(in_force)
            if lower is None:
                ctx.part(f"{label}: not judged, no drive level below the drive in force ({in_force}, LIMIT_FWD_POWER "
                         f"{limit})")
                h.stop()
                stop_rf()
                return DAC_NOT_JUDGED
            o.set(ptt=True)
            o.idle(0.1)
            if not ctx.eq(f"{label}: keyed before the drive change", (read(h, TX_STATE) or 0) & 1, 1):
                h.stop()
                stop_rf()
                return DAC_NOT_JUDGED
        ctx.fixture("pa_dac.fail", when=when, channel=1)
        if when == "key":
            o.set(ptt=True)
        else:  # the host's drive change while keyed: one High Priority packet with the lower level (B10.8)
            o.set(drive=lower)
            ctx.notes.append(f"{label}: drive level {DAC_KEY_DRIVE} -> {lower} while keyed (the drive in force after "
                             f"the cap {in_force}, LIMIT_FWD_POWER {limit} mW)")
        h.hp_kw = dict(o.hp)
        pushed = sum((parse_regs(d) for _, d, _ in h.recv_alive(0.3, PORT_REG)), [])
        rec = ctx.fixture("pa_dac.fail", read=True) or {}
        if rec.get("state") != "fired":
            ts = read(h, TX_STATE)
            keyed = ts is not None and ts & 1 == 1
            if when == "next" and key_case == DAC_KEYED_NO_WRITE:
                ctx.notes.append(f"{label}: not applicable, the key case keyed (TX_STATE bit 0) with no drive DAC write "
                                 f"either (a build that acts on the drive by scaling the samples alone, 0086; spec "
                                 f"258129ae; pa_dac.fail read: {rec})")
            else:
                ctx.part(f"{label}: not judged, the drive write did not fail (pa_dac.fail read: {rec}; "
                         f"{'keyed' if keyed else 'not keyed'}, TX_STATE {ts})")
            o.set(ptt=False)
            o.idle(0.05)
            h.stop()
            stop_rf()
            ctx.fixture("pa_dac.fail", clear=True)
            return DAC_KEYED_NO_WRITE if keyed else DAC_NOT_JUDGED
        if rec.get("latch_pulsed"):
            ctx.notes.append(f"{label}: the image pulsed the DAC latch for the failed word (latch_pulsed; no output "
                             "changes, not judged)")
        byte2 = lambda v: None if v is None else v >> 16 & 0xFF
        ctx.eq(f"{label}: TX_STATE pushed, unkey reason 5 (fault)", byte2(value(pushed, TX_STATE)), UNKEY_FAULT)
        ctx.eq(f"{label}: TX_ARM_STATE pushed, drop reason 6 FAULT", byte2(value(pushed, TX_ARM_STATE)), DROP_FAULT)
        ctx.eq(f"{label}: SAFETY_STATE 1, FAULT_CODE 19 INTERNAL_ERROR, FAULT_CLASS 2, each pushed",
               (value(pushed, SAFETY_STATE), value(pushed, FAULT_CODE), value(pushed, FAULT_CLASS)), (1, INTERNAL_ERROR, 2))
        o.set(ptt=False)
        o.idle(0.05)
        ctx.eq(f"{label}: unkeyed, the bias at 0 (hw.observe, channels 2, 7, 8)", bias_now(ctx), (0, 0, 0))
        ctx.eq(f"{label}: SEND released, the T/R lines at their RX levels (hw.observe)",
               tr_levels(ctx.fixture("hw.observe") or {}), RX_TR)
        if when == "key":
            if rflog:
                ev = (ctx.fixture("rf.log", action="read") or {}).get("events") or []
                ctx.eq(f"{label}: no RF before the unkey (rf.log: no rf 1)", [e for e in ev if e["kind"] == "rf" and
                                                                                e["value"] == 1], [])
            else:
                ctx.part(f"{label}: no RF before the unkey: needs rf.log (or hw.trace's drive and SEND order)")
        st = value(o.write([(TX_ARM, need_token(ctx, h) ^ ARM_MAGIC)]), TX_ARM_STATE)
        ctx.check(f"{label}: an arm request refused in the fault state", st is not None and st & 0xF != 1, f"{st}")
        o.set(ptt=True)
        o.idle(0.1)
        ctx.eq(f"{label}: a later PTT edge does not key", (read(h, TX_STATE) or 0) & 1, 0)
        o.set(ptt=False)
        ctx.check(f"{label}: RX goes on (status packets)", len(h.recv_alive(0.3, PORT_DDC)) >= 3, "too few")
        ctx.eq(f"{label}: FAULT_CLEAR 19 rejected with NOT_CLEARABLE", clear(o, INTERNAL_ERROR), ["NOT_CLEARABLE"])
        with Mgmt(ctx.net) as c:
            new = [e[2] for e in read_log(c, n0 + 1, complete=True)]
        ctx.check(f"{label}: READ_LOG holds the fault entry (a line naming the fault)",
                  any("fault" in x.lower() for x in new), f"{new[-3:]}")
        h.stop()
    if rflog:
        ctx.fixture("rf.log", action="stop")
    ctx.fixture("pa_dac.fail", clear=True)
    with updating(ctx, s):  # its RESTART, without the fixture
        pass
    with Host(ctx.net) as h:
        ctx.eq(f"{label}: after a RESTART without the fixture SAFETY_STATE 0", read(h, SAFETY_STATE), 0)
    return DAC_FIRED


@test("T-A3-79", whole=True)
@item4_after("T-A3-79")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_a3_79(ctx: Ctx):
    """A3.5 on the emulator, needs the TX path: the PA drive DAC write failing (pa_dac.fail: MODF at the drive word,
    emu's agreed shape), once at the key and once at a drive change while keyed, in separate runs, keyed at drive level
    255; the drive change the host's, a High Priority packet with drive level 128 while keyed (below the capped drive
    in force, else a lower level; spec 258129ae, B10.8), recorded not applicable where the build writes no drive DAC
    (samples alone, 0086): the fault state (TX_STATE reason 5, TX_ARM_STATE drop 6, SAFETY_STATE 1, FAULT_CODE 19, FAULT_CLASS 2, each
    pushed), the bias 0 and SEND released, at the key no RF, the fault in READ_LOG, an arm refused and a PTT edge not
    keying, RX on, FAULT_CLEAR 19 NOT_CLEARABLE, SAFETY_STATE 0 after a RESTART without the fixture (Table B8-3 code
    19; B10.8)."""
    from .core import Skip
    from .t_emu_a3 import EMU_KEYS, tx_path
    from .t_update import secret
    for f in ("pa_dac.fail", "hw.observe"):
        ctx.need(f)
    with Host(ctx.net) as h:
        if not tx_path(ctx, h) and not ctx.__dict__.get("_flag_route"):
            raise Skip("the PA drive DAC write failing at a key and at a drive change: " + EMU_KEYS + LOCKED)
    s = secret(ctx)
    try:
        key_case = dac_fail_case(ctx, s, "key", "the drive write failing at the key")
        dac_fail_case(ctx, s, "next", "the drive write failing at a drive change while keyed", key_case=key_case)
    finally:
        try:
            ctx.fixture("pa_dac.fail", clear=True)
        except Exception:
            pass


NOT_KEYING = "an RF off that keeps failing at an unkey: " + EMU_KEYS + LOCKED
RF_OFF_FIX = "rf_off.fail"  # emu, agreed 10 Dec: {when: key|next}; {read: true} -> {state, attempts, first_t_us}; {clear}


def rf_off_entry(entries: list) -> int | None:
    """The uptime ms of the first READ_LOG entry naming rf-off (A3.9a item 1c's fixed code), None if none."""
    return next((ms for _, ms, text in entries if "rf-off" in text), None)


NO_STEP_LOG = ("the emu-keys step log ('TEST emu-keys step: NAME' in READ_LOG, fw-m3's next commit on fw/v2-m3) is not in "
               "this image: the order of item 1c on emu-keys is judged from it (spec 2aa22ac)")
EMU_KEYS_STEP = "TEST emu-keys step:"
# the unkey with an RF off that keeps failing, in item 1c's order (fw-m3, 10 Dec): steps, and the two fault entries
EMU_KEYS_UNKEY = ("step:rf-off", "step:rf-off-failed", "step:bias-safe", "fault-19", "internal-error-rf-off",
                  "step:rf-gone", "step:send-released", "step:tr-bias-chain-a-back", "step:deferred", "step:pins-back")


TAKEN_WINDOW_S = 5.0  # radio time to wait after the clear for the owed RF off to be retried (A3.9a item 1c names no bound)


def retry_taken(read, wait, now, first_us: int, window_s: float = TAKEN_WINDOW_S):
    """After the clear: rf_off.fail read until its taken_t_us is set (emu 4b7adeae), at most window_s of radio time.
    (None, read) where the read gives no taken_t_us key (an emulator before that commit); else (ok, detail, read):
    ok when the retry took after the first failure (taken_t_us > first_t_us)."""
    t0, last = now(), read() or {}
    while "taken_t_us" in last and last.get("taken_t_us") is None and now() - t0 < window_s:
        wait()
        last = read() or {}
    if "taken_t_us" not in last:
        return None, "", last
    t = last.get("taken_t_us")
    if t is None:
        return False, f"no retry took within {window_s:g} s of radio time after the clear: {last}", last
    return int(t) > int(first_us), f"taken_t_us {t}, first failure {first_us}", last


def step_name(name: str) -> str:
    """A step name as EMU_KEYS_UNKEY spells it: a0558f5b logs CamelCase ('RfOff', 'BiasSafe', 'TrBiasChainABack',
    fw-m3 12 Dec), the agreed list is kebab-case ('rf-off', ...); either form gives the same."""
    import re
    name = re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "-", name.strip())
    return re.sub(r"[\s_]+", "-", name).lower()


def emu_keys_sequence(entries: list) -> list[str]:
    """READ_LOG entries (seq, ms, text) as tokens in log order: 'step:NAME' for an emu-keys step, 'fault-19' for the
    fault 19 entry, 'internal-error-rf-off' for the internal error naming rf-off; 'overflow' for the step queue's
    overflow entry ('TEST emu-keys step: N more not logged (queue full)'); 'noop:NAME' for the build's FPGA no-op lines
    ('TEST emu-keys: <step> (simulated: a no-op step, the FPGA gate closed)': three after step rf, one after the
    unkey's first rf-off; fw-m3, 12 Dec), expected and not judged; 'emu-keys?' for any other emu-keys line; others
    left out."""
    out = []
    for _, _, text in entries:
        low = text.lower()
        if EMU_KEYS_STEP.lower() in low:
            name = text[low.index(EMU_KEYS_STEP.lower()) + len(EMU_KEYS_STEP):]
            out.append("overflow" if "more not logged" in name.lower() or "queue full" in low else "step:" + step_name(name))
        elif "emu-keys" in low and "queue full" in low:
            out.append("overflow")
        elif "emu-keys:" in low and "(simulated" in low:
            name = text[low.index("emu-keys:") + len("emu-keys:"):low.index("(simulated")]
            out.append("noop:" + step_name(name))
        elif "emu-keys" in low:
            out.append("emu-keys?")
        elif "internal error" in low and "rf-off" in low:
            out.append("internal-error-rf-off")
        elif "fault 19" in low:
            out.append("fault-19")
    return out


def emu_keys_order(seq: list[str]) -> tuple[bool, str]:
    """EMU_KEYS_UNKEY in order by first occurrence (the RF off's retries repeat rf-off and rf-off-failed later);
    an overflow entry fails, as a step log that lost steps."""
    first = {k: seq.index(k) for k in EMU_KEYS_UNKEY if k in seq}
    missing = [k for k in EMU_KEYS_UNKEY if k not in first]
    at = [first[k] for k in EMU_KEYS_UNKEY if k in first]
    ok = not missing and at == sorted(at) and "overflow" not in seq
    shown = [k for k in seq if not k.startswith("noop:")]  # every entry read, past 16 (the unkey's tail included)
    firsts = [f"{k} x{shown.count(k)}" if shown.count(k) > 1 else k for k in dict.fromkeys(shown)]
    return ok, (f"missing {missing}; " if missing else "") + ("an overflow entry; " if "overflow" in seq else "") + \
        f"logged ({len(seq)} entries, {len(seq) - len(shown)} FPGA no-op lines), in first-occurrence order: {firsts}"


@test("T-A3-80", whole=True)
def t_a3_80(ctx: Ctx):
    """A3.9a item 1c on the emulator (0131; spec 44d715b's order), on an image that keys (the 0129 emu-keys build):
    keyed, the RF off made to fail on every retry from the unkey on (rf_off.fail when next; in that build the RF off
    is a no-op whose result comes from an emulator-only word, PWR 0x3F8, HIS 10 his/next 27a96e7a). INTERNAL_ERROR
    (19, class 2) pushed; an arm refused while the fixture holds and after it is cleared; the fixture's state after
    the clear, and the retry that took (taken_t_us) where the read gives it.
    The order: on emu-keys (spec 2aa22ac: SEND a logged no-op, RF delay 0) from its step log in READ_LOG ('TEST
    emu-keys step: NAME', fw-m3), with no time bound: rf-off, rf-off-failed, bias-safe, the fault 19 entry, the
    internal error rf-off, then rf-gone, send-released, tr-bias-chain-a-back, deferred, pins-back (EMU_KEYS_UNKEY).
    On a build that drives the pins (params drives_pins) from hw.trace: bias 2, 7, 8 at 0 and PB14 low at the first
    failure, the rf-off entry after the bias and before SEND, SEND t_rf_off after the bias in guard mode, then T/R and
    chain A to receive. No FPGA transmit-enable write is judged (none in that build, emu 10 Dec). Skipped with the
    reason until the endpoint lists rf_off.fail, the image keys and (emulator) its step log is in."""
    from .mgmt import Mgmt, read_log
    from .p2 import ARM_MAGIC, PORT_REG, TX_ARM, TX_ARM_STATE, TX_STATE, need_token, parse_regs, value
    from .t_atu import F_TX
    from .t_emu_a3 import tx_path
    from .t_m3_rfpath import TOL_US, t_rf_off_us
    from .t_mgmt import last_seq
    from .t_update import secret, updating
    from .core import Skip
    from .trace import load, rf_off_fail_order
    for f in (RF_OFF_FIX, "hw.observe"):
        ctx.need(f)
    pins = bool(ctx.params.get("drives_pins"))  # a build that drives the HIS pins: the order from hw.trace
    if pins:
        ctx.need("hw.trace")
        if not ctx.trace_file:
            raise Skip("fixture:hw.trace (the order of item 1c needs the trace of the test)")
    with Host(ctx.net) as h:
        if not tx_path(ctx, h):
            raise Skip(NOT_KEYING)
    s = secret(ctx)
    with Mgmt(ctx.net) as c:
        n0 = last_seq(c)
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX)
            o.setup(CLASS_SSB)
            o.set(ptt=True)
            o.idle(0.1)
            if not ctx.eq("keyed before the unkey", (read(h, TX_STATE) or 0) & 1, 1):
                return
            ctx.fixture(RF_OFF_FIX, when="next")
            o.set(ptt=False)
            h.hp_kw = dict(o.hp)
            pushed = sum((parse_regs(d) for _, d, _ in h.recv_alive(0.3, PORT_REG)), [])
            rec = ctx.fixture(RF_OFF_FIX, read=True) or {}
            if rec.get("state") != "fired" or rec.get("first_t_us") is None:
                ctx.part(f"not judged: the RF off did not fail ({RF_OFF_FIX} read: {rec})")
                ctx.no_pass = True
                return
            ctx.eq("SAFETY_STATE 1, FAULT_CODE 19 INTERNAL_ERROR, FAULT_CLASS 2, each pushed",
                   (value(pushed, SAFETY_STATE), value(pushed, FAULT_CODE), value(pushed, FAULT_CLASS)),
                   (1, INTERNAL_ERROR, 2))
            st = value(o.write([(TX_ARM, need_token(ctx, h) ^ ARM_MAGIC)]), TX_ARM_STATE)
            ctx.check("an arm request refused while the RF off keeps failing", st is not None and st & 0xF != 1, f"{st}")
            ctx.notes.append(f"{RF_OFF_FIX} while it held: {rec}")
            ctx.fixture(RF_OFF_FIX, clear=True)
            o.idle(0.3)  # the owed RF off retried (A3.9a item 1c)
            clock = RadioClock(ctx)
            ok, detail, after = retry_taken(lambda: ctx.fixture(RF_OFF_FIX, read=True), lambda: o.idle(0.1), clock.now,
                                            int(rec["first_t_us"]))
            ctx.eq(f"with the fixture removed: {RF_OFF_FIX} cleared", after.get("state"), "cleared")
            if ok is None:
                ctx.part("the RF off succeeding by a retry: this rf_off.fail read gives no taken_t_us (emu 4b7adeae)")
            else:
                ctx.check("with the fixture removed the RF off succeeds by a retry (rf_off.fail taken_t_us, after the "
                          "first failure)", ok, detail)
            st = value(o.write([(TX_ARM, need_token(ctx, h) ^ ARM_MAGIC)]), TX_ARM_STATE)
            ctx.check("an arm request still refused after the clear (the fault state, A3.5)", st is not None and
                      st & 0xF != 1, f"{st}")
            h.stop()
        # the log read after the session's last use: the owner sends no keepalive meanwhile, and on a0558f5b the
        # watchdog ended the session during the read, before the arm checks (emu, 12 Dec). The order is judged by
        # first occurrence, so the entries the retries add later change nothing.
        with Mgmt(ctx.net) as c:
            entries = read_log(c, n0 + 1, complete=True)
        if pins:
            ctx.__dict__["_trace_used"] = True
            for name, ok, detail in rf_off_fail_order(load(ctx.trace_file), int(rec["first_t_us"]),
                                                      rf_off_entry(entries), t_rf_off_us(ctx), TOL_US):
                ctx.check(name, ok, detail)
        else:
            seq = emu_keys_sequence(entries)
            if not any(k.startswith("step:") for k in seq):
                raise Skip(NO_STEP_LOG)
            ok, detail = emu_keys_order(seq)
            ctx.check("emu-keys: the unkey's logged steps in item 1c's order, the fault after bias-safe and before "
                      "rf-gone (spec 2aa22ac, 44d715b; no time bound)", ok, detail)
    finally:
        try:
            ctx.fixture(RF_OFF_FIX, clear=True)
        except Exception:  # noqa: BLE001 - the test's own clear above is the judged one
            pass
        with updating(ctx, s):  # its RESTART: INTERNAL_ERROR is not clearable, a reset ends the fault state
            pass
