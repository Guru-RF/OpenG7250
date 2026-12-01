"""The radio day (PLAN 35 item 2): what the bench runs first on a real radio, in order, with stop rules, from spec
analysis/measurement-protocols.md section 0 (0.1 the order, from no RF to RF and from the lowest power up; 0.2 the
bench rules of every keyed step, 0105 item 6 and 0109).

  python3 -m testbench radio-day --endpoint ep.json [--stage 1|2|3] [--dry-run] [--allow-key --dummy-load]
                                 [--readings FILE] [--operator] [--param k=v] [-o dir]

Stages (each runs only after the one before it ended without a failure):
1. No RF: the drill with keying refused (it ends before the arm, or at NOT_CALIBRATED), then every needs-radio test
   without a TX part. Set-up: a dummy load on both antenna ports, no antenna (HIS 90).
2. Receive: the needs-radio tests of B6 (DDC0); a TX request among them is refused. Set-up: a dummy load on both ports, or for T-B6-28
   the generator on one port and a dummy load on the other, under the signal-generator rule (HIS 90).
3. Keyed at 5 W at most, on the measurement build of 0105 with its cap: the drill with keying (LIMIT_FWD_POWER
   5 W), then the needs-radio tests with a TX part. Set-up, 0.2: a dummy load rated for the cap on the port in
   use and one on the other port, no antenna; an external wattmeter in line; the operator at the bench; the supply
   within 13.8 V +-15 % by the DMM (11.73 to 15.87 V), never above; the PA temperature read before the stage and
   after it; each keyed step at most 30 s of continuous TX (the bench's keyed tests stay far below it). A test the
   TX guard stopped in stage 1 or 2 runs again here for its keyed half. In this stage alone, while keying is
   allowed, a test that holds PTT itself gets zero DUC I&Q (every sample exactly 0) so that the TX IQ underrun of
   B10.5 does not unkey it; each such result says "zero I&Q feed while PTT held" (the coordinator, 1 Dec, pending
   ON8ST).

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
PA_TEMP_C = (-10.0, 60.0)  # a plausible heat-spreader reading before a keyed stage; the limits are the radio's
DRILL_POWER_MW = 5000  # 0.1 steps 4 to 6: the cap of 0105 item 4


@dataclass
class Stage:
    n: int
    name: str
    key: bool
    setup: tuple  # (key, prompt) confirmations
    select: object  # catalogue entry -> bool


def is_rx(t: dict) -> bool:
    return t["id"].startswith("T-B6-")


STAGES = (
    Stage(1, "no RF", False, (("loads both", "a dummy load on both antenna ports, no antenna connected (HIS 90)"),),
          lambda t: not t.get("tx_part") and not is_rx(t)),
    Stage(2, "receive", False, (("rx set-up", "a dummy load on both antenna ports, or for T-B6-28 the generator on one "
                                              "port and a dummy load on the other, under the signal-generator rule "
                                              "(HIS 90)"),),
          lambda t: is_rx(t)),  # receive tests, T-B6-28 too (protocol 1.2): a TX request is refused here
    Stage(3, "keyed at 5 W at most (0105 measurement build)", True,
          (("measurement build", "the measurement build of 0105 runs, with its cap of 5 W (0105 item 4)"),
           ("loads keyed", "a dummy load rated for 5 W on the port in use and one on the other port, no antenna"),
           ("wattmeter", "an external wattmeter in line, read at every keyed step"),
           ("operator", "the operator at the bench for every keyed step")),
          lambda t: bool(t.get("tx_part")) and not is_rx(t)),
)


def gate(ctx, st: Stage) -> list[str]:
    """The stage's set-up; the stop reasons (empty: go)."""
    why = [p for k, p in st.setup if not ctx.confirm(k, p)]
    if st.key:
        v = ctx.reading("supply V", "DMM: the supply at the radio's terminals", "V", *SUPPLY_V)
        if v is None:
            why.append(f"the supply not read within {SUPPLY_V[0]:.2f} to {SUPPLY_V[1]:.2f} V (0.2)")
        t = ctx.reading("PA temp before", "thermometer: the PA heat spreader before the keyed stage", "degC", *PA_TEMP_C)
        if t is None:
            why.append("the PA temperature not read before the keyed stage (0.2)")
    return [f"stage {st.n}: not confirmed or not read: {w}" for w in why]


def tests_of(st: Stage, catalogue: list) -> list[str]:
    return [t["id"] for t in catalogue if t.get("target") == "needs-radio" and t.get("scope", "v1.0") == "v1.0"
            and st.select(t)]


def run_drill(a, key: bool, out: Path | None) -> int:
    from . import drill
    ns = argparse.Namespace(endpoint=a.endpoint, dry_run=a.dry_run, allow_key=key and a.allow_key,
                            dummy_load=a.dummy_load, param=list(a.param) + [f"drill_power_mw={DRILL_POWER_MW}"],
                            o=str(out) if out else None)
    return drill.main(ns)


def run_tests(a, ids: list[str], key: bool, out: Path) -> list[dict]:
    from .__main__ import cmd_radio
    ns = argparse.Namespace(endpoint=a.endpoint, test=ids, tests=None, json=False, param=list(a.param), o=str(out),
                            plan=False, dry_run=a.dry_run, allow_key=key and a.allow_key, dummy_load=a.dummy_load,
                            no_arm=not key, readings=a.readings, operator=a.operator, zero_iq=key)
    cmd_radio(ns)
    return json.loads(out.read_text(encoding="utf-8"))["results"] if out.exists() else []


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
    log, refused = [], []  # refused: tests the TX guard stopped before stage 3; their keyed halves run in stage 3
    for st in STAGES:
        if a.stage and st.n != a.stage:
            continue
        if st.key and not a.allow_key:
            log.append(dict(stage=st.n, outcome="ended", why="keying not allowed (--allow-key --dummy-load): the keyed "
                                                             "stage does not run"))
            break
        readings.SOURCES = readings.Sources.load(a.readings, a.operator)
        ctx = core.Ctx(ep)
        ctx.__dict__["_test_id"] = "radio-day"
        try:
            stop = gate(ctx, st)
        finally:
            readings.SOURCES = None
        entry = dict(stage=st.n, name=st.name, readings=ctx.__dict__.get("_readings", []))
        if stop:
            log.append(dict(entry, outcome="stopped", why=stop))
            break
        if st.n in (1, 3):
            rc = run_drill(a, st.key, outdir / f"stage{st.n}-drill.json")
            if rc == 1:
                log.append(dict(entry, outcome="stopped", why=[f"stage {st.n}: the drill stopped on a safety check"]))
                break
        ids = tests_of(st, cat)
        if st.key:
            ids += [i for i in refused if i not in ids]
        res = run_tests(a, ids, st.key, outdir / f"stage{st.n}-tests.json")
        failed = [r["id"] for r in res if r.get("status") in ("fail", "error")]
        if not st.key:
            refused += [r["id"] for r in res if "TX guard" in (r.get("reason") or "")]
        summary = {s: sum(1 for r in res if r.get("status") == s) for s in ("pass", "fail", "skip", "blocked", "error")}
        log.append(dict(entry, outcome="stopped" if failed else "done", tests=len(ids), summary=summary,
                        why=[f"stage {st.n}: failed or error: {', '.join(failed)}"] if failed else []))
        if failed:
            break
    (outdir / "radio-day.json").write_text(json.dumps(log, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    for e in log:
        print(f"stage {e['stage']}: {e['outcome']} {e.get('summary', '')} {'; '.join(e.get('why') or [])}".rstrip())
    return 1 if any(e["outcome"] == "stopped" for e in log) else 0
