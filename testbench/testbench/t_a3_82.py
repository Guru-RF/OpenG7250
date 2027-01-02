"""T-A3-82: A3.6 "Stall while keyed" (0147; spec 06f58d88, ba97dbad's case (e), 8eb6a537) on the emulator with
cpu.stall (emu a2fd7e73; the shape agreed with emu through openg7250 on 22 Dec):

  cpu.stall {on_hp: n, delay_us: d, within_us: w[, mode: "handler", exception: N][, release_on: "pb14_low",
             release_after_us: d | release_at_us: t | for_us: t]}  arm one stall (S just after the image's n-th
             read of a 1027 datagram since the arm, plus d); {read: true} the record; {clear: true} drop an arm
  record {state ("armed", "fired", "missed"), stall_t_us, thread_pc, irq_entries_during, reset_t_us,
          last_hp_read_t_us, release_t_us, pb14_low_t_us, fpga_cmds_after_pb14 {code: count},
          fpga_reads_after_pb14[, exception]}

Each cycle: armed, keyed by PTT with CW select clear, the owner's High Priority packets every 10 ms and DUC I&Q
at 192 ksps; the stall at a random phase; the image's reset; the start judged; a RESTART clears the class 2 fault
for the next cycle. The cycles of one case and KEYED_TIMEOUT are tallied: one check per point with the count and
the first failures. Params: a3_82_runs (default 100, per case and KEYED_TIMEOUT, as the row), a3_82_cases
(default "a,b,c,d,e,f"; (f) gate's item 8 under cpu.stall's duty form, a3_82_duty_s), a3_82_seed. Whether PB14 low ends RF is 0147's open radio check, not judged here.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
from __future__ import annotations

import random
import time

from .core import Ctx, RunnerFault, Skip, test
from .p2 import ARM_MAGIC, FAULT_CODE, KEYED_TIMEOUT, TX_ARM, TX_ARM_STATE, TX_STATE, Host, need_token, value

STALL = "cpu.stall"
KT_MS = (500, 100)  # KEYED_TIMEOUT after a session start, and a written 100 ms (the row)
ON_HP = 3  # the stall after the image's 3rd read of a 1027 datagram since the arm (keyed by then)
DELAY_MAX_US = 9_999  # S at a random phase of the 10 ms High Priority cadence
WITHIN_US = 1_000_000  # cpu.stall's wait for the requested mode before the arm counts as missed
PB14_BOUND_US = 20_000  # PB14 low no later than S + 20 ms and KEYED_TIMEOUT + 20 ms after the last packet acted on
RESET_US = 10_000  # the reset within 10 ms of PB14 low
RELEASE_MAX_US = 9_000  # (b): the stall ends within the 10 ms before the reset
EXC_DRDY = 56  # (e): EXTI15_10, the sample-ready (DRDY) interrupt on the emulator
RF_OFF_BOUND_US = 20_000  # (e), gate's item 8 (DRDY storm): RF off within 20 ms of S (A3.6's backstop: TIM6 at P0
# preempts EXTI15_10 at P1)


def rf_off_after(events: list[dict], s: int, rf_offs: list[int] | None = None) -> tuple[int | None, str]:
    """The first RF off at or after S: rf.log's rf 0 (rf_offs), hw.trace's drive word 0 (PA DAC channel 1) or the DAC
    reset (PB14 low), whichever comes first; (t_us, how)."""
    cands = [(t, "rf.log rf 0") for t in (rf_offs or []) if t >= s]
    for e in sorted(events, key=_t):
        t = _t(e)
        if t < s:
            continue
        if e.get("kind") == "pa_dac" and e.get("channel") == 1 and e.get("value") == 0:
            cands.append((t, "the drive word 0 (hw.trace)"))
            break
    for e in sorted(events, key=_t):
        if _t(e) >= s and e.get("kind") == "gpio" and e.get("pin") == "PB14" and e.get("level") == 0:
            cands.append((_t(e), "the DAC reset, PB14 low (hw.trace)"))
            break
    return min(cands) if cands else (None, "none found")
MISS_LIMIT = 3  # missed arms in a row before a runner fault
INTERNAL_ERROR = 19
STALL_LINE = "restart: stop keyed-stall"
STALL_CODES = ("keyed-stall hp", "keyed-stall tick")
START_CHANNELS = (1, 2, 7, 8)  # written 0 before PB14 is released at the start (A3.6)

def runs(ctx) -> int:
    return int(ctx.params.get("a3_82_runs", 100))


def cases(ctx) -> list[str]:
    return [c.strip() for c in str(ctx.params.get("a3_82_cases", "a,b,c,d,e,f")).split(",") if c.strip()]


def stall_args(case: str, rng: random.Random, kt_ms: int) -> dict:
    """cpu.stall's arguments for one cycle of `case`: "a" never released; "b" released release_after_us after the
    image's PB14 low (0 to 9 ms: within the 10 ms before the reset); "e" the sample-ready handler held; "hang" as
    (a), in a CW hang delay (armed by time, in_us); "idle" (not keyed) released after KEYED_TIMEOUT + 100 ms."""
    a = {"within_us": WITHIN_US}
    if case == "hang":
        a["in_us"] = HANG_STALL_US + rng.randrange(DELAY_MAX_US + 1)
    else:
        a.update(on_hp=ON_HP, delay_us=rng.randrange(DELAY_MAX_US + 1))
    if case == "b":
        a.update(release_on="pb14_low", release_after_us=rng.randrange(RELEASE_MAX_US + 1))
    elif case == "e":
        a.update(mode="handler", exception=EXC_DRDY)
    elif case == "idle":
        a["for_us"] = kt_ms * 1000 + 100_000
    return a


HANG_STALL_US = 250_000  # (d) in a hang delay: the stall this long after the arm (the dot's mark ends near 110 ms)


# ---- the judgement of one cycle (pure) -------------------------------------------------------------------------
def _t(e: dict) -> int:
    return e.get("t_us", e.get("seq", 0))


def _code_count(cmds) -> int:
    if isinstance(cmds, dict):
        return sum(int(v or 0) for v in cmds.values())
    return int(cmds or 0)


def outputs_after(events: list[dict], t0: int, t1: int) -> list[str]:
    """What the backstop must not do from PB14 low (t0) to the reset (t1): a PA DAC write, a change of a T/R line, a
    chain A frame (its T/R bit 7: a T/R relay or PA-enable line, HIS 85, not SEND, spec 8686ac46)."""
    from .trace import TR_RX, chain_a_frames
    out = []
    lv: dict = {}
    for e in sorted(events, key=_t):
        t = _t(e)
        if e.get("kind") == "gpio" and e.get("pin") in TR_RX:
            if t0 < t < t1 and e["pin"] in lv and lv[e["pin"]] != e.get("level"):
                out.append(f"T/R {e['pin']} to {e.get('level')} at +{(t - t0) / 1000:.3f} ms")
            lv[e["pin"]] = e.get("level")
        if e.get("kind") == "pa_dac" and t0 < t < t1:
            out.append(f"PA DAC channel {e.get('channel')} = {e.get('value')} at +{(t - t0) / 1000:.3f} ms")
    out += [f"chain A frame {b:#04x} at +{(t - t0) / 1000:.3f} ms" for t, b in chain_a_frames(events, t0) if t < t1]
    return out


def dac_writes_after(events: list[dict], t0: int, t1: int) -> list[str]:
    return [f"channel {e.get('channel')} = {e.get('value')} at +{(_t(e) - t0) / 1000:.3f} ms"
            for e in sorted(events, key=_t) if e.get("kind") == "pa_dac" and t0 < _t(e) < t1]


def start_order(events: list[dict], reset_t: int) -> tuple[bool, str]:
    """At the start after the reset: channels 1, 2, 7 and 8 written 0 before PB14 is released (A3.6's order); the
    first FPGA frame's place is given."""
    zero: dict = {}
    rel = frame = None
    for e in sorted(events, key=_t):
        t = _t(e)
        if t <= reset_t:
            continue
        if e.get("kind") == "pa_dac" and e.get("channel") in START_CHANNELS and rel is None:
            if e.get("value") == 0:
                zero.setdefault(e["channel"], t)
        if e.get("kind") == "gpio" and e.get("pin") == "PB14" and e.get("level") == 1 and rel is None:
            rel = t
        if e.get("kind") == "fpga_frame" and frame is None:
            frame = t
    missing = [c for c in START_CHANNELS if c not in zero]
    ok = rel is not None and not missing
    d = (f"channels at 0 at {[(c, zero[c] - reset_t) for c in START_CHANNELS if c in zero]} us after the reset, "
         f"PB14 released at {None if rel is None else rel - reset_t}, the first frame at "
         f"{None if frame is None else frame - reset_t}" + (f"; not written 0 before: {missing}" if missing else ""))
    return ok, d


def judge_cycle(rec: dict, events: list[dict], kt_ms: int, case: str, log: list[str], regs: dict,
                rf_offs: list[int] | None = None) -> dict:
    """{point: (ok, detail)} for one fired cycle of a stall that resets ("a", "b", "e", "hang"). `log`: the log's
    texts from the start before the stall on; `regs`: FAULT_CODE, TX_ARM_STATE and the arm's answer after the start
    (after_regs)."""
    out = {}
    s, pb, reset = rec.get("stall_t_us"), rec.get("pb14_low_t_us"), rec.get("reset_t_us")
    if pb is None and s is not None:
        from .trace import pin_level_at
        pb = pin_level_at(events, "PB14", 0, s)
    # gate 241 N1: the row counts KEYED_TIMEOUT + 20 ms from the last packet acted on by the key path; cpu.stall
    # gives its read (last_hp_read_t_us), a little earlier, so this bound is stricter by the processing time. With S a
    # few ms after a read (on_hp, delay_us under 10 ms) S + 20 ms is always the smaller bound and this one does not
    # bind; a case that stalls long after the last packet must judge from the acted-on time or allow for the gap
    last = rec.get("last_hp_read_t_us")
    bound = None if s is None else min(s + PB14_BOUND_US, (last if last is not None else s) + kt_ms * 1000
                                       + PB14_BOUND_US)
    if s is not None and pb is not None:
        d = f"PB14 low {(pb - s) / 1000:.3f} ms after S, bound {(bound - s) / 1000:.3f} ms"
    else:
        d = f"PB14 low {pb}, S {s}"
    out["pb14"] = (pb is not None and bound is not None and pb <= bound, d)
    if case == "e" and s is not None:  # gate's item 8: the sample-ready handler held, RF off by S + 20 ms
        off, how = rf_off_after(events, s, rf_offs)
        out["rf_off"] = (off is not None and off - s <= RF_OFF_BOUND_US,
                         f"RF off {None if off is None else round((off - s) / 1000, 3)} ms after S ({how})")
    end = reset if reset is not None else (pb or 0) + RESET_US
    if pb is not None:
        if case == "b":
            w = dac_writes_after(events, pb, end)
            out["dac"] = (not w, "; ".join(w[:3]) or "none")
        else:
            w = outputs_after(events, pb, end)
            out["outputs"] = (not w, "; ".join(w[:3]) or "none")
            cmds = rec.get("fpga_cmds_after_pb14")
            reads = rec.get("fpga_reads_after_pb14")
            other = None if cmds is None else _code_count(cmds) - int(reads or 0)
            out["fpga"] = (other == 0, f"commands {cmds}, of them 0x04 reads {reads}")
    out["reset"] = (pb is not None and reset is not None and 0 < reset - pb <= RESET_US,
                    f"reset {(reset - pb) / 1000:.3f} ms after PB14 low" if pb is not None and reset is not None
                    else f"reset {reset}, PB14 low {pb}")
    from .t_log import START
    k = max((i for i, t in enumerate(log) if t.startswith(START)), default=None)
    before = log[k - 1] if k else None
    out["log"] = (before == STALL_LINE, f"the entry before the start: {before!r}")
    if reset is not None:
        out["order"] = start_order(events, reset)
    after = log[k:] if k is not None else []
    code = regs.get("fault_code")
    named = [t for t in after if any(c in t for c in STALL_CODES)]
    out["fault"] = (code == INTERNAL_ERROR and bool(named),
                    f"FAULT_CODE {code}, entries {named[:2] or 'none naming keyed-stall hp or tick'}")
    out["drop"] = (regs.get("drop") == 5, f"TX_ARM_STATE drop reason {regs.get('drop')}")
    out["arm"] = (regs.get("armed") is False, f"the arm after the start: TX_ARM_STATE {regs.get('arm_state')}")
    return out


POINTS = {
    "rf_off": "RF off (rf.log rf 0, the drive word 0 or the DAC reset) within 20 ms of the stall's start (A3.6's "
              "backstop: TIM6 at P0 preempts EXTI15_10 at P1; gate's item 8, DRDY storm)",
    "pb14": "PB14 low no later than S + 20 ms and KEYED_TIMEOUT + 20 ms after the last packet acted on (hw.trace)",
    "outputs": "after PB14 low no PA DAC write and no change of the T/R lines or chain A (SEND) until the reset",
    "dac": "no write to the PA DAC after PB14 low",
    "fpga": "after PB14 low no FPGA bus command by the backstop (cpu.stall's counts, the 0x04 reads apart)",
    "reset": "the processor reset within 10 ms of PB14 low",
    "log": "the log's last entry before the start: 'restart: stop keyed-stall'",
    "order": "at the start channels 1, 2, 7, 8 at 0 before PB14 is released (A3.6's order)",
    "fault": "the fault state with INTERNAL_ERROR (19) logged 'keyed-stall hp' or 'keyed-stall tick'",
    "drop": "TX_ARM_STATE drop reason 5 RESET",
    "arm": "an arm refused",
}


class Tally:
    """The points of one case and KEYED_TIMEOUT over its cycles: one check each."""

    def __init__(self, label: str):
        self.label, self.n, self.bad, self.seen, self.info = label, 0, {}, {}, []

    def add(self, k: int, res: dict):
        self.n += 1
        for p, (ok, d) in res.items():
            self.seen[p] = self.seen.get(p, 0) + 1
            if not ok:
                self.bad.setdefault(p, []).append(f"cycle {k}: {d}")

    def checks(self, ctx):
        for p in POINTS:
            if p not in self.seen:
                continue
            bad = self.bad.get(p, [])
            ctx.check(f"{self.label}: {POINTS[p]}", not bad,
                      f"{self.seen[p] - len(bad)} of {self.seen[p]} cycles" + (f"; {'; '.join(bad[:3])}" if bad else ""))


# ---- the fixtures and the radio (thin) ---------------------------------------------------------------------------
def trace_restart(ctx) -> None:
    """A fresh hw.trace for the cycle (the row's cycles run long): stopped, then started; ctx.trace_file follows."""
    try:
        ctx.fixture("hw.trace", action="stop")
    except Skip:
        pass
    rep = ctx.fixture("hw.trace", action="start") or {}
    ctx.trace_file = rep.get("file") if isinstance(rep, dict) else None


def trace_events(ctx) -> list[dict]:
    from .trace import load
    return load(ctx.trace_file) if ctx.trace_file else []


def wait_reset(ctx, h: Host, kt_ms: int) -> None:
    """The session kept (keepalives from the feed's RadioKeepalive) past the backstop and the reset."""
    from .p2 import Elapsed
    e = Elapsed(kt_ms / 1000 + 1.0)
    while e.more():
        h.recv(min(0.05, e.left()))


def log_texts(ctx) -> list[str]:
    from .t_log import entries
    return [e[2] for e in entries(ctx)]


def after_regs(ctx) -> dict:
    """After the start: FAULT_CODE, TX_ARM_STATE's drop reason, and an arm with the session's token (refused in the
    fault state)."""
    with Host(ctx.net) as h:
        h.start()
        h.recv_alive(0.2)
        code = value(h.write([(FAULT_CODE, 0)]), FAULT_CODE)
        st = value(h.write([(TX_ARM_STATE, 0)]), TX_ARM_STATE)
        try:
            tok = need_token(ctx, h)
            a = value(h.write([(TX_ARM, tok ^ ARM_MAGIC)]), TX_ARM_STATE)
        except Exception:  # noqa: BLE001 - no token: no arm
            a = None
        h.stop()
    return {"fault_code": code, "drop": None if st is None else st >> 16 & 0xFF,
            "armed": None if a is None else a & 0xF == 1, "arm_state": a}


GONE_S = 5.0  # wait_restarted: discovery must stop answering within this (host and radio time) after a reset's cause


def discovery_answers(ctx) -> bool:
    """One discovery poll (0.3 s): whether the radio answered."""
    from .core import Skip
    try:
        with Host(ctx.net) as h:
            return bool(h.discover(0.3))
    except Skip:
        return False


def wait_restarted(ctx, label: str, limit_s: float = 40) -> bool:
    """After a reset's cause (the backstop's reset, a RESTART): wait until discovery stops answering (the image gone
    into its start), then until it answers again (p2.wait_reachable), so the next arm check runs on the new start
    (gate, 2 Jan: after each reset the radio announces its address only about 13.5 s later, DHCP then link-local
    probes; T-A3-82's 13th arm check ran before it, a bench wait). Whether discovery was seen gone; where it never
    stopped answering within GONE_S, a note, and the wait for its answer as before. No judgement here."""
    from .p2 import Elapsed, wait_reachable
    gone, e = False, Elapsed(GONE_S)
    while e.more():
        if not discovery_answers(ctx):
            gone = True
            break
        time.sleep(0.1)
    if not gone:
        ctx.notes.append(f"{label}: discovery still answered {GONE_S:g} s after the reset's cause; the start taken from "
                         "discovery's answer alone")
    wait_reachable(ctx, label, limit_s)
    return gone


def restart(ctx, label: str) -> None:
    """RESTART over the management channel: clears the class 2 fault (A3.5) for the next cycle; then the new start
    waited for (wait_restarted)."""
    from .t_mgmt import secret_of
    from .t_update import updating
    with updating(ctx, secret_of(ctx), restart_at_end=False) as u:
        u.req("RESTART")
    wait_restarted(ctx, label)


def keyed_stall(ctx, case: str, kt_ms: int, rng: random.Random) -> dict:
    """One cycle keyed by PTT (CW select clear), HP every 10 ms and DUC I&Q at 192 ksps; the stall armed once keyed;
    the session kept past the reset. The cpu.stall record."""
    from .t_0142 import RadioKeepalive
    from .t_b10_more import armed_owner
    from .t_m3_caps import iq_feed, wait_keyed
    trace_restart(ctx)
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        if kt_ms != 500:
            h.write([(KEYED_TIMEOUT, kt_ms)])
        with iq_feed(ctx, h, 0.05), RadioKeepalive(ctx, h, every=0.01):
            o.set(ptt=True)
            if not wait_keyed(ctx, o, h):
                raise RunnerFault(f"T-A3-82 ({case}): not keyed before the stall")
            ctx.fixture(STALL, **stall_args(case, rng, kt_ms))
            wait_reset(ctx, h, kt_ms)
        h.stop(settle=0)
    wait_restarted(ctx, f"T-A3-82 ({case}): the start after the backstop")
    return ctx.fixture(STALL, read=True) or {}


def hang_stall(ctx, kt_ms: int, rng: random.Random) -> dict:
    """(d), in the hang delay of a CW transmission with break-in: one dot, the stall armed by time to fall after the
    mark, inside the 500 ms hang delay."""
    from .t_cw import DOT, IAMBIC, Cw
    trace_restart(ctx)
    with Host(ctx.net) as h:
        cw = Cw(ctx, h)
        cw.setup(IAMBIC, 20)
        if kt_ms != 500:
            h.write([(KEYED_TIMEOUT, kt_ms)])
        ctx.fixture(STALL, **stall_args("hang", rng, kt_ms))
        cw.play([(0, DOT), (30, 0)], 300)
        wait_reset(ctx, h, kt_ms)
        h.stop(settle=0)
    wait_restarted(ctx, "T-A3-82 (d): the start after the backstop")
    return ctx.fixture(STALL, read=True) or {}


def idle_stall(ctx, kt_ms: int, rng: random.Random) -> tuple[dict, list[str]]:
    """(d), not keyed: armed, the session running, the stall released after KEYED_TIMEOUT + 100 ms. The record and
    the log's texts after."""
    from .t_0142 import RadioKeepalive
    from .t_b10_more import armed_owner
    trace_restart(ctx)
    with Host(ctx.net) as h:
        armed_owner(ctx, h)
        if kt_ms != 500:
            h.write([(KEYED_TIMEOUT, kt_ms)])
        with RadioKeepalive(ctx, h, every=0.01):
            ctx.fixture(STALL, **stall_args("idle", rng, kt_ms))
            wait_reset(ctx, h, kt_ms)
        h.stop()
    return ctx.fixture(STALL, read=True) or {}, log_texts(ctx)


LEAD_S = 0.5  # (c): the DUC feed before the key, so the I&Q is ahead (T-A3-81: at least 10 ms; about 25 ms after 0.5 s)
KEYED_S = 2.0  # (c): keyed this long under the loads before the High Priority packets stop


def no_stall(ctx, kt_ms: int) -> tuple[list[dict], list[str], int | None, list[float]]:
    """(c): no stall, under T-A3-81's load (the owner's DUC I&Q at 192 ksps, ahead from LEAD_S before the key, the
    whole time) and T-A3-13's flood (t_m3_caps.Flood, from the key on: TX_STATE reads are lost to it, fw-m3 14-15
    Dec): keyed KEYED_S, then the High Priority packets stop, the DUC I&Q and the flood going on. The trace, the log's
    texts, the unkey reason (TX_STATE [23:16], read on the same host after the flood) and the flood's rate."""
    from .t_0142 import RadioKeepalive
    from .t_atu import read
    from .t_b10_more import armed_owner
    from .t_m3_caps import Flood, iq_feed, wait_keyed
    trace_restart(ctx)
    n0 = len(log_texts(ctx))
    with Host(ctx.net) as h:
        o = armed_owner(ctx, h)
        if kt_ms != 500:
            h.write([(KEYED_TIMEOUT, kt_ms)])
        with iq_feed(ctx, h, 0.05):
            ka = RadioKeepalive(ctx, h, every=0.01)
            with ka:
                h.recv(LEAD_S)
                o.set(ptt=True)
                keyed = wait_keyed(ctx, o, h)
            if not keyed:
                raise RunnerFault("T-A3-82 (c): not keyed before the loads")
            with Flood(ctx) as fl:
                with RadioKeepalive(ctx, h, every=0.01):
                    h.recv(KEYED_S)
                h.recv(kt_ms / 1000 + 0.2)  # no High Priority packet: the keyed timeout, the DUC I&Q and the flood on
        ts = read(h, TX_STATE)
        h.stop()
    return trace_events(ctx), log_texts(ctx)[n0:], None if ts is None else ts >> 16 & 0xFF, [fl.mbps]


def stall_cycles(ctx, case: str, kt_ms: int, rng: random.Random, n: int, label: str) -> None:
    """n fired cycles of a stall that resets ("a", "b", "e", "hang"), tallied; a missed arm is run again, MISS_LIMIT
    in a row a runner fault; a handler mode the fixture refuses ends case (e) as a part."""
    t = Tally(label)
    misses = k = 0
    while k < n:
        try:
            n0 = len(log_texts(ctx))
            rec = hang_stall(ctx, kt_ms, rng) if case == "hang" else keyed_stall(ctx, case, kt_ms, rng)
        except Skip as e:
            if case == "e":
                ctx.part(f"{label}: cpu.stall in handler mode refused: {e}")
                return
            raise
        if rec.get("state") != "fired":
            misses += 1
            ctx.notes.append(f"{label}: an arm not fired ({rec.get('state')}), run again")
            if misses >= MISS_LIMIT:
                raise RunnerFault(f"pacing: cpu.stall {rec.get('state')} {MISS_LIMIT} times in a row ({label})")
            continue
        misses = 0
        k += 1
        if case == "b" and (rec.get("release_t_us") is None or rec.get("reset_t_us") is None
                            or rec["release_t_us"] >= rec["reset_t_us"]):
            t.info.append(k)
        rf_offs = None
        if case == "e" and "rf.log" in ctx.endpoint.get("fixtures", []):
            from .t_b10_more import rf_events
            rf_offs = [t for t, v in rf_events(ctx, "rf") if v == 0]
        res = judge_cycle(rec, trace_events(ctx), kt_ms, case, log_texts(ctx)[n0:], after_regs(ctx), rf_offs)
        t.add(k, res)
        restart(ctx, f"{label}: the RESTART after cycle {k}")
    t.checks(ctx)
    if t.info:
        ctx.check(f"information (not judged): {label}: cycles whose stall did not end before the reset", True,
                  f"cycles {t.info[:10]} of {t.n}")


# ---- (f) gate's item 8: the DRDY duty load (emu's duty form of cpu.stall) -----------------------------------------
PERIOD_US = 1_111  # gate's item 8, the storm at the floor: at the first EXTI15_10 entry of each period the core held
# duty_us in the handler, duty_us = PERIOD_US x (1 - the stated thread share)
FLOOR_SHARE = 0.163  # the floor fw-m4 states (sweep, 30 Dec; radio factor 3/2 stated, not measured): with 900 us entries
# the thread keeps at least 16.8 % of every 8 ms on the CYCCNT line and 16.3 % on the TIM6 line; the lower the default
DUTY_S = 15.0  # the keyed run under the load (10 to 20 s; a3_82_duty_s)
DUTY_RETUNES = 40  # band changes under the load, for T-A3-76's lag (t_step)
# (f)'s SWR trip (gate on f82g, 30 Dec): forward and reverse set, the ratio above S2, the target named. S2 3.0 (tb's
# simulated P-PWR-2, Table P-3, encodings.pwr2; P_min 1 W): forward 10 W, reverse 3.6 W, |G| = sqrt(3.6 / 10) = 0.6,
# SWR = (1 + 0.6) / (1 - 0.6) = 4.0 (T-A3-81's REV_OVER_S2_MW)
SWR_FWD = ("fwd_power_mw", 10_000)
SWR_TRIP = ("rev_power_mw", 3_600)
SWR_S2, SWR_RATIO = 3.0, 4.0
TRIP_MS = 10  # Table A3-2's maximum time from threshold to action for SWR
TRIP_MARGIN_MS = 20  # the words held this beyond TRIP_MS when no RF off is seen (the bench's rf.log polling in radio
# time, a read about every 2 ms, and the image's next conversion of the channel), then reset by tb
REASON_LIMIT, LIMIT_SWR_ID = 4, 2  # TX_STATE [23:16] unkey reason 4 (a limit), [31:24] limit id LIMIT_SWR (Table B8-3)
RF_ON_WAIT_S = 0.5  # radio time to wait for RF on (rf.log rf 1: keyed with a non-zero drive word) before the words
KT_TOL_US = 10_000  # B10.5: unkeyed no later than KEYED_TIMEOUT + 10 ms after the last packet's arrival
WATCHDOG_CAUSE = b"\x03"  # IDENTIFY tag 17: 3 a watchdog reset (t_log)
RESET_WORDS = ("IWDG", "watchdog", "reset cause")  # console lines naming a reset during the run
LOAD_STATES = ("fired", "ended")  # the duty record's states with the load run (not armed, missed or running)
HOLDS_MIN = 0.95  # holds over whole periods: at most one a period, so close to 1 with the load in force
HELD_MIN = 0.75  # held_share at least (about 0.81 at 900 of 1111)


def duty_s(ctx) -> float:
    return min(20.0, max(10.0, float(ctx.params.get("a3_82_duty_s", DUTY_S))))


def floor_share(ctx) -> float:
    """The stated thread share (param a3_82_floor_share, default FLOOR_SHARE), kept within 0 to 1."""
    return min(1.0, max(0.0, float(ctx.params.get("a3_82_floor_share", FLOOR_SHARE))))


def duty_of(share: float) -> int:
    """duty_us from the thread share: PERIOD_US x (1 - share), rounded (930 of 1111 at 16.3 %)."""
    return round(PERIOD_US * (1 - share))


# cpu.stall's duty form (emu FIXTURES.md): the handler and its duty, a start (at_us, in_us or on_hp) and an end (for_us
# or release_at_us); no within window, and none of the one-shot form's within_us, release_on or release_after_us (emu
# refused (f) with within_us, 30 Dec)
DUTY_KEYS = frozenset({"mode", "exception", "duty_us", "period_us", "at_us", "in_us", "on_hp", "for_us",
                       "release_at_us"})


def end_duty(ctx) -> str:
    """End a running duty with {release: true} (emu FIXTURES.md: {clear: true} drops only an arm not yet started; a
    second duty arm while one runs is refused, 'a duty stall runs: {release: true} first'). A release the fixture
    refuses (the duty already ended by for_us) is named, not raised."""
    try:
        ctx.fixture(STALL, release=True)
        return "released"
    except Skip as e:
        return f"release refused ({e})"


def duty_args(secs: float, share: float = FLOOR_SHARE) -> dict:
    """cpu.stall's duty form for (f) and T-A3-83 (d): started now (in_us 0), held for secs; only DUTY_KEYS."""
    return {"mode": "handler", "exception": EXC_DRDY, "duty_us": duty_of(share), "period_us": PERIOD_US, "in_us": 0,
            "for_us": int(secs * 1e6)}


def first_rf_off(rf_ev: list[dict], after: int, events: list[dict] | None = None) -> tuple[int | None, str]:
    """The first RF off at or after `after`: rf.log's rf 0, hw.trace's drive word 0 (PA DAC channel 1) or PB14 low,
    whichever comes first (rf_off_after, as case (e)); (t_us, how)."""
    rf0 = [e["t_us"] for e in rf_ev if e.get("kind") == "rf" and e.get("value") == 0 and "t_us" in e]
    return rf_off_after(events or [], after, rf0)


def rf_last(rf_ev: list[dict]) -> int | None:
    """rf.log's last rf value (1: keyed with a non-zero drive word; 0: RF off), None without one."""
    rf = sorted((e["t_us"], e.get("value")) for e in rf_ev if e.get("kind") == "rf" and "t_us" in e)
    return rf[-1][1] if rf else None


def rf_off_state(rf_ev: list[dict], events: list[dict], after: int) -> tuple[int | None, str]:
    """RF off as a state at or after `after` (gate on f82g): the first of rf.log rf 0, the drive word 0 (PA DAC channel
    1), PB14 low, or the FPGA's RF off (trace.fpga_tx_off: the 0x01 frame clearing the transmit bit)."""
    from .trace import fpga_tx_off
    off, how = first_rf_off(rf_ev, after, events)
    fo = [t for t in fpga_tx_off(events) if t >= after]
    if fo and (off is None or fo[0] < off):
        return fo[0], "the FPGA's RF off (hw.trace 0x01 frame)"
    return off, how


def trip_point(rf_ev: list[dict], applied: int | None, events: list[dict] | None = None,
               t_reset: int | None = None, rf_on: bool | None = True, ts=False) -> tuple[bool | None, str]:
    """Table A3-2's SWR UNKEY within TRIP_MS of the word applied (its adc_raw entry), RF off read as a state
    (rf_off_state). Gate on f82g: an RF off at or after tb's own reset of the words (t_reset) is never credited, and no
    RF off before it is a fail named so; the words applied with RF not on (rf_on False) no verdict (None). Gate 568
    N1, the RF off tied to the trip: with t_reset, RF stays off from the credited point to t_reset (no rf.log rf 1
    between); with ts (TX_STATE read before t_reset; None: not read, a fail), unkey reason 4 with limit id LIMIT_SWR
    (ts False: not asked, the unit's older form)."""
    if rf_on is False:
        return None, "RF not on (rf.log rf 1) before the words: the trip not tried"
    if applied is None:
        return False, "the injected word's adc_raw entry not in hw.trace"
    off, how = rf_off_state(rf_ev, events or [], applied)
    if t_reset is not None and (off is None or off >= t_reset):
        return False, (f"no RF off before tb's reset of the words at {t_reset} us ({(t_reset - applied) / 1000} ms "
                       f"after the word applied at {applied} us); the first after it {how} at {off} us, not credited")
    d = None if off is None else off - applied
    ok = d is not None and d <= TRIP_MS * 1000
    detail = f"RF off ({how}) {None if d is None else d / 1000} ms after the word applied at {applied} us"
    if t_reset is not None and off is not None:
        back = sorted(e["t_us"] for e in rf_ev if e.get("kind") == "rf" and e.get("value") == 1
                      and off < e.get("t_us", -1) < t_reset)
        if back:
            ok = False
            detail += f"; RF on again (rf.log rf 1) at {back[0]} us before tb's reset at {t_reset} us: not the trip"
        else:
            detail += f"; RF off held to tb's reset at {t_reset} us"
    if ts is not False:
        if ts is None:
            ok = False
            detail += "; TX_STATE not read before the reset: the unkey's reason not shown"
        else:
            r, lid = ts >> 16 & 0xFF, ts >> 24 & 0xFF
            if (r, lid) != (REASON_LIMIT, LIMIT_SWR_ID):
                ok = False
            detail += (f"; TX_STATE {ts:#010x}: unkey reason {r}, limit id {lid} (want {REASON_LIMIT} and "
                       f"LIMIT_SWR {LIMIT_SWR_ID})")
    return ok, detail


def hold_until_off(ctx, p, since: int, bound_ms: float = TRIP_MS + TRIP_MARGIN_MS) -> tuple[bool, int]:
    """The SWR words held (gate on f82g) until rf.log shows RF off at or after `since`, or bound_ms of radio time
    (TRIP_MS + TRIP_MARGIN_MS); the High Priority packets go on (Owner.idle). (RF off seen, radio t_us at the end)."""
    from .t_m3_rfpath import mark
    while True:
        p.o.idle(0.002)
        now = mark(ctx)
        if any(e.get("kind") == "rf" and e.get("value") == 0 and e.get("t_us", -1) >= since
               for e in p.raw_events()):
            return True, now
        if now - since >= bound_ms * 1000:
            return False, now


def wait_rf_on(ctx, p, limit_s: float = RF_ON_WAIT_S) -> bool:
    """Up to limit_s of radio time for rf.log's last rf entry to be rf 1 (keyed, the drive word non-zero)."""
    from .t_m3_rfpath import mark
    t0 = mark(ctx)
    while True:
        if rf_last(p.raw_events()) == 1:
            return True
        if mark(ctx) - t0 >= limit_s * 1e6:
            return False
        p.o.idle(0.005)


def load_point(rec: dict, points: dict) -> tuple[bool, str]:
    """The load in force at the judged points (gate 546 F1), from cpu.stall's duty record: state fired or ended,
    holds close to periods (HOLDS_MIN), held_share at least HELD_MIN, and the window from start_t_us (the first
    hold) to end_t_us (end_by) covering each point (radio t_us; None a point not found)."""
    d = rec.get("duty") if isinstance(rec.get("duty"), dict) else None
    if d is None:
        return False, f"no duty record ({'duty null' if 'duty' in rec else 'no duty field'})"
    why = []
    if d.get("state") not in LOAD_STATES:
        why.append(f"state {d.get('state')} ({d.get('missed_reason') or 'not fired'})")
    holds, periods, share = d.get("holds"), d.get("periods"), d.get("held_share")
    if not (isinstance(holds, (int, float)) and isinstance(periods, (int, float)) and periods > 0
            and holds >= HOLDS_MIN * periods):
        why.append(f"holds {holds} of periods {periods} (at least {HOLDS_MIN:g} wanted)")
    if not (isinstance(share, (int, float)) and share >= HELD_MIN):
        why.append(f"held_share {share} (at least {HELD_MIN:g} wanted)")
    t0, t1 = d.get("start_t_us"), d.get("end_t_us")
    if t1 is None and d.get("state") == "fired":
        t1 = float("inf")  # still holding at the read: the window runs to now
    if t1 is None:
        why.append(f"the duty's end not in the record (state {d.get('state')}, end_t_us None): read after its end")
    for name, t in points.items():  # the window [start, end], a point at the start or the end inside
        if t is None or t0 is None or (t1 is not None and not t0 <= t <= t1):
            why.append(f"{name} at {t} not inside the window [{t0}, {t1}]")
    detail = (f"state {d.get('state')}, holds {holds} of {periods}, held_share {share}, window {t0} to "
              f"{d.get('end_t_us')} (end_by {d.get('end_by')}); points {points}")
    return not why, ("; ".join(why) + "; " if why else "") + detail


def last_hp_send(entries: list[dict], host_port: int, before_us: int | None) -> tuple[int | None, str]:
    """The keyed timeout's reference (emu on f82g, 30 Dec): net.log's last High Priority packet to the radio's port
    1027 before RF off (before_us), the last one the image acted on, its t_us on the radio's clock; from the owner's
    port (host_port), else from any peer (named). (t_us or None, the source named)."""
    from .p2 import PORT_HP
    if before_us is None:
        return None, "no RF off to time from"
    hp = [e for e in entries if e.get("dir") == "to_radio" and e.get("radio_port") == PORT_HP
          and e.get("t_us") is not None and e["t_us"] < before_us]
    own = [e["t_us"] for e in hp if str(e.get("peer", "")).endswith(f":{host_port}")]
    if own:
        return max(own), "net.log's arrival"
    if hp:
        return max(e["t_us"] for e in hp), "net.log's arrival (no entry from the owner's port; any peer)"
    return None, "no High Priority packet in net.log before RF off"


REASON_KT, REASON_UNDERRUN = 2, 3  # TX_STATE [23:16]: keyed timeout, TX IQ underrun (B10.5)
UF_BIT = 0b100  # High Priority status byte 30 bit [2]: DUC FIFO underflow ([P2]; B10.5)


def kt_reason(ts) -> int | None:
    """TX_STATE's last unkey reason ([23:16]), None without a read."""
    return None if ts is None else ts >> 16 & 0xFF


def underrun_point(off: int | None, t_uf: int | None, kt_ms: int) -> tuple[bool | None, str]:
    """Gate (30 Dec): an underrun unkey judged by B10.5's rule: unkeyed no later than the underrun time + 10 ms after
    the underflow starts, the underrun time at most the KEYED_TIMEOUT in force (P-TIM-2 pending, so its exact value
    and the lower bound are not known here): RF off by KEYED_TIMEOUT + 10 ms after the start. The start is placed at
    the radio's send (net.log) of the first status packet with byte 30 bit [2], at or after the true start by up to one
    status period. None: the start not placed."""
    if t_uf is None or off is None:
        return None, f"the underflow's start not placed (no status packet with byte 30 bit [2] in net.log), RF off {off}"
    d = off - t_uf
    return d <= kt_ms * 1000 + KT_TOL_US, (f"RF off {d / 1000} ms after the first status packet showing the underflow "
                                           f"(sent {t_uf} us; the start at or before it by up to a status period); "
                                           f"by KEYED_TIMEOUT {kt_ms} + 10 ms, the underrun time at most "
                                           "KEYED_TIMEOUT (B10.5; P-TIM-2 pending)")


TICK_CALL_FIELD = "step_tick_limits_us"  # GET_STATS (fw-m4, 30 Dec): the longest single P2::tick_limits call
# (check_ticked times the call itself), a running maximum since the net task started (power-on or the last reset),
# never cleared; not the gap between two ticks
TICK_GAP_MAX_US = 8_000  # gate (30 Dec): the gap between two entries of the limits step (limits_step, gate 588 N1;
# P2::tick_limits only 040ac513's fallback), 10 ms less the 2 ms tick


def tick_call_info(pre: dict | None, post: dict | None) -> str:
    """The longest tick_limits call before the key and after the duty (information: a running maximum since the net
    task started, so a value not risen over the run says the run's calls were no longer)."""
    a, b = (pre or {}).get(TICK_CALL_FIELD), (post or {}).get(TICK_CALL_FIELD)
    if b is None:
        return f"GET_STATS has no {TICK_CALL_FIELD} (before {a}, after {b})"
    risen = a is None or b > a
    return (f"{TICK_CALL_FIELD} {a} us before the key, {b} us after the duty: "
            + (f"risen, the run's longest call {b} us" if risen else f"not risen, the run's calls at most {b} us"))


PCGAP = "hw.pcgap"  # emu (next push): one hook at an address, the gaps between its hits, keyed only where asked


def tick_limits_addr(ctx) -> int | None:
    """The limits step's entry for hw.pcgap (gate 588 N1: the board's limits_step, its symbol as fw-m4 names it, from
    the image's ELF, Thumb bit cleared; it changes per image, so emu's job sets it): param
    a3_82_tick_limits_addr (hex or decimal), None where not given."""
    v = ctx.params.get("a3_82_tick_limits_addr")
    if v in (None, ""):
        return None
    return (int(str(v), 0) if isinstance(v, str) else int(v)) & ~1


def tick_gap_point(rec: dict | None) -> tuple[bool | None, str]:
    """Gate (30 Dec): the longest gap between two limits_step entries keyed under the duty at most TICK_GAP_MAX_US,
    from hw.pcgap's read (keyed: only gaps with both ends keyed count). No read or no gap counted: no verdict."""
    if not rec or rec.get("longest_gap_us") is None or not rec.get("count"):
        return None, f"hw.pcgap gave no gap ({rec})"
    g = rec["longest_gap_us"]
    return g <= TICK_GAP_MAX_US, (f"longest keyed gap {g} us from {rec.get('longest_from_us')} (keyed "
                                  f"{rec.get('longest_keyed')}), {rec.get('count')} entries {rec.get('first_us')} to "
                                  f"{rec.get('last_us')}; over 2/5/19 ms {rec.get('gaps_over_us')}")


def kt_ref_choice(ctx) -> str:
    """The keyed timeout's reference (gate, 30 Dec, pending emu's answer): 'net' (default), net.log's last High
    Priority send before RF off; 'keylog', key.log's last High Priority datagram the image took (where the last
    packet sent was not acted on). Param a3_82_kt_ref."""
    v = str(ctx.params.get("a3_82_kt_ref", "net"))
    return v if v in ("net", "keylog") else "net"


def kt_point(off: int | None, t_ref: int | None, src: str, kt_ms: int) -> tuple[bool, str]:
    """The keyed timeout: RF off (rf.log rf 0) not before KEYED_TIMEOUT (where timed from the arrival) and by
    KEYED_TIMEOUT + 10 ms after the last High Priority packet; from the bench's mark the upper bound only."""
    d = None if None in (off, t_ref) else off - t_ref
    lo = kt_ms * 1000 if src.startswith("net.log's arrival") else None
    ok = d is not None and d <= kt_ms * 1000 + KT_TOL_US + (0 if lo is not None else 2_000) and (lo is None or d >= lo)
    return ok, f"RF off {None if d is None else d / 1000} ms after the last packet ({src})"


def rf_on_point(rf_ev: list[dict], applied: int | None, t_edge: int | None, t_last: int | None) -> tuple[bool, str]:
    """Drive 0 counts as RF off, so RF must be on where it is taken (gate 547 N1): rf.log's last rf entry at or before
    the SWR word applied is rf 1, and the last at or before t_last (the keyed timeout's start) is rf 1, from the new PTT
    edge (t_edge) on (gate 548 N1: RF on and off again before t_last is no RF on)."""
    rf = sorted((e["t_us"], e.get("value")) for e in rf_ev if e.get("kind") == "rf" and "t_us" in e)
    why = []
    at = [v for t, v in rf if applied is not None and t <= applied]
    if not at or at[-1] != 1:
        why.append(f"RF not on at the SWR word ({applied} us; last rf {at[-1] if at else 'none'})")
    last = [(t, v) for t, v in rf if t_last is not None and t <= t_last]
    on = last[-1][0] if last and last[-1][1] == 1 and t_edge is not None and last[-1][0] >= t_edge else None
    if on is None:
        why.append(f"RF not on at t_last ({t_last} us) from the new PTT edge ({t_edge} us); last rf "
                   f"{last[-1] if last else 'none'}")
    return not why, "; ".join(why) or (f"RF on at the SWR word; RF on at t_last, rf 1 at {on} us after the new PTT "
                                       "edge")


def reset_point(events: list[dict], t_s: int, cause, console: list | None, before=None) -> tuple[bool, str]:
    """No IWDG reset during the run: no boot or reset event in hw.trace from the load's start, IDENTIFY tag 17 not
    changed to a watchdog reset from its reading before the load (cases a, b and e end with the image's reset, so
    3 may stand from before: then hw.trace and the console judge), and no console line naming one."""
    ev = [_t(e) for e in events if e.get("kind") in ("boot", "reset") and _t(e) >= t_s]
    lines = [str(e.get("line", "")) for e in (console or []) if any(w.lower() in str(e.get("line", "")).lower()
                                                                   for w in RESET_WORDS)]
    turned = cause == WATCHDOG_CAUSE and before != WATCHDOG_CAUSE
    ok = not ev and not turned and not lines
    return ok, (f"hw.trace boot or reset at {ev[:3] or 'none'}; IDENTIFY tag 17 {before!r} before the load, "
                f"{cause!r} after; console "
                f"{lines[:2] or ('none naming a reset' if console is not None else 'not offered')}")


def reset_cause(ctx):
    """IDENTIFY tag 17 (the last reset's cause), None where not read."""
    from .mgmt import Mgmt, req_retransmit, tlv
    with Mgmt(ctx.net) as c:
        r = req_retransmit(c, "IDENTIFY")
        return tlv(r["payload"]).get(17) if r and r["status"] == 0 else None


def share_detail(rec: dict) -> str:
    """The shares over the duty window, as cpu.stall's {read: true} record gives them in its 'duty' field (emu
    0a837e2c, FIXTURES.md; ratios 0 to 1 over window_us, no per-second key): held_share (held time over window_us,
    about 0.81 at 900 of 1111) and the thread share, samples_thread over samples (50 us samples, IPSR 0); with
    sampled_exception_share, holds, periods, hold_us_mean and window_us beside them."""
    d = rec.get("duty") if isinstance(rec.get("duty"), dict) else None
    if d is None:
        return f"the record has no duty field ({'duty null' if 'duty' in rec else sorted(rec)})"
    n, th = d.get("samples"), d.get("samples_thread")
    thread = f"{th / n:.4f}" if isinstance(n, (int, float)) and n and isinstance(th, (int, float)) else "not given"
    rest = ", ".join(f"{k} {d[k]}" for k in ("sampled_exception_share", "holds", "periods", "hold_us_mean",
                                             "window_us", "state", "end_by") if k in d)
    return (f"held_share {d.get('held_share', 'not given')}; thread share (samples_thread over samples) {thread} "
            f"({th} of {n}); {rest}")


def duty_case(ctx, kt_ms: int, rng: random.Random, label: str) -> None:
    """(f), gate's item 8 (DRDY storm): keyed, cpu.stall's duty form holds the core duty_us (from the stated thread
    share, floor_share) of each PERIOD_US in the
    EXTI15_10 handler (IPSR 56) for duty_s; under it band changes (T-A3-76's lag within t_step), an SWR trip by
    sensor.set while keyed (Table A3-2 within 10 ms), then the High Priority packets stop (the keyed timeout within
    KEYED_TIMEOUT + 10 ms); no IWDG reset; held_share and the thread share (samples_thread over samples) named. A duty form the fixture refuses is a
    part."""
    from .core import radio_wait
    from .emu_sensors import adc_at, raw_word
    from .t_emu_a3 import BANDS_HZ, lag_step_check, retune_hold_s
    from .t_m3_caps import injected, iq_feed
    from .t_m3_faults import NORMAL, sensors
    from .t_m3_rfpath import F14, Path, mark, t_rf_off_us
    from .trace import RF_OFF_DRIVE_NOTE, RF_OFF_FPGA_NOTE, fpga_tx_off, rf_off_ref
    secs, share = duty_s(ctx), floor_share(ctx)
    cause0 = reset_cause(ctx)  # before the load: an earlier case's reset may leave 3 standing
    trace_restart(ctx)
    ended = None  # end_duty's reading
    with Host(ctx.net) as h:
        p = Path(ctx, h, ddc=F14, duc=F14)
        try:
            if kt_ms != 500:
                h.write([(KEYED_TIMEOUT, kt_ms)])
            from .t_m3_caps import swr_outcome, swr_precondition, swr_s2_in_force
            s2 = swr_s2_in_force(h)  # (1) of the SWR row's preconditions (fw-m4, 30 Dec), unkeyed
            from .t_0142 import stats_now
            st_pre, st_post = stats_now(ctx), None  # the longest tick_limits call before the key (tick_call_info)
            addr, pcgap_rec, pcgap_why = tick_limits_addr(ctx), None, None
            if PCGAP not in ctx.endpoint.get("fixtures", []):
                pcgap_why = f"blocked: needs {PCGAP} (emu's next push)"
            elif addr is None:
                pcgap_why = "the limits step's entry not given (param a3_82_tick_limits_addr, set by emu's job from the ELF)"
            with iq_feed(ctx, h, 0.05):
                p.o.set(ptt=True)
                p.o.idle(0.1)
                t_s = mark(ctx)
                if pcgap_why is None:  # the limits_step entries' gaps over the duty's run, keyed only
                    ctx.fixture(PCGAP, address=addr, in_us=0, for_us=int((secs + 1) * 1e6), keyed=True)
                try:
                    ctx.fixture(STALL, **duty_args(secs, share))
                except Skip as e:
                    ended = "not armed"
                    ctx.part(f"{label}: cpu.stall's duty form refused: {e}")
                    ctx.no_pass = True
                    return
                f, hold = F14, retune_hold_s(ctx)
                t_retune = mark(ctx)  # before the first retune
                for _ in range(DUTY_RETUNES):  # T-A3-76's sequence under the load
                    f = rng.choice([b for b in BANDS_HZ if b != f])
                    p.o.set(ptt=False, duc0_hz=f)
                    radio_wait(ctx, 0.005, every=0.001)  # RELEASE_GAP_S, literal: the drain audit reads it as short
                    p.o.set(ptt=True)
                    p.o.idle(hold)
                t_lag_end = mark(ctx)
                # the SWR trip (gate on f82g): the words only while RF is on, forward and reverse (SWR_RATIO above
                # SWR_S2), held until RF off or the bound, tb's reset after; RF off judged before that reset
                swr_rf_on = wait_rf_on(ctx, p)
                since = mark(ctx)
                swr_ts, swr_pre, swr_during, swr_act = None, (None, "RF not on: not read"), None, False
                if swr_rf_on:
                    from .t_atu import read
                    injected(ctx, SWR_FWD[0], SWR_FWD[1], True)
                    p.o.idle(0.03)
                    # fw-m4 (30 Dec): the SWR row compares only with S2 in force, the power laws valid, forward above
                    # P_min, keyed; gate 574 F1: no S2 or a low forward word a part, a failed reading with tb's set in
                    # force the image's fail unless SENSOR_IMPLAUSIBLE and the unkey (judged, the next key refused)

                    def rekey():
                        p.o.set(ptt=False)
                        p.o.idle(0.1)
                        p.o.set(ptt=True)
                        p.o.idle(0.1)
                        return read(h, TX_STATE)
                    swr_pre = swr_precondition(ctx, h, SWR_FWD[1], s2, gap=lambda: p.o.idle(0.01))
                    swr_act = swr_outcome(ctx, f"{label}: the SWR row", swr_pre, rekey)
                    since = mark(ctx)
                    if swr_act:
                        injected(ctx, SWR_TRIP[0], SWR_TRIP[1], True)
                        hold_until_off(ctx, p, since)
                        from .t_b9 import TLM_SWR
                        from .t_a3_81 import LIMIT_STATUS
                        h.recv(0.002)  # the host's socket drained right before the read (the drain audit, openg7250)
                        swr_ts = read(h, TX_STATE)  # gate 568 N1: the unkey's reason, the words still held
                        p.o.idle(0.01)
                        swr_during = (read(h, LIMIT_STATUS), read(h, TLM_SWR))  # during the word, information
                t_reset = mark(ctx)  # tb's own reset of the words: no RF off at or after it credited
                sensors(ctx, **NORMAL)
                p.o.set(ptt=False)
                p.o.idle(0.1)
                t_edge = mark(ctx)
                p.o.set(ptt=True)  # a new edge after the SWR unkey
                left_s = secs - (mark(ctx) - t_s) / 1e6 - kt_ms / 1000 - 0.5
                if left_s > 0:
                    p.o.idle(left_s)
                netlog = "net.log" in ctx.endpoint.get("fixtures", [])
                keylog = "key.log" in ctx.endpoint.get("fixtures", [])
                if netlog:  # the last High Priority send from net.log (emu on f82g: the mark was 22.5 ms late)
                    ctx.fixture("net.log", action="start")
                if keylog:  # the last High Priority datagram the image took (gate: where the last sent is not acted on)
                    ctx.fixture("key.log", action="start")
                if netlog or keylog:
                    p.o.idle(0.03)  # High Priority packets in the logs
                t_last = mark(ctx)
                # no High Priority packet: the keyed timeout; the socket read meanwhile (status packets for the
                # underflow bit), the DUC I&Q going on (iq_feed's own thread or the emulator's feed) past KT + 10 ms
                kt_pk = h.recv(kt_ms / 1000 + 0.2)
                from .t_atu import read as read_reg
                kt_ts = read_reg(h, TX_STATE)  # the unkey's reason (gate: KT judged only on reason 2)
                rf_ev = p.events()
                ended = end_duty(ctx)  # after the judged points (emu f82g: read while running, the end None)
                st_post = stats_now(ctx)  # unkeyed by the keyed timeout: the longest tick_limits call after the run
                if pcgap_why is None:
                    pcgap_rec = ctx.fixture(PCGAP, read=True) or {}
        finally:
            if ended is None:  # a raise before the points: the duty ended all the same, the next arm not refused
                ended = end_duty(ctx)
            p.o.set(ptt=False)
            p.o.idle(0.06)
            try:
                rec = ctx.fixture(STALL, read=True) or {}  # after the end: the window [start_t_us, end_t_us]
                ctx.fixture(STALL, clear=True)
            except Skip:
                rec = {}
            p.stop()
            h.stop()
    events = trace_events(ctx)
    applied = adc_at(events, SWR_TRIP[0], raw_word(ctx, SWR_TRIP[0], SWR_TRIP[1]), since)
    off, how = first_rf_off(rf_ev, t_last, events)
    t_ref, src, nl = None, "the bench's mark after its last send", []
    if netlog:
        from .t_a2 import netlog_read
        nl = netlog_read(ctx)
        t_ref, src = last_hp_send(nl, h.port, off)
    taken = None
    if keylog:
        from .t_a3_81 import keylog_last_taken, keylog_read
        taken = keylog_last_taken(keylog_read(ctx), t_last).get("last_hp_us")
        ctx.fixture("key.log", action="stop")
        ctx.check(f"information (not judged): {label}: the last High Priority packet, sent (net.log) and taken by the "
                  "image (key.log)", True, f"sent {t_ref} us ({src}), taken {taken} us; RF off {off} us")
        if kt_ref_choice(ctx) == "keylog" and taken is not None:
            t_ref, src = taken, "net.log's arrival (key.log: the last datagram the image took)"
    if t_ref is None:
        t_ref, src = t_last, f"the bench's mark after its last send ({src})"
    # the load in force at the judged points, else the case is a part (gate 546 F1)
    loaded, ld = load_point(rec, {"the first retune": t_retune, "the SWR word applied": applied,
                                  "the keyed timeout's RF off": off})
    ctx.check(f"information (not judged): {label}: the load in force at the judged points (cpu.stall's duty "
              "record, read after the duty's end)", True, f"{ld}; the duty {ended}")
    rf_on, rd = rf_on_point(rf_ev, applied, t_edge, t_last)
    ctx.check(f"information (not judged): {label}: RF on where RF off is taken (rf.log)", True, rd)
    pre = "" if loaded and rf_on else "information (not judged, a precondition not met): "
    if not loaded:
        ctx.part(f"{label}: the load not shown in force at the judged points: {ld}")
    if not rf_on:
        ctx.part(f"{label}: RF not shown on where RF off is taken: {rd}")
    if pre:
        ctx.no_pass = True
    loaded = loaded and rf_on
    # the share and its run
    ctx.check(f"information (not judged): {label}: held_share and the thread share under EXTI15_10 (cpu.stall's duty record)", True,
              f"{share_detail(rec)}; duty {duty_of(share)} of {PERIOD_US} us asked for the stated thread share "
              f"{share:.1%} (a3_82_floor_share), {secs:g} s from {t_s} us")
    # T-A3-76's lag over the band changes
    fo = [t for t in fpga_tx_off(events) if t_s <= t <= t_lag_end]
    win = [e for e in rf_ev if t_s <= e.get("t_us", -1) <= t_lag_end]
    offs = [rf_off_ref(fo, e["t_us"])[0] for e in win if e.get("kind") == "rf" and e.get("value") == 0]
    lag_step_check(ctx, win, offs, t_rf_off_us(ctx), 0, f"{RF_OFF_FPGA_NOTE if fo else RF_OFF_DRIVE_NOTE}; "
                   f"{label}{'' if loaded else '; a precondition not met'}", judged=loaded, lower=not fo)
    # Table A3-2's SWR trip (gate on f82g: RF on first, RF off as a state, before tb's reset of the words)
    ctx.check(f"information (not judged): {label}: the SWR row's preconditions before the reverse word, and "
              "LIMIT_STATUS and TLM_SWR during it", True,
              f"{swr_pre[1]}; during: LIMIT_STATUS, TLM_SWR {swr_during}")
    ok, d = trip_point(rf_ev, applied, events, t_reset, swr_rf_on, swr_ts)
    swr_name = (f"{label}: SWR above S2 (sensor.set while keyed, forward {SWR_FWD[1] / 1000:g} W and reverse "
                f"{SWR_TRIP[1] / 1000:g} W, SWR {SWR_RATIO:g} against S2 {SWR_S2:g}): RF off within {TRIP_MS} ms of the "
                f"word applied, before tb's reset of the words, held off to it, TX_STATE reason 4 with LIMIT_SWR (Table A3-2)")
    if swr_rf_on and not swr_act:
        pass  # swr_outcome judged it (a part, the image failing open, or SENSOR_IMPLAUSIBLE's reaction)
    elif ok is None:
        ctx.part(f"{swr_name}: {d}")
        ctx.no_pass = True
    else:
        ctx.check(f"{pre}{swr_name}", ok or not loaded, d)
    # the keyed timeout, judged only on a reason 2 unkey (gate, 30 Dec); an underrun's own point against B10.5
    reason = kt_reason(kt_ts)
    if reason == REASON_KT:
        ok, d = kt_point(off, t_ref, src, kt_ms)
        ctx.check(f"{pre}{label}: the keyed timeout: RF off by KEYED_TIMEOUT + 10 ms after the last High Priority "
                  "packet (B10.5)", ok or not loaded, f"{d}; RF off {how}; TX_STATE unkey reason 2")
    else:
        ctx.check(f"{label}: the row's setup: the keyed timeout's stretch unkeyed by reason 2 (keyed timeout), so the "
                  "keyed timeout is what was tested", False,
                  f"TX_STATE {None if kt_ts is None else hex(kt_ts)}: unkey reason {reason}"
                  + (" (TX IQ underrun: the DUC FIFO ran empty first)" if reason == REASON_UNDERRUN else ""))
        if reason == REASON_UNDERRUN:
            from .p2 import PORT_DDC
            from .t_a2 import sends_in_order
            uf = [d for p_, d, _ in kt_pk if p_ == PORT_DDC and len(d) > 30 and d[30] & UF_BIT]
            t_uf = next((t for t in sends_in_order(nl, PORT_DDC, h.port, uf) if t is not None), None) if uf else None
            ok, d = underrun_point(off, t_uf, kt_ms)
            name = f"{label}: the TX IQ underrun's unkey by the underrun time + 10 ms (B10.5)"
            if ok is None:
                ctx.part(f"{name}: {d}")
                ctx.no_pass = True
            else:
                ctx.check(f"{pre}{name}", ok or not loaded, f"{d}; RF off {how}")
    # gate (30 Dec): the longest gap between two limits_step entries keyed under the duty, a part until a gap measure
    # exists; the longest single tick_limits call (step_tick_limits_us, fw-m4) shown as information
    ctx.check(f"information (not judged): {label}: the longest single tick_limits call (GET_STATS "
              f"{TICK_CALL_FIELD}, a running maximum since the net task started)", True, tick_call_info(st_pre, st_post))
    name = (f"{label}: the longest gap between two limits_step entries keyed under the duty at most "
            f"{TICK_GAP_MAX_US / 1000:g} ms (10 ms less the 2 ms tick; {PCGAP})")
    ok, d = (None, pcgap_why) if pcgap_why else tick_gap_point(pcgap_rec)
    if ok is None:
        ctx.part(f"{name}: {d}")
        ctx.no_pass = True
    else:
        ctx.check(f"{pre}{name}", ok or not loaded, d)
    # no IWDG reset
    from .t_a3_emu import console_lines
    cause = reset_cause(ctx)
    con = console_lines(ctx, t_s) if "console.log" in ctx.endpoint.get("fixtures", []) else None
    ok, d = reset_point(events, t_s, cause, con, cause0)
    ctx.check(f"{pre}{label}: no IWDG reset under the load (hw.trace, IDENTIFY tag 17's change, the console)",
              ok or not loaded, d)


@test("T-A3-82")
def t_a3_82(ctx: Ctx):
    """A3.6 "Stall while keyed" (0147): cases (a) to (e) of the row at KEYED_TIMEOUT 500 ms and a written 100 ms,
    a3_82_runs cycles each (default 100). Needs cpu.stall (emu a2fd7e73) and hw.trace."""
    if STALL not in ctx.endpoint.get("fixtures", []):
        raise Skip("needs cpu.stall (the emulator's stall fixture, emu a2fd7e73; Annex P \"Emulator keying build\")")
    ctx.need("hw.trace")
    n, rng = runs(ctx), random.Random(int(ctx.params.get("a3_82_seed", 82)))
    cal = True
    if "f" in cases(ctx):  # (f)'s SWR row needs a calibration set in force (fw-m4, 30 Dec): tb's simulated set where
        from .t_emu_a3 import tx_path  # TX is locked (P-SEN-1 set 0 for every band; P-PWR-2 the build's board values)
        with Host(ctx.net) as h:
            cal = tx_path(ctx, h)
            h.stop()
    for kt in KT_MS:
        kts = f"KEYED_TIMEOUT {kt} ms"
        for case in cases(ctx):
            if case == "a":
                stall_cycles(ctx, "a", kt, rng, n, f"(a) {kts}, the stall never ends")
            elif case == "b":
                stall_cycles(ctx, "b", kt, rng, n, f"(b) {kts}, the stall ends within 10 ms before the reset")
            elif case == "e":
                stall_cycles(ctx, "e", kt, rng, n, f"(e) {kts}, the sample-ready handler never ends")
            elif case == "d":
                stall_cycles(ctx, "hang", kt, rng, n, f"(d) {kts}, a stall in a CW hang delay")
                idle_cases(ctx, kt, rng, n, f"(d) {kts}, a stall while not keyed")
            elif case == "c":
                clear_case(ctx, kt, f"(c) {kts}, no stall")
            elif case == "f" and not cal:
                ctx.part(f"(f) {kts}: TX locked, tb's simulated calibration set not taken (tx_path): not run")
                ctx.no_pass = True
            elif case == "f":
                sh = floor_share(ctx)
                duty_case(ctx, kt, rng, f"(f) {kts}, EXTI15_10 held {duty_of(sh)} of each {PERIOD_US} us, the stated "
                                        f"thread share {sh:.1%} (DRDY storm)")


def idle_cases(ctx, kt_ms: int, rng: random.Random, n: int, label: str) -> None:
    """(d) not keyed: nothing from the backstop: no reset by it (the record's reset_t_us empty) and no keyed-stall
    entry."""
    bad, k, misses = [], 0, 0
    while k < n:
        rec, log = idle_stall(ctx, kt_ms, rng)
        if rec.get("state") != "fired":
            misses += 1
            if misses >= MISS_LIMIT:
                raise RunnerFault(f"pacing: cpu.stall {rec.get('state')} {MISS_LIMIT} times in a row ({label})")
            continue
        misses = 0
        k += 1
        named = [t for t in log if "keyed-stall" in t]
        if rec.get("reset_t_us") is not None or named:
            bad.append(f"cycle {k}: reset {rec.get('reset_t_us')}, entries {named[:2]}")
    ctx.check(f"{label}: nothing from the backstop (no reset, no keyed-stall entry)", not bad,
              f"{n - len(bad)} of {n} cycles" + (f"; {'; '.join(bad[:3])}" if bad else ""))


def clear_case(ctx, kt_ms: int, label: str) -> None:
    """(c) no stall, under T-A3-81's load and T-A3-13's flood (no_stall): PB14 never low while keyed, no keyed-stall
    entry, and the keyed timeout's unkey (reason 2) when the packets stop; the flood's rate noted, a part below line
    rate (flood_rates)."""
    from .trace import pin_level_at
    from .t_m3_caps import flood_rates
    events, log, reason, rates = no_stall(ctx, kt_ms)
    key = next((_t(e) for e in sorted(events, key=_t) if e.get("kind") == "gpio" and e.get("pin") == "PF6"
                and e.get("level") == 1), None)
    low = None if key is None else pin_level_at(events, "PB14", 0, key)
    ctx.check(f"{label}: the backstop never acts: PB14 not low while keyed (hw.trace)", key is not None and low is None,
              f"keyed (T/R) at {key}, PB14 low at {low}")
    named = [t for t in log if "keyed-stall" in t]
    ctx.check(f"{label}: no keyed-stall entry", not named, f"{named[:2]}")
    ctx.eq(f"{label}: the keyed timeout unkeys when the packets stop (TX_STATE unkey reason 2)", reason, 2)
    flood_rates(ctx, rates)  # a part where the bench's flood did not reach line rate (as T-A3-13)
