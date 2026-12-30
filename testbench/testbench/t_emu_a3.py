"""T-A3-69 to T-A3-77: the emulator counterparts of radio-only A3 tests (spec analysis/coverage-audit-m1-m5.md,
section 3, e233fc8 on spec/draft). They judge SEND, the T/R relay, relay order, pa_dac codes and register answers
through hw.observe, hw.trace, key.log and the register answers, never RF.

The image does not key on the emulator yet (fw, 1 Dec: no run-time calibration set, no key sequence, relay or
pa_dac drive; that is M4). So each test judges now the halves where nothing keys: an edge, an arm or a setting that
is refused, and the TX settings a new session gets. Each half that asserts SEND or moves a relay or pa_dac is a
named part, M4 below, and a test made only of such halves is a skip with that reason. T-A3-69 and T-A3-71 are
registered whole (their unkeyed halves are only "no SEND", lock evidence while TX is locked, and T-A3-71's is A3.6's
safe state, not its A3.4 claim), so they skip until M4. T-A3-74 and T-A3-77 are not (coordinator, 8 Dec): their unkeyed
halves are judged from register answers, so they pass with the keyed halves listed as parts. The bench writes those halves
when the image keys; then they light up. fw's host tests cover the rules of T-A3-69, -72 to -75 and -77 meanwhile.

"No SEND" is judged three ways (testlist-format, hw.observe and key.log): TX_STATE bit 0 clear; the T/R lines at
their RX levels (PF4 1, PF6, PC7, PH11 0) and the bias (hw.observe pa_dac.ch 2, 7 and 8) zero or never written;
and where key.log is offered, no key-on (key.log's key with on 1). While TX is locked (record tx
bit 4 = 0) those results are lock evidence only ("no SEND: TX locked"); the register answers (T-A3-74's settings, T-A3-77,
T-B10-49's reason 9, T-B10-52's reason 14) are the judged part. Each no-SEND half gets its positive control with M4
(CONTROL): the same sequence with the refused condition removed must key (fw review of 5091f73, aef2105).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import time

from .core import Ctx, Skip, radio_wait, test
from .item4 import item4_after
from .p2 import (ARM_MAGIC, KEYED_TIMEOUT, PORT_DDC, PORT_DISC, PORT_DUC, PORT_HP, PORT_REG, TX_ARM, TX_ARM_STATE,
                 TX_MODE_CLASS, TX_STATE, Host, ddc_specific, duc_specific, general, high_priority, need_record,
                 need_token, parse_regs, value)
from .t_atu import F_TX, read

M4 = "needs the TX path (M4): the image does not key on the emulator yet (no run-time calibration set, key sequence, " \
     "relay or pa_dac drive)"
# the rows that name the emu-keys build (spec b4b9290: "on the emu-keys build until a release build keys"):
# T-A3-70, -72, -73, -75, -76, -79, -80, T-B10-50, -51, -53
EMU_KEYS = ("needs an image that keys: on the emulator the emu-keys build (Annex P \"Emulator test builds\"; 0129) until "
            "a release build keys (M4)")
LOCKED = "; this image does not key (record tx bit 4 = 0)"  # added where the record was read
RX_TR = {"PF4": 1, "PF6": 0, "PC7": 0, "PH11": 0}  # the T/R lines at their RX levels (testlist-format, key.log)
BIAS = (2, 7, 8)  # the bias entries of hw.observe pa_dac.ch (testlist-format, key.log bias_nonzero)
EDGE_S = 0.1  # radio s after an edge before "no SEND" is judged


EMU_CAL_REFUSED = "_emu_cal_refused"  # the endpoint's own key (kept by reread_endpoint): a build that refused the set


def emu_calibrate(ctx) -> int | None:
    """On the emulator, before a keyed row finds TX locked: tb's simulated calibration set written with SET_CALIBRATION
    (fw-m3: the image's unit values come only from a stored set, A1.12 item 3; an empty emulator store means
    NOT_CALIBRATED), as the reference model's cal.plant gives it its set. 57 while another session still runs is retried
    after its watchdog. Cleared again at the test end (emu_uncalibrate, from the runner), so the TX-locked rows that
    follow find the store empty. A build that refuses it is noted once and not asked again; the row goes on to its own
    skip. The status, or None where nothing was written (not an emulator)."""
    if ctx.kind != "emulator":
        return None
    if EMU_CAL_REFUSED in ctx.endpoint:
        return ctx.endpoint[EMU_CAL_REFUSED]
    if "_emu_cal" in ctx.__dict__:
        return ctx.__dict__["_emu_cal"]
    st = cal_write(ctx, "SET_CALIBRATION")
    ctx.__dict__["_emu_cal"] = st
    if st == 0:
        ctx.notes.append("the emulator's calibration store: tb's simulated set written with SET_CALIBRATION for this row "
                         "(fw-m3, A1.12 item 3), cleared at its end")
    else:
        ctx.endpoint[EMU_CAL_REFUSED] = st
        ctx.notes.append(f"the emulator's calibration store: SET_CALIBRATION of tb's simulated set answered {st}, so TX "
                         "stays locked on this build (not asked again in this run)")
    return st


def cal_write(ctx, cmd: str) -> int | None:
    """SET_CALIBRATION (tb's simulated set) or CLEAR_CALIBRATION, with 57 retried after a session's watchdog."""
    from .mgmt import Mgmt, authed_retransmit
    from .p2 import radio_pause
    from .t_mgmt import secret_of, simulated_set
    s, r = secret_of(ctx), None
    with Mgmt(ctx.net) as c:
        for _ in range(4):
            r = authed_retransmit(c, cmd, s, simulated_set(ctx) if cmd == "SET_CALIBRATION" else b"")
            if not r or r.get("status") != 57:
                break
            radio_pause(0.6)  # a P2 session still running: its watchdog ends it in a radio second
        c.authed("END_WRITE_SESSION", s)
    return None if r is None else r.get("status")


def emu_uncalibrate(ctx) -> None:
    """At the test end (the runner): the set this row wrote cleared again (CLEAR_CALIBRATION)."""
    if ctx.__dict__.pop("_emu_cal", None) == 0:
        st = cal_write(ctx, "CLEAR_CALIBRATION")
        if st != 0:
            ctx.notes.append(f"at the test end: CLEAR_CALIBRATION of the set this row wrote answered {st}")


ARM_SENSORS = dict(supply_mv=13_800, pa_temp_mc=25_000)  # inside 11.73-15.87 V; below T3 minus the hysteresis
SUPPLY_OK_S = 2.0  # Table A3-2: the supply inhibit lifts 2 s inside the range
ARM_MARGIN_S = 0.2


def arm_raw(name: str, eng: int) -> int:
    """The raw word of an engineering value under tb's simulated set, the one the emulator converts with (its store
    holds it: emu_calibrate): supply through P-SEN-1 (V = x / N x c), PA temperature through P-SEN-6."""
    from .encodings import sim_raw
    return sim_raw(name, eng)


def arm_sensors(ctx, h: Host | None = None) -> None:
    """On the emulator, before an arm (openg7250, 13 Dec): with no sensor value set the supply reads 0 V, below the
    build's simulated under-voltage UNKEY value (10.5 V), so the supply inhibit holds (0091 (a)) and every arm gets
    INHIBITED (TX_ARM_STATE 0x050500). So the supply at 13.8 V and the PA temperature at 25 degC, at least 2 s of radio
    time before the arm, sent as raw words (sensor.set name and raw: the emulator takes no engineering units and its
    endpoint gives no sensor_conv) computed from tb's simulated set (arm_raw), each inside P-SEN-2's plausible range. Once per test, again
    after a power cycle (hw.observe's t_us restarts); a sensor the test set itself is left as it is (an inhibit test
    means it). Elsewhere nothing. The wait: where h runs a session, h.recv_alive (High Priority keepalives every 100 ms),
    so the watchdog does not end the session (a session ended unarmed gets a new token, A3.2, and the arm would carry
    the old one from its session-start pairs: BAD_TOKEN, T-B10-49 on emu's count, fw-m3 13 Dec); else radio_pause."""
    if ctx.kind != "emulator":
        return
    if "sensor.set" not in ctx.endpoint.get("fixtures", []):
        if not ctx.__dict__.get("_arm_sensors_noted"):
            ctx.__dict__["_arm_sensors_noted"] = True
            ctx.notes.append("no sensor.set here: the supply and PA temperature before the arm not set (an arm may get "
                             "INHIBITED, 0091 (a))")
        return
    t = now_us(ctx) if "hw.observe" in ctx.endpoint.get("fixtures", []) else None
    at = ctx.__dict__.get("_arm_sensors_at")
    if at is None or (t is not None and at[0] is not None and t < at[0]):  # first arm, or after a power cycle
        mine = ctx.__dict__.get("_sensors_test") or set()
        todo = {k: v for k, v in ARM_SENSORS.items() if k not in mine}
        ctx.__dict__["_arm_sensor_call"] = True
        try:
            for k, v in todo.items():
                ctx.fixture("sensor.set", name=k, raw=arm_raw(k, v))
        finally:
            ctx.__dict__["_arm_sensor_call"] = False
        if at is None and todo:
            ctx.notes.append("before the arm: " + ", ".join(f"{k} {v} (raw {arm_raw(k, v)})" for k, v in todo.items())
                             + " (sensor.set raw, tb's simulated set), "
                             f"{SUPPLY_OK_S:g} s before TX_ARM (the supply inhibit, 0091 (a))")
        ctx.__dict__["_arm_sensors_at"] = at = (t, time.monotonic())
    left = SUPPLY_OK_S + ARM_MARGIN_S
    if at[0] is not None and t is not None:
        left -= (t - at[0]) / 1e6
    else:
        left -= time.monotonic() - at[1]
    if left > 0:
        if h is not None and getattr(h, "running", False):
            h.recv_alive(left)
        else:
            from .p2 import radio_pause
            radio_pause(left)


def alive_here(ctx) -> bool:
    """Where sensors_alive sets anything: the emulator with sensor.set."""
    return ctx.kind == "emulator" and "sensor.set" in ctx.endpoint.get("fixtures", [])


def sensors_alive(ctx) -> int | None:
    """On the emulator, in a long row: the PA temperature and supply raw words moved by one LSB, base and base + 1 in
    turn (arm_sensors' words), so neither reads the same word for longer than P-SEN-2's detection time. The spec
    judges a temperature or supply word stuck once tx bit 4 = 1 when it holds for longer than that time (Table A3-2;
    0090, 0137). A real PA's words always move. emu run 1594966a-emu-keys (tb 1c2995dd) shows T-A3-81 (b), paced,
    with FAULT_CODE 9 SENSOR_IMPLAUSIBLE (class 2) from trial 65, past 600 s after the one set. The likely cause
    (fw-m4) is the stuck PA temperature word.
    One LSB is about 0.1 degC and a few mV: inside the plausible range, far from T1 and the supply limits. A sensor
    the test set itself is left as it is. The call is not recorded as the test's own (core's _sensors_test). It
    returns the step count, or None where nothing is set (not the emulator, or no sensor.set)."""
    if not alive_here(ctx):
        return None
    mine = ctx.__dict__.get("_sensors_test") or set()
    todo = {k: v for k, v in ARM_SENSORS.items() if k not in mine}
    n = ctx.__dict__.get("_sensors_alive", 0) + 1
    ctx.__dict__["_arm_sensor_call"] = True
    try:
        for k, v in todo.items():
            ctx.fixture("sensor.set", name=k, raw=arm_raw(k, v) + (n & 1))
    finally:
        ctx.__dict__["_arm_sensor_call"] = False
    ctx.__dict__["_sensors_alive"] = n
    if n == 1 and todo:
        ctx.notes.append("long row: " + ", ".join(f"{k} raw {arm_raw(k, v)} and {arm_raw(k, v) + 1}" for k, v in
                                                  todo.items())
                         + " in turn, one LSB (sensors_alive), so no word reads stuck past P-SEN-2's detection time "
                         "(Table A3-2)")
    return n


def tx_path(ctx, h: Host) -> bool:
    """Record tx bit 4: TX unlocked (a calibration set in force). On the emulator with TX locked, tb's simulated set is
    written first (emu_calibrate, once per run) and the record read again. On the emulator the supply and PA temperature
    are set for the arm first (arm_sensors, h's session kept alive meanwhile)."""
    arm_sensors(ctx, h)
    if need_record(ctx, h)[0x20] >> 4 & 1:
        return True
    if emu_calibrate(ctx) == 0:
        return bool(need_record(ctx, h)[0x20] >> 4 & 1)
    return False


def up(h: Host, pa: bool = True, mode_class: int | None = None, **hp) -> list:
    """A session from h: General (PA enable as given), DDC- and DUC-specific, High Priority with run on DUC0 = F_TX;
    TX_MODE_CLASS written where given. The session-start pushes."""
    h.send(PORT_DISC, general(pa=pa))
    h.send(PORT_DDC, ddc_specific())
    h.send(PORT_DUC, duc_specific())
    kw = dict(duc0_hz=F_TX, **hp)
    h.send(PORT_HP, high_priority(run=True, **kw))
    h.running, h.hp_kw = True, kw
    pairs = sum((parse_regs(d) for _, d, _ in h.recv(0.3, PORT_REG)), [])
    if mode_class is not None:
        h.write([(TX_MODE_CLASS, mode_class)])
    return pairs


def arm(ctx, h: Host, pairs) -> tuple | None:
    """An arm with the session's token: TX_ARM_STATE's (state [3:0], reject reason [15:8]). On the emulator the supply
    and PA temperature set first (arm_sensors, h's session kept alive meanwhile, so the token in pairs stays the
    session's)."""
    arm_sensors(ctx, h)
    tok = need_token(ctx, h, pairs)
    st = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
    return None if st is None else (st & 0xF, st >> 8 & 0xFF)


def key_log_on(ctx) -> bool:
    if "key.log" not in ctx.endpoint.get("fixtures", []):
        return False
    ctx.fixture("key.log", action="start")
    return True


def tr_levels(o: dict) -> dict:
    pins = o.get("pins") or {}
    tr = o.get("tr_lines") or {}
    return {p: (pins[p].get("level") if p in pins else tr.get(p)) for p in RX_TR}


CONTROL = ("the positive control: the same sequence with the refused condition removed keys, so that the refusal is "
           "told from a radio that never keys (fw review of 5091f73, aef2105): " + M4)


def no_send(ctx, h: Host, label: str, log: bool):
    """Not keyed, T/R at RX, no bias (hw.observe), and no key-on in key.log since its start (where offered). While
    record tx bit 4 is 0 every such result is lock evidence ("no SEND: TX locked"), not evidence for the rule in the
    label: a TX-locked image keys nothing whatever the rule (fw review: on fw/v2 BoardRf::key never keys)."""
    from .t_cw import read_all
    if not tx_path(ctx, h):
        label = f"no SEND: TX locked (lock evidence, not the rule of '{label}')"
    ts = read(h, TX_STATE)
    ctx.eq(f"{label}: not keyed (TX_STATE bit 0)", None if ts is None else ts & 1, 0)
    if "hw.observe" in ctx.endpoint.get("fixtures", []):
        o = ctx.fixture("hw.observe") or {}
        ctx.eq(f"{label}: the T/R lines at their RX levels (hw.observe)", tr_levels(o), RX_TR)
        ch = (o.get("pa_dac") or {}).get("ch") or []
        bias = [ch[c - 1] if c - 1 < len(ch) else None for c in BIAS]  # pa_dac.ch holds entry c at index c - 1 (v1.3)
        ctx.check(f"{label}: the bias (hw.observe pa_dac.ch 2, 7, 8) zero or never written",
                  all(not v for v in bias), f"{bias}")
    if log:
        ons = [e for e in read_all(ctx)["key"] if e.get("on")]
        ctx.eq(f"{label}: key.log: no key-on (key with on 1)", len(ons), 0)


TX_TR = {"PF4": 0, "PF6": 1, "PC7": 1, "PH11": 1}  # the T/R lines at their TX levels (HIS 85, Keying: lines, levels; PROBABLE)
OUT_OF_RANGE_HZ = 12.5e6  # DUC0 outside every transmit range (no amateur band at 12.5 MHz)


def sends(ctx, h: Host, label: str) -> bool:
    """SEND on an image that keys: TX_STATE keyed, the T/R lines at their TX levels and a bias entry above 0
    (hw.observe). The positive control of the no-SEND halves (fw review of 5091f73, aef2105)."""
    ts = read(h, TX_STATE)
    ok = ctx.eq(f"{label}: keyed (TX_STATE bit 0)", None if ts is None else ts & 1, 1)
    o = ctx.fixture("hw.observe") or {}
    ok &= ctx.eq(f"{label}: the T/R lines at their TX levels (hw.observe)", tr_levels(o), TX_TR)
    ch = (o.get("pa_dac") or {}).get("ch") or []
    bias = [ch[c - 1] if c - 1 < len(ch) else None for c in BIAS]
    return ctx.check(f"{label}: a bias entry (hw.observe pa_dac.ch 2, 7, 8) above 0", any(bias), f"{bias}") and ok


def positive_control(ctx, label: str) -> bool | None:
    """CONTROL run where the image keys: the same sequence with the refused condition removed (TX_MODE_CLASS 1, DUC0
    at 192 ksps and 24 bits, PA enable, an arm, a new edge 10 ms or more after the confirmation) gives SEND (sends:
    TX_STATE keyed, the T/R lines at TX_TR, a bias entry above 0). None where TX stays locked (tx_path): CONTROL
    stays a part there; else whether it keyed (its checks recorded)."""
    with Host(ctx.net) as h:
        if not tx_path(ctx, h):  # before the session: on the emulator tb's simulated set written first
            return None
        pairs = up(h, pa=True, mode_class=1)
        st = arm(ctx, h, pairs)
        ok = ctx.check(f"{label}: armed (TX_ARM_STATE [3:0] = 1)", st is not None and st[0] == 1, f"{st}")
        if ok:
            radio_wait(ctx, 0.02)  # the edge 10 ms or more after the confirmation (B11.6a)
            ptt_edge(ctx, h)
            ok = sends(ctx, h, f"{label}: a PTT edge keys")
            release(h)
            radio_wait(ctx, 0.05)
        h.stop()
    return ok


def ptt_edge(ctx, h: Host):
    """A PTT 0 -> 1 edge on DUC0 = F_TX, held for EDGE_S of radio time."""
    h.keepalive(**dict(h.hp_kw, ptt=False))
    radio_wait(ctx, 0.02)
    h.keepalive(**dict(h.hp_kw, ptt=True))
    radio_wait(ctx, EDGE_S)


def release(h: Host):
    h.keepalive(**dict(h.hp_kw, ptt=False))


@test("T-A3-69", whole=True)  # the keyed half is an M4 part: no pass until it lights up
def t_a3_e01(ctx: Ctx):
    """A3.1a key rule: SEND and the T/R relay move only on an allowed request under a valid arm. Now: a PTT edge
    without an arm, and (TX locked) one after a refused arm, give no SEND. Under a valid arm, an edge before the
    confirmation, one with DUC0 outside the ranges in force, and the allowed request that keys: M4."""
    ctx.need("hw.observe")
    with Host(ctx.net) as h:
        pairs = up(h, mode_class=1)
        log = key_log_on(ctx)
        ptt_edge(ctx, h)
        no_send(ctx, h, "a PTT edge without an arm", log)
        release(h)
        if not tx_path(ctx, h):
            st = arm(ctx, h, pairs)
            ctx.check("TX locked: the arm is not accepted (TX_ARM_STATE [3:0] not 1)", st is not None and st[0] != 1,
                      f"{st}")
            log = key_log_on(ctx)
            ptt_edge(ctx, h)
            no_send(ctx, h, "TX locked: a PTT edge after the refused arm", log)
            release(h)
            h.stop()
            ctx.part("under a valid arm: no SEND before the confirmation or with DUC0 outside the ranges in force, "
                     "and SEND and the T/R relay on the allowed request: " + EMU_KEYS + LOCKED)
            ctx.part(CONTROL)
            return
        h.stop()
    valid_arm_halves(ctx)


def valid_arm_halves(ctx: Ctx):
    """T-A3-69 under a valid arm, on an image that keys: a PTT edge sent with the arm, before its confirmation (B11.6a:
    an edge counts from 10 ms after it), gives no SEND; one with DUC0 outside every transmit range gives no SEND; the
    allowed request (DUC0 in range, a new edge) gives SEND and the T/R relay at TX, the positive control."""
    from .p2 import regs
    arm_sensors(ctx)
    with Host(ctx.net) as h:
        up(h, mode_class=1)
        tok = need_token(ctx, h, [])
        h.send(PORT_REG, regs([(TX_ARM, tok ^ ARM_MAGIC)]))
        h.hp_kw = dict(h.hp_kw, ptt=True)
        h.keepalive(**h.hp_kw)  # the edge in the same burst: before the confirmation
        h.recv_alive(EDGE_S)  # the host read meanwhile (the drain audit), its keepalives holding the PTT
        no_send(ctx, h, "a PTT edge sent with the arm, before its confirmation", key_log_on(ctx))
        h.hp_kw = dict(h.hp_kw, ptt=False)
        release(h)
        h.recv_alive(0.05)
        st = read(h, TX_ARM_STATE)
        st = None if st is None else st & 0xF
        if st != 1:  # the arm of the burst not in force: arm again for the halves after
            a = arm(ctx, h, [])
            st = None if a is None else a[0]
            radio_wait(ctx, 0.02)  # the next edge 10 ms or more after the confirmation (B11.6a)
        if not ctx.check("armed for the halves after (TX_ARM_STATE [3:0] = 1)", st == 1, f"{st}"):
            h.stop()
            return
        h.hp_kw = dict(h.hp_kw, duc0_hz=OUT_OF_RANGE_HZ)
        ptt_edge(ctx, h)
        no_send(ctx, h, f"a PTT edge with DUC0 at {OUT_OF_RANGE_HZ / 1e6:g} MHz, outside the ranges in force",
                key_log_on(ctx))
        release(h)
        h.hp_kw = dict(h.hp_kw, duc0_hz=F_TX)
        radio_wait(ctx, 0.05)
        ptt_edge(ctx, h)
        sends(ctx, h, f"the allowed request (DUC0 {F_TX / 1e6:g} MHz, a new edge under the arm)")
        release(h)
        radio_wait(ctx, 0.05)
        h.stop()


def relay_moves(events: list[dict], after: int = 0) -> list[int]:
    """The t_us of every band relay move from after on: the model's "relay" entries or the emulator's raw "relay_word"
    (the TX low-pass bank, at each latch that changes it; emu 8 Dec)."""
    from .t_m3_rfpath import RELAY_MOVES
    return [e["t_us"] for e in events if e.get("kind") in RELAY_MOVES and e.get("t_us", 0) >= after]


def keyed_rows_path(ctx, label: str):
    """The keyed relay rows need rf.log and an image that keys (tx_path); else a Skip naming the emu-keys build."""
    ctx.need("rf.log")
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Skip(label + ": " + EMU_KEYS + LOCKED)


def pa10(ctx) -> int | None:
    """The TX low-pass relays' output enable now, hw.observe spi1_a.oe_PA10; 1 is its safe level (high: outputs disabled, Table
    A3-6b). None where hw.observe does not give it."""
    if "hw.observe" not in ctx.endpoint.get("fixtures", []):
        return None
    v = ((ctx.fixture("hw.observe") or {}).get("spi1_a") or {}).get("oe_PA10")
    return None if v is None else int(v)


def unkeyed_follow(ctx, p, t0: int, label: str):
    """T-A3-70's unkeyed half after DDC0 changes from t0 on (spec 3354b2c4): the RX band-pass segment
    follows DDC0 only once P-RF-1 maps the receive frequencies: judged where the build holds P-RF-1 and rf.log gives
    that receive state (the reference model's "relay"), else a part; the TX low-pass relays do not move while
    unkeyed where their output enable is held at its safe level: hw.observe spi1_a.oe_PA10 1 on the emulator."""
    from .t_proposed import board_held
    # the receive state in rf.log: the model's "relay" (one RF-path state, the receive one while unkeyed); the
    # emulator's rf.log has the TX low-pass word only (relay_word), no RX band-pass event
    if board_held(ctx, "P-RF-1") and ctx.kind == "refmodel":
        ctx.check(f"{label}: the receive state (RX band-pass segment) follows DDC0 (P-RF-1 held by the build)",
                  bool([e for e in p.events() if e.get("kind") == "relay" and e.get("t_us", 0) >= t0]),
                  f"{p.events()[-4:]}")
    else:
        ctx.part(f"{label}: the RX band-pass segment following DDC0: waits for P-RF-1 (no receive-frequency "
                 "mapping in this build or in tb's simulated set, which holds unit values only)")
    oe = pa10(ctx)
    if oe is None:
        ctx.part(f"{label}: the TX low-pass relays not moving while unkeyed: hw.observe gives no spi1_a.oe_PA10 here")
    else:
        ctx.eq(f"{label}: the TX low-pass relays' output enable (spi1_a.oe_PA10) held at its safe level (1), so they do not "
               "move while unkeyed (A3.1b; Table A3-6b)", oe, 1)


@test("T-A3-70")
def t_a3_e02(ctx: Ctx):
    """A3.1b on an image that keys (spec 3354b2c4): unkeyed, the RX band-pass segment follows DDC0 once P-RF-1
    maps the receive frequencies (else a part), and the TX low-pass relays do not move (spi1_a.oe_PA10 at its safe level);
    with DDC0 at 7.1 MHz, a PTT edge with DUC0 at 14.2 MHz (another tx_band entry) sets the relays first and keys no
    earlier than t_settle after the last move (relays switched and settled before SEND); after the unkey the same
    unkeyed half again."""
    from .t_m3_rfpath import F7, F14, TOL_US, Path, mark, t_settle_us
    keyed_rows_path(ctx, "the relays unkeyed, and their switch and settle before SEND")
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F7, duc=F7)
        try:
            t0 = mark(ctx)
            p.o.set(ddc0_hz=F14)
            p.o.idle(0.15)
            unkeyed_follow(ctx, p, t0, "unkeyed, DDC0 7.1 -> 14.2 MHz")
            p.o.set(ddc0_hz=F7)
            p.o.idle(0.15)
            t1 = mark(ctx)
            p.o.set(duc0_hz=F14, ptt=True)
            p.o.idle(0.15)
            ev = p.events()
            key = p.at("key", 1, t1)
            moves = relay_moves(ev, t1)
            ctx.check("a PTT edge with DUC0 on another tx_band entry: the relays set at the key", bool(moves) and
                      key is not None, f"relay moves {moves[:4]}, key {key}")
            # spec 77b16ffd (gate 297): SEND is PC7, PF6, PH11 until P-SYS-8; the order at the key waits for it
            ctx.part("a PTT edge on another tx_band entry: the relays switch and settle before SEND (t_settle): the "
                     "order at the key waits for P-SYS-8 to name SEND's line (spec 77b16ffd)")
            p.o.set(ptt=False)
            p.o.idle(0.2)
            t2 = mark(ctx)
            p.o.set(ddc0_hz=F14)
            p.o.idle(0.15)
            p.o.set(ddc0_hz=F7)
            p.o.idle(0.15)
            unkeyed_follow(ctx, p, t2, "after the unkey, DDC0 changed")
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.stop()
            h.stop()


