"""M3 safety tests of the fold-back caps (A3.4a), the tune power (A3.9b item 3) and "RF while not keyed" (Table
A3-2, A3.9a item 6) that the catalogue names "reference model": T-A3-11, T-A3-12, T-A3-22, T-A3-37, T-A3-53,
T-A3-57. They need the model-only fixtures sensor.set, pa.detector, pa.observe and rf.log, so elsewhere they skip.

The thresholds are the model's simulated values (placeholders, P-PWR-2 and P-SEN-3 pending): S1 2.0, S2 3.0,
T2 60 degC with 5 degC hysteresis, P_swr = P_temp = 50 W, the profile's tune power 10 W, the "RF while not keyed"
threshold 500 mW, t_blank 10 ms. A pass on the model is no radio result.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import threading
import time

from .core import Ctx, radio_wait, test
from .p2 import PORT_DUC, PORT_DUCIQ, PORT_HP, Host, duc_specific, high_priority
from .t_atu import ATU_TUNE, F_TX, tx_state
from .t_cw import BREAK_IN, CWX, DOT
from .t_m3_atu import CLASS_CW, CLASS_SSB, Owner
from .t_m3_faults import NORMAL, fresh, leave, sensors, state, wait_radio
from .t_m3_power import LIMIT_FWD_POWER, TOL, constant, held, packet, stream
from .t_m3_rfpath import F14, Path, mark

P_SWR_MW = P_TEMP_MW = 50_000.0  # the model's simulated caps
TUNE_MW = 10_000.0  # the model's simulated tune power of the ATU profile
L_MW = 100_000.0  # built-in L
SWR_25 = dict(fwd_power_mw=10_000, rev_power_mw=1_837)  # SWR 2.5: between S1 (2.0) and S2 (3.0)
RF_NOT_KEYED = 10  # FAULT_CODE (Table B8-3)
INJECT_MW = 5_000  # above the 500 mW threshold, below any power limit
T_BLANK_S = 0.010


def keyed_sensors(ctx, **kv):
    """Sensor values the PA's output gives while RF is enabled (0 otherwise)."""
    for k, v in kv.items():
        ctx.fixture("sensor.set", name=k, value=v, while_keyed=True)


def observe(ctx) -> dict:
    return ctx.fixture("pa.observe") or {}


def cap_is(ctx, label: str, want: float):
    got = observe(ctx)
    ctx.eq(f"{label}: the cap in force (pa.observe cap_mw)", got.get("cap_mw"), want)
    return got


def code(h) -> int | None:
    return state(h)["code"]


@test("T-A3-11")
def t_a3_11(ctx: Ctx):
    """SWR above S1 caps the forward power at P_swr to the end of the continuous transmission even if SWR falls
    back; with break-in the cap holds across gaps shorter than the hang delay and lifts only after it; the next
    transmission starts uncapped (A3.4a)."""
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
                keyed_sensors(ctx, **SWR_25)
                stream(o, constant, 0.4)
                got = cap_is(ctx, "PTT, SWR 2.5", P_SWR_MW)
                held(ctx, "PTT, SWR 2.5: the PEP held at P_swr", got.get("pep_mw"), P_SWR_MW)
                keyed_sensors(ctx, rev_power_mw=0)  # SWR falls back to 1.0
                stream(o, constant, 0.3)
                got = cap_is(ctx, "PTT, SWR back to 1.0 in the same transmission", P_SWR_MW)
                held(ctx, "the same transmission: the PEP still at P_swr", got.get("pep_mw"), P_SWR_MW)
                o.set(ptt=False)
                o.idle(0.15)
                stream(o, constant, 0.4)
                got = cap_is(ctx, "PTT, the next transmission", 0)
                held(ctx, "the next transmission: uncapped (the PEP at L)", got.get("pep_mw"), L_MW)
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
    for f in ("sensor.set", "pa.detector", "pa.observe"):
        ctx.need(f)
    ctx.fixture("pa.detector", kind="pep_env")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            try:
                stream(o, constant, 0.3)
                cap_is(ctx, "25 degC", 0)
                for t_mc, want, label in ((65_000, P_TEMP_MW, "65 degC (above T2)"),
                                          (57_000, P_TEMP_MW, "57 degC (below T2, inside the hysteresis)"),
                                          (54_000, 0, "54 degC (below T2 minus the hysteresis)")):
                    sensors(ctx, pa_temp_mc=t_mc)
                    stream(o, constant, 0.3)
                    got = cap_is(ctx, label, want)
                    held(ctx, f"{label}: the PEP", got.get("pep_mw"), want or L_MW)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        sensors(ctx, **NORMAL)
        ctx.fixture("pa.detector", kind="mean")
    ctx.part("a spike shorter than the filter time constant does not cap: the model has no temperature filter "
             "(P-SEN-4)")


