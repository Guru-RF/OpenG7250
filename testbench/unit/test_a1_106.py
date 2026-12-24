"""T-A1-106 (0112, Annex P "Measurement build") and T-A1-104 without RF fixtures: the bias channels 2, 7, 8 read from
hw.observe pa_dac.ch at index channel - 1; a release build only judges the arm. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_proposed as P


class BiasNow(unittest.TestCase):
    def read(self, ch):
        ctx = core.Ctx({"kind": "refmodel", "fixtures": ["hw.observe"]})
        with mock.patch.object(ctx, "fixture", lambda op, **a: {"pa_dac": {"ch": ch}}):
            return P.bias_now(ctx)

    def test_channels_2_7_8_at_index_channel_minus_one(self):
        self.assertEqual(self.read([10, 291, 0, 0, 0, 0, 165, 1023]), (291, 165, 1023))

    def test_no_channels_is_none(self):
        self.assertIsNone(self.read(None))
        self.assertIsNone(self.read([0] * 7))

    def test_the_codes_are_ten_bit_and_distinct(self):
        self.assertEqual(len(set(P.PWR5)), 3)
        self.assertTrue(all(0 < c < 1024 for c in P.PWR5))

    def test_registered_whole(self):
        self.assertTrue(core.REGISTRY["T-A1-106"].whole)


if __name__ == "__main__":
    unittest.main()