DRIVE_CH = 1  # hw.trace pa_dac's channel field for the drive (A3.4; B10.8: the build's choice, 0086)
LIMITS_MW = (100_000, 50_000)  # L at the first key, then a lower LIMIT_FWD_POWER at the next (0085)
LIMIT_FWD_POWER = 0x0231


def capped_drive(limit_mw: int) -> int:
    """The drive P-PWR-1 maps L to (A3.4 item 4): tb's simulated P-PWR-1 is one set, drive 0 -> 0, 255 -> 150 W,
    linear between (encodings.py), so 100 W -> 170."""
    from .encodings import P4
    v = P4["P-PWR-1"]
    top_drive, top_mw = v[7], int.from_bytes(v[8:12], "big")
    return min(top_drive, round(limit_mw * top_drive / top_mw))


def drive_code(drive: int) -> int:
    """The emu-keys build's law from the drive to its 10-bit pa_dac code: drive x 1023 / 255 (fw-m3 through
    openg7250, 12 Dec: 170 -> 682). The law is the firmware's (B10.8); A3.4 bounds it: no higher than this."""
    return round(drive * 1023 / 255)


def drive_codes(events: list[dict], since_us: int) -> list[int]:
    """The nonzero drive codes written since since_us (hw.trace pa_dac events)."""
    return [int(e["value"]) for e in events if e.get("kind") == "pa_dac" and e.get("channel") == DRIVE_CH
            and e.get("t_us", 0) >= since_us and e.get("value")]


