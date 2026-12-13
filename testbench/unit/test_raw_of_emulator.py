"""The review of emu's count on 8fd028c8 (group B): T-A1-103 and T-B9-07 compute the expected raw word with
t_proposed.raw_of, which read model.sensor_conv only (a KeyError on the emulator once sensor.set passed). raw_of now
falls back on the emulator to tb's simulated set (sim_raw), as core.sensor_raw_args does; T-A1-103's PA current, with
no law in that set, goes as a raw word (inject); a PA current of 0 is raw 0 (the NORMAL sensors every fault test sets
at its end). Fakes, no network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_proposed as P
from testbench.encodings import sim_raw


def ctx_for(kind="emulator", ep=None):
    return core.Ctx(dict({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set"],
                          "fixture_options": {"sensor.set": ["raw"]}, "control": {"address": "127.0.0.1:1"}},
                         **(ep or {})))


class RawOf(unittest.TestCase):
    def test_emulator_without_conversion_uses_the_simulated_set(self):
        ctx = ctx_for()
        self.assertEqual(P.raw_of(ctx, "pa_temp_mc", 41_234), sim_raw("pa_temp_mc", 41_234))
        self.assertEqual(P.raw_of(ctx, "supply_mv", 13_800), 2760)

    def test_the_endpoints_conversion_wins(self):
        ctx = ctx_for(ep={"model": {"sensor_conv": {"pa_temp_mc": [100, 0]}}})
        self.assertEqual(P.raw_of(ctx, "pa_temp_mc", 41_234), 412)
        ctx = ctx_for(ep={"sensor_conv": {"pa_temp_mc": [100, 0]}})
        self.assertEqual(P.raw_of(ctx, "pa_temp_mc", 41_234), 412)

    def test_no_law_a_skip_that_names_it(self):
        with self.assertRaises(core.Skip) as e:
            P.raw_of(ctx_for(), "current_ma", 1_200)
        self.assertIn("current_ma", str(e.exception))

    def test_the_model_as_before(self):
        ctx = ctx_for(kind="refmodel", ep={"model": {"sensor_conv": {"supply_mv": [5, 0]}}})
        self.assertEqual(P.raw_of(ctx, "supply_mv", 13_800), 2760)


class Inject(unittest.TestCase):
    def run_it(self, ctx, name, v):
        calls = []
        with mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a)) or {}):
            r = P.inject(ctx, name, v)
        return r, calls

    def test_a_sensor_with_no_law_goes_raw_on_the_emulator(self):
        r, calls = self.run_it(ctx_for(), "current_ma", 1_200)
        self.assertEqual(r, P.NO_LAW_RAW)
        self.assertEqual(calls, [("sensor.set", {"name": "current_ma", "raw": P.NO_LAW_RAW})])

    def test_a_sensor_with_a_law_goes_as_a_value_and_its_word_is_returned(self):
        r, calls = self.run_it(ctx_for(), "pa_temp_mc", 31_000)
        self.assertEqual(r, sim_raw("pa_temp_mc", 31_000))
        self.assertEqual(calls, [("sensor.set", {"name": "pa_temp_mc", "value": 31_000})])

    def test_the_model_sends_values(self):
        ctx = ctx_for(kind="refmodel", ep={"model": {"sensor_conv": {"current_ma": [1, 0]}}})
        r, calls = self.run_it(ctx, "current_ma", 1_200)
        self.assertEqual((r, calls), (1_200, [("sensor.set", {"name": "current_ma", "value": 1_200})]))


class ZeroCurrent(unittest.TestCase):
    def test_a_zero_current_is_raw_0_and_core_sends_it(self):
        self.assertEqual(sim_raw("current_ma", 0), 0)
        self.assertIsNone(sim_raw("current_ma", 1_000))
        ctx = ctx_for()
        self.assertEqual(ctx.sensor_raw_args({"name": "current_ma", "value": 0}), {"name": "current_ma", "raw": 0})

    def test_the_normal_sensors_all_have_words_on_the_emulator(self):
        from testbench.t_m3_faults import NORMAL
        ctx = ctx_for()
        for k, v in NORMAL.items():
            self.assertIn("raw", ctx.sensor_raw_args({"name": k, "value": v}), k)


if __name__ == "__main__":
    unittest.main()
