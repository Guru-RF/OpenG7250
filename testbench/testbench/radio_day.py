"""The radio day (PLAN 35 item 2): what the bench runs first on a real radio, in order, with stop rules, from spec
analysis/measurement-protocols.md section 0 (0.1 the order, from no RF to RF and from the lowest power up; 0.2 the
bench rules of every keyed step, 0105 item 6 and 0109).

  python3 -m testbench radio-day --endpoint ep.json [--stage 1|2|3|4] [--dry-run] [--allow-key --dummy-load]
                                 [--readings FILE] [--operator] [--param k=v] [-o dir]

Stages (each runs only after the one before it ended without a failure; spec's cross-check of b47f0b8 and the
coordinator's decisions, 1 Dec):
1. No RF: the drill with keying refused (it ends before the arm, or at NOT_CALIBRATED), then every needs-radio test
   without a TX part. Set-up: a dummy load on both antenna ports, no antenna (HIS 90); this image flashed after F1
   passed (P-SYS-5).
2. Receive: protocol 1.2 is ctl's (measure rx twice, rx1-file pass, then measure rx --keep writes and keeps the
   P-RX-2 set; T-B6-28 writes nothing); the stage starts once that is confirmed ("rx kept"), runs T-B6-28 as a test on
   the kept set, which must pass (DDC0 is not offered before P-RX-2, B6.1), then the other B6 tests, the generator
   with a known tone confirmed for T-B6-11 and -12. A TX request is refused.
3. Keyed at 5 W at most, on the measurement build of 0105 with its cap: the drill with keying (LIMIT_FWD_POWER 5 W),
   then the needs-radio tests with a TX part and those the TX guard stopped in stages 1 and 2, one at a time. Every
   result is marked "measurement build: not counted" (Annex P: a test build is not for a conformance test). Here
   alone, a test that holds PTT itself gets zero DUC I&Q (every sample 0; 0.2, ec1ef99), logged as "zero I&Q feed
   while PTT held".
4. Keyed conformance, counted: a release build with record tx bit 4 = 1 (0109 item 2); the same tests. It does not
   start while the record says tx bit 4 = 0.
Set-up of the keyed stages (0.2): a dummy load rated for the cap on the port in use and one on the other port, no
antenna; the wattmeter in line; the operator at the bench; the supply within 13.8 V +-15 % by the DMM (11.73 to
15.87 V), never above; 0093's gate, "first key: ON8ST's go" until 0093 is accepted. The PA temperature is read
before the stage and after each keyed test (above 60 degC: a stop, to cool). Each keyed session gets
LIMIT_TX_TIME = 30 s (0.2: at most 30 s of continuous TX), so the radio enforces it.
Stage 3 starts once ctl's supply step 2.2 is confirmed. Inside it, in ctl's order: the drill at 5 W; then the
operator confirms P-PWR-5 (the bias, 0112; protocol 6.1) and P-SEN-1 and P-PWR-1 written (ctl's sweeps 6 and 7 at
5 W and calibration add); then the keyed tests. At a raised cap ctl's sweeps come again first. Before P-PWR-1 the
drive is capped by the measurement flag's drive cap (0105 item 4, spec a321d95): at most 25 at the first setting,
raised only between sessions after the wattmeter is read at the cap in force.

Stop rules: a set-up step not confirmed, a reading missing or outside its range, a drill stop, or a test with
status fail or error ends the day at that stage; nothing after it runs. The confirmations and readings come from
--readings or --operator (testbench/readings.py), under the test id "radio-day". Exit status: 0 every stage asked
ran without a failure; 1 a stop rule ended the day; 2 the preflight refused the endpoint.

GPL-3.0-or-later, (c) 2026 ON8ST.
"""
from __future__ import annotations

import argparse
import json
import sys
from dataclasses import dataclass
from pathlib import Path

from . import core, readings

SUPPLY_V = (13.8 * 0.85, 13.8 * 1.15)  # 0.2: 13.8 V +-15 % ([G7250-MAN]), never above
PA_TEMP_C = (-10.0, 60.0)  # a heat-spreader reading at which a keyed step may start; above it: stop, let it cool
DRILL_POWER_MW = 5000  # 0.1 steps 4 to 6: the cap of 0105 item 4
STAGE3_DRIVE_CAP = 25  # 0105 item 4 (a321d95): at most 25 at the first setting, before P-PWR-1
TX_LIMIT_MS = 30_000  # 0.2: each keyed step at most 30 s of continuous TX: LIMIT_TX_TIME in each keyed session
NOT_COUNTED = "measurement build: not counted"  # stage 3 (the coordinator, 1 Dec; Annex P, 0105)
GO_0093 = ("first key: ON8ST's go", "first key: ON8ST's go (0093: P-SYS-1 shown or a mitigation decided; until 0093 "
                                    "is accepted, ON8ST's go)")