def keyed_codes(ctx, h: Host) -> dict:
    """The owner keys with PTT at drive 255 (High Priority byte 345, above any cap) once at each L of LIMITS_MW, SSB;
    {L: (keyed, the drive DAC codes of that key)}. hw.trace of this test, radio time from hw.observe."""
    from .p2 import TX_STATE as TS
    from .t_m3_atu import CLASS_SSB, Owner
    from .trace import load
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX, drive=255)
    o.setup(CLASS_SSB)
    out = {}
    for limit in LIMITS_MW:
        o.write([(LIMIT_FWD_POWER, limit)])
        t0 = int((ctx.fixture("hw.observe") or {}).get("t_us", 0))
        o.set(ptt=True)
        o.idle(0.1)
        ts = read(h, TS)
        o.set(ptt=False)
        o.idle(0.1)
        out[limit] = (None if ts is None else ts & 1, drive_codes(load(ctx.trace_file), t0))
    return out


@test("T-A3-71", whole=True)  # TX locked: the keyed half a part, so a skip; on an image that keys it is judged
def t_a3_e03(ctx: Ctx):
    """A3.4: at each key the drive code (hw.trace pa_dac) is no higher than the one P-PWR-1 maps the
    limit in force to; a lower LIMIT_FWD_POWER gives a lower code at the next key (0085). Unkeyed first, A3.6's safe
    state: the bias (hw.observe pa_dac.ch 2, 7 and 8) holds no drive (hw.observe; spec d5e64c7, Annex X3). The keyed half on
    an image that keys (the emu-keys build: tx_path writes tb's simulated set): the owner keys SSB with drive 255 (above
    the cap; the drive in force is the least of the host's, the cap and any REDUCE) at L 100 W, then 50 W; with tb's
    150 W P-PWR-1 and the build's law the codes are 682 (drive 170) and 341 (drive 85)."""
    ctx.need("hw.observe")
    with Host(ctx.net) as h:
        up(h, mode_class=1)
        no_send(ctx, h, "unkeyed, in a session with PA enable", False)
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        ctx.part("the drive DAC code at each key within the limit in force, and lower after a lower LIMIT_FWD_POWER: "
                 + EMU_KEYS + LOCKED)
        ctx.part(CONTROL)
        return
    ctx.need("hw.trace")
    if not ctx.trace_file:
        raise Skip("fixture:hw.trace (the drive DAC codes come from the trace of the test)")
    with Host(ctx.net) as h:
        got = keyed_codes(ctx, h)
        h.stop()
    top = {}
    for limit, (keyed, codes) in got.items():
        cap = drive_code(capped_drive(limit))
        label = f"L {limit // 1000} W, SSB, drive 255"
        if not ctx.eq(f"{label}: keyed (TX_STATE bit 0)", keyed, 1):
            continue
        top[limit] = max(codes) if codes else None
        ctx.check(f"{label}: the drive code (hw.trace pa_dac) no higher than P-PWR-1's map of L, {cap} (drive "
                  f"{capped_drive(limit)})", bool(codes) and max(codes) <= cap, f"codes written {codes[:8]}")
        if codes and max(codes) != cap:
            ctx.notes.append(f"{label}: the highest code {max(codes)}, below {cap} (A3.4 bounds it from above only)")
    a, b = (top.get(x) for x in LIMITS_MW)
    if a is not None and b is not None:
        ctx.check(f"a lower LIMIT_FWD_POWER ({LIMITS_MW[1] // 1000} W) gives a lower code at the next key", b < a,
                  f"{a} at {LIMITS_MW[0] // 1000} W, {b} at {LIMITS_MW[1] // 1000} W")


FEED_AMP = 0.05  # T-A3-72's DUC I&Q while keyed: non-zero, well below full scale (the drive code is the judged value)
T2_MC, HYST_MC = 60_000, 5_000  # tb's simulated T2 and its hysteresis (65 degC above it, 57 inside, 54 below)
REKEY_AFTER_S = 0.3  # radio s from an unkey to the next PTT edge: t_rf_off (30 ms) and t_settle (20 ms) well past
CAP_MW = 50_000  # P_swr = P_temp in tb's simulated P-PWR-2 (encodings.pwr2): drive 85, code 341
SWR_25 = dict(fwd_power_mw=10_000, rev_power_mw=1_837)  # SWR 2.5: above S1 (2.0), below S2 (3.0)
NORMAL_SENSORS = dict(pa_temp_mc=25_000, fwd_power_mw=0, rev_power_mw=0)


def code_at(events: list[dict], t_us: int) -> int | None:
    """The drive code (hw.trace pa_dac) in force at t_us: the last written at or before it (hw.trace)."""
    w = [(e["t_us"], int(e["value"])) for e in events if e.get("kind") == "pa_dac" and e.get("channel") == DRIVE_CH
         and e.get("t_us", 0) <= t_us]
    return max(w)[1] if w else None


def now_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


@test("T-A3-72")
def t_a3_e04(ctx: Ctx):
    """A3.4a fold-back caps on an image that keys (the emu-keys build; tx_path writes tb's simulated set), drive 255 at
    L 100 W, SSB: SWR 2.5 while keyed (sensor.set fwd and rev, while_keyed) lowers the drive DAC code to the one for
    P_swr (50 W: 341), held to the end of the transmission after the SWR falls back, and the next key starts uncapped
    (682); PA temperature 65 degC (above T2) lowers it to the code for P_temp, 57 degC (inside the hysteresis) keeps the
    cap, 54 degC (below T2 minus the hysteresis) lifts it, within the key. Codes in force from hw.trace."""
    for f in ("hw.observe", "sensor.set"):
        ctx.need(f)
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Skip("the fold-back cap on pa_dac while keyed (sensor.set or sensor.raw): " + EMU_KEYS + LOCKED)
    ctx.need("hw.trace")
    if not ctx.trace_file:
        raise Skip("fixture:hw.trace (the drive DAC codes come from the trace of the test)")
    from .p2 import radio_pause
    from .t_m3_atu import CLASS_SSB, Owner
    from .t_m3_faults import PaFilter, wait_radio
    from .trace import load
    full, cap = drive_code(capped_drive(LIMITS_MW[0])), drive_code(capped_drive(CAP_MW))
    steps = []  # (label, radio time at the end of the step, want: "cap" | "full")
    feed = None

    def step(label, want, secs=0.2):
        radio_pause(secs)
        steps.append((label, now_us(ctx), want))

    def sensor(**kv):
        for k, v in kv.items():
            ctx.fixture("sensor.set", name=k, value=v, while_keyed=k != "pa_temp_mc")
    try:
        with Host(ctx.net) as h:
            o = Owner(ctx, h)
            o.hp = dict(duc0_hz=F_TX, drive=255)
            o.setup(CLASS_SSB)
            o.write([(LIMIT_FWD_POWER, LIMITS_MW[0])])
            from .t_m3_caps import swr_outcome, swr_precondition, swr_s2_in_force
            s2 = swr_s2_in_force(h)  # the SWR row's (1), unkeyed (fw-m4, 30 Dec)
            # non-zero DUC I&Q for the whole keyed spell, as a PTT SSB host feeds it (fw-m3, 15 Dec, ek35: with no
            # samples commanding RF, the SWR injection's forward reading above P_rf_off was 'RF while not keyed' from
            # t_blank after the key, fault 10, A3.9a item 6; the second key then refused, arm dropped)
            from .t_m3_caps import iq_feed  # in emulated time (net.inject) on the emulator: openg7250, 15 Dec (ek35)
            feed = iq_feed(ctx, h, FEED_AMP).__enter__()
            o.set(ptt=True)
            o.idle(0.2)
            steps.append(("keyed, SWR 1", now_us(ctx), "full"))
            # keyed at each key (fw-m3, 15 Dec, ek35: drive 0 at all steps): tells 'not keyed' from 'keyed at drive 0';
            # every High Priority packet of this row carries drive 255 (byte 345, Owner.hp)
            ctx.eq("keyed at the first key, drive 255 sent (TX_STATE bit 0)", (read(h, TX_STATE) or 0) & 1, 1)
            # fw-m4 (30 Dec): the SWR row compares only with S2 in force, the power laws valid, forward above P_min,
            # keyed: read with the forward word alone first; not active, the two SWR steps a part, not a missed cap
            sensor(fwd_power_mw=SWR_25["fwd_power_mw"])
            o.idle(0.05)
            swr_pre = swr_precondition(ctx, h, SWR_25["fwd_power_mw"], s2, gap=lambda: o.idle(0.01))
            ctx.check("information (not judged): the SWR row's preconditions before SWR 2.5", True, swr_pre[1])

            def rekey():
                o.set(ptt=False)
                wait_radio(o, REKEY_AFTER_S)
                o.set(ptt=True)
                o.idle(0.2)
                return read(h, TX_STATE)
            swr_ok = swr_outcome(ctx, "SWR 2.5 while keyed: the SWR row", swr_pre, rekey)
            sensor(**SWR_25)
            o.idle(0.2)
            steps.append(("SWR 2.5 while keyed: capped at P_swr", now_us(ctx), "cap" if swr_ok else "inactive"))
            sensor(rev_power_mw=0)
            o.idle(0.2)
            steps.append(("SWR back to 1 in the same transmission: the cap held", now_us(ctx),
                          "cap" if swr_ok else "inactive"))

            o.set(ptt=False)
            # the unkey's sequence (t_rf_off, SEND released, T/R, t_settle) runs out in radio time before the next
            # PTT edge: an edge during it is refused, not latched (A3.1a, A3.9a item 3; fw-m3, 14 Dec, ek32: the
            # re-key about 60 ms of radio time after the unkey keyed nothing, drive 0)
            wait_radio(o, REKEY_AFTER_S)
            o.set(ptt=True)
            o.idle(0.2)
            steps.append(("the next key: uncapped", now_us(ctx), "full"))
            ctx.eq("keyed at the next key (TX_STATE bit 0)", (read(h, TX_STATE) or 0) & 1, 1)
            f = PaFilter(ctx, NORMAL_SENSORS["pa_temp_mc"])  # T2 acts on the filtered temperature (P-SEN-4)
            for t_mc, level, label, want in ((65_000, T2_MC, "65 degC (above T2): capped at P_temp", "cap"),
                                             (57_000, 58_000, "57 degC (inside the hysteresis): still capped", "cap"),
                                             (54_000, T2_MC - HYST_MC, "54 degC (below T2 minus the hysteresis): "
                                              "lifted", "full")):
                sensor(pa_temp_mc=t_mc)
                f.wait(o, t_mc, level, short_s=0.3)
                steps.append((label, now_us(ctx), want))
            o.set(ptt=False)
            feed.__exit__(None, None, None)
            feed = None
            o.idle(0.1)
            h.stop()
    finally:
        sensor(**NORMAL_SENSORS)
        if feed is not None:
            feed.__exit__(None, None, None)
    ev = load(ctx.trace_file)
    for label, t, want in steps:
        c = code_at(ev, t)
        if want == "inactive":  # the SWR row not active (a part above): not judged
            continue
        if want == "cap":
            ctx.check(f"{label}: the drive DAC code at most {cap} (P-PWR-1's map of 50 W)", c is not None and 0 < c <= cap,
                      f"code {c}")
        else:
            ctx.check(f"{label}: the drive DAC code above the cap's {cap}, at most {full}", c is not None and cap < c <= full,
                      f"code {c}")


