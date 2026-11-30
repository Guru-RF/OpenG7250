"""sensor.raw (format v1.11, 2026-11-30): every signal a test set is cleared at that test's end, a clear the test made
itself is not repeated, and a failing clear is noted. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core


def run(fn, fail_clear=False):
    calls = []
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.raw"], "control": {"address": "x:1"}})

    def fixture(self, op, /, _timeout=30.0, **a):
        calls.append((op, a))
        if fail_clear and a.get("clear"):
            raise core.RunnerFault("runner: no answer")
        return _track(self, op, a)

    def _track(self, op, a):
        raw = self.__dict__.setdefault("_raw_signals", [])
        if op == "sensor.raw":
            if a.get("clear"):
                raw.remove(a["signal"]) if a["signal"] in raw else None
            elif a["signal"] not in raw:
                raw.append(a["signal"])
        return {}
    with mock.patch.object(core.Ctx, "fixture", fixture), mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        r = core.run_one("T-X", ctx)
    return r, calls


class TestEndClear(unittest.TestCase):
    def test_signals_set_are_cleared_at_the_end(self):
        def fn(ctx):
            ctx.fixture("sensor.raw", signal="forward", value=5000)
            ctx.fixture("sensor.raw", signal="supply", value=100)
            ctx.fixture("sensor.raw", signal="supply", clear=True)
            ctx.check("ok", True)
        r, calls = run(fn)
        self.assertEqual(r["status"], "pass")
        self.assertEqual(calls[-1], ("sensor.raw", {"signal": "forward", "clear": True}))
        self.assertEqual(sum(1 for op, a in calls if a.get("clear")), 2)  # supply by the test, forward at the end

    def test_a_failing_clear_is_noted(self):
        def fn(ctx):
            ctx.fixture("sensor.raw", signal="reverse", value=1)
            ctx.check("ok", True)
        r, _ = run(fn, fail_clear=True)
        self.assertIn("sensor.raw reverse clear answered RunnerFault", r["reason"])


class Tracking(unittest.TestCase):
    def test_the_real_fixture_records_and_forgets_signals(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.raw"], "control": {"address": "127.0.0.1:1"}})

        class S:
            def __init__(self, *a, **k):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def sendall(self, b):
                pass

            def makefile(self):
                import io
                return io.StringIO('{"ok": true}\n')
        with mock.patch.object(core.socket, "create_connection", S):
            ctx.fixture("sensor.raw", signal="forward", value=4096)
            self.assertEqual(ctx.__dict__["_raw_signals"], ["forward"])
            ctx.fixture("sensor.raw", signal="forward", clear=True)
            self.assertEqual(ctx.__dict__["_raw_signals"], [])


if __name__ == "__main__":
    unittest.main()
