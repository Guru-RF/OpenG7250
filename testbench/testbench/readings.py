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

GPL-3.0-or-later, (c) 2026 ON8ST.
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
