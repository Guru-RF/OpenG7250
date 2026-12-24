"""t_rf_off_us: the model's own guard time from its endpoint (model.t_rf_off_ms) first, then params t_rf_off_ms, then
30 ms (openg7250, 13 Dec: the --t-rf-off-ms 10 variant was judged against 30 ms). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_radio_bodies
from testbench.t_m3_rfpath import t_rf_off_us


def ctx(model=None, params=None):
    ep = {"kind": "model", "radio": {"ip": "x"}}
    if model is not None:
        ep["model"] = model
    return core.Ctx(ep, params=params or {})


class TRfOff(unittest.TestCase):
    def test_the_model_s_endpoint_value_first(self):
        self.assertEqual(t_rf_off_us(ctx({"t_rf_off_ms": 10}, {"t_rf_off_ms": "20"})), 10_000)

    def test_the_default_model_variant_is_30_ms(self):
        self.assertEqual(t_rf_off_us(ctx({"t_rf_off_ms": 30})), 30_000)

    def test_params_where_the_endpoint_gives_none(self):
        self.assertEqual(t_rf_off_us(ctx({}, {"t_rf_off_ms": "20"})), 20_000)
        self.assertEqual(t_rf_off_us(ctx(None, {"t_rf_off_ms": "20"})), 20_000)

    def test_else_30_ms(self):
        self.assertEqual(t_rf_off_us(ctx()), 30_000)

    def test_the_older_helper_gives_the_same(self):
        for c in (ctx({"t_rf_off_ms": 10}), ctx(None, {"t_rf_off_ms": "20"}), ctx()):
            self.assertEqual(t_radio_bodies.model_t_rf_off_us(c), t_rf_off_us(c))


if __name__ == "__main__":
    unittest.main()
