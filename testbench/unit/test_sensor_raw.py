"""core.Ctx.sensor_raw_args (format v1.12): where the endpoint offers sensor.set's raw form, an engineering value goes
as raw by the endpoint's sensor_conv; no conversion, or a missing sensor, is a skip; elsewhere nothing changes.
No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import core
from testbench.core import Ctx, Skip

EP = {"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.set"], "fixture_options": {"sensor.set": ["raw", "clear"]},
      "sensor_conv": {"pa_temp_mc": [50, -50000], "supply_mv": [5, 0]}}


class Raw(unittest.TestCase):
    def test_converted_where_raw_is_offered(self):
        c = Ctx(EP)
        self.assertEqual(c.sensor_raw_args({"name": "pa_temp_mc", "value": 25000}), {"name": "pa_temp_mc", "raw": 1500})
        self.assertEqual(c.sensor_raw_args({"name": "supply_mv", "value": 13800, "while_keyed": True}),
                         {"name": "supply_mv", "raw": 2760, "while_keyed": True})

    def test_no_conversion_or_missing_is_a_skip(self):
        c = Ctx(EP)
        with self.assertRaises(Skip):
            c.sensor_raw_args({"name": "current_ma", "value": 1000})
        with self.assertRaises(Skip):
            c.sensor_raw_args({"name": "supply_mv", "value": None})

    def test_unchanged_elsewhere(self):
        c = Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.set"]})
        a = {"name": "supply_mv", "value": 13800}
        self.assertEqual(c.sensor_raw_args(a), a)

    def test_fixture_sends_the_raw_form(self):
        sent = {}

        class Done(Exception):
            pass

        def fake(*a, **k):
            raise Done()
        c = Ctx(dict(EP, control={"address": "x:1"}))
        real = core.socket.create_connection
        core.socket.create_connection = fake
        orig = c.sensor_raw_args
        c.sensor_raw_args = lambda args: sent.update(orig(args)) or orig(args)
        try:
            with self.assertRaises(Exception):
                c.fixture("sensor.set", name="pa_temp_mc", value=30000)
        finally:
            core.socket.create_connection = real
        self.assertEqual(sent, {"name": "pa_temp_mc", "raw": 1600})


if __name__ == "__main__":
    unittest.main()
