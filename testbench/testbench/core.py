"""Test framework: registry, checks, endpoint, results (testbench/docs/testlist-format.md).

Black box: a test knows the spec and the endpoint only. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import json
import socket
import time
from dataclasses import dataclass, field
from typing import Callable

REGISTRY: dict[str, Callable] = {}


IQ_FEEDS = ("quiet", "zero", "own")  # a test's declared DUC I&Q while it holds PTT (the radio target; radio.py)


def test(*ids: str, trace_pins: list | None = None, trace_since: str = "start", whole=False, own_boot=False,
         iq: str | None = None):
    """Register a test function for one or more catalogue ids. `trace_pins`: extra pins the
    hw.trace of this test watches; `trace_since`: "start" (judge pins from the trace start
    snapshot on) or "boot" (from the boot event + 20 us on, A3.6; 0045). `whole`: the claim needs
    every part, so a part that cannot run (PartSkip, Ctx.part) leaves no pass; a tuple: only where
    the endpoint offers all these fixtures and the run gives these parameters. `own_boot`: the test
    cannot put back what it changes; not in lists for --boot per-list. `iq`: the DUC I&Q the test needs while it
    holds PTT on the radio target, which feeds only what a test declares (radio.py): "quiet" (the model's quiet
    samples, I = +64 LSB, about -100 dBFS: RF commanded, no measurable power), "zero" (every sample 0: RF not
    commanded, A3.9a item 6) or "own" (the test sends its own samples)."""
    if iq is not None and iq not in IQ_FEEDS:
        raise ValueError(f"iq must be one of {IQ_FEEDS}, not {iq!r}")

    def deco(fn):
        fn.whole = whole
        fn.own_boot = own_boot
        fn.iq = iq
        fn.trace_pins = trace_pins
        fn.trace_since = trace_since
        for i in ids:
            REGISTRY[i] = fn
        return fn
    return deco


class Skip(Exception):
    pass


class PartSkip(Skip):
    """A later part of a test cannot run here: with checks already made, the test is judged on
    them and the part is noted; with none, it is a skip."""


class NotShown(Skip):
    """The test ran but could show nothing of its claim: a skip (a failed check still fails it),
    whatever checks its preparation made."""


class Blocked(Exception):
    pass


# Operations of a fixture group whose name is not the group's own (testlist-format section 4)
FIXTURE_GROUP = {op: "dhcp.server" for op in ("dhcp.start", "dhcp.stop", "dhcp.offer", "dhcp.nak",
                                              "dhcp.expire", "dhcp.log")}
FIXTURE_GROUP["time.advance"] = "time.scale"

NOT_READY_RETRY_S = 60
NOT_READY_POLL_S = 0.2
CLEARABLE = ("power.cut", "flash.fault", "cpu.fault", "cpu.stall")  # (v1.11) fixtures that arm something a clear can
# drop; cpu.stall (emu a2fd7e73; T-A3-82): a stall armed in a cycle that ends in an error must not reach the next test


class RunnerFault(Exception):
    """The runner or its control socket failed (no answer, broken connection): the result is
    "error" with the runner named as the cause, not a verdict on the firmware."""


class Missing(Exception):
    """An expected reply did not come: the test fails (it is a verdict on the endpoint, not a
    bench error). Raised by Ctx.got() and by the helpers that read replies."""


def is_model(endpoint: dict) -> bool:
    """The reference model, by its own marker: the endpoint's kind "refmodel". Not by a "model" key: another target
    may carry one too (the emulator's model.proposed list of 1 Dec made the bench take the emulator for the model, so
    every radio-time wait ran in host time)."""
    return endpoint.get("kind") == "refmodel"


# Decisions accepted by ON8ST on 5 Dec 2026 (spec/draft bc0335a): spec text, in force on every target. The bench judges
# them whatever an endpoint lists. 0088 and 0104 are the build's (no model switch).
ACCEPTED = ("0084", "0085", "0086", "0088", "0089", "0090", "0091a", "0094", "0095", "0098", "0099", "0100", "0101",
            "0102", "0103", "0104", "0105", "0106", "0107a", "0108", "0110")


def proposed_list(endpoint: dict) -> list:
    """The decisions the target follows: every accepted one (ACCEPTED, in force on every target), and any other the
    emulator's emulator.proposed or the reference model's model.proposed lists (a decision still proposed)."""
    out = list(ACCEPTED)
    for block in ("emulator", "model"):
        for sw in ((endpoint.get(block) or {}).get("proposed") or []):
            if sw not in out:
                out.append(sw)
    return out


@dataclass
class Ctx:
    endpoint: dict
    params: dict = field(default_factory=dict)
    checks: list = field(default_factory=list)
    notes: list = field(default_factory=list)
    parts: list = field(default_factory=list)  # parts of the claim that did not run
    no_pass: bool = False  # a part that did not run leaves no pass here, whatever the test's `whole`
    trace_pins: list | None = None  # extra pins a test watches (hw.trace start {pins})
    trace_since: str = "start"  # from when pin levels are judged: "start" or "boot" (+20 us)
    trace_start_t_us: int | None = None  # emulated time of the trace start, if the runner gives it

    fixture_retries: int = 0  # "not ready" answers retried in this test (result.json fixture_retries)
    data: dict = field(default_factory=dict)  # result.json "data": a test's raw inputs to its judging (T-A3-81 key.log)

    @property
    def trace_file(self) -> str | None:
        """v1.3: the live trace file of this test, from hw.trace start. Reading it marks the test as one that uses
        the trace, so a trace start or stop that failed is a part of it (run_one)."""
        self.__dict__["_trace_used"] = True
        return self.__dict__.get("_trace_path")

    @trace_file.setter
    def trace_file(self, v: str | None):
        self.__dict__["_trace_path"] = v

    @property
    def net(self):
        from .net import Net
        if "_net" not in self.__dict__:
            self.__dict__["_net"] = Net(self.endpoint)
        return self.__dict__["_net"]

    @property
    def radio_ip(self) -> str:
        return self.endpoint["radio"]["ip"]

    def reading(self, key: str, prompt: str, unit: str, lo: float | None = None, hi: float | None = None):
        """An operator's instrument reading on the radio target (readings.py); None and a part where none is given."""
        from .readings import reading
        return reading(self, key, prompt, unit, lo, hi)

    def capture(self, key: str, prompt: str, kinds: dict) -> list | None:
        """An operator's (or a capture tool's) scope capture on the radio target (readings.py); None and a part."""
        from .readings import capture
        return capture(self, key, prompt, kinds)

    def confirm(self, key: str, prompt: str) -> bool:
        """An operator's yes to a set-up step on the radio target (readings.py); False and a part otherwise."""
        from .readings import confirm
        return confirm(self, key, prompt)

    @property
    def operator(self) -> bool:
        """The radio target with operator inputs (a readings file or the terminal): instruments stand in for the
        model's observation fixtures."""
        from . import readings
        return readings.SOURCES is not None

    @property
    def host_ip(self) -> str:
        return self.endpoint["hosts"][0]["ip"]

    @property
    def kind(self) -> str:
        return self.endpoint.get("kind", "?")

    def check(self, name: str, ok, detail: str = "") -> bool:
        ok = bool(ok)
        if not detail:
            detail = "ok" if ok else "condition not met"
        self.checks.append({"name": name, "ok": ok, "detail": detail})
        return ok

    def part(self, why: str):
        """A part of the claim that cannot run here: noted; no pass where the test is whole."""
        self.parts.append(why)
        self.notes.append(why)

    def at_least(self, name: str, n: int, k: int = 1, what: str = "packets") -> bool:
        return self.check(name, n >= k, f"{n} {what}")

    def all_of(self, name: str, items: list, pred) -> bool:
        """Every item satisfies pred; the detail names the first that does not."""
        bad = [i for i in items if not pred(i)]
        return self.check(name, not bad and bool(items),
                          "nothing received" if not items else
                          f"all {len(items)} ok" if not bad else f"{len(bad)} of {len(items)} not, first: {bad[0]!r}"[:300])

    def got(self, value, what: str, observed: str = "no reply"):
        """The reply a test needs; without it the test fails here with `what` and the
        observation (format v1.3 section 5: a missing reply is a fail, not an error)."""
        if value is None or value == [] or value == {}:
            raise Missing(f"{what}: {observed}")
        return value

    def eq(self, name: str, got, want) -> bool:
        return self.check(name, got == want, f"got {fmt(got)}, want {fmt(want)}")

    def need(self, fixture: str):
        """A fixture is offered when `fixtures` lists it by its group name (section 4 table) or
        by the operation name; either form satisfies a need for the other."""
        have = set(self.endpoint.get("fixtures", []))
        if fixture == "fixed_ports" and any(h.get("fixed_ports") for h in self.endpoint.get("hosts", [])):
            return  # v1.12: met by hosts[i].fixed_ports also where the endpoint (v1.4-v1.11) lacks the flag
        group = FIXTURE_GROUP.get(fixture, fixture)
        ops = {op for op, g in FIXTURE_GROUP.items() if g == group}
        if fixture in have or group in have or ops & have:
            return
        raise Skip(f"fixture:{fixture}")

    def sensor_raw_args(self, args: dict) -> dict:
        """(v1.12) sensor.set where the endpoint offers the raw form (fixture_options lists "raw"): the engineering
        `value` turned into `raw` with the endpoint's `sensor_conv` {name: [scale, offset]} (engineering = raw x scale
        + offset; the conversion of the calibration set the run uses), so a test written in engineering units runs
        there. No conversion known for the name, or a missing sensor (value null, which raw cannot say): a skip that
        names it. Elsewhere (the reference model) the value goes as it is."""
        if "raw" not in ((self.endpoint.get("fixture_options") or {}).get("sensor.set") or []):
            return args
        args = dict(args)
        name, v = args.get("name"), args.pop("value")
        if v is None:
            raise Skip("fixture:sensor.set (a missing sensor: this endpoint takes the raw form only)")
        conv = (self.endpoint.get("sensor_conv") or {}).get(name)
        if not conv and self.kind == "emulator":
            # no sensor_conv (emu's FIXTURES: not delivered): the image converts with the set in its store, tb's
            # simulated set (emu_calibrate), so the raw word comes from that set (openg7250, 13 Dec)
            from .encodings import sim_raw
            raw = sim_raw(name, v)
            if raw is not None:
                args["raw"] = raw
                return args
        if not conv:
            raise Skip(f"fixture:sensor.set (raw, no conversion known: {name})")
        scale, off = conv
        args["raw"] = max(0, int((v - off) // scale))
        return args

    def fixture(self, op: str, /, _timeout: float = 30.0, **args):  # "op" may be an argument too (flash.fault)
        """Call a fixture on the control socket (section 4). `_timeout`: the wall time the answer
        may take (30 s; a blocking fixture such as time.advance passes more)."""
        if op == "rf.log" and self.operator:  # the radio target: scope captures stand in (t_m3_rfpath.scope_rflog)
            from .t_m3_rfpath import scope_rflog
            return scope_rflog(self, args.get("action"))
        if op == "sensor.set" and "value" in args:
            args = self.sensor_raw_args(args)
        self.need(op)
        ask = self.__dict__.get("_agent_timeout_s")  # emu/bench b915a855: the runner's agent request timeout per call
        if ask and self.kind == "emulator" and "agent_timeout_s" not in args:
            args = dict(args, agent_timeout_s=ask)
            _timeout = max(_timeout, ask + 5.0)  # the bench's socket wait past the runner's own
        addr = self.endpoint["control"]["address"]
        host, port = addr.rsplit(":", 1)
        # emulated time can run slower than wall time: allow 30 s per fixture call. During a
        # power cycle the runner answers "emulator not ready" at once (v1.4): retried for 60 s,
        # only where the op was not carried out (carried_out false, or no such field before v1.11);
        # carried_out "unknown" is a runner error, never retried. Each retried call is noted.
        w_first = time.monotonic()
        deadline = w_first + NOT_READY_RETRY_S
        retries = 0
        while True:
            t_call = time.monotonic()
            try:
                with socket.create_connection((host, int(port)), timeout=_timeout) as s:
                    s.sendall((json.dumps({"op": op, "args": args}) + "\n").encode())
                    line = s.makefile().readline()
                rep = json.loads(line)
            except (OSError, ValueError) as e:  # socket.timeout is an OSError
                raise RunnerFault(f"runner: fixture {op}: {type(e).__name__}: {e} (after {time.monotonic() - t_call:.1f} s "
                                  f"wall, bench timeout {_timeout:.0f} s)") from None
            if not rep.get("ok") and "carried_out" not in rep and \
                    "carried_out" in (self.endpoint.get("fixture_error_fields") or {}):
                # (v1.11) the endpoint names the field: an error answer without it says nothing safe
                self.fixture_retries += retries
                raise RunnerFault(f"runner: fixture {op}: {rep.get('error')!r} with no carried_out, which the endpoint "
                                  "names in fixture_error_fields: not retried")
            if not rep.get("ok") and rep.get("carried_out") == "unknown":
                # the op may have been carried out (a request with no reply): a retry could do it twice
                self.fixture_retries += retries
                raise RunnerFault(f"runner: fixture {op}: {rep.get('error')!r} (carried_out unknown: not retried)")
            if rep.get("ok") or "not ready" not in str(rep.get("error", "")) or rep.get("carried_out", False) is not False:
                break
            if retries == 0:
                first_err, first_rep = rep.get("error"), rep
            if time.monotonic() >= deadline:
                self.fixture_retries += retries
                raise RunnerFault(f"runner: fixture {op}: still {rep.get('error')!r} after {NOT_READY_RETRY_S} s "
                                  f"({retries} retries)")
            retries += 1
            time.sleep(NOT_READY_POLL_S)
        if retries:
            self.fixture_retries += retries
            self.notes.append(f"runner: fixture {op} answered {first_err!r} and was retried {retries} times over "
                              f"{time.monotonic() - w_first:.1f} s wall before its answer"
                              + ("" if "carried_out" in first_rep else " (no carried_out field: the runner did not "
                                 "say whether the op was carried out)"))
        if not rep.get("ok"):
            raise Skip(rep.get("error", f"fixture:{op}"))
        if op == "sensor.set" and not self.__dict__.get("_arm_sensor_call"):  # the arm path leaves these alone
            self.__dict__.setdefault("_sensors_test", set()).add(args.get("name"))
        if op == "sensor.raw" and args.get("signal") is not None:  # (v1.11) cleared at the test end (run_one)
            raw = self.__dict__.setdefault("_raw_signals", [])
            if args.get("clear"):
                if args["signal"] in raw:
                    raw.remove(args["signal"])
            elif args["signal"] not in raw:
                raw.append(args["signal"])
        if op in CLEARABLE:
            armed = self.__dict__.setdefault("_armed_fixtures", [])
            if args.get("clear"):
                if op in armed:
                    armed.remove(op)
            elif not args.get("read") and op not in armed:
                armed.append(op)
        val = rep.get("value")
        if op == "rf.log" and args.get("action") in ("start", "stop") and args.get("from") is None:
            self.rf_log_mark(args["action"], val)
        if op == "rf.log" and args.get("action") in ("read", "stop") and args.get("from") is None:
            val = self.rf_log_pages(val, args["action"])
        return val

    def rf_log_mark(self, action: str, val) -> None:
        """rf.log's runs in radio time, (start, stop or None) in _rf_log_runs: on the emulator the SEND lines' ports
        (A, C, F, H) are hooked, their gpio events store-exact, only while rf.log runs (emu, 27 Dec); elsewhere a 50 us
        sampler's (item4). The time from the answer's t_us, else hw.observe, else None (unknown)."""
        t = val.get("t_us") if isinstance(val, dict) else None
        if t is None and "hw.observe" in self.endpoint.get("fixtures", []):
            try:
                t = (self.fixture("hw.observe") or {}).get("t_us")
            except Skip:
                t = None
        runs = self.__dict__.setdefault("_rf_log_runs", [])
        if action == "start":
            runs.append([t, None])
        elif runs and runs[-1][1] is None:
            runs[-1][1] = t if t is not None else -1  # stopped at an unknown time: -1, judged as not hooked after it

    def rf_log_pages(self, val, action: str):
        """The emulator's rf.log answers at most 5000 events a page ({count, dropped, from, next, events}): the rest is
        read from `next` on and joined. The model's answer has no `next` and is returned as it is. A page that does not
        move on ends the loop, so a runner that repeats a page cannot hold the test."""
        if not isinstance(val, dict) or not isinstance(val.get("next"), int):
            return val
        events, page = list(val.get("events") or []), val
        for _ in range(200):  # 200 pages are a million events; the log keeps 100000
            nxt = page["next"]
            if len(page.get("events") or []) < 5000 or nxt <= (page.get("from") or 0):  # a page that is not full is the last
                break
            page = self.fixture("rf.log", action=action, **{"from": nxt})
            if not isinstance(page, dict) or not isinstance(page.get("next"), int):
                break
            events += page.get("events") or []
        out = dict(val)
        out["events"] = events
        if len(events) > len(val.get("events") or []):
            self.notes.append(f"rf.log: {len(events)} events read in pages")
        return out

    def clear_armed(self, where: str):
        """(v1.11) Drop what this test armed with power.cut, flash.fault, cpu.fault or cpu.stall and has not fired, with the
        fixture's clear where the endpoint's fixture_options lists it, so that it cannot fire in a put-back or in
        the next test. What a clear still found armed is noted; a fault not clearable here is noted too."""
        armed = self.__dict__.get("_armed_fixtures") or []
        opts = self.endpoint.get("fixture_options") or {}
        for op in list(armed):
            if "clear" not in (opts.get(op) or []):
                armed.remove(op)
                self.notes.append(f"{where}: {op} was armed in this test and fixture_options offers no clear for it: "
                                  "if it did not fire, it may still")
                continue
            try:
                r = self.fixture(op, clear=True)
            except Exception as e:  # noted only: it runs in finally blocks, where it must not hide the first error
                armed.remove(op)
                self.notes.append(f"{where}: {op} clear answered {type(e).__name__}: {e}: what it armed may still fire")
                continue
            r = r if isinstance(r, dict) else {}
            if r.get("cleared"):
                extra = f", state before {r['state_before']}" if r.get("state_before") is not None else ""
                self.notes.append(f"{where}: {op} still armed, dropped by its clear (cleared {r['cleared']}{extra})")
        for sig in list(self.__dict__.get("_raw_signals") or []):  # (v1.11) sensor.raw values set by this test
            try:
                self.fixture("sensor.raw", signal=sig, clear=True)
            except Exception as e:  # noqa: BLE001 - noted only, as the clears above
                self.__dict__["_raw_signals"].remove(sig)
                self.notes.append(f"{where}: sensor.raw {sig} clear answered {type(e).__name__}: {e}: the value may stay")


class RadioClock:
    """Seconds of radio time: hw.observe t_us on an emulator, else the wall clock (the reference
    model runs in real time; its clock only jumps on time.advance). t_us restarts at a power
    cycle; now() keeps counting. While hw.observe does not answer, wall time stands in."""

    def __init__(self, ctx):
        self.ctx = ctx
        self.emu = "hw.observe" in ctx.endpoint.get("fixtures", []) and not is_model(ctx.endpoint)
        self.total, self.last, self.wall, self.misses = 0.0, None, time.monotonic(), 0

    def now(self) -> float:
        t, err = None, None
        if self.emu:
            try:
                t = (self.ctx.fixture("hw.observe") or {}).get("t_us")
            except (Skip, RunnerFault) as e:
                self.misses += 1
                err = str(e)
        w = time.monotonic()
        if t is not None and self.last is not None:
            self.total += (t - self.last if t >= self.last else t) / 1e6
        else:
            self.total += w - self.wall
            if self.emu and (t is None or self.misses):  # a step counted in wall time for want of hw.observe
                miss = self.ctx.__dict__.setdefault("_clock_misses", dict(n=0, wall_s=0.0, steps=0, first=None))
                miss["n"] += t is None
                miss["steps"] += 1
                miss["wall_s"] += w - self.wall
                miss["first"] = miss["first"] or err
        self.last, self.wall = t, w
        return self.total


def time_scale(endpoint: dict) -> float:
    """Radio seconds per host second: the emulator block's time_scale (emu's speed study), else a top-level one, else
    1. Only a value above 1 changes the bench (p2.Host.time_scale)."""
    for v in ((endpoint.get("emulator") or {}).get("time_scale"), endpoint.get("time_scale")):
        try:
            if v is not None and float(v) > 0:
                return float(v)
        except (TypeError, ValueError):
            pass
    return 1.0


WALL_CAP = (12, 60)  # a radio-time wait gives up on the wall clock only after 12x its radio time + 60 s


def radio_poll(ctx, limit_s: float, probe, every: float = 0.5, clock: RadioClock | None = None):
    """probe() until it gives a truthy value or limit_s of radio time has passed (hw.observe on an emulator, the
    wall clock on the model), so a slow host makes the wait longer on the wall clock and never shorter in radio
    time. (value or None, radio s waited, capped): capped is True where the wall cap ended the wait before
    limit_s of radio time had passed, which is the bench's give-up, not the radio's failure."""
    clock = clock or RadioClock(ctx)
    w0, r0 = time.monotonic(), clock.now()
    while True:
        got = probe()
        el = clock.now() - r0
        if got:
            return got, el, False
        if el >= limit_s:
            return None, el, False
        if time.monotonic() - w0 > WALL_CAP[0] * limit_s + WALL_CAP[1]:
            return None, el, True
        if every:
            time.sleep(every)


def judge_silent(ctx, name: str, radio_s: float, probe, every: float = 0.0) -> bool:
    """A negative check ("nothing answers") held for radio_s of radio time, not host time: on an emulator slower than
    the host the window grows on the wall clock by the emulated-to-wall ratio (hw.observe), so it never covers less
    of the radio's time than the claim. probe(): one short send and listen, truthy (what came) on an answer. An
    answer fails the check; a window the wall cap ended early is a part not judged, and no pass."""
    got, el, capped = radio_poll(ctx, radio_s, probe, every=every)
    if got:
        return ctx.check(name, False, f"{got!r} after {el:.2f} s of radio time"[:300])
    if capped:
        ctx.part(f"{name}: not judged: the bench's wall cap ended the window after {el:.2f} of {radio_s:g} s of radio "
                 "time")
        ctx.no_pass = True
        return True
    return ctx.check(name, True, f"nothing in {el:.2f} s of radio time")


def radio_wait(ctx, radio_s: float, every: float = 0.25) -> float:
    """Wait radio_s of radio time (wall time on the model); the radio s waited."""
    return radio_poll(ctx, radio_s, lambda: None, every=every)[1]


def fmt(v):
    if isinstance(v, int) and v > 255:
        return hex(v)
    return repr(v)


def run_one(tid: str, ctx: Ctx) -> dict:
    fn = REGISTRY.get(tid)
    t0 = time.monotonic()
    res: dict = {"id": tid}
    if fn is None:
        res.update(status="skip", reason="not implemented in the test bench yet")
        return res
    ctx.trace_pins = getattr(fn, "trace_pins", None)
    ctx.trace_since = getattr(fn, "trace_since", "start")
    ctx.__dict__["_test_id"] = tid  # the key of a readings file's entry (readings.py)
    flash = False
    lost: list[tuple[str, str]] = []  # (what, why): a fixture error that left a check of this test not run

    def flash_rules():
        if not flash:
            return
        from .flash import check_flash
        entries: list = []
        for _ in range(1000):
            r = ctx.fixture("flash.log", action="read", **{"from": len(entries)}) or {}
            entries += r.get("entries", [])
            if len(entries) >= r.get("count", 0):
                if r.get("dropped"):
                    ctx.check("flash.log: no entries dropped", False, f"dropped {r.get('dropped')}")
                break
        for name, ok_, detail in check_flash(entries):
            ctx.check(name, ok_, detail)

    def whole() -> bool:
        if ctx.no_pass:
            return True
        w = getattr(fn, "whole", False)
        return w if isinstance(w, bool) else all(x in ctx.endpoint.get("fixtures", []) or ctx.params.get(x) for x in w)

    def judged(otherwise: str, reason: str):
        """Failed checks fail the test; with none the result is `otherwise`."""
        bad = [c for c in ctx.checks if not c["ok"]]
        res.update(status="fail" if bad else otherwise, reason=reason if not bad else
                   f"{bad[0]['name']}: {bad[0]['detail']}" + (f" (+{len(bad) - 1} more)" if len(bad) > 1 else ""))
        if bad and reason:
            ctx.notes.append(reason)
    from . import p2
    p2.Host.radio_clock = (lambda: RadioClock(ctx).now)  # the quiet I&Q feed paced in this test's radio time
    p2.Host.time_scale = time_scale(ctx.endpoint)
    try:
        if "hw.trace" in ctx.endpoint.get("fixtures", []):
            # safe-state checks count from the start of each test (format v1.1 section 4)
            try:
                rep = ctx.fixture("hw.trace", action="start", **({"pins": ctx.trace_pins} if ctx.trace_pins else {}))
                ctx.trace_file = (rep or {}).get("file") if isinstance(rep, dict) else None
                ctx.trace_start_t_us = (rep or {}).get("t_us") if isinstance(rep, dict) else None
            except Skip as e:
                lost.append(("trace_start", f"hw.trace start answered {e}: no trace for this test, so its trace checks "
                                            "(safe state since the start, boot, link and force events) did not run"))
        flash = "flash.log" in ctx.endpoint.get("fixtures", []) and not getattr(fn, "flash_log_own", False)
        if flash:  # v1.8: run-wide flash rules from the start of each test
            try:
                ctx.fixture("flash.log", action="start")
            except Skip as e:
                flash = False
                lost.append(("flash_log", f"flash.log start answered {e}: the run-wide flash rules of this test did "
                                          "not run"))
        ctx.__dict__.pop("_trace_used", None)  # from here: whether the test itself reads the trace
        ctx.__dict__.pop("_agent_timeout_s", None)  # a row's raised agent timeout (T-A3-13) stays its own
        fn(ctx)
        own = len(ctx.checks)  # the run-wide flash rules alone are no verdict on the test's claim
        flash_rules()
        if own:
            judged("skip" if ctx.parts and whole() else "pass", "")
        elif ctx.parts:  # nothing judged here, every part named (an also row on a target without its fixtures)
            judged("skip", "parts only: " + "; ".join(ctx.parts)[:300])
        else:
            judged("fail", "no checks recorded")
    except RunnerFault as e:
        res.update(status="error", reason=str(e))
    except Missing as e:
        ctx.checks.append({"name": str(e).split(":")[0], "ok": False, "detail": str(e)})
        res.update(status="fail", reason=str(e))
    except PartSkip as e:  # the rest of the test cannot run: the checks so far still judge it
        own = len(ctx.checks)
        try:
            flash_rules()
        except (Skip, RunnerFault) as e2:
            ctx.notes.append(f"run-wide flash rules not judged: {e2}")
        judged("pass" if own and not whole() else "skip", f"part not run: {e}" if own else str(e))
    except Skip as e:
        judged("skip", str(e))
    except Blocked as e:
        res.update(status="blocked", reason=str(e))
    except Exception as e:  # noqa: BLE001 - a broken test is an error result
        res.update(status="error", reason=f"{type(e).__name__}: {e}")
    p2.Host.radio_clock = None
    p2.Host.time_scale = 1.0
    try:  # gate 605 N1: the rows that judge a span across a WFI say on which clock (a note, no verdict change)
        from .time_base_n1 import note
        note(ctx, tid)
    except Exception as e:  # noqa: BLE001 - the result is already judged
        ctx.notes.append(f"gate 605 N1 note not added: {type(e).__name__}: {e}")
    try:  # (v1.11) nothing this test armed reaches the next one
        ctx.clear_armed("at the test end")
    except Exception as e:  # noqa: BLE001 - the result is already judged; say what was not cleared
        ctx.notes.append(f"at the test end: the clears did not run: {type(e).__name__}: {e}")
    if "_emu_cal" in ctx.__dict__:  # the calibration set a keyed row wrote on the emulator (t_emu_a3.emu_calibrate)
        try:
            from .t_emu_a3 import emu_uncalibrate
            emu_uncalibrate(ctx)
        except Exception as e:  # noqa: BLE001 - the result is already judged; say what was not cleared
            ctx.notes.append(f"at the test end: the calibration set not cleared: {type(e).__name__}: {e}")
    used = ctx.__dict__.get("_trace_used", False)
    if ctx.__dict__.get("_trace_path"):
        try:  # v1.3: dropped events make the trace checks incomplete
            rep = ctx.fixture("hw.trace", action="stop") or {}
            if rep.get("dropped"):
                ctx.checks.append({"name": "hw.trace: no events dropped", "ok": False, "detail": str(rep)})
                if res.get("status") == "pass":
                    res["status"] = "fail"
        except Skip as e:
            lost.append(("trace_stop", f"hw.trace stop answered {e}: 'hw.trace: no events dropped' not checked, so "
                                       "the trace this test read may be incomplete"))
        except RunnerFault as e:
            ctx.notes.append(f"{e} (at the end of the test)")
            if res.get("status") == "pass":
                res["status"] = "error"
    for what, why in lost:
        # the verdict relies on it: the flash rules always; the trace where the test read it
        if what == "flash_log" or used:
            ctx.part(why)
            ctx.no_pass = True
            if res.get("status") == "pass":
                res.update(status="skip", reason=f"part not run: {why}")
        else:
            ctx.notes.append(f"{why} (this test reads no trace: its verdict does not rely on it)")
    miss = ctx.__dict__.get("_clock_misses")
    if miss:
        ctx.notes.append(f"radio clock: hw.observe gave no time {miss['n']} times ({miss['first'] or 'no t_us'}); "
                         f"{miss['steps']} steps, {miss['wall_s']:.1f} s in all, counted in wall time instead of "
                         "emulated time")
    res["fixture_retries"] = ctx.fixture_retries
    if ctx.notes:
        res["reason"] = "; ".join(filter(None, [res.get("reason", ""), *ctx.notes]))
    res["duration_s"] = round(time.monotonic() - t0, 3)
    res["wall_s"] = res["duration_s"]  # the bench measures wall time; a runner may replace duration_s
    res["checks"] = ctx.checks
    if ctx.data:
        res["data"] = ctx.data
    if ctx.parts:
        res["parts"] = list(ctx.parts)  # the parts of the claim not run (the radio day's gates read them)
    if ctx.__dict__.get("_readings"):
        res["readings"] = ctx.__dict__["_readings"]  # the operator inputs the verdict used (readings.py)
    return res
