"""0094 (b) on tb/proposed: whether the build holds S2 and T3 comes from the endpoint (emulator.build_pwr2 or
model.build_pwr2); on an emulator that does not state it, T-A1-96 and T-A1-64 skip with a named reason instead of
taking a build that holds them. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_flash as F
from testbench.core import Ctx, Skip



def ctx(**ep):
    return Ctx(dict(radio=dict(ip="192.168.73.50"), **ep))


class T(unittest.TestCase):
    def test_model_default_holds_them(self):
        self.assertIs(F.build_pwr2(ctx(kind="refmodel", model=dict(proposed=["0094"]))), True)

    def test_model_build_pwr2_off(self):
        c = ctx(kind="refmodel", model=dict(proposed=["0094"], build_pwr2=False))
        self.assertIs(F.build_pwr2(c), False)
        self.assertTrue(F.build_without_s2t3(c))

    def test_emulator_states_it(self):
        for v in (True, False):
            c = ctx(kind="emulator", emulator=dict(proposed=["0094"], build_pwr2=v))
            self.assertIs(F.build_pwr2(c), v)
            self.assertIs(F.need_build_pwr2(c), v)

    def test_emulator_unstated_is_unknown_and_a_skip(self):
        c = ctx(kind="emulator", emulator=dict(proposed=["0094"]))
        self.assertIsNone(F.build_pwr2(c))
        self.assertFalse(F.build_without_s2t3(c))
        with self.assertRaises(Skip) as e:
            F.need_build_pwr2(c)
        self.assertEqual(str(e.exception), F.NO_BUILD_PWR2)


if __name__ == "__main__":
    unittest.main()
