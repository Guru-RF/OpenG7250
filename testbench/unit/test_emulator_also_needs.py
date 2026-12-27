"""Every catalogue row the emulator runner now takes through also (emu c2bd6488: a host or needs-radio row whose also
names the emulator, when the endpoint offers all its needs) declares every fixture its body requires (ctx.need,
directly or in the bench functions it calls), so none runs half-judged there (openg7250, 8 Dec). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import ast
import inspect
import json
import textwrap
import types
import unittest
from pathlib import Path

import testbench.__main__  # noqa: F401  (registers every test)
from testbench.core import REGISTRY

CAT = Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json"

# A need only one half of the body has; the other half judges without it on purpose.
HALF = {
    "T-A1-61": "the gate-closed half runs on any firmware; the gate-open half needs the model's installer",
    "T-A3-13": "TX locked: the unarmed standby case; sensor.set only on the keyed path",
    "T-A1-54": "not for r1.0 (0114): a skip before any need off the model; the model with --f1 open needs its installer",
    "T-A1-55": "not for r1.0 (0114): a skip before any need off the model; the model with --f1 open needs its installer",
    "T-B3-36": "state.dump only on the model's way; the emulator's way (EmuState) uses net.endpoint and flash.log, its "
               "declared needs (emu 9 Dec: no state.dump)",
    # group B (27 Dec): two bodies, one per target; the declared needs are the ones both offer, each body checks its own
    "T-A3-02": "pa.detector and pa.observe on the model's way only; the emulator's (t_a3_02_emu) needs rf.log, hw.trace "
               "and hw.observe, which it checks itself",
    "T-A3-11": "pa.* on the model's way only; the emulator's (t_a3_11_emu) needs hw.trace and hw.observe, checked there",
    "T-A3-12": "pa.* on the model's way only; the emulator's (t_a3_12_emu) needs hw.trace and hw.observe, checked there",
    "T-A3-22": "hw.trace and hw.observe on the emulator's way only (the decay's end read from adc_raw), checked there",
    "T-B11-06": "duc.fifo on the model's way only; the emulator's (t_b11_06_emu) needs duc.feed and hw.observe, checked "
                "there",
}


def requires(fn, seen=None, depth=0) -> set:
    """The fixture names fn requires through ctx.need (a constant, or a loop over constants), following calls to
    bench functions (by name, also those imported inside fn) up to 4 levels."""
    seen = set() if seen is None else seen
    if depth > 4 or fn in seen or not isinstance(fn, types.FunctionType):
        return set()
    seen.add(fn)
    try:
        tree = ast.parse(textwrap.dedent(inspect.getsource(fn)))
    except (OSError, TypeError, SyntaxError):
        return set()
    loops = {n.target.id: [e.value for e in n.iter.elts if isinstance(e, ast.Constant)]
             for n in ast.walk(tree) if isinstance(n, ast.For) and isinstance(n.target, ast.Name)
             and isinstance(n.iter, (ast.Tuple, ast.List))}
    local = {}
    for n in ast.walk(tree):
        if isinstance(n, ast.ImportFrom) and n.module:
            try:
                mod = __import__("testbench." + n.module.lstrip("."), fromlist=["x"])
            except ImportError:
                continue
            for a in n.names:
                local[a.asname or a.name] = getattr(mod, a.name, None)
    out = set()
    for n in ast.walk(tree):
        if not isinstance(n, ast.Call):
            continue
        f = n.func
        name = f.attr if isinstance(f, ast.Attribute) else f.id if isinstance(f, ast.Name) else None
        if name == "need" and n.args:
            a = n.args[-1]
            if isinstance(a, ast.Constant):
                out.add(a.value)
            elif isinstance(a, ast.Name) and a.id in loops:
                out |= set(loops[a.id])
        if isinstance(f, ast.Name):
            t = local.get(f.id) or fn.__globals__.get(f.id)
            if isinstance(t, types.FunctionType) and t.__module__.startswith("testbench"):
                out |= requires(t, seen, depth + 1)
    return {x for x in out if isinstance(x, str) and "." in x}


class AlsoEmulatorNeeds(unittest.TestCase):
    def test_every_required_fixture_is_declared(self):
        rows = [t for t in json.loads(CAT.read_text())["tests"]
                if t["target"] != "emulator" and "emulator" in t["also"] and t["id"] in REGISTRY]
        self.assertGreater(len(rows), 40)
        missing = {t["id"]: sorted(requires(REGISTRY[t["id"]]) - set(t["needs"])) for t in rows if t["id"] not in HALF}
        self.assertEqual({k: v for k, v in missing.items() if v}, {})

    def test_the_half_rows_still_need_what_they_say(self):
        for tid in HALF:
            self.assertTrue(requires(REGISTRY[tid]), tid)


if __name__ == "__main__":
    unittest.main()