FWD_INSIDE_MW, FWD_OVER_MW = 50_000, 150_000  # the coupler's reading while keyed: inside L 100 W, above it
UNKEY_AFTER_REDUCE_US = (200_000, 210_000)  # Table A3-2 forward power: UNKEY 200-210 ms after the REDUCE (6c5f83f1)
TRACE_TOL_US = 2_000  # the trace's time resolution on the emulator, as T-A3-80's TOL_US
TX_REDUCE_BIT = 2  # TX_STATE bit 2: REDUCE in force (Table A3-2)


def reduce_and_unkey_us(events: list[dict], since_us: int, guard_us: int = 0) -> tuple[int | None, int | None]:
    """From hw.trace since a key: the REDUCE's start, the first drive code (hw.trace pa_dac) written above 0 but below
    the key's first code, and the UNKEY: the first time after it with the bias (pa_dac.ch 2, 7, 8) all at 0, less
    guard_us. The bias reaches 0 at RF gone, after the unkey's RF off (A3.9a item 1's order: RF off, RF gone, SEND
    released, then T/R, the bias and the TX low-pass relays), and on a guard-time build RF gone is t_rf_off after the unkey (fw-m3,
    13 Dec, ek23: the UNKEY 200 ms after the REDUCE, the bias at 0 at 232.1 ms, t_rf_off 30 ms): guard_us is t_rf_off
    there, else 0."""
    from .trace import bias_zero_at
    codes = sorted((e["t_us"], int(e["value"])) for e in events if e.get("kind") == "pa_dac"
                   and e.get("channel") == DRIVE_CH and e.get("t_us", 0) >= since_us and e.get("value"))
    if not codes:
        return None, None
    t_r = next((t for t, v in codes if v < codes[0][1]), None)
    off = None if t_r is None else bias_zero_at(events, t_r)
    return t_r, None if off is None else off - guard_us


def judge_unkey_73(ctx, t_r: int, t_u: int | None, guard: int, log: dict | None, events: list | None = None) -> None:
    """T-A3-73 above L (f4b990b6): UNKEY is RF off (key.log's rf list) 200 to 210 ms after the REDUCE started, and SEND
    (PC7, PF6, PH11 back at RX in hw.trace, spec 8686ac46) t_rf_off to t_rf_off + 10 ms after it, on a guard-time build
    (B10.5). Without the rf list
    both are a part, and the bias at 0 (less t_rf_off) after the REDUCE is information."""
    from .t_a3_81 import first_off
    lo, hi = UNKEY_AFTER_REDUCE_US
    if not (log and log.get("has_rf")):
        ctx.part("above L: UNKEY (RF off) after the REDUCE and SEND after RF gone: need key.log's rf list (RF off on "
                 "the radio's clock; f4b990b6)")
        d = None if t_u is None else t_u - t_r
        ctx.check(f"information (not judged): above L, the bias 2, 7, 8 at 0{f' less t_rf_off {guard // 1000} ms' if guard else ''} "
                  "after the REDUCE started", True, "none" if d is None else f"{d / 1000:.1f} ms")
        return
    rf = first_off(log["rf"], t_r)
    d = None if rf is None else rf - t_r
    key_off = first_off(log["key"], t_r)
    if d is not None and d < lo - TRACE_TOL_US and (key_off is None or key_off > rf):
        # key.log's rf off also comes when the drive goes back to 0 (emu 97d83f09): a REDUCE that takes the drive to 0
        # while keyed gives it before the UNKEY, which then shows no RF off of its own
        d0 = next((e["t_us"] for e in sorted(events or [], key=lambda e: e.get("t_us", 0))
                   if e.get("kind") == "pa_dac" and e.get("channel") == DRIVE_CH and e.get("t_us", 0) >= t_r
                   and not e.get("value")), None)
        ctx.notes.append(f"T-A3-73: key.log rf off at {rf} us, {d / 1000:.1f} ms after the REDUCE started ({t_r} us), "
                         f"with the key still on (key off at {key_off} us); the drive went to 0 at "
                         f"{d0} us{'' if d0 is None else f', {(d0 - t_r) / 1000:.1f} ms after the REDUCE'}: the REDUCE's "
                         "drive 0, before the UNKEY")
        ctx.part("above L: UNKEY's RF off and SEND after it: RF was off by the REDUCE's drive 0 before the UNKEY "
                 "(key.log rf), so the UNKEY has no RF-off moment of its own")
        return
    ctx.check(f"above L: UNKEY, RF off {lo // 1000} to {hi // 1000} ms after the REDUCE started (key.log rf; Table "
              f"A3-2; trace tolerance {TRACE_TOL_US // 1000} ms)",
              d is not None and lo - TRACE_TOL_US <= d <= hi + TRACE_TOL_US,
              "no RF off after the REDUCE" if d is None else f"{d / 1000:.1f} ms")
    if not guard:
        ctx.part("above L: SEND after RF gone on a threshold-mode build (within 10 ms of the first reading below "
                 "P_rf_off) is not judged here")
        return
    from .t_a3_81 import send_released_at
    # SEND (spec 8686ac46, until P-SYS-8): PC7, PF6, PH11 back at RX (hw.trace), not key.log's key off (chain A's T/R
    # bit 7, a T/R relay or PA-enable line, HIS 85, ordered with the relays, A3.9a)
    send = None if rf is None else send_released_at(events or [], rf)
    e = None if send is None else send - rf
    ctx.check(f"above L: SEND (PC7, PF6, PH11 back at RX) released {guard // 1000} to {guard // 1000 + 10} ms (t_rf_off "
              "to + 10 ms) after RF off (hw.trace after key.log's rf off; B10.5)",
              e is not None and guard <= e <= guard + 10_000,
              "no SEND after RF off" if e is None else f"{e / 1000:.1f} ms")


def status_fwd_raw(got) -> list[int]:
    """The forward power raw words (High Priority status bytes 14-15, Table B9-1) of the status packets in got."""
    from .p2 import PORT_DDC as PORT_STATUS  # High Priority status, radio port 1025 (B9.2)
    return [d[14] << 8 | d[15] for p, d, _ in got if p == PORT_STATUS and len(d) >= 16]


def fwd_raw_mgmt(ctx) -> int | None:
    """GET_SENSORS_RAW's forward power word (kind 0, index 0; 0098), quietly: None where not answered."""
    import struct
    from .mgmt import Mgmt
    try:
        with Mgmt(ctx.net) as c:
            r = c.req("GET_SENSORS_RAW")
        pl = r["payload"] if r and r.get("status") == 0 else b""
        for i in range(pl[4] if len(pl) > 4 else 0):
            kind, idx, raw, _t = struct.unpack_from(">BBHI", pl, 5 + 8 * i)
            if (kind, idx) == (0, 0):
                return raw
    except (OSError, KeyError, struct.error):
        pass
    return None


def fwd_diag_note(ctx, fwd_mw: int, words: list[int], mgmt_raw, ts_keyed, ts_end, lim) -> None:
    """T-A3-73's evidence of the forward reading (fw-m3, 13 Dec: no fault in the code, the image may never have read
    the word): the words injected and read, keyed or not, L read back."""
    from .encodings import sim_raw
    try:
        want = sim_raw("fwd_power_mw", fwd_mw)
    except Exception:  # noqa: BLE001 (a note, never a check)
        want = None
    seen = sorted(set(words))
    ctx.notes.append(
        f"forward {fwd_mw // 1000} W held keyed: sensor.set raw {want}; status bytes 14-15 (forward raw word) over the "
        f"hold: {len(words)} packets, first {words[:3]}, last {words[-3:]}, distinct {seen[:8]}"
        f"{'...' if len(seen) > 8 else ''}; GET_SENSORS_RAW forward (kind 0) during the hold {mgmt_raw}; TX_STATE "
        f"bit 0 after {KEYED_DIAG_S:g} s {None if ts_keyed is None else ts_keyed & 1} and at the hold's end "
        f"{None if ts_end is None else ts_end & 1}; LIMIT_FWD_POWER read back {lim} (written {LIMITS_MW[0]})")


KEYED_DIAG_S = 0.1
HOLD_OPTION = "follow_drive"  # sensor.set's option (emu/bench eaf2e287): false holds the reading while keyed


def holds_while_keyed(ctx) -> bool:
    """Whether the endpoint offers a forward reading that holds while keyed whatever the drive: sensor.set's
    follow_drive in fixture_options (emu/bench eaf2e287; its default, true, is the old rule: the reading follows the
    drive, so after the REDUCE steps the drive to 0 the reading falls back inside L and the image rightly cancels the
    UNKEY, Table A3-2; openg7250, 15 Dec). Not an emulator: the reading is the set value while keyed, as asked."""
    if ctx.kind != "emulator":
        return True
    return HOLD_OPTION in ((ctx.endpoint.get("fixture_options") or {}).get("sensor.set") or [])
FWD_AFTER_KEY_S = 0.05  # the reading set this long after the PTT, the key in place (T-A3-72: 0.2)


def keyed_with_fwd(ctx, h: Host, fwd_mw: int, secs: float, diag: bool = False,
                   hold: bool = False) -> tuple[int, int | None]:
    """The owner keys SSB at drive 255 with L 100 W (the bench's quiet DUC I&Q feed, I 64 LSB, from the PTT on), then,
    keyed, the coupler reads fwd_mw (sensor.set while_keyed) for secs of radio time: (the key's radio time from
    hw.observe, TX_STATE read while still on PTT); the reading back to 0 before the bench unkeys. The reading comes
    after the key, as T-A3-72's: a reading set before the key is in force from the image's first keyed reading on
    (1aa884f7-emu-keys: the forward reading (raw 2048), set before the key, was read 0.4 ms after it and taken as RF
    while not keyed, fault 10, an image bug fw-m3 fixed in 4339a582; emu honours while_keyed with raw). diag: the
    evidence of the reading in the notes (fwd_diag_note): the status packets' forward word over the hold,
    GET_SENSORS_RAW's, TX_STATE bit 0 early and at the end, LIMIT_FWD_POWER read back. hold: the reading holds while
    keyed whatever the drive (sensor.set follow_drive false, emu/bench eaf2e287), the caller having checked that the
    endpoint offers it (holds_while_keyed)."""
    from .p2 import TX_STATE as TS
    from .t_m3_atu import CLASS_SSB, HP_EVERY_S, Owner
    o = Owner(ctx, h)
    o.hp = dict(duc0_hz=F_TX, drive=255)
    o.setup(CLASS_SSB)
    o.write([(LIMIT_FWD_POWER, LIMITS_MW[0])])
    t0 = int((ctx.fixture("hw.observe") or {}).get("t_us", 0))
    o.set(ptt=True)
    o.idle(FWD_AFTER_KEY_S)
    extra = {HOLD_OPTION: False} if hold else {}
    ctx.fixture("sensor.set", name="fwd_power_mw", value=fwd_mw, while_keyed=True, **extra)
    if not diag:
        o.idle(secs)
    else:
        from .p2 import Elapsed
        got = []

        from .p2 import PORT_REG, parse_regs
        dropped = []

        def unkeyed(g):
            return any(p == PORT_REG and any(a == TS and not v & 1 for a, v in parse_regs(d)) for p, d, _ in g)

        def hold(s):
            # the image's own UNKEY (above L, 200 ms after the REDUCE) shows as a TX_STATE push: the reading is
            # dropped at once, so no forward power stays after the unkey for longer than t_blank (10 ms in the
            # simulated set), which would rightly be RF while not keyed (fw-m3, 13 Dec, ek23: fault 10)
            e = Elapsed(s)
            while e.more():
                h.keepalive(**o.hp)
                chunk = h.recv(min(HP_EVERY_S, e.left()), until=unkeyed)
                got.extend(chunk)
                if not dropped and unkeyed(chunk):
                    ctx.fixture("sensor.set", name="fwd_power_mw", value=0)
                    dropped.append(True)

        hold(KEYED_DIAG_S)
        ts_k = read(h, TS)
        mgmt_raw = fwd_raw_mgmt(ctx)
        hold(max(secs - KEYED_DIAG_S, 0.0))
    ts = read(h, TS)
    if diag:
        fwd_diag_note(ctx, fwd_mw, status_fwd_raw(got), mgmt_raw, ts_k, ts, read(h, LIMIT_FWD_POWER))
    ctx.fixture("sensor.set", name="fwd_power_mw", value=0)  # no reading left for the unkey
    o.set(ptt=False)
    o.idle(0.1)
    return t0, ts


