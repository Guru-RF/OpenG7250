"""Operator inputs on the radio target (PLAN 35 item 1): the set-up confirmations an operator gives at the bench, and
the readings taken from the instruments (wattmeter, spectrum analyser, oscilloscope, DMM, thermometer; spec
analysis/measurement-protocols.md 0.3), typed in as values with a unit and a plausible range.

A body asks with `ctx.reading(key, prompt, unit, lo, hi)` or `ctx.confirm(key, prompt)`. The answer comes from the
sources the run was given, in order:
- a readings file (`--readings FILE`): JSON {"<test id>": {"<key>": value}, "*": {"<key>": value}}, a test's own
  entry first; used for a repeat of a radio day and for the dry run against the model;
- the operator at the terminal (`--operator`): the prompt on stderr, the answer on stdin; a value outside the range
  is asked again (three times at most), and an empty answer or "s" is no reading.
With no answer the reading is None (a confirmation False), and the part is named: "<prompt>: no operator reading".
The body then judges what it can, as for any part. Every answer goes into the result (`readings`), with its
source, so a verdict can be checked against what was typed.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
"""
from __future__ import annotations

import json
import os
import sys
from dataclasses import dataclass, field


@dataclass
class Sources:
    """The answer sources of a run: a readings file's content and/or the terminal."""
    file: dict = field(default_factory=dict)
    file_name: str = ""
    tty: bool = False
    stdin: object = None  # for tests: a file-like object read instead of sys.stdin
    stderr: object = None

    @classmethod
    def load(cls, path: str | None, tty: bool) -> "Sources":
        data = {}
        if path:
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
        # the file name only in the results: no home or other absolute path (ctl's report day refuses them)
        return cls(file=data, file_name=os.path.basename(path) if path else "", tty=tty)

    def from_file(self, test_id: str, key: str):
        for k in (test_id, "*"):
            entry = self.file.get(k) or {}
            if key in entry:
                return entry[key]
        return None

    def ask(self, text: str) -> str | None:
        out, inp = self.stderr or sys.stderr, self.stdin or sys.stdin
        print(text, end=" ", file=out, flush=True)
        line = inp.readline()
        return None if not line else line.strip()


SOURCES: Sources | None = None  # set by the radio target for the run (cmd_radio); None: no operator inputs


def _record(ctx, row: dict):
    ctx.__dict__.setdefault("_readings", []).append(row)


def reading(ctx, key: str, prompt: str, unit: str, lo: float | None = None, hi: float | None = None):
    """A typed instrument reading in `unit`, within [lo, hi] where given; None where no source answers (a part)."""
    tid = ctx.__dict__.get("_test_id", "")
    rng = f" [{'' if lo is None else lo}..{'' if hi is None else hi}]" if lo is not None or hi is not None else ""
    ok = lambda v: (lo is None or v >= lo) and (hi is None or v <= hi)
    src = SOURCES
    if src is not None:
        v = src.from_file(tid, key)
        if v is not None:
            if isinstance(v, (int, float)) and not isinstance(v, bool) and ok(float(v)):
                _record(ctx, dict(key=key, prompt=prompt, unit=unit, value=float(v), source=f"file:{src.file_name}"))
                return float(v)
            ctx.notes.append(f"{key}: the readings file gives {v!r}, not a number in {unit}{rng}: not used")
        if src.tty:
            for _ in range(3):
                a = src.ask(f"[{tid}] {prompt} ({unit}{rng}; empty: no reading):")
                if not a or a.lower() == "s":
                    break
                try:
                    v = float(a.replace(",", "."))
                except ValueError:
                    continue
                if ok(v):
                    _record(ctx, dict(key=key, prompt=prompt, unit=unit, value=v, source="operator"))
                    return v
    ctx.part(f"{prompt}: no operator reading ({unit})")
    return None


def capture(ctx, key: str, prompt: str, kinds: dict) -> list | None:
    """A scope capture as events [{"kind", "value", "t_ms"}] (t_ms from the scope's trigger), kinds as given
    (kind -> its probe point). From a readings file (the key's value: such a list; a ctl capture tool can write it)
    or the terminal (one event per line, "kind value t_ms", an empty line ends; "none" alone: a capture with no
    event). None where no source gives one (a part)."""
    tid = ctx.__dict__.get("_test_id", "")
    src = SOURCES

    def valid(evs):
        return isinstance(evs, list) and all(isinstance(e, dict) and e.get("kind") in kinds
                                             and isinstance(e.get("value"), (int, float))
                                             and isinstance(e.get("t_ms"), (int, float)) for e in evs)
    if src is not None:
        v = src.from_file(tid, key)
        if v is not None:
            if valid(v):
                _record(ctx, dict(key=key, prompt=prompt, unit="events", value=v, source=f"file:{src.file_name}"))
                return v
            ctx.notes.append(f"{key}: the readings file's capture is not a list of {{kind, value, t_ms}} events of "
                             f"{sorted(kinds)}: not used")
        if src.tty:
            out, evs = src.stderr or sys.stderr, []
            print(f"[{tid}] {prompt}. One event per line 'kind value t_ms' (kinds: " +
                  "; ".join(f"{k} at {p}" for k, p in kinds.items()) + "); an empty line ends; 'none': no event.",
                  file=out, flush=True)
            while True:
                a = src.ask(">")
                if a is None or a == "":
                    break
                if a.lower() == "none":
                    evs = []
                    break
                parts = a.split()
                try:
                    e = dict(kind=parts[0], value=float(parts[1]), t_ms=float(parts[2].replace(",", ".")))
                except (IndexError, ValueError):
                    continue
                if e["kind"] in kinds:
                    evs.append(e)
            if a is not None:
                _record(ctx, dict(key=key, prompt=prompt, unit="events", value=evs, source="operator"))
                return evs
    ctx.part(f"{prompt}: no scope capture")
    return None


def confirm(ctx, key: str, prompt: str) -> bool:
    """An operator's yes to a set-up step (a load connected, an instrument set); False where no source says yes."""
    tid = ctx.__dict__.get("_test_id", "")
    src = SOURCES
    if src is not None:
        v = src.from_file(tid, key)
        if isinstance(v, bool):
            _record(ctx, dict(key=key, prompt=prompt, value=v, source=f"file:{src.file_name}"))
            if v:
                return True
        elif src.tty:
            a = src.ask(f"[{tid}] {prompt} (y/n):")
            yes = bool(a) and a.lower() in ("y", "yes")
            _record(ctx, dict(key=key, prompt=prompt, value=yes, source="operator"))
            if yes:
                return True
    ctx.part(f"{prompt}: not confirmed by the operator")
    return False
