"""sensor.raw (format v1.11, 2026-11-30): every signal a test set is cleared at that test's end, a clear the test made
itself is not repeated, and a failing clear is noted. sensor.set's raw form (format v1.12; core.Ctx.sensor_raw_args):
where the endpoint offers raw, an engineering value goes as raw by the endpoint's sensor_conv; no conversion, or a
missing sensor, is a skip; elsewhere nothing changes. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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


EP = {"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.set"], "fixture_options": {"sensor.set": ["raw", "clear"]},
      "sensor_conv": {"pa_temp_mc": [50, -50000], "supply_mv": [5, 0]}}


class SensorSetRaw(unittest.TestCase):
    def test_converted_where_raw_is_offered(self):
        c = core.Ctx(EP)
        self.assertEqual(c.sensor_raw_args({"name": "pa_temp_mc", "value": 25000}), {"name": "pa_temp_mc", "raw": 1500})
        self.assertEqual(c.sensor_raw_args({"name": "supply_mv", "value": 13800, "while_keyed": True}),
                         {"name": "supply_mv", "raw": 2760, "while_keyed": True})

    def test_no_conversion_or_missing_is_a_skip(self):
        c = core.Ctx(EP)
        with self.assertRaises(core.Skip):
            c.sensor_raw_args({"name": "current_ma", "value": 1000})
        with self.assertRaises(core.Skip):
            c.sensor_raw_args({"name": "supply_mv", "value": None})

    def test_unchanged_elsewhere(self):
        c = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.set"]})
        a = {"name": "supply_mv", "value": 13800}
        self.assertEqual(c.sensor_raw_args(a), a)

    def test_fixture_sends_the_raw_form(self):
        sent = {}

        class Done(Exception):
            pass

        def fake(*a, **k):
            raise Done()
        c = core.Ctx(dict(EP, control={"address": "x:1"}))
        orig = c.sensor_raw_args
        c.sensor_raw_args = lambda args: sent.update(orig(args)) or orig(args)
        with mock.patch.object(core.socket, "create_connection", fake):
            with self.assertRaises(Exception):
                c.fixture("sensor.set", name="pa_temp_mc", value=30000)
        self.assertEqual(sent, {"name": "pa_temp_mc", "raw": 1600})


if __name__ == "__main__":
    unittest.main()