@test("T-A3-22", own_boot=True)
def t_a3_22(ctx: Ctx):
    """RF decaying within t_blank after a normal unkey gives no RF_NOT_KEYED; RF above the threshold after t_blank
    while not keyed does."""
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.setup(CLASS_SSB)
            o.set(ptt=True)
            o.idle(0.1)
            sensors(ctx, fwd_power_mw=INJECT_MW)  # the PA's output, not cut by the unkey: it decays
            o.set(ptt=False)
            radio_wait(ctx, T_BLANK_S * 0.4, every=0.0005)
            sensors(ctx, fwd_power_mw=0)
            o.idle(0.2)
            ctx.eq("RF that decays within t_blank after the unkey: no fault", code(h), 0)
            sensors(ctx, fwd_power_mw=INJECT_MW)
            o.idle(0.05)
            ctx.eq("RF above the threshold after t_blank while not keyed: FAULT_CODE RF_NOT_KEYED", code(h),
                   RF_NOT_KEYED)
            sensors(ctx, fwd_power_mw=0)
            h.stop()
    finally:
        leave(ctx)


def last_before(events, kind: str, t: int):
    v = [e["value"] for e in events if e["kind"] == kind and e["t_us"] <= t]
    return v[-1] if v else None


@test("T-A3-53", own_boot=True, whole=True)
def t_a3_53(ctx: Ctx):
    """Break-in, hang delay 500 ms: RF above the threshold injected in a gap after t_blank from the element's end
    enters the fault state with RF_NOT_KEYED although SEND and T/R are in their TX position; RF that decays within
    t_blank after each element gives no fault (Table A3-2, A3.9a item 6). With break-in clear inside a PTT
    transmission: a part (the model keys CWX elements only with break-in)."""
    fresh(ctx)
    try:
        with Host(ctx.net) as h:
            p = Path(ctx, h, ddc=F14, cls=CLASS_CW, cw_opts=BREAK_IN)
            try:
                h.send(PORT_DUC, duc_specific(cw=BREAK_IN, speed=20, weight=50, hang=500))
                for i in range(2):  # RF that decays within t_blank after each element
                    p.o.set(cwx=CWX | DOT)
                    p.o.idle(0.08)
                    sensors(ctx, fwd_power_mw=INJECT_MW)
                    p.o.set(cwx=0)
                    radio_wait(ctx, T_BLANK_S * 0.4, every=0.0005)
                    sensors(ctx, fwd_power_mw=0)
                    p.o.idle(0.1)
                ctx.eq("RF that decays within t_blank after each element: no fault", code(h), 0)
                p.o.set(cwx=CWX | DOT)
                p.o.idle(0.04)
                p.o.set(cwx=0)
                p.o.idle(0.05)  # in the gap, past t_blank, inside the hang delay
                t0 = mark(ctx)
                sensors(ctx, fwd_power_mw=INJECT_MW)
                p.o.idle(0.03)
                ctx.eq("RF injected in the gap after t_blank: FAULT_CODE RF_NOT_KEYED", code(h), RF_NOT_KEYED)
                ev = p.events()
                ctx.eq("at the injection SEND and the T/R relay in their TX position, RF off",
                       (last_before(ev, "send", t0), last_before(ev, "tr", t0), last_before(ev, "rf", t0)), (1, 1, 0))
                sensors(ctx, fwd_power_mw=0)
            finally:
                p.stop()
                h.stop()
    finally:
        leave(ctx)
    ctx.part("break-in clear inside a PTT transmission: the model keys CWX elements only with break-in")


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
    """PTT held, DUC I&Q at 192 ksps after `plan`: [(seconds, kind)], kind 'on' (full scale), 'zero' or 'noise'
    (+-64 LSB). hook(segment index, seconds into it) is called on every packet; it may block (the loop catches up)."""
    o.hp = dict(o.hp, ptt=True, drive=255)
    o.h.send(PORT_HP, high_priority(run=True, **o.hp))
    o.idle(0.06)  # the key sequence before RF (A3.9a item 4)
    level = {"on": lambda k: 1.0, "zero": lambda k: 0.0, "noise": lambda k: (64 if k % 2 else -64) / ((1 << 23) - 1)}
    n, last_hp, t0 = 0, -1.0, time.perf_counter()
    start = 0.0
    for i, (dur, kind) in enumerate(plan):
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

                def decay(i, s):
                    if i % 2 == 0 and (i, "on") not in done and s > 0.05:
                        done.add((i, "on"))
                        aside(th, sensors, ctx, fwd_power_mw=INJECT_MW)
                    if i % 2 == 1 and (i, "off") not in done and s > T_BLANK_S * 0.4:
                        done.add((i, "off"))
                        aside(th, sensors, ctx, fwd_power_mw=0)
                cw_iq(o, [(0.1, "on"), (0.3, "zero"), (0.1, "on"), (0.3, "zero")], decay)
                join(th)
                ctx.eq("RF that decays within t_blank after each element: no fault", code(h), 0)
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
                        at["code"], at["ts"] = code(h), tx_state(h)
                cw_iq(o, [(0.1, "on"), (0.3, "zero")], inject2)
                ctx.eq("RF injected in a zero gap: FAULT_CODE RF_NOT_KEYED within t_blank + 10 ms of the injection "
                       "(read just after)", at.get("code"), RF_NOT_KEYED)
                ctx.eq("PTT still set at the fault (the High Priority state)", o.hp.get("ptt"), True)
                sensors(ctx, fwd_power_mw=0)
            finally:
                o.set(ptt=False)
                o.idle(0.06)
                h.stop()
    finally:
        leave(ctx)
    ctx.part("zero samples fed during an underflow shorter than the underrun time: the model has no DUC FIFO")