@test("T-A3-73")
@item4_after("T-A3-73")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_a3_e05(ctx: Ctx):
    """A3.4c on an image that keys (the emu-keys build; tx_path writes tb's simulated set): the coupler gives a
    forward-power reading while keyed (sensor.set fwd_power_mw, while_keyed, raw where the endpoint takes raw). Inside
    L (50 W at L 100 W): still keyed, no REDUCE (TX_STATE bit 2). Above L (150 W): REDUCE, the drive DAC code lowered
    (hw.trace), and as the reading stays over, UNKEY 200 to 210 ms after the REDUCE started (Table A3-2, spec 6c5f83f1):
    RF off (key.log's rf list) in that window and SEND released t_rf_off to t_rf_off + 10 ms after it (f4b990b6, B10.5;
    without the rf list a part), and TX_STATE unkeyed with REDUCE reported (held to the next request).
    The 150 W reading holds while keyed whatever the drive (sensor.set follow_drive false): a reading that follows the
    drive falls inside L once the REDUCE steps the drive to 0 and the UNKEY is rightly cancelled (openg7250, 15 Dec:
    the image at 0 drive in 39 ms). An emulator without the option: the 150 W half a part that names it."""
    for f in ("hw.observe", "sensor.set"):
        ctx.need(f)
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Skip("REDUCE and UNKEY after a forward-power reading above L while keyed: " + EMU_KEYS + LOCKED)
    ctx.need("hw.trace")
    if not ctx.trace_file:
        raise Skip("fixture:hw.trace (the REDUCE and UNKEY times come from the trace of the test)")
    from .trace import load
    try:
        with Host(ctx.net) as h:
            _, ts = keyed_with_fwd(ctx, h, FWD_INSIDE_MW, 0.3)
            ctx.eq(f"forward power {FWD_INSIDE_MW // 1000} W inside L {LIMITS_MW[0] // 1000} W: keyed, no REDUCE "
                   "(TX_STATE bits 0, 2)", None if ts is None else (ts & 1, ts >> TX_REDUCE_BIT & 1), (1, 0))
            h.stop()
        if not holds_while_keyed(ctx):
            ctx.part(f"forward power {FWD_OVER_MW // 1000} W above L: REDUCE, then UNKEY 200 to 210 ms after it: needs "
                     f"a reading that holds while keyed whatever the drive, sensor.set {HOLD_OPTION} false (emu/bench "
                     f"eaf2e287), not in this endpoint's fixture_options")
            return
        keylog = "key.log" in ctx.endpoint.get("fixtures", [])
        if keylog:
            ctx.fixture("key.log", action="start")  # RF off and SEND on the radio's clock (f4b990b6)
        with Host(ctx.net) as h:
            t0, ts = keyed_with_fwd(ctx, h, FWD_OVER_MW, 0.5, diag=True, hold=True)
            ctx.eq(f"forward power {FWD_OVER_MW // 1000} W above L: unkeyed, REDUCE reported (TX_STATE bits 0, 2)",
                   None if ts is None else (ts & 1, ts >> TX_REDUCE_BIT & 1), (0, 1))
            h.stop()
        from .t_m3_rfpath import t_rf_off_us
        from .t_reset_rf import guard_time_build
        guard = t_rf_off_us(ctx) if guard_time_build(ctx) else 0
        events = load(ctx.trace_file)
        t_r, t_u = reduce_and_unkey_us(events, t0, guard)
        ctx.check("above L: REDUCE, the drive code lowered while keyed (hw.trace pa_dac)", t_r is not None,
                  "no lower drive code after the key's first")
        log = None
        if keylog:
            from .t_a3_81 import keylog_read, keep_log
            log = keylog_read(ctx)
            ctx.fixture("key.log", action="stop")
            ctx.data["key.log"] = keep_log(log)
        if t_r is not None:
            judge_unkey_73(ctx, t_r, t_u, guard, log, events)
    finally:
        ctx.fixture("sensor.set", name="fwd_power_mw", value=0)


@test("T-A3-74")  # the register half is judged now: a pass with the keyed half (M4) as a part
def t_a3_e06(ctx: Ctx):
    """A3.6a: after a session end and after a takeover, the values of Table A3-4 are in force for the next session:
    PA enable cleared (TX_STATE bit 4, PA disabled), TX_MODE_CLASS 0, KEYED_TIMEOUT 500 ms; the new owner's PTT edge
    gives no SEND until it sets PA enable again. That it keys once set again: M4. Not whole: the values of Table A3-4
    come from register answers, real evidence while TX is locked, so the test passes with the keyed half as a part;
    its "no SEND" checks stay lock evidence (no_send)."""
    ctx.need("hw.observe")
    for how in ("a session end (watchdog)", "a takeover"):
        with Host(ctx.net) as a:
            up(a, mode_class=1)
            a.write([(KEYED_TIMEOUT, 100)])
            got = (read(a, TX_MODE_CLASS), read(a, KEYED_TIMEOUT))
            if not ctx.eq(f"{how}: the first owner's TX_MODE_CLASS 1 and KEYED_TIMEOUT 100 in force", got, (1, 100)):
                a.stop()
                continue
            if how.startswith("a session end"):
                a.running = False
                radio_wait(ctx, 1.5)  # no C&C: the watchdog ends the session
            with Host(ctx.net) as b:  # another source port: another host (a takeover while A's session runs)
                b.send(PORT_HP, high_priority(run=True, duc0_hz=F_TX))  # a run bit alone: no General packet
                b.running, b.hp_kw = True, dict(duc0_hz=F_TX)
                b.recv(0.15)
                ts = read(b, TX_STATE)
                ctx.eq(f"after {how}: PA enable cleared (TX_STATE bit 4, PA disabled = 1)",
                       None if ts is None else ts >> 4 & 1, 1)
                ctx.eq(f"after {how}: TX_MODE_CLASS 0", read(b, TX_MODE_CLASS), 0)
                ctx.eq(f"after {how}: KEYED_TIMEOUT 500 ms", read(b, KEYED_TIMEOUT), 500)
                log = key_log_on(ctx)
                ptt_edge(ctx, b)
                no_send(ctx, b, f"after {how}: the new owner's PTT edge before PA enable is set again", log)
                release(b)
                if tx_path(ctx, b):  # the positive control: PA enable set again, an arm, a new edge keys
                    pairs = up(b, pa=True, mode_class=1)
                    st = arm(ctx, b, pairs)
                    if ctx.check(f"after {how}: the new owner armed (TX_ARM_STATE [3:0] = 1)", st is not None and
                                 st[0] == 1, f"{st}"):
                        radio_wait(ctx, 0.02)  # the edge 10 ms or more after the confirmation (B11.6a)
                        ptt_edge(ctx, b)
                        sends(ctx, b, f"after {how}: the new owner's PTT edge once PA enable is set again")
                        release(b)
                        radio_wait(ctx, 0.05)
                else:
                    ctx.__dict__["_a3_74_locked"] = True
                b.stop()
            a.running = False
    if ctx.__dict__.pop("_a3_74_locked", False):
        ctx.part("the new owner's PTT edge keys once it sets PA enable again: " + EMU_KEYS + LOCKED)
        ctx.part(CONTROL)


SEND_NOTE = "SEND on the emulator is PC7, PF6, PH11 until P-SYS-8 (spec 77b16ffd), read from hw.trace"


def send_release(ctx, after_us: int) -> int | None | bool:
    """The emulator's SEND release from after_us on (spec 77b16ffd): the first time all three of PC7, PF6, PH11 are
    back at RX (hw.trace, trace.send_line_changes); None if none; False without hw.trace."""
    if not ctx.trace_file:
        return False
    from .trace import load, send_line_changes
    return next((t for t, v in send_line_changes(load(ctx.trace_file)) if v == 0 and t >= after_us), None)


def moves_at(ev: list[dict], t0: int) -> list[int]:
    """T-A3-75's relay moves from t0 on: the low-pass word and chain A's T/R bit 7 (rf.log key 0), sorted."""
    return sorted(e["t_us"] for e in ev if e.get("t_us", 0) >= t0 and (
        e.get("kind") == "relay_word" or (e.get("kind") == "key" and e.get("value") == 0)))


def release_seq(ctx, rel) -> tuple:
    """The write number (hw.trace seq, emu f3857a77) of SEND's release at rel (send_release), and the trace: (seq or
    None, events); (None, []) without hw.trace or a release."""
    if not ctx.trace_file or rel in (None, False):
        return None, []
    from .trace import load, send_line_changes
    try:
        tr = load(ctx.trace_file)
    except OSError:
        return None, []
    return next((q for t, v, q in send_line_changes(tr, with_seq=True) if v == 0 and t == rel), None), tr


def first_index(events: list[dict], kind: str, value=None, after: int = 0) -> int | None:
    """The position in rf.log's order (the emulator's fixed order within one command: rf 0, relay_word, key,
    tr_lines, tr, rf 1) of the first event of kind (and value) from after on."""
    return next((i for i, e in enumerate(events) if e.get("kind") == kind and e.get("t_us", 0) >= after
                 and (value is None or e.get("value") == value)), None)


@test("T-A3-75")
@item4_after("T-A3-75")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_a3_e07(ctx: Ctx):
    """A3.9 on an image that keys (the emu-keys build; Path writes tb's simulated set through route_or_block): keyed
    on 14.2 MHz, a DUC0 retune to 7.1 MHz (another tx_band entry) releases the key (rf.log key 0) before the first
    low-pass relay word changes (relay_word), in rf.log's order, with TX_STATE reason 6; keyed again, an Alex word
    change writes no relay word and keeps the key."""
    from .t_m3_rfpath import F7, F14, Path, alex, mark
    from .trace import later_in_same_us
    ctx.need("rf.log")
    with Host(ctx.net) as h:
        keys = tx_path(ctx, h)
        h.stop()
    if not keys:
        raise Skip("SEND released before the relays on a keyed retune (reason 6), no relay write from an Alex word "
                   "change while keyed: " + EMU_KEYS + LOCKED)
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            if not ctx.eq("keyed on 14.2 MHz", (read(h, TX_STATE) or 0) & 1, 1):
                return
            t0 = mark(ctx)
            p.o.set(duc0_hz=F7)
            p.o.idle(0.15)
            ev = p.events()
            rel = send_release(ctx, t0)
            same_us = rel not in (None, False) and bool(moves_at(ev, t0)) and moves_at(ev, t0)[0] == rel
            rel_seq, tr = release_seq(ctx, rel) if same_us else (None, [])  # the trace read only for a tie
            # the relays of A3.9a, the low-pass word, and chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85,
            # rf.log key 0) ordered with them, in a later write than SEND's release (spec 77b16ffd; gate 297: the same
            # t_us is not after it)
            moves = moves_at(ev, t0)
            if rel is False:
                ctx.part(f"a keyed retune to another tx_band entry: SEND released before any relay moves: {SEND_NOTE}; "
                         "no hw.trace for this test")
            else:
                ctx.check("a keyed retune to another tx_band entry: SEND released (PC7, PF6, PH11 back at RX) before "
                          "any relay moves (the low-pass word; chain A's T/R bit 7 ordered with them), "
                          "in a later write",
                          rel is not None and (not moves or moves[0] > rel
                                               or moves[0] == rel and later_in_same_us(tr, rel, rel_seq)),
                          f"SEND released at {rel} (seq {rel_seq}), the first relay move at "
                          f"{moves[0] if moves else None} us (a later write in the same us by hw.trace's seq counts as "
                          "after it, emu f3857a77)")
            ts = read(h, TX_STATE)
            ctx.eq("and TX_STATE unkeyed with reason 6 ([23:16])", None if ts is None else (ts & 1, ts >> 16 & 0xFF),
                   (0, 6))
            p.o.set(ptt=False, duc0_hz=F14)
            p.o.idle(0.15)
            p.o.set(ptt=True)
            p.o.idle(0.1)
            t1 = mark(ctx)
            alex(p)
            p.o.idle(0.15)
            ctx.eq("an Alex word change while keyed: no relay word written", [e for e in p.events()
                   if e.get("kind") == "relay_word" and e.get("t_us", 0) >= t1], [])
            ctx.eq("and the key kept", (read(h, TX_STATE) or 0) & 1, 1)
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.stop()
            h.stop()


BANDS_HZ = (3.6e6, 7.1e6, 10.12e6, 14.2e6, 18.1e6, 21.2e6, 24.94e6, 28.5e6)  # one frequency in each tx_band entry
RETUNES = 1000  # the row's count; params retunes for a shorter run (noted)
HOLD_MARGIN_S = 0.02  # T-A3-76: keyed this long past the key's bound before the next retune
T_STEP_US = 1_000  # 0153 (a): the firmware's own step from RF gone to the relay command, in A3.9a item 3's bound
RELEASE_GAP_S = 0.005  # T-A3-76: from the release to the new edge (openg7250, 27 Dec: 2 ms arrived at once on emu)
QUIET_S = 0.006  # and no PTT-1 packet in this long before the release, so the last is >= 10 ms before the edge (B11.6a)


def moves_before(events: list[dict], t_us: int) -> int:
    """The relay word's changes in rf.log before t_us (the learning keys')."""
    ws = [e.get("value") for e in sorted(events, key=lambda e: e.get("t_us", 0))
          if e.get("kind") == "relay_word" and e.get("t_us", t_us) < t_us]
    return sum(1 for a, b in zip(ws, ws[1:]) if a != b)


def learn_band_words(p, freqs) -> dict:
    """On the emulator: each band's low-pass word as Path.learn finds a tx_band entry's (a short PTT key with DUC0 in
    the band, the relay_word in force after the unkey), for T-A3-76's coverage where the keys do not map to the retunes
    one to one; DUC0 back. Elsewhere {}."""
    from .t_m3_rfpath import LEARN_KEY_S, LEARN_S
    if not p.emu():
        return {}
    words, duc0 = {}, p.o.hp.get("duc0_hz")
    for f in freqs:
        p.o.set(duc0_hz=f, ptt=True)
        p.o.idle(LEARN_KEY_S)
        p.o.set(ptt=False)
        p.o.idle(LEARN_S)
        rw = [e for e in p.raw_events() if e.get("kind") == "relay_word"]
        words[f] = rw[-1]["value"] if rw else None
    p.o.set(duc0_hz=duc0)
    p.o.idle(LEARN_S)
    return words


