"""Test bench command line (testbench/docs/testlist-format.md).

  python3 -m testbench list [--target emulator] [--scope v1.0] [-o tests.json]
  python3 -m testbench run --endpoint ep.json (--test ID ... | --tests tests.json) [--json] [-o result.json]
      [--param key=value ...]
  python3 -m testbench radio --endpoint ep.json (--test ID ... | --tests tests.json) [--dry-run | --plan]
      [--allow-key --dummy-load] [--no-arm] [...the options of run]   (testbench/radio.py)
  python3 -m testbench drill --endpoint ep.json [--dry-run] [--allow-key --dummy-load] [--param k=v] [-o out.json]
      the radio drill toward M4 (testbench/drill.py): a stop on every safety check

The M3 safety tests on the radio: list --target needs-radio --section A3 --section B11 -o m3.json.

Run from the testbench/ folder (or with testbench/ on PYTHONPATH).
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import subprocess
import sys
from pathlib import Path

from . import core
from . import t_a2, t_a3, t_b2_sockets, t_a3_emu, t_b10_more, t_atu, t_auth, t_cw, t_details, t_dhcpmode, t_flash, t_installer, t_linklocal, t_log, t_m3_atu, t_m3_b11, t_m3_caps, t_m3_drops, t_m3_faults, t_m3_keying, t_m3_power, t_m3_rfpath, t_mgmt, t_setip, t_stale, t_store, t_stored, t_unarmed, t_update, t_p2, t_radio_bodies, t_b5_more, t_tx_locked, t_emu_a3, t_emu_b10, t_proposed, t_b9, t_b7, t_ctl, t_b6_wb, t_b6_ddc, t_rx_loss, t_reset_rf, t_b8_token, t_dhcp_keyed, t_duc_burst, t_emu_measure, t_0142, t_a3_81, t_a3_82, t_a3_83, t_a3_84, t_a3_85  # noqa: F401  (register tests)

FORMAT_MINOR = 13  # docs/testlist-format.md; informative only: nothing is decided by it
HERE = Path(__file__).resolve().parent
CATALOGUE = HERE.parent / "catalogue" / "catalogue.json"


def git_commit() -> str:
    try:
        return subprocess.run(["git", "-C", str(HERE), "log", "-1", "--format=%h"], capture_output=True,
                              text=True, check=True).stdout.strip()
    except Exception:
        return "unknown"


def load_catalogue() -> dict:
    return json.loads(CATALOGUE.read_text(encoding="utf-8"))


# Rows whose run time grows with a parameter: (the parameter, its environment variable, timeout_s for a value n in
# emulated s). T-B10-51 (08e38ede: 105 repeats of case (2) ran out of the default 30 s): per repeat the band reset
# (0.2 s), the 300 ms play, the hang delay out (0.6 s) and a read, about 1.2 s; 2 s each with margin, on the row's 30 s
SCALED_TIMEOUTS = {"T-B10-51": ("t_b10_51_repeat", "G7250_T_B10_51_REPEAT", lambda n: 30 + 2 * n)}


def scaled_timeout(tid: str, params: dict, base: int | None) -> tuple[int | None, dict]:
    """(timeout_s, the row's params) for a row whose run time grows with a parameter given to the list (--param) or
    in the environment; else (base, {})."""
    import os
    rule = SCALED_TIMEOUTS.get(tid)
    if rule is None:
        return base, {}
    key, env, f = rule
    v = params.get(key, os.environ.get(env))
    try:
        n = int(v) if v not in (None, "") else 1
    except (TypeError, ValueError):
        return base, {}
    if n <= 1:
        return base, {}
    return max(base or 30, f(n)), {key: n}


def cmd_list(a) -> int:
    cat = load_catalogue()
    tests = []
    for t in cat["tests"]:
        if a.target and t["target"] != a.target and not (a.include_also and a.target in t.get("also", [])):
            continue
        if a.scope and t["scope"] != a.scope:
            continue
        if a.section and t["id"].split("-")[1] not in a.section:
            continue
        if a.implemented and t["id"] not in core.REGISTRY:
            continue
        if a.boot == "per-list" and getattr(core.REGISTRY.get(t["id"]), "own_boot", False):
            continue
        e = {k: t[k] for k in ("id", "reqs", "target", "scope")}
        e["title"] = t["title"]
        if t.get("needs"):
            e["needs"] = t["needs"]
        if t.get("pending"):
            e["params"] = {"pending": t["pending"]}
        to, extra = scaled_timeout(t["id"], dict(p.split("=", 1) for p in getattr(a, "param", None) or []),
                                   t.get("timeout_s"))
        if extra:
            e["params"] = {**e.get("params", {}), **extra}
        if to:
            e["timeout_s"] = to
        tests.append(e)
    doc = {"format": "g7250-testlist", "version": 1, "minor": FORMAT_MINOR, "spec": cat["spec"], "his": cat["his"],
           "catalogue": {"commit": git_commit(),
                         "sha256": hashlib.sha256(CATALOGUE.read_bytes()).hexdigest()},
           "defaults": {"timeout_s": 30}, "boot": a.boot, "tests": tests}
    text = json.dumps(doc, indent=1, ensure_ascii=False) + "\n"
    if a.o:
        Path(a.o).write_text(text, encoding="utf-8")
        print(f"{len(tests)} tests -> {a.o}", file=sys.stderr)
    else:
        sys.stdout.write(text)
    return 0


def cmd_run(a, run_one=None, runner_extra: dict | None = None) -> int:
    endpoint = json.loads(Path(a.endpoint).read_text(encoding="utf-8"))
    run_one = run_one or (lambda tid, ctx, pending: core.run_one(tid, ctx))
    params = dict(p.split("=", 1) for p in a.param)
    for k, v in list(params.items()):
        if v.isdigit():
            params[k] = int(v)
    ids: list[str] = list(a.test)
    tl_hash = None
    per_test_params: dict[str, dict] = {}
    if a.tests:
        raw = Path(a.tests).read_bytes()
        tl_hash = hashlib.sha256(raw).hexdigest()
        tl = json.loads(raw)
        for t in tl["tests"]:
            ids.append(t["id"])
            per_test_params[t["id"]] = t.get("params", {})
    started = datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds")
    results, memo = [], {}
    for tid in ids:
        fn = core.REGISTRY.get(tid)
        if fn is not None and fn in memo:
            r = dict(memo[fn], id=tid)
            r["reason"] = (r.get("reason", "") + f" (shared with {memo[fn]['id']})").strip()
        else:
            ctx = core.Ctx(endpoint, {**per_test_params.get(tid, {}), **params})
            r = run_one(tid, ctx, per_test_params.get(tid, {}).get("pending") or pending_of(tid))
            if fn is not None:
                memo[fn] = r
        results.append(r)
        if a.json:
            print(json.dumps(r, ensure_ascii=False), flush=True)
        else:
            print(f"{r['status']:8} {tid}  {r.get('reason', '')}", flush=True)
            for c in r.get("checks", []):
                if not c["ok"]:
                    print(f"         FAIL {c['name']}: {c['detail']}", flush=True)
    if a.o:
        summary = {s: sum(1 for r in results if r["status"] == s)
                   for s in ("pass", "fail", "skip", "blocked", "error", "not_run")}
        doc = {"format": "g7250-testresult", "version": 1, "minor": FORMAT_MINOR, "testlist": {"sha256": tl_hash},
               "subject": {"kind": endpoint.get("kind"), "model": endpoint.get("model")},
               "runner": {"name": "testbench", "version": 1, **(runner_extra or {})},
               "testbench": {"commit": git_commit()},
               "started": started,
               "finished": datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds"),
               "results": results, "summary": summary}
        Path(a.o).write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
        print(json.dumps(summary), file=sys.stderr)
    return 0


def pending_of(tid: str) -> list:
    for t in load_catalogue()["tests"]:
        if t["id"] == tid:
            return t.get("pending", [])
    return []


def cmd_radio(a) -> int:
    from . import radio
    endpoint = json.loads(Path(a.endpoint).read_text(encoding="utf-8"))
    policy = radio.Policy(allow_key=a.allow_key, allow_arm=not a.no_arm, dummy_load=a.dummy_load,
                          zero_iq=getattr(a, "zero_iq", False),  # zero_iq: set only by the radio day's stage 3
                          tx_limit_ms=getattr(a, "tx_limit_ms", None),  # the radio day's keyed stages (0.2)
                          dry_run=bool(a.dry_run),
                          power_limit_mw=getattr(a, "power_limit_mw", None), drive_cap=getattr(a, "drive_cap", None),
                          quiet_iq_only=getattr(a, "quiet_iq_only", False),
                          watch_takeover=getattr(a, "watch_takeover", False))  # the radio day's stage 3 (fw point 4)
    ids = list(a.test)
    if a.tests:
        ids += [t["id"] for t in json.loads(Path(a.tests).read_text(encoding="utf-8"))["tests"]]
    if a.plan:
        cat = {t["id"]: t for t in load_catalogue()["tests"]}
        params = dict(p.split("=", 1) for p in a.param)
        rows = radio.plan([dict(cat.get(i, {"id": i}), params={"pending": cat.get(i, {}).get("pending", [])})
                           for i in ids], endpoint, policy, params)
        for e in rows:
            print(f"{e['at_most']:16} {e['id']}  {e.get('why', '')}")
        print(json.dumps({k: sum(1 for e in rows if e["at_most"] == k) for k in ("pass", "skip or blocked", "skip")}),
              file=sys.stderr)
        return 0
    bad = radio.preflight(endpoint, policy, a.dry_run)
    if bad:
        for b in bad:
            print(f"radio: {b}", file=sys.stderr)
        return 2
    from . import readings
    if a.readings or a.operator:  # instruments stand in for the model's observation fixtures (readings.py)
        readings.SOURCES = readings.Sources.load(a.readings, a.operator)
    try:
        with radio.Guard(endpoint, policy) as g:
            rc = cmd_run(a, lambda tid, ctx, pending: radio.run_one(g, tid, ctx, pending),
                         {"target": "dry-run" if a.dry_run else "radio", "tx_guard": policy.describe(),
                          "operator_inputs": {"readings": Path(a.readings).name if a.readings else None,
                                              "terminal": bool(a.operator)}})
    finally:
        readings.SOURCES = None
    if g.refused:
        print(f"TX guard: {len(g.refused)} datagrams refused in {len({t for t, _ in g.refused})} tests", file=sys.stderr)
    return rc


def add_run_args(r):
    r.add_argument("--endpoint", required=True)
    r.add_argument("--test", action="append", default=[])
    r.add_argument("--tests")
    r.add_argument("--json", action="store_true")
    r.add_argument("--param", action="append", default=[])
    r.add_argument("-o")


def build_parser() -> argparse.ArgumentParser:
    """The command line's parser (main; unit/test_readme.py parses the README's command lines with it)."""
    p = argparse.ArgumentParser(prog="testbench")
    sub = p.add_subparsers(dest="cmd", required=True)
    l = sub.add_parser("list")
    l.add_argument("--target", choices=["host", "emulator", "needs-radio"])
    l.add_argument("--include-also", action="store_true", help="also tests whose `also` names the target")
    l.add_argument("--scope", default="v1.0")
    l.add_argument("--section", action="append", help="only these requirement sections of the id (A3, B11, ...)")
    l.add_argument("--implemented", action="store_true", help="only tests the bench implements")
    l.add_argument("--boot", choices=["per-test", "per-list"], default="per-test",
                   help="per-list only for lists whose tests restore what they change")
    l.add_argument("--param", action="append", default=[], help="key=value for the rows that take it; a row whose "
                   "run time grows with it gets its params and timeout_s scaled (SCALED_TIMEOUTS: t_b10_51_repeat)")
    l.add_argument("-o")
    add_run_args(sub.add_parser("run"))
    rd = sub.add_parser("radio", help="run on the radio behind the TX guard (testbench/radio.py)")
    add_run_args(rd)
    mode = rd.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="the reference model or an emulator stands in for the radio")
    mode.add_argument("--plan", action="store_true", help="send nothing: what each test can give at most here")
    rd.add_argument("--allow-key", action="store_true", help="let TX requests through (with --dummy-load and the "
                                                             "test's pending parameters set); only after M4's go")
    rd.add_argument("--dummy-load", action="store_true", help="the operator confirms the dummy load on both ports")
    rd.add_argument("--no-arm", action="store_true", help="refuse arms too")
    rd.add_argument("--readings", help="the operator's inputs as a JSON file {test id or '*': {key: value}} "
                                       "(testbench/readings.py): a repeat of a radio day, or the dry run")
    rd.add_argument("--operator", action="store_true", help="ask the operator at the terminal for the set-up "
                                                            "confirmations and instrument readings not in --readings")
    dr = sub.add_parser("drill", help="the radio drill toward M4 (testbench/drill.py)")
    dr.add_argument("--endpoint", required=True)
    dr.add_argument("--dry-run", action="store_true", help="the reference model or an emulator stands in for the radio")
    dr.add_argument("--allow-key", action="store_true", help="the keyed steps may run (with --dummy-load); only "
                                                             "after the TX values are measured")
    dr.add_argument("--dummy-load", action="store_true", help="the operator confirms the dummy load on both ports")
    dr.add_argument("--param", action="append", default=[])
    dr.add_argument("-o")
    rday = sub.add_parser("radio-day", help="the radio day in its order, with stop rules (testbench/radio_day.py)")
    rday.add_argument("--endpoint", required=True)
    rday.add_argument("--stage", type=int, choices=[1, 2, 3, 4], help="only this stage")
    rday.add_argument("--dry-run", action="store_true", help="the reference model or an emulator stands in for the radio")
    rday.add_argument("--allow-key", action="store_true", help="stage 3 may key (with --dummy-load)")
    rday.add_argument("--dummy-load", action="store_true", help="the operator confirms the dummy loads (HIS 90)")
    rday.add_argument("--readings", help="the set-up confirmations and readings as a JSON file (readings.py)")
    rday.add_argument("--operator", action="store_true", help="ask the operator at the terminal")
    rday.add_argument("--param", action="append", default=[])
    rday.add_argument("-o", help="the folder for the stage results and radio-day.json")
    return p


def main() -> int:
    a = build_parser().parse_args()
    if a.cmd == "radio-day":
        from . import radio_day
        return radio_day.main(a)
    if a.cmd == "drill":
        from . import drill
        return drill.main(a)
    return {"list": cmd_list, "run": cmd_run, "radio": cmd_radio}[a.cmd](a)


if __name__ == "__main__":
    sys.exit(main())