@test("T-A3-37", whole=True)
def t_a3_37(ctx: Ctx):
    """With a session power limit below the ATU profile's tune power the tune carrier stays at the limit; with no
    stricter limit it is at the profile's tune power (A3.4 rule 5, A3.9b item 3). "Before the first ATU relay moves"
    is a part: the model's rf.log has no ATU relays."""
    for f in ("atu.sim", "pa.detector", "pa.observe"):
        ctx.need(f)
    ctx.fixture("pa.detector", kind="pep_env")
    ctx.fixture("atu.sim", result="none")  # the cycle runs until stopped
    try:
        for limit, want, label in ((5_000, 5_000.0, "limit 5 W, below the tune power"),
                                   (None, TUNE_MW, "no stricter limit")):
            with Host(ctx.net) as h:
                o = Owner(ctx, h)
                o.hp = dict(duc0_hz=F_TX, drive=255)
                o.setup(CLASS_CW)
                try:
                    if limit is not None:
                        o.write([(LIMIT_FWD_POWER, limit)], 0.1)
                    else:
                        wait_radio(o, 2.5)  # with keepalives; a start within 2 s of the previous cycle's end is a no-op (A3.9b)
                    o.write([(ATU_TUNE, 1)])
                    o.idle(0.2)
                    got = cap_is(ctx, label, want)
                    held(ctx, f"{label}: the tune carrier's PEP", got.get("pep_mw"), want)
                    o.write([(ATU_TUNE, 0)])
                finally:
                    o.idle(0.3)  # RF gone and the relays back before the next session
                    h.stop()
    finally:
        ctx.fixture("atu.sim", result="tuned")
        ctx.fixture("pa.detector", kind="mean")
    ctx.part("the tune power set before the first ATU relay moves: the model's rf.log has no ATU relays")