KEYED_SETUP = (("loads keyed", "a dummy load rated for the cap in force on the port in use and one on the other "
                               "port, no antenna (0.2)"),
               ("wattmeter", "an external wattmeter in line, read at every keyed step (0.2)"),
               ("operator", "the operator at the bench for every keyed step (0.2)"))


@dataclass
class Stage:
    n: int
    name: str
    key: bool
    setup: tuple  # (key, prompt) confirmations
    select: object  # catalogue entry -> bool
    counted: bool = True


def is_rx(t: dict) -> bool:
    return t["id"].startswith("T-B6-")


FIRST_RX = "T-B6-28"  # B6.1: DDC0 is not offered until P-RX-2 is set; protocol 1.2 writes the set (--keep)
TONE = ("T-B6-11", "T-B6-12")  # receive tests that need a known tone: the generator rule applies to them too

STAGES = (
    Stage(1, "no RF", False, (("loads both", "a dummy load on both antenna ports, no antenna connected (HIS 90)"),
                              ("after F1", "this image was flashed after F1 passed (P-SYS-5)")),
          lambda t: not t.get("tx_part") and not is_rx(t)),
    Stage(2, "receive", False, (("rx set-up", "for T-B6-28: the generator on one antenna port and a dummy load on the "
                                              "other, under the signal-generator rule (HIS 90), the test build"),
                                ("rx kept", "protocol 1.2 done by ctl: measure rx twice and rx1-file with verdict pass, "
                                            "then measure rx --keep: the P-RX-2 set written and kept")),
          lambda t: is_rx(t)),  # T-B6-28 first, as a test on the kept set, then the others; TX requests refused
    Stage(3, "keyed at 5 W at most (0105 measurement build)", True,
          (("measurement build", "the measurement build of 0105 runs, with its cap of 5 W (0105 item 4)"),
           ("supply step", "ctl's supply step 2.2 done (0.1 step 3; no RF)")) +
          KEYED_SETUP + (GO_0093,),
          lambda t: bool(t.get("tx_part")) and not is_rx(t), counted=False),
    Stage(4, "keyed conformance (release build, tx bit 4 = 1)", True,
          (("release build", "a release build runs, with the calibration set complete (record tx bit 4 = 1; 0109 "
                             "item 2)"),) + KEYED_SETUP + (GO_0093,),
          lambda t: bool(t.get("tx_part")) and not is_rx(t)),
)


def gate(ctx, st: Stage) -> list[str]:
    """The stage's set-up; the stop reasons (empty: go)."""
    why = [p for k, p in st.setup if not ctx.confirm(k, p)]
    if st.key:
        v = ctx.reading("supply V", "DMM: the supply at the radio's terminals", "V", *SUPPLY_V)
        if v is None:
            why.append(f"the supply not read within {SUPPLY_V[0]:.2f} to {SUPPLY_V[1]:.2f} V (0.2)")
        if pa_temp(ctx, "before the keyed stage") is None:
            why.append("the PA temperature not read before the keyed stage, or above "
                       f"{PA_TEMP_C[1]:g} degC (0.2)")
    return [f"stage {st.n}: not confirmed or not read: {w}" for w in why]


def pa_temp(ctx, when: str):
    """0.2: the PA temperature read between keyed steps; None: not read, or too hot to go on (a stop)."""
    return ctx.reading("PA temp", f"thermometer: the PA heat spreader {when}", "degC", *PA_TEMP_C)


def tests_of(st: Stage, catalogue: list) -> list[str]:
    return [t["id"] for t in catalogue if t.get("target") == "needs-radio" and t.get("scope", "v1.0") == "v1.0"
            and st.select(t)]


def run_drill(a, key: bool, out: Path | None) -> int:
    from . import drill
    ns = argparse.Namespace(endpoint=a.endpoint, dry_run=a.dry_run, allow_key=key and a.allow_key,
                            dummy_load=a.dummy_load, param=list(a.param) + [f"drill_power_mw={DRILL_POWER_MW}"],
                            o=str(out) if out else None)
    return drill.main(ns)


