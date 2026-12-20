"""T-A3-81 (spec ab24d9bf): A3.10 under a DUC stream on the emulator keying build. Keyed by PTT (CW select clear),
the owner's DUC I&Q at 192 ksps on port 1029 the whole time (duc.feed on the radio clock where offered), at least 10 ms
ahead: (a) the High Priority packets stop while the I&Q goes on: SEND released KEYED_TIMEOUT to KEYED_TIMEOUT + 10 ms
after the last packet, unkey reason 2, the arm kept, at 500 ms and at a written 100 ms; (b) with forward power above
P_min a reverse-power reading above S2: UNKEY, SEND released within 10 ms of the injected sample, reason 4 with limit id
LIMIT_SWR; (c) above S1 and below S2: REDUCE, the drive DAC code at the one for P_swr within 10 ms, TX_STATE bit 2 and
LIMIT_STATUS bit 2. Each at least 100 times at a random phase; the latest time judged, not the mean; times from
hw.trace (SEND: chain A bit 7; the drive: pa_dac channel 1) and net.log (the last packet's arrival).

The trials record what the bench did; the judging (judge_*) runs over the trace afterwards, so it is tested on
synthetic traces (unit/test_a3_81.py). GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import random
import threading

from .core import Ctx, Skip, test
from .p2 import KEYED_TIMEOUT, TX_ARM_STATE, TX_STATE, Host
from .t_atu import F_TX, read

TRIALS = 100  # each case at least 100 times (the row)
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
CHAIN_A_SEND = 0x80  # chain A bit 7: SEND (trace.SEND_BIT)


def radio_us(ctx) -> int:
    return int((ctx.fixture("hw.observe") or {}).get("t_us", 0))


def wait_ms(ctx, ms: float):
    from .t_a3 import wait_radio
    wait_radio(ctx, ms)


def send_released_at(events: list[dict], since_us: int) -> int | None:
    """The first chain A frame with SEND (bit 7) clear from since_us on (hw.trace)."""
    from .trace import chain_a_frames
    return next((t for t, b in chain_a_frames(events, since_us) if not b & CHAIN_A_SEND), None)


def last_hp_before(netlog: list[dict], port: int, t_us: int) -> int | None:
    """net.log: the last High Priority packet (radio port 1027) from the host port that arrived at or before t_us."""
    ts = [e["t_us"] for e in netlog if e.get("dir") == "to_radio" and e.get("radio_port") == 1027
          and str(e.get("peer", "")).endswith(f":{port}") and e.get("t_us", 0) <= t_us]
    return max(ts) if ts else None


def code_at_or_below_after(events: list[dict], cap: int, since_us: int) -> int | None:
    """The first time from since_us on at which the drive DAC code (channel 1) written is above 0 and at most cap."""
    from .t_emu_a3 import DRIVE_CH
    return next((e["t_us"] for e in sorted(events, key=lambda e: e.get("t_us", 0))
                 if e.get("kind") == "pa_dac" and e.get("channel") == DRIVE_CH and e.get("t_us", 0) >= since_us
                 and 0 < int(e.get("value") or 0) <= cap), None)


def latest(ds: list) -> str:
    v = [d for d in ds if d is not None]
    return (f"{len(v)} of {len(ds)} measured; latest {max(v) / 1000:.2f} ms, earliest {min(v) / 1000:.2f} ms"
            if v else f"none of {len(ds)} measured")


def judge_timeout(ctx, events, netlog, port: int, trials: list[dict], kt_ms: int, guard_us: int) -> None:
    """(a): for each trial the time from the last High Priority packet (net.log) to SEND released (less t_rf_off on a
    guard-time build), between KEYED_TIMEOUT and + 10 ms, the latest judged; reason 2 and the arm kept in every one."""
    tag = f"[KEYED_TIMEOUT {kt_ms} ms]"
    ds = []
    for tr in trials:
        # the trial's own net.log (started before it, read after it: run_timeout), else the whole run's
        last = tr["last_hp_us"] if "last_hp_us" in tr else last_hp_before(netlog, port, tr["stop_us"])
        rel = None if last is None else send_released_at(events, last)
        ds.append(None if rel is None else rel - guard_us - last)
    v = [d for d in ds if d is not None]
    lo, hi = kt_ms * 1000, kt_ms * 1000 + REACT_US
    g = f", less t_rf_off {guard_us // 1000} ms" if guard_us else ""
    ctx.check(f"(a) SEND released {kt_ms} to {kt_ms + 10} ms after the last High Priority packet in every trial "
              f"(chain A bit 7{g}; net.log; the latest judged) {tag}",
              len(v) == len(ds) and bool(v) and min(v) >= lo and max(v) <= hi, latest(ds))
    bad = [(i, tr.get("ts"), tr.get("arm")) for i, tr in enumerate(trials)
           if tr.get("ts") is None or tr["ts"] & 1 or tr["ts"] >> 16 & 0xFF != REASON_TIMEOUT
           or tr.get("arm") is None or tr["arm"] & 0xF != 1]
    ctx.check(f"(a) every trial: unkeyed with reason 2 (TX_STATE [23:16]) and the arm kept (TX_ARM_STATE [3:0] = 1) "
              f"{tag}", bool(trials) and not bad, f"{len(bad)} of {len(trials)} not: {bad[:3]}")


def judge_unkey(ctx, events, trials: list[dict], guard_us: int) -> None:
    """(b): SEND released within 10 ms of the injected sample (less t_rf_off on a guard-time build), the latest
    judged; reason 4 with limit id LIMIT_SWR in every trial."""
    ds = []
    for tr in trials:
        rel = send_released_at(events, tr["inj_us"])
        ds.append(None if rel is None else rel - guard_us - tr["inj_us"])
    v = [d for d in ds if d is not None]
    g = f", less t_rf_off {guard_us // 1000} ms" if guard_us else ""
    ctx.check(f"(b) reverse power above S2: SEND released within 10 ms of the injected sample in every trial (chain A "
              f"bit 7{g}; the latest judged)", len(v) == len(ds) and bool(v) and max(v) <= REACT_US, latest(ds))
    bad = [(i, tr.get("ts")) for i, tr in enumerate(trials) if tr.get("ts") is None or tr["ts"] & 1
           or tr["ts"] >> 16 & 0xFF != REASON_LIMIT or tr["ts"] >> 24 != LIMIT_SWR_ID]
    ctx.check("(b) every trial: unkeyed with reason 4 and limit id LIMIT_SWR (TX_STATE [23:16], [31:24])",
              bool(trials) and not bad, f"{len(bad)} of {len(trials)} not: {bad[:3]}")


def judge_reduce(ctx, events, trials: list[dict], cap: int) -> None:
    """(c): the drive DAC code at the one for P_swr (at most cap) within 10 ms of the injected sample, the latest
    judged; TX_STATE bit 2 and LIMIT_STATUS bit 2 in every trial, still keyed."""
    ds = []
    for tr in trials:
        t = code_at_or_below_after(events, cap, tr["inj_us"])
        ds.append(None if t is None else t - tr["inj_us"])
    v = [d for d in ds if d is not None]
    ctx.check(f"(c) reverse power above S1, below S2: the drive DAC code at the one for P_swr ({cap}) within 10 ms of "
              f"the injected sample in every trial (hw.trace pa_dac; the latest judged)",
              len(v) == len(ds) and bool(v) and max(v) <= REACT_US, latest(ds))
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
        self.ka, self.key_fails = None, []

    def keepalives(self, on: bool):
        if on and self.ka is None:
            self.h.hp_kw = dict(self.o.hp)
            self.ka = WallKeepalive(self.h).__enter__()
        elif not on and self.ka is not None:
            self.ka.__exit__(None, None, None)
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
            self.key_fails.append(ts)
            return False
        return True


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


def run_timeout(ctx, s: Session, rng, kt_ms: int) -> list[dict]:
    out = []
    s.o.write([(KEYED_TIMEOUT, kt_ms)])
    for _ in range(TRIALS):
        s.keepalives(True)
        ctx.fixture("net.log", action="start")  # this trial's log only, far below the cap
        if not s.key():
            out.append(dict(stop_us=radio_us(ctx), ts=None, arm=None, last_hp_us=None))
            continue
        wait_ms(ctx, rng.uniform(0, PHASE_MAX_MS))
        s.keepalives(False)  # the High Priority packets stop; the DUC I&Q goes on
        stop = radio_us(ctx)
        wait_ms(ctx, kt_ms + AFTER_MS)
        tr = dict(stop_us=stop, ts=read(s.h, TX_STATE), arm=read(s.h, TX_ARM_STATE))
        tr["last_hp_us"], tr["netlog_n"] = trial_last_hp(ctx, s.h.port, stop)
        out.append(tr)
    s.keepalives(True)
    return out


def key_info(ctx, s: Session, case: str, trials: list[dict]) -> None:
    """Information (not judged): keys confirmed, the reads of the ones that were not, the keepalives sent."""
    fails = s.key_fails
    ctx.check(f"information (not judged): keys confirmed {case}", True,
              f"{len(trials) - len(fails)} of {len(trials)}; not confirmed, TX_STATE read: "
              f"{[None if v is None else hex(v) for v in fails[:8]]}; keepalives sent {getattr(s.ka, 'sent', None)}")
    s.key_fails = []


def run_swr(ctx, s: Session, rng, rev_mw: int) -> list[dict]:
    out = []
    s.keepalives(True)
    for _ in range(TRIALS):
        if not s.key():
            out.append(dict(inj_us=radio_us(ctx), ts=None, ls=None))
            continue
        sensors(ctx, fwd_power_mw=FWD_MW)  # each trial's own injections, at its own phase
        wait_ms(ctx, rng.uniform(0, PHASE_MAX_MS))
        sensors(ctx, rev_power_mw=rev_mw)
        inj = radio_us(ctx)  # after the call: at or after the sample (never stricter than the row)
        wait_ms(ctx, AFTER_MS)
        out.append(dict(inj_us=inj, ts=read(s.h, TX_STATE), ls=read(s.h, LIMIT_STATUS)))
        sensors(ctx, rev_power_mw=0, fwd_power_mw=0)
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
    ctx.notes.append(f"T-A3-81: random phases from seed {seed}; {TRIALS} trials per case")
    netlog = "net.log" in ctx.endpoint.get("fixtures", [])  # started before each trial of (a) (run_timeout)
    timeouts, unkeys, reduces, port = {}, [], [], None
    try:
        with Host(ctx.net) as h:
            port = h.port
            s = Session(ctx, h)
            with iq_feed(ctx, h, 0.05):  # duc.feed where offered (the radio clock), else net.inject, else the host
                for kt in TIMEOUTS_MS:
                    if netlog:
                        timeouts[kt] = run_timeout(ctx, s, rng, kt)
                        key_info(ctx, s, f"[KEYED_TIMEOUT {kt} ms]", timeouts[kt])
                if not netlog:
                    ctx.part("(a) the keyed timeout's time from the last packet: needs net.log (the packet's arrival)")
                s.o.write([(KEYED_TIMEOUT, 500)])
                if holds_while_keyed(ctx):
                    unkeys = run_swr(ctx, s, rng, REV_OVER_S2_MW)
                    key_info(ctx, s, "[(b) above S2]", unkeys)
                    reduces = run_swr(ctx, s, rng, REV_S1_S2_MW)
                    key_info(ctx, s, "[(c) above S1, below S2]", reduces)
                else:
                    ctx.part("(b) and (c): need a reading that holds while keyed whatever the drive (sensor.set "
                             "follow_drive false, emu/bench eaf2e287)")
                s.keepalives(False)
                s.ptt(False)
            h.stop()
    finally:
        for k in ("rev_power_mw", "fwd_power_mw"):
            ctx.fixture("sensor.set", name=k, value=0)
    events = load(ctx.trace_file)
    guard = t_rf_off_us(ctx) if guard_time_build(ctx) else 0
    for kt, trials in timeouts.items():
        judge_timeout(ctx, events, [], port, trials, kt, guard)
    if unkeys:
        judge_unkey(ctx, events, unkeys, guard)
    if reduces:
        judge_reduce(ctx, events, reduces, drive_code(capped_drive(CAP_MW)))
