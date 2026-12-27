"""T-B10-32 under 0153 (a): the underrun time at least t_rf_off + t_settle + t_step + 1.25 ms (t_step 1 ms). No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_b10_more as B


class Floor(unittest.TestCase):
    def test_floor_with_t_step(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertEqual(B.underrun_floor_us(c), 30_000 + 20_000 + 1_000 + 1_250)

    def test_the_models_75_ms_above_it(self):
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        self.assertLessEqual(B.underrun_floor_us(c), B.underrun_us(c))


if __name__ == "__main__":
    unittest.main()