def retune_hold_s(ctx) -> float:
    """T-A3-76's keyed hold per retune (openg7250's go, 26 Dec, in place of 100 ms): A3.9a item 3's bound, t_rf_off +
    t_settle, plus HOLD_MARGIN_S, so each key has finished (SEND asserted) before the next unkey; on a target whose
    relays wait out their settle before a re-command (the model's --relays settle, item 3a) one t_settle more, the
    return's own settle before the switch."""
    from .t_m3_rfpath import t_rf_off_us, t_settle_us
    settle = t_settle_us(ctx) * (2 if (ctx.endpoint.get("model") or {}).get("relays") == "settle" else 1)
    return (t_rf_off_us(ctx) + T_STEP_US + settle) / 1e6 + HOLD_MARGIN_S  # 0153 (a): t_step in the bound


def send_asserts(events: list[dict], lines=None, kind: str = "send") -> list[int]:
    """The times SEND went asserted (0 to 1): the emulator's three lines (lines, trace.send_line_changes) where given,
    else rf.log's `kind` (the model's send)."""
    seq = lines if lines is not None else [(e.get("t_us", 0), e.get("value")) for e in events if e.get("kind") == kind]
    out, prev = [], 0
    for x in sorted(seq, key=lambda x: x[0]):  # (t, v) or send_line_changes(with_seq)'s (t, v, seq)
        t, v = x[0], x[1]
        if v == 1 and prev != 1:
            out.append(t)
        prev = v
    return out


LATCH_LEAD_US = 100  # a window from the key latch opens this far before it: SEND comes 0 to 21 us before the latch (emu)
EDGE_GAP_US = 10_000  # B11.6a: a 0->1 of the PTT bit less than 10 ms after the last packet with it at 1 is ignored


def hp_ptt_events(hp: list[dict]) -> list[dict]:
    """key.log's hp entries (every High Priority packet on the radio's clock, b4 bit 1 the PTT bit) as T-A3-76's
    events: ptt_edge at each 0->1 (value 1 where B11.6a accepts it: EDGE_GAP_US or more after the last packet with the
    bit at 1, else 0, ignored), ptt_release at each 1->0. The emulator's rf.log has neither (emu f3857a77: only 697
    key latches for 1001 retunes; a key that never latches leaves no rf.log start)."""
    out, ptt, last1 = [], False, None
    for e in sorted(hp, key=lambda e: e.get("t_us", 0)):
        t, now = e.get("t_us", 0), bool(int(e.get("b4") or 0) & 0b10)
        if now and not ptt:
            out.append(dict(kind="ptt_edge", t_us=t, value=int(last1 is None or t - last1 >= EDGE_GAP_US), src="hp"))
        elif ptt and not now:
            out.append(dict(kind="ptt_release", t_us=t, value=1, src="hp"))
        if now:
            last1 = t
        ptt = now
    return out


def key_starts(events: list[dict]) -> tuple[list[int], str]:
    """Each key's own start for T-A3-76's windows (gate 359 F1): the accepted PTT edges (ptt_edge 1: rf.log's on the
    model, key.log hp's on the emulator, hp_ptt_events) where present, else the image's key latch (rf.log key 1,
    chain A's T/R bit 7), whose window opens LATCH_LEAD_US before it (key_windows). (the times, the source named)."""
    edges = [e for e in events if e.get("kind") == "ptt_edge" and e.get("value") == 1]
    if edges:
        src = "key.log hp PTT edges" if any(e.get("src") == "hp" for e in edges) else "rf.log ptt_edge"
        return sorted(e["t_us"] for e in edges), src
    return (sorted(e["t_us"] for e in events if e.get("kind") == "key" and e.get("value") == 1),
            f"rf.log key 1, the window from {LATCH_LEAD_US} us before it")


RELEASE_UNKEY_US = 10_000  # gate 363 N1: the unkey (RF off) within 10 ms of the PTT release as the radio saw it


PAIR_US = 1_000  # a release less than this before its edge (key.log hp): the bench's pair, both in the buffer at once
UNKEY_TR_US = 5_000  # a T/R return this soon after a SEND release is that unkey's own step (A3.9a), no refusal


def send_releases(events: list[dict], lines=None, kind: str = "send") -> list[int]:
    """The times SEND was released (1 to 0): the emulator's three lines (lines) where given, else rf.log's `kind`."""
    seq = lines if lines is not None else [(e.get("t_us", 0), e.get("value")) for e in events if e.get("kind") == kind]
    out, prev = [], 0
    for x in sorted(seq, key=lambda x: x[0]):
        t, v = x[0], x[1]
        if v == 0 and prev == 1:
            out.append(t)
        prev = v
    return out


def key_windows(events: list[dict], asserts: list[int], hold_us: int,
                releases: list[int] | None = None, rf_offs: list[int] | None = None) -> tuple[list[int], list[tuple]]:
    """Gate 359 F1: each key matched to its own window [start, start + hold_us] (key_starts), one SEND assertion in it;
    an assertion outside every window counts for none. The keys without one, classed: "coalesced" (no unkey, rf 0 or
    key 0, since the key before: the bench's 2 ms PTT pair seen as one; gate 363 N1: where rf.log notes the release,
    ptt_release (the model), only with no release seen there; a release seen with RF off or the key latch released
    within RELEASE_UNKEY_US after it is a slow but correct unkey, classed on; without that unkey "unreleased", its
    time before the start; a release less than PAIR_US before its edge is the bench's pair, coalesced, as both entered
    the socket buffer at once: emu 07d02618-ek key 9), "late" (an assertion after the window, before the next key: its
    time after the start; tested before "dropped"), "dropped" (rf.log key_refused, the model's note of item 3's
    refusal, or the T/R relay back at RX, tr 0, inside the window with no SEND, but not within UNKEY_TR_US after a SEND
    release, `releases`: that is the previous key's unkey, T/R back after SEND's release, which on emu-keys falls
    about 31 ms into the next key's window; A3.9a item 3's bounded wait; its time after the start), "never". (the
    starts, [(index, start, class, time after the start or None)])."""
    if releases is None:
        releases = send_releases(events)
    # 0153 (a): each key's window from the later of its edge and the unkey before it (RF off, B10.5): a press that
    # arrives with the release (the next frequency) is judged from the RF off, which then comes after the edge
    offs = sorted(rf_offs if rf_offs is not None else
                  [e["t_us"] for e in events if e.get("kind") == "rf" and e.get("value") == 0 and "t_us" in e])
    starts, src = key_starts(events)
    lead = LATCH_LEAD_US if src.startswith("rf.log key 1") else 0  # emu f3857a77: SEND 0 to 21 us before the latch
    ev = sorted(events, key=lambda e: e.get("t_us", 0))
    logged = any(e.get("kind") == "ptt_release" for e in ev)
    missing = []
    for i, edge in enumerate(starts):
        nxt = starts[i + 1] if i + 1 < len(starts) else None
        prev = starts[i - 1] if i else None
        uk = next((r for r in offs if (prev is None or r > prev) and r <= edge + hold_us
                   and (nxt is None or r < nxt)), None) if i else None
        t0 = max(edge, uk) if uk is not None else edge
        end = t0 + hold_us if nxt is None else min(t0 + hold_us, nxt - lead)
        if any(t0 - lead <= a <= end for a in asserts):
            continue
        unkey = prev is None or any(prev < e.get("t_us", 0) <= t0 and e.get("value") == 0 and e.get("kind") in
                                    ("rf", "key") for e in ev)  # RF off or the key latch released: SEND's release
        # comes t_rf_off later, after the new edge (the model's dump), so it is no sign of an unkey before it
        drop = next((e["t_us"] for e in ev if t0 < e.get("t_us", 0) <= end and (
            e.get("kind") == "tr" and e.get("value") == 0
            and not any(0 <= e["t_us"] - r <= UNKEY_TR_US for r in releases)  # the unkey's own T/R return
            or e.get("kind") == "key_refused")), None)  # the model notes item 3's refusal itself (key_refused), also
        # where T/R never left RX (--relays settle; model run of 27 Dec)
        late = next((a for a in asserts if a > end and (nxt is None or a < nxt)), None)
        if not unkey and logged:  # gate 363 N1: a release seen (rf.log ptt_release, the model) is no bench's pair
            rel = next((e["t_us"] for e in ev if e.get("kind") == "ptt_release" and prev < e.get("t_us", 0) <= t0), None)
            if rel is None or t0 - rel < PAIR_US:  # none seen, or the bench's pair in the buffer at once
                missing.append((i, t0, "coalesced", None))
                continue
            if not any(rel <= e.get("t_us", 0) <= rel + RELEASE_UNKEY_US and e.get("value") == 0
                       and e.get("kind") in ("rf", "key") for e in ev):
                missing.append((i, t0, "unreleased", rel - t0))
                continue
            unkey = True  # a slow but correct unkey (RF off within 10 ms of the release, after the new edge)
        if not unkey:
            missing.append((i, t0, "coalesced", None))  # no release logged here (the emulator): told apart only so
        elif late is not None:
            missing.append((i, t0, "late", late - t0))
        elif drop is not None:
            missing.append((i, t0, "dropped", drop - t0))
        else:
            missing.append((i, t0, "never", None))
    return starts, missing


def keys_reached(ctx: Ctx, events: list[dict], asserts: list[int], n: int, hold: float, bound_us: int,
                 releases: list[int] | None = None, rf_offs: list[int] | None = None) -> tuple[list[int], list[tuple]]:
    """Gate 341 N1, gate 359 F1: each key judged in its own window (key_windows): SEND asserted within the hold
    (A3.9a item 3's bound + 20 ms) after its start. A late assertion, none at all, a release seen with no unkey
    within 10 ms (gate 363 N1), or a drop before the bound (less TOL_US) fails; a drop at or after the bound (the image's own bounded wait) and a coalesced pair (the bench's) are
    parts, named. The missing keys listed by index and time (us). The model's run of 26 Dec at 6179fd27: 999 of 1001
    by the count alone; the dump showed drops about 51 ms after the edge (SEND released 32.5 ms after RF off,
    t_settle 20 ms, a little past the bound of 50 ms under host jitter)."""
    from .t_m3_rfpath import TOL_US
    starts, missing = key_windows(events, asserts, int(hold * 1e6), releases, rf_offs)
    _, src = key_starts(events)
    ignored = sorted(e["t_us"] for e in events if e.get("kind") == "ptt_edge" and e.get("value") == 0)
    fails = [m for m in missing if m[2] in ("late", "never", "unreleased")
             or m[2] == "dropped" and m[3] < bound_us - TOL_US]
    parts = [m for m in missing if m not in fails]

    def show(ms):
        return "; ".join(f"key {i} at {t0} us {c}" + (f" {abs(d) / 1000:.1f} ms {'after' if d >= 0 else 'before'}"
                                                      if d is not None else "")
                         for i, t0, c, d in ms[:5]) + (" and more" if len(ms) > 5 else "")
    ctx.check(f"each key's SEND within its own hold of {hold * 1000:.0f} ms (t_rf_off + t_step + t_settle + "
              f"{HOLD_MARGIN_S * 1000:.0f} ms, the key's T/R settle; A3.9a item 3, 0153 (a)) after the later of its "
              f"edge ({src}) and the unkey before it (RF off): {n + 1} keys (the first and "
              f"{n} retunes)", len(starts) + len(ignored) == n + 1 and not fails,
              f"{len(starts) - len(missing)} of {len(starts)} keys in their window ({n + 1} expected"
              + (f", {len(ignored)} edges ignored by B11.6a" if ignored else "") + "); "
              + (f"failing: {show(fails)}" if fails else "none late or missing") + (f"; parts: {show(parts)}" if parts else ""))
    for c, why in (("dropped", "dropped by the image's bounded wait (A3.9a item 3) at or after the bound, not keyed: "
                    "their order at the key not judged"),
                   ("coalesced", "the bench's PTT release and new edge 2 ms apart seen as one (no unkey before the "
                    "key): no retune there")):
        ms = [m for m in parts if m[2] == c]
        if ms:
            ctx.part(f"{len(ms)} of {len(starts)} keys {why} ({show(ms)})")
    if ignored:
        ctx.part(f"{len(ignored)} PTT edges ignored by B11.6a (less than 10 ms after the last packet with the bit at "
                 f"1: the bench's keepalive close before its release), no key there (at {ignored[:3]} us)")
    return starts, missing


def settle_before_rf(ctx, label: str, rf_events: list[dict], since_t_us: int = 0) -> None:
    """Gate (28 Dec, the early end_us): RF on (rf.log rf 1, the TX enable with a drive; the image's Send step has no
    pin in the emulator keying build) no earlier than t_settle after the last relay command before it (gate 527 F1 (b):
    chain A's band frames, its T/R-bit frames and the T/R line writes, hw.trace by seq), no tolerance. Each key with a relay move judged; keys with none before
    them not counted. On the emulator with hw.trace only."""
    from .emu_sensors import on_emulator, trace_events
    from .t_m3_rfpath import t_settle_us
    from .trace import last_relay_command
    if not on_emulator(ctx) or not getattr(ctx, "trace_file", None):
        return
    ev = trace_events(ctx)
    ts = t_settle_us(ctx)
    ons = sorted(e["t_us"] for e in rf_events if e.get("kind") == "rf" and e.get("value") == 1
                 and e.get("t_us", -1) >= since_t_us)
    pairs, prev_on = [], since_t_us
    for on in ons:
        lr = last_relay_command(ev, on, prev_on)
        if lr is not None:
            pairs.append((on - lr, on, lr))
        prev_on = on
    if not pairs:
        ctx.check(f"information (not judged): {label}: RF on no earlier than t_settle after the last relay command",
                  True, f"{len(ons)} RF-on, none with a relay command before it")
        return
    bad = [p for p in pairs if p[0] < ts]
    worst = min(pairs)
    ctx.check(f"{label}: RF on (rf 1) no earlier than t_settle ({ts / 1000:g} ms) after the last relay command (band "
              "frame, T/R-bit frame or T/R line, by seq), no tolerance", not bad,
              f"{len(pairs)} keys with a relay move, {len(bad)} early; the shortest {worst[0] / 1000:.3f} ms (RF on at "
              f"{worst[1]} us, the relay command at {worst[2]} us)")