def run_tests(a, ids: list[str], key: bool, out: Path, zero_iq: bool = False) -> list[dict]:
    """The tests through the radio target; keyed: the guard allows keying, and each session gets LIMIT_TX_TIME 30 s
    (0.2); zero_iq: stage 3's zero I&Q feed (0.2, ec1ef99)."""
    from .__main__ import cmd_radio
    ns = argparse.Namespace(endpoint=a.endpoint, test=ids, tests=None, json=False, param=list(a.param), o=str(out),
                            plan=False, dry_run=a.dry_run, allow_key=key and a.allow_key, dummy_load=a.dummy_load,
                            no_arm=not key, readings=a.readings, operator=a.operator, zero_iq=zero_iq,
                            tx_limit_ms=TX_LIMIT_MS if key else None,
                            # stage 3 (fw point 4): 5 W in each session, the drive cap of 0105, quiet I&Q only
                            power_limit_mw=DRILL_POWER_MW if zero_iq else None, drive_cap=STAGE3_DRIVE_CAP if zero_iq else None,
                            quiet_iq_only=zero_iq, watch_takeover=key,  # fw point 5
                            feed_approved=getattr(a, "feed_approved", False))
    cmd_radio(ns)
    return json.loads(out.read_text(encoding="utf-8"))["results"] if out.exists() else []


SAFETY_REGS = {"SAFETY_STATE": 0x0210, "FAULT_CODE": 0x0211, "TRIP_COUNT": 0x0214, "LIMIT_INHIBIT": 0x0221}


def safety_read(ep: dict) -> dict | None:
    """The four read-only registers of the radio's safety view (register map: SAFETY_STATE, FAULT_CODE, TRIP_COUNT,
    LIMIT_INHIBIT), read by one register packet from a host outside any session: fw answers a non-owner with the
    values in force and changes nothing (B8.4a; fw's cross-check, 2 Dec), at most once per 100 ms per source. None
    where the answer lacks one of them."""
    from . import core
    from .p2 import Host, PORT_REG, parse_regs, regs
    with Host(core.Ctx(ep).net) as h:
        h.send(PORT_REG, regs([(a, 0) for a in SAFETY_REGS.values()]))
        got = h.recv(0.3, PORT_REG, lambda g: all(any(x == a for d in g for x, _ in parse_regs(d[1]))
                                                  for a in SAFETY_REGS.values()))
    pairs = [x for _, d, _ in got for x in parse_regs(d)]
    out = {}
    for name, addr in SAFETY_REGS.items():
        vals = [v for x, v in pairs if x == addr]
        if not vals:
            return None
        out[name] = vals[-1]
    return out


def drill_outcome(path: Path) -> str | None:
    """The drill's outcome ("completed", "ended", "stopped") from its result file; None where there is none."""
    try:
        return json.loads(path.read_text(encoding="utf-8")).get("outcome")
    except (OSError, ValueError):
        return None


def first_rx_stop(r: dict | None) -> str | None:
    """Stage 2's gate on T-B6-28 (fw's cross-check point 2, 2 Dec): T-B6-28 is whole and always names its standing
    part (the drill's half of the P-RX-2 route), so it is a skip at best. It counts when it ran checks, none failed
    or errored, and its only part is that standing one. None: go on; else the stop reason. DDC0 not offered after
    "rx kept" (record streams bit 0 = 0) is named as such: P-RX-2 not set, or the FPGA bus gate closed (on fw/v2
    STREAM_STATUS DDC0 reason 2)."""
    from .t_radio_bodies import B6_28_STANDING
    if r is None:
        return f"stage 2: {FIRST_RX} gave no result"
    if "streams bit 0 = 0" in (r.get("reason") or ""):
        return (f"stage 2: DDC0 not offered after 'rx kept' (record streams bit 0 = 0): P-RX-2 not in force, or the "
                f"FPGA bus gate closed (STREAM_STATUS DDC0 reason 2; B6.1, 0042)")
    checks = r.get("checks") or []
    ok = (r.get("status") in ("pass", "skip") and checks and all(c.get("ok") for c in checks)
          and all(p == B6_28_STANDING for p in r.get("parts") or []))
    if ok:
        return None
    bad = [c["name"] for c in checks if not c.get("ok")]
    return (f"stage 2: {FIRST_RX} on the kept set: {r.get('status')}"
            + (f", failed: {'; '.join(bad[:3])}" if bad else "")
            + ("" if checks else ", no check ran")
            + "; the other receive tests need DDC0 (B6.1, P-RX-2)")


