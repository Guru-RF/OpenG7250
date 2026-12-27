"""T-A3-76's keyed hold per retune: t_rf_off + t_settle + 20 ms (openg7250's go, 26 Dec), one t_settle more where the
relays wait out their settle (the model's --relays settle). No network. MIT, Copyright (c) 2026 Joeri Van Dooren
(Guru-RF) and ON8ST."""
import unittest

from testbench import t_emu_a3 as E
from testbench.core import Ctx


def ctx(model=None, params=None):
    ep = {"fixtures": []}
    if model is not None:
        ep["model"] = model
    c = Ctx(ep)
    c.params = params or {}
    return c


class Hold(unittest.TestCase):
    def test_emulator_simulated_values(self):  # P-RF-3 guard 30 ms, P-RF-2 20 ms, re-command allowed
        self.assertAlmostEqual(E.retune_hold_s(ctx()), 0.071)  # 0153 (a): + t_step 1 ms

    def test_model_relays_settle_one_more_settle(self):
        self.assertAlmostEqual(E.retune_hold_s(ctx({"relays": "settle", "t_rf_off_ms": 10})), 0.071)

    def test_params_followed(self):
        self.assertAlmostEqual(E.retune_hold_s(ctx(params={"t_rf_off_ms": 40, "t_settle_ms": 25})), 0.086)

    def test_shorter_than_before(self):
        self.assertLess(E.retune_hold_s(ctx()), 0.1)

    def test_the_row_uses_it(self):
        import inspect
        src = inspect.getsource(E.t_a3_e08)
        self.assertIn("p.o.set(ptt=True)\n                p.o.idle(hold - QUIET_S)", src)  # in the retune loop
        self.assertNotIn("p.o.set(ptt=True)\n                p.o.idle(0.1)", src)


if __name__ == "__main__":
    unittest.main()