DAC0_MARGIN_US = 50  # the drive DAC's 0 before the image's RF off in the emulator keying build (fw-m4, 28 Dec)


def lag_step_check(ctx, events: list[dict], rf_offs: list[int], t_rf_off: int, tol: int, note: str,
                   judged: bool = True, lower: bool = False) -> None:
    """0153 (a), T-A3-76: at every unkey the time from t_rf_off to RF gone being judged plus the step from RF gone to the
    relay command at most t_step (1 ms), the latest judged. Each RF off (rf_offs, as the row takes it: the FPGA write
    where traced, else the drive DAC 0, a lower bound; note) is paired with the first relay command after it (rf.log
    tr, relay or relay_word) before the next RF off or the next key (rf.log rf 1 or key 1), with no time cap (gate
    446 F1: a late command fails, it is not dropped); 'J of M unkeys' named, with those that had no relay command
    before the next. tol: the model's tick (TOL_US); judged false: the model's line is information (its wall-clock
    ticks). Judged with unkeys but none paired: a part and no pass, the duty unjudged. lower: rf_offs are the drive
    DAC's 0, which in the emulator keying build is the image's RF off itself, early by microseconds only (fw-m4, 28 Dec:
    DriveWriter::at_unkey writes it first, the FPGA RF-off step a logged no-op, RF gone counted from right after it):
    judged against t_step plus DAC0_MARGIN_US, the margin named."""
    from .t_m3_rfpath import RELAY_MOVES
    moves = sorted(e["t_us"] for e in events if "t_us" in e and (e.get("kind") in RELAY_MOVES or e.get("kind") == "tr"))
    stops = sorted(e["t_us"] for e in events if "t_us" in e and e.get("value") == 1 and e.get("kind") in ("rf", "key"))
    offs = sorted(rf_offs)
    ds, unpaired = [], 0
    for i, r in enumerate(offs):
        nxt = min([x for x in (offs[i + 1] if i + 1 < len(offs) else None,
                               next((t for t in stops if t > r), None)) if x is not None], default=None)
        m = next((t for t in moves if t > r and (nxt is None or t < nxt)), None)
        if m is None:
            unpaired += 1
        else:
            ds.append((m - (r + t_rf_off), r))
    total = len(offs)
    if not total:
        return
    pre = "" if judged else "information (not judged; the model's wall-clock ticks, not firmware timing): "
    name = (f"{pre}at every unkey: from t_rf_off to RF gone judged plus the step to the relay command at most t_step "
            f"({T_STEP_US / 1000:g} ms; A3.9a item 3, 0153 (a); the latest judged)")
    if not ds:
        detail = f"0 of {total} unkeys with a relay command before the next RF off or key; RF off {note}"
        if judged:
            ctx.part(f"{name}: not judged, {detail}")
            ctx.no_pass = True
        else:
            ctx.check(name, True, detail)
        return
    worst_d, at = max(ds)
    if lower:  # the DAC's 0 is RF off in this build, early by microseconds: a stated margin, not a part (fw-m4)
        tol += DAC0_MARGIN_US
        note = f"{note}; + {DAC0_MARGIN_US} us for the drive DAC's 0 before the image's RF off (fw-m4: microseconds)"
        over = sum(1 for d, _ in ds if d > T_STEP_US + tol)
        note += f"; {over} of {len(ds)} paired unkeys over the bound"
    ctx.check(name, worst_d <= T_STEP_US + tol or not judged,
              f"{len(ds)} of {total} unkeys judged ({unpaired} with no relay command before the next RF off or key); "
              f"latest {worst_d / 1000:.2f} ms after t_rf_off past RF off (RF off at {at} us)"
              f"{f'; the model tick {tol / 1000:g} ms allowed' if tol else ''}; RF off {note}")


def needs_move(table: dict, a: float, b: float) -> bool:
    """A retune from band a to b needs a relay move unless both bands' learned low-pass words are known and equal."""
    wa, wb = table.get(a), table.get(b)
    return not (wa is not None and wa == wb)


def shared_text(table: dict) -> str:
    by: dict = {}
    for f, w in table.items():
        if w is not None:
            by.setdefault(w, []).append(f)
    return "; ".join("/".join(f"{x / 1e6:g}" for x in sorted(bs)) for bs in by.values() if len(bs) > 1)


def coverage_check(ctx, n: int, changes: int, starts: list[int], missing: list[tuple], bands: list[float] | None = None,
                   table: dict | None = None) -> None:
    """T-A3-76's coverage where the keys do not map to the retunes one to one (openg7250's go, 27 Dec): band relay
    moves after the key's release in at least 0.9 of the retunes whose key reached SEND (the missed keys named, the
    keys check judges them). With the bands' learned low-pass words (table, learn_band_words; openg7250, 29 Dec: e7793681's
    897 of 999 counted retunes between bands sharing a word) only the retunes that need a move count. Not A3.9a item 3
    or 4: the order is the order check's."""
    miss = [f"key {i} at {t0} us {c}" for i, t0, c, _ in missing[:5]] + (["and more"] if len(missing) > 5 else [])
    missed = f"; {len(missing)} keys missed, judged by the keys check: {', '.join(miss)}" if missing else ""
    if bands and table:
        miss_i = {m[0] for m in missing}
        need = sum(1 for i in range(1, len(bands)) if i not in miss_i and needs_move(table, bands[i - 1], bands[i]))
        sh = shared_text(table)
        ctx.check(f"{n} random band changes: band relay moves seen after the key release in at least 90 % of the keyed "
                  "retunes whose bands' low-pass words differ (the bands' words learned before the run; the row's "
                  "coverage, the order judged apart)", need > 0 and changes >= need * 0.9,
                  f"{changes} band changes in rf.log over {need} keyed retunes that need a move (the keys not one to "
                  f"one with the retunes: {len(starts)} keys, {len(bands)} bands)"
                  + (f"; bands sharing a word: {sh}" if sh else "") + missed)
        return
    keyed = max(0, len(starts) - len(missing) - 1)  # the first key is no retune
    ctx.check(f"{n} random band changes: band relay moves seen after the key release in at least 90 % of the retunes "
              "whose key reached SEND (the row's coverage; the order is judged apart; no band words learned)",
              changes >= keyed * 0.9, f"{changes} band changes in rf.log over {keyed} keyed retunes" + missed)


def word_at(moves: list[tuple[int, int]], t: int):
    """The relay word in force at t (moves: (t_us, word) in order); None before the first."""
    w = None
    for tm, v in moves:
        if tm > t:
            break
        w = v
    return w


def coverage_by_words(ctx, n: int, events: list[dict], starts: list[int], missing: list[tuple], bands: list[float],
                      hold_us: int, changes: int, table: dict | None = None) -> None:
    """T-A3-76's coverage by the run's own low-pass words (openg7250's go, 27 Dec; emu cd323efe-ek: 894 band changes
    over 1000, the bench's seed giving 46 retunes between 24.94 and 28.5 MHz and 46 between 18.1 and 21.2, bands a low-pass
    bank often shares; P-RF-1, which band shares a word, pending). Each key's band (bands: the first key's, then each
    retune's) and the relay word in force at the end of its window (rf.log relay or relay_word), learned per band as the
    most common among the keys that reached SEND; a retune needs a move where its two bands' words differ; the moves
    seen (the word in force changed from the key before to this one) at or above 0.9 of the keyed retunes that need
    one; the bands sharing a word and the needed-but-missing moves named. Not A3.9a item 3 or 4. Where the keys do not
    map to the retunes one to one (an ignored edge), coverage_check's count as before."""
    from collections import Counter
    from .t_m3_rfpath import RELAY_MOVES
    if len(starts) != len(bands):
        coverage_check(ctx, n, changes, starts, missing, bands, table)
        return
    moves = sorted((e["t_us"], e.get("value")) for e in events if e.get("kind") in RELAY_MOVES and "t_us" in e)
    miss_i = {m[0] for m in missing}
    ends = [min(t0 + hold_us, starts[i + 1]) if i + 1 < len(starts) else t0 + hold_us for i, t0 in enumerate(starts)]
    words = [word_at(moves, t) for t in ends]
    seen = {}
    for i, (b, w) in enumerate(zip(bands, words)):
        if i not in miss_i and w is not None:
            seen.setdefault(b, Counter())[w] += 1
    word = dict(table or {})  # the bands' words learned before the run, where the run's own keys give none
    word.update({b: c.most_common(1)[0][0] for b, c in seen.items()})
    shared = {}
    for b, w in word.items():
        shared.setdefault(w, []).append(b)
    shared = [sorted(bs) for bs in shared.values() if len(bs) > 1]
    need, moved, lost = 0, 0, []
    for i in range(1, len(bands)):
        if i in miss_i or (i - 1) in miss_i:
            continue  # a key not reached: judged by the keys check
        a, b = word.get(bands[i - 1]), word.get(bands[i])
        if a is not None and a == b:
            continue  # the same low-pass word: no move asked
        need += 1
        if words[i] != words[i - 1]:
            moved += 1
        else:
            lost.append(f"retune {i} at {starts[i]} us, {bands[i - 1] / 1e6:g} to {bands[i] / 1e6:g} MHz")
    mhz = "; ".join("/".join(f"{x / 1e6:g}" for x in bs) for bs in shared)
    ctx.check(f"{n} random band changes: a band relay move after the key release in at least 90 % of the keyed retunes "
              "whose bands' low-pass words differ (learned from the run; the row's coverage, the order judged apart)",
              need > 0 and moved >= 0.9 * need,
              f"{moved} of {need} retunes that need a move" + (f"; bands sharing a word: {mhz}" if shared else "")
              + (f"; needed and missing: {lost[:5]}{' and more' if len(lost) > 5 else ''}" if lost else "")
              + (f"; {len(missing)} keys missed, judged by the keys check" if missing else ""))


SEND_KINDS = ("send", "key")  # band_change_order's SEND in rf.log: the model's send (the emulator: band_change_order_lines)


def band_change_order(events: list[dict], t_rf_off: int, t_settle: int, tol: int) -> tuple[list[str], int]:
    """Over rf.log in its order, the order of A3.9a after spec 617728e1 (A3.1b): RF off, t_rf_off, SEND released, the
    relays, t_settle, SEND, where rf.log has SEND (the model's send; else key, a scope capture). Judged: each SEND
    release no earlier than t_rf_off after the RF off (rf 0) since the last SEND, where one is seen; no relay move while
    SEND is asserted, nor in the same write as its release (gate 297 N1: the same t_us is not after it); each SEND no
    earlier than t_settle after the last relay move since the release. A relay entry repeating the value before it is
    no move. The emulator: band_change_order_lines (SEND the three lines, spec 77b16ffd). (the problems, the number of
    band changes seen)."""
    from .t_m3_rfpath import RELAY_MOVES
    kinds = {e.get("kind") for e in events}
    send = next(k for k in SEND_KINDS if k in kinds or k == "key")
    bad, asserted, rf_off, released, last_move, counted, changes, prev = [], False, None, None, None, False, 0, {}
    for e in events:
        k, t, v = e.get("kind"), e.get("t_us", 0), e.get("value")
        if k == "rf" and v == 0:
            rf_off = t
        elif k == send:
            if v == 1:
                if last_move is not None and released is not None and t - last_move < t_settle - tol:
                    bad.append(f"{t}: SEND {(t - last_move) / 1000:.1f} ms after the last relay move (t_settle)")
                asserted, rf_off, released, last_move, counted = True, None, None, None, False
            elif asserted:
                if rf_off is not None and t - rf_off < t_rf_off - tol:
                    bad.append(f"{t}: SEND released {(t - rf_off) / 1000:.1f} ms after RF off (t_rf_off)")
                asserted, released = False, t
        elif k in RELAY_MOVES:
            if k in prev and prev[k] == v:
                continue
            prev[k] = v
            if asserted:
                bad.append(f"{t}: a relay move while SEND is asserted")
                continue
            if released is not None and t == released:  # gate 297 N1: the same write as the release is not after it
                bad.append(f"{t}: a relay move in the same write as SEND's release, not after it")
                continue
            if not counted:
                changes += 1
                counted = True
            last_move = t
    return bad, changes