def tx_unlocked(ep: dict) -> bool | None:
    """Record tx bit 4 (B4.8): TX unlocked, the calibration set complete; None: no record."""
    from .p2 import Host, need_record
    try:
        with Host(core.Ctx(ep).net) as h:
            return bool(need_record(core.Ctx(ep), h)[0x20] >> 4 & 1)
    except Exception:  # noqa: BLE001 - no answer: not known
        return None


def operator_ctx(a, ep):
    readings.SOURCES = readings.Sources.load(a.readings, a.operator)
    ctx = core.Ctx(ep)
    ctx.__dict__["_test_id"] = "radio-day"
    return ctx


def main(a) -> int:
    from . import radio
    from .__main__ import load_catalogue
    ep = json.loads(Path(a.endpoint).read_text(encoding="utf-8"))
    policy = radio.Policy(allow_key=a.allow_key, allow_arm=True, dummy_load=a.dummy_load)
    bad = radio.preflight(ep, policy, a.dry_run)
    if bad:
        for b in bad:
            print(f"radio-day: {b}", file=sys.stderr)
        return 2
    outdir = Path(a.o or ".")
    outdir.mkdir(parents=True, exist_ok=True)
    cat = load_catalogue()["tests"]
    log, refused = [], []  # refused: tests the TX guard stopped before the keyed stages; they run there again
    for st in STAGES:
        if a.stage and st.n != a.stage:
            continue
        if st.key and not a.allow_key:
            log.append(dict(stage=st.n, outcome="ended", why=["keying not allowed (--allow-key --dummy-load): the keyed "
                                                              "stages do not run"]))
            break
        if st.n == 4 and tx_unlocked(ep) is not True:
            log.append(dict(stage=st.n, outcome="ended", why=["stage 4: record tx bit 4 is not 1 (the calibration set "
                                                              "is not complete): the keyed conformance tests wait"]))
            break
        ctx = operator_ctx(a, ep)
        try:
            stop = gate(ctx, st)
        finally:
            readings.SOURCES = None
        entry = dict(stage=st.n, name=st.name, counted=st.counted, readings=ctx.__dict__.get("_readings", []))
        if stop:
            log.append(dict(entry, outcome="stopped", why=stop))
            break
        if st.n in (1, 3):
            rc = run_drill(a, st.key, outdir / f"stage{st.n}-drill.json")
            if rc == 1:
                log.append(dict(entry, outcome="stopped", why=[f"stage {st.n}: the drill stopped on a safety check"]))
                break
            if st.n == 3 and drill_outcome(outdir / "stage3-drill.json") != "completed":
                # fw's cross-check point 3: a drill that ended before keying (TX locked: record tx bit 4 = 0 and no
                # measurement flag in force; fw/v2 has no measurement build) leaves nothing to key in this stage
                log.append(dict(entry, outcome="stopped", why=[
                    f"stage 3: the drill ended before keying ({drill_outcome(outdir / 'stage3-drill.json')}): TX "
                    "locked (record tx bit 4 = 0, no measurement flag in force): nothing keys in this stage"]))
                break
        ids = tests_of(st, cat)
        if st.key:
            ids += [i for i in refused if i not in ids]
        res, why = run_stage(a, ep, st, ids, outdir, entry)
        failed = [r["id"] for r in res if r.get("status") in ("fail", "error")]
        took = next((r["takeover"] for r in res if r.get("takeover")), None)
        if took:  # fw point 5: the day ends; the bench never takes the radio back
            why.append(f"stage {st.n}: {took}; the day ends")
        elif st.key and res and all(r.get("status") == "blocked" for r in res):  # fw point 3: nothing keyed
            why.append(f"stage {st.n}: every keyed test blocked ({len(res)}): nothing keyed, the stage is not done")
        if not st.key:
            refused += [r["id"] for r in res if "TX guard" in (r.get("reason") or "")]
        if failed:
            why.append(f"stage {st.n}: failed or error: {', '.join(failed)}")
        summary = {s: sum(1 for r in res if r.get("status") == s) for s in ("pass", "fail", "skip", "blocked", "error")}
        log.append(dict(entry, outcome="stopped" if why else "done", tests=len(res), summary=summary, why=why))
        if why:
            break
    (outdir / "radio-day.json").write_text(json.dumps(log, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    for e in log:
        print(f"stage {e['stage']}: {e['outcome']} {e.get('summary', '')} {'; '.join(e.get('why') or [])}".rstrip())
    return 1 if any(e["outcome"] == "stopped" for e in log) else 0


def run_stage(a, ep, st: Stage, ids: list[str], outdir: Path, entry: dict) -> tuple[list[dict], list[str]]:
    """The stage's tests; (results, stop reasons). Stage 2: T-B6-28 first, which must pass, with the P-RX-2 set
    then kept, before the other receive tests (B6.1). Keyed stages: one test at a time, the PA temperature read
    after each (0.2); stage 3's results marked NOT_COUNTED and fed zero I&Q while a test holds PTT."""
    res: list[dict] = []
    if st.n == 2 and FIRST_RX in ids:
        first = run_tests(a, [FIRST_RX], False, outdir / "stage2-T-B6-28.json")
        res += first
        why = first_rx_stop(first[0] if first else None)
        if why:
            return res, [why]
        ctx = operator_ctx(a, ep)
        try:
            stop = [p for k, p in (("tone", "for T-B6-11 and T-B6-12: the generator with the known tone on one port "
                                            "and a dummy load on the other, under the signal-generator rule (HIS 90)"),)
                    if not ctx.confirm(k, p)]
        finally:
            readings.SOURCES = None
        entry["readings"] += ctx.__dict__.get("_readings", [])
        if stop:
            return res, [f"stage 2: not confirmed: {w}" for w in stop]
        ids = [i for i in ids if i != FIRST_RX]
    if not st.key:
        return res + run_tests(a, ids, False, outdir / f"stage{st.n}-tests.json"), []
    if st.n == 3:  # 0.1: the bias first (protocol 6.1), before any keyed test of this stage
        ctx = operator_ctx(a, ep)
        try:
            miss = [p for k, p in (("P-PWR-5", "P-PWR-5 (the bias, 0112) in the stored set: protocol 6.1 done"),
                                   ("P-SEN-1 P-PWR-1", "P-SEN-1 and P-PWR-1 written (protocols 2 and 6.2: ctl's sweeps "
                                                       "6 and 7 at 5 W, sen1-file and pwr1-file checked, the entries by "
                                                       "calibration add)"))
                    if not ctx.confirm(k, p)]
        finally:
            readings.SOURCES = None
        entry["readings"] += ctx.__dict__.get("_readings", [])
        if miss:
            return res, [f"stage 3: not confirmed (before the keyed tests): {m}" for m in miss]
    s0 = safety_read(ep)  # fw point 6: the radio's own view, before the first keyed test and after each
    entry["safety"] = [dict(before=None, **(s0 or {}))]
    if s0 is None:
        return res, [f"stage {st.n}: the radio's safety state not read before the keyed tests (SAFETY_STATE, "
                     "FAULT_CODE, LIMIT_INHIBIT, TRIP_COUNT)"]
    for tid in ids:
        r = run_tests(a, [tid], True, outdir / f"stage{st.n}-{tid}.json", zero_iq=not st.counted)
        for x in r:
            if not st.counted:
                x["counted"] = False
                x["reason"] = "; ".join(filter(None, [NOT_COUNTED, x.get("reason", "")]))
        res += r
        ctx = operator_ctx(a, ep)
        try:
            t = pa_temp(ctx, f"after {tid}")
        finally:
            readings.SOURCES = None
        entry["readings"] += ctx.__dict__.get("_readings", [])
        s1 = safety_read(ep)
        entry["safety"].append(dict(after=tid, **(s1 or {})))
        if s1 != s0:
            moved = ("not read" if s1 is None else
                     ", ".join(f"{k} {s0[k]:#x} -> {s1[k]:#x}" for k in s0 if s1.get(k) != s0[k]))
            return res, [f"stage {st.n}: the radio's safety state after {tid}: {moved} (fw point 6): find the cause, "
                         "then go on with --stage"]
        if any(x.get("status") in ("fail", "error") for x in r):
            break
        if t is None:
            return res, [f"stage {st.n}: the PA temperature after {tid} not read, or above {PA_TEMP_C[1]:g} degC "
                         "(0.2): let it cool, then go on with --stage"]
    (outdir / f"stage{st.n}-tests.json").write_text(json.dumps({"results": res}, indent=1, ensure_ascii=False) + "\n",
                                                    encoding="utf-8")
    return res, []