def band_change_order_lines(events: list[dict], lines: list[tuple], t_rf_off: int,
                            tol: int, trace: list[dict] | None = None) -> tuple[list[str], int]:
    """T-A3-76 on the emulator after spec 77b16ffd (gate 297): SEND is the three lines PC7, PF6, PH11 (hw.trace,
    trace.send_line_changes: 1 all at TX, 0 all back at RX) until P-SYS-8 names its line. At each unkey: SEND released
    (0) no earlier than t_rf_off after the RF off (rf 0) since the last key; the relays of A3.9a, the low-pass word
    (relay_word), and chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85, rf.log key 0) ordered with them, in a
    later write than that release: one before it, or at its
    t_us (the same write), fails. While keyed (after the key's own latch, rf.log key 1, and before the release) no
    relay_word moves. The order at the key (the relays, t_settle, SEND) waits for P-SYS-8: not judged here. A relay
    entry repeating the value before it is no move. Where the lines carry hw.trace's seq (send_line_changes with_seq)
    and `trace` is given, a move at the release's own t_us whose chain A writes all come after the release's write by
    seq is a later write (emu f3857a77: PF6, PC7, PH11, then PA10 in one us, seq 58 to 62; trace.later_in_same_us).
    (the problems, the number of band changes seen)."""
    from .t_m3_rfpath import RELAY_MOVES
    from .trace import fpga_tx_off, later_in_same_us, rf_off_ref
    offs = fpga_tx_off(trace or [])  # gate j4: RF off from the FPGA write where traced, else the drive's 0 (rf 0)
    ev = sorted([dict(e) for e in events] + [dict(t_us=ln[0], kind="send3", value=ln[1],
                                                 seq3=ln[2] if len(ln) > 2 else None) for ln in lines],
                key=lambda e: (e.get("t_us", 0), e.get("kind") != "send3"))  # at one t_us the lines first: same write
    bad, rf_off, k1, released, counted, changes, prev, rel_seq = [], None, None, None, False, 0, {}, None

    def same_write(t):
        return t == released and not (trace and later_in_same_us(trace, t, rel_seq))
    for e in ev:
        k, t, v = e.get("kind"), e.get("t_us", 0), e.get("value")
        if k == "rf" and v == 0:
            rf_off = rf_off_ref(offs, t)[0]
        elif k == "key" and v == 1:
            k1, released, rf_off, counted = t, None, None, False
        elif k == "send3" and v == 0 and k1 is not None and released is None:
            if rf_off is not None and t - rf_off < t_rf_off - tol:
                bad.append(f"{t}: SEND (PC7, PF6, PH11) back at RX {(t - rf_off) / 1000:.1f} ms after RF off (t_rf_off)")
            released, rel_seq = t, e.get("seq3")
        elif k == "key" and v == 0 and k1 is not None:
            if released is None:
                bad.append(f"{t}: chain A's T/R bit 7 released (key 0) before SEND (PC7, PF6, PH11) is back at RX")
            elif same_write(t):
                bad.append(f"{t}: chain A's T/R bit 7 released in the same write as SEND, not after it")
        elif k in RELAY_MOVES:
            if k in prev and prev[k] == v:
                continue
            prev[k] = v
            if k1 is not None and t > k1 and released is None:
                bad.append(f"{t}: a relay move while SEND is asserted")
                continue
            if released is not None and same_write(t):
                bad.append(f"{t}: a relay move in the same write as SEND's release, not after it")
                continue
            if released is not None and not counted:
                changes += 1
                counted = True
    return bad, changes


@test("T-A3-76")
@item4_after("T-A3-76")  # A3.9a item 4 at every unkey, by hw.trace seq (gate, 27 Dec)
def t_a3_e08(ctx: Ctx):
    """A3.9a on an image that keys (rf.log), after spec 617728e1 (A3.1b): over a band change RF off, t_rf_off (P-RF-3,
    simulated), SEND released, the relays, t_settle (P-RF-2, simulated), then SEND; no relay move while SEND is asserted; over 1000 random retunes,
    each a DUC0 change to another tx_band entry with the PTT released and a new edge (A3.9a item 3's bounded wait)."""
    import random
    from .t_m3_rfpath import F14, TOL_US, Path, t_rf_off_us, t_settle_us
    keyed_rows_path(ctx, "the relay switching sequence over a band change, 1000 random retunes")
    n = int(ctx.params.get("retunes", RETUNES))
    if n < RETUNES:
        ctx.notes.append(f"{n} retunes (params retunes), not the row's {RETUNES}")
    from .t_m3_rfpath import rf_offers
    rnd = random.Random(76)
    lines = False
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            f = F14
            table = learn_band_words(p, BANDS_HZ)  # before the run, as Path.learn's keys (coverage only)
            from .t_m3_rfpath import mark
            t_run0 = mark(ctx) if table else 0
            hold = retune_hold_s(ctx)
            ctx.notes.append(f"keyed {hold * 1000:.0f} ms per retune (t_rf_off + t_step + t_settle + "
                             f"{HOLD_MARGIN_S * 1000:.0f} ms)")
            hp_log = "key.log" in ctx.endpoint.get("fixtures", []) and not rf_offers(ctx, "ptt_edge")
            if hp_log:  # the emulator: each key's PTT edge from key.log's hp entries (hp_ptt_events)
                ctx.fixture("key.log", action="start")
            p.o.set(ptt=True)
            p.o.idle(0.1)
            bands = [f]  # each key's band: the first key's, then each retune's (coverage_by_words)
            for _ in range(n):
                f = rnd.choice([b for b in BANDS_HZ if b != f])
                bands.append(f)
                p.o.set(ptt=False, duc0_hz=f)
                radio_wait(ctx, RELEASE_GAP_S, every=0.001)  # the edge 5 ms after the release (not one buffer entry)
                p.o.set(ptt=True)
                p.o.idle(hold - QUIET_S)
                radio_wait(ctx, QUIET_S, every=0.001)  # no keepalive: the last PTT-1 packet >= 10 ms before the edge
            p.o.set(ptt=False)
            p.o.idle(0.1)
            ev = p.events()
            extra = []
            if hp_log:
                from .t_a3_81 import keylog_read
                log = keylog_read(ctx)
                ctx.fixture("key.log", action="stop")
                if log.get("dropped"):
                    ctx.notes.append(f"key.log dropped {log['dropped']} entries: the keys from rf.log's key latch")
                else:
                    extra = hp_ptt_events(log.get("hp", []))
            asserts, releases = None, None
            if rf_offers(ctx, "send"):  # the model: its own send, the order at the key judged too
                bad, changes = band_change_order(ev, t_rf_off_us(ctx), t_settle_us(ctx), TOL_US)
                asserts, releases = send_asserts(ev), send_releases(ev)
            elif ctx.trace_file:  # the emulator: SEND the three lines (spec 77b16ffd)
                from .trace import load, send_line_changes
                tr = load(ctx.trace_file)
                sl = send_line_changes(tr, with_seq=True)
                bad, changes = band_change_order_lines(ev, sl, t_rf_off_us(ctx), TOL_US, tr)
                asserts, releases = send_asserts(ev, sl), send_releases(ev, sl)
                lines = True
            else:
                bad, changes = None, None
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.stop()
            h.stop()
    if bad is None:
        ctx.part("RF off, t_rf_off, SEND released, the relays: SEND on the emulator is PC7, PF6, PH11 (spec 77b16ffd), "
                 "read from hw.trace; no hw.trace for this test")
        return
    from .trace import RF_OFF_DRIVE_NOTE, RF_OFF_FPGA_NOTE, fpga_tx_off, load as load_trace, rf_off_ref
    fo = fpga_tx_off(load_trace(ctx.trace_file)) if lines and ctx.trace_file else []
    rf_offs = [rf_off_ref(fo, e["t_us"])[0] for e in ev if e.get("kind") == "rf" and e.get("value") == 0 and "t_us" in e]
    starts, missing = keys_reached(ctx, ev + extra, asserts, n, hold,
                                   t_rf_off_us(ctx) + T_STEP_US + t_settle_us(ctx), releases, rf_offs)  # 0153 (a)
    # RF off for the lag (emu 0b86cc4f, 28 Dec): key.log's rf list (the image's own RF-off moments) where it is
    # there; else the FPGA TX-off write if traced; else the drive DAC's 0, a lower bound (a lag over t_step a part)
    kl = ([e["t_us"] for e in (log.get("rf") or []) if not e.get("on") and e.get("t_us") is not None]
          if lines and hp_log and isinstance(locals().get("log"), dict) and log.get("has_rf") else [])
    lag_offs, lag_note = (kl, "key.log rf (the image's RF-off moments)") if kl else \
        (rf_offs, RF_OFF_FPGA_NOTE if fo else RF_OFF_DRIVE_NOTE)
    lag_step_check(ctx, ev, lag_offs, t_rf_off_us(ctx), 0 if lines else TOL_US, lag_note, judged=lines,
                   lower=bool(lines and not kl and not fo))  # the model: information (its
    # wall-clock ticks run late under host load: 5.05 ms in the a110bda5 recount); judged on the emulator
    settle_before_rf(ctx, f"{n} random band changes", ev)  # gate (28 Dec): the early end_us, no tolerance
    if changes is not None and t_run0:  # the learning keys' moves before the run are no retune's
        changes = max(0, changes - moves_before(ev, t_run0))
    coverage_by_words(ctx, n, ev, starts, missing, bands, int(hold * 1e6), changes, table)
    if lines:
        from .trace import RF_OFF_DRIVE_NOTE, RF_OFF_FPGA_NOTE, fpga_tx_off, load
        note = RF_OFF_FPGA_NOTE if ctx.trace_file and fpga_tx_off(load(ctx.trace_file)) else RF_OFF_DRIVE_NOTE
        ctx.check("RF off, t_rf_off, SEND released (PC7, PF6, PH11 back at RX), then the relays in a later write (the "
                  "low-pass word; chain A's T/R bit 7 ordered with them); no relay move while SEND is asserted",
                  not bad,
                  f"{len(bad)} problems: {bad[:5]}; t_rf_off counted {note} (gate j4)")
        ctx.part("the order at the key (the relays, t_settle, then SEND): waits for P-SYS-8 to name SEND's line "
                 "(spec 77b16ffd)")
        return
    ctx.check("RF off, t_rf_off, SEND released, the relays, t_settle, SEND; no relay move while SEND is asserted", not bad,
              f"{len(bad)} problems: {bad[:5]}")


@test("T-A3-77")  # the unkeyed half is judged now: a pass with the keyed half (M4) as a part
def t_a3_e09(ctx: Ctx):
    """A3.9c: a TX_MODE_CLASS write with another value while keyed releases SEND, with TX_STATE reason 10, before the
    class reads back changed; a write of the value in force changes nothing. Now, unkeyed: a write of the value in
    force reads back unchanged and leaves the unkey reason as it was; a write of another value reads back changed.
    The keyed half: M4. Not whole: the unkeyed half (the value in force changes nothing, another value reads back
    changed) is half of A3.9c's claim, from register answers, so the test passes with the keyed half as a part."""
    with Host(ctx.net) as h:
        up(h, mode_class=1)
        ts0 = read(h, TX_STATE)
        h.write([(TX_MODE_CLASS, 1)])
        ts1 = read(h, TX_STATE)
        ctx.eq("unkeyed: TX_MODE_CLASS 1 written again reads 1", read(h, TX_MODE_CLASS), 1)
        ctx.eq("unkeyed: the write of the value in force leaves TX_STATE as it was (bit 0, unkey reason [23:16])",
               None if ts1 is None else (ts1 & 1, ts1 >> 16 & 0xFF), None if ts0 is None else (ts0 & 1, ts0 >> 16 & 0xFF))
        h.write([(TX_MODE_CLASS, 2)])
        ctx.eq("unkeyed: TX_MODE_CLASS 2 written reads 2", read(h, TX_MODE_CLASS), 2)
        keys = tx_path(ctx, h)
        h.stop()
    if keys and "rf.log" in ctx.endpoint.get("fixtures", []):
        class_change_keyed(ctx)
        return
    ctx.part("keyed first (TX_STATE bit 0 = 1 before the write: on fw/v2 a TX_MODE_CLASS change while unkeyed also "
             "sets the last unkey reason to 10, so reason 10 alone would pass on an unkeyed write), then another "
             "TX_MODE_CLASS releases SEND with TX_STATE reason 10 before the class reads back changed: " + M4)


def class_change_keyed(ctx: Ctx):
    """T-A3-77's keyed half on an image that keys: keyed first (TX_STATE bit 0 = 1), then TX_MODE_CLASS 2 written: the
    key released (rf.log key 0) between the write's sending and its answer, which reads the class back changed, and
    TX_STATE unkeyed with reason 10."""
    from .t_m3_rfpath import F14, Path
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            p.o.set(ptt=True)
            p.o.idle(0.1)
            ts = read(h, TX_STATE)
            if not ctx.eq("keyed first (TX_STATE bit 0)", None if ts is None else ts & 1, 1):
                return
            t0 = now_us(ctx)
            ans = p.o.write([(TX_MODE_CLASS, 2)], 0.1)
            t1 = now_us(ctx)
            rel = send_release(ctx, t0)
            if rel is False:
                ctx.part(f"keyed, TX_MODE_CLASS 2 written: SEND released by the time the answer reads it back: "
                         f"{SEND_NOTE}; no hw.trace for this test")
            else:
                ctx.check("keyed, TX_MODE_CLASS 2 written: SEND released (PC7, PF6, PH11 back at RX) by the time the "
                          "answer reads it back", rel is not None and rel <= t1,
                          f"SEND released at {rel}, the write from {t0} to {t1}")
            ctx.eq("the answer reads the class back changed (2)", value(ans, TX_MODE_CLASS), 2)
            ts = read(h, TX_STATE)
            ctx.eq("TX_STATE unkeyed with reason 10 ([23:16])", None if ts is None else (ts & 1, ts >> 16 & 0xFF),
                   (0, 10))
        finally:
            p.o.set(ptt=False)
            p.o.idle(0.1)
            p.stop()
            h.stop()
