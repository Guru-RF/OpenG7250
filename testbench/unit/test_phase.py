"""p2.phase: a word aimed at a transmit-range edge gives a frequency inside the range (B3.8; Table A3-0). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import p2


class Edges(unittest.TestCase):
    def test_every_edge_stays_inside(self):
        for lo, hi in p2.TX_RANGES_HZ:
            self.assertGreaterEqual(p2.word_hz(p2.phase(lo)), lo, lo)
            self.assertLessEqual(p2.word_hz(p2.phase(hi)), hi, hi)

    def test_plain_rounding_would_not(self):
        # the case that needed the fix: at some edge the nearest word lies outside the range
        out = [e for lo, hi in p2.TX_RANGES_HZ for e, inside in ((lo, lambda f, lo=lo: f >= lo), (hi, lambda f, hi=hi: f <= hi))
               if not inside(p2.word_hz(round(e * 2**32 / p2.DSP_CLOCK)))]
        self.assertTrue(out, "no edge where the nearest word falls outside: the test shows nothing")

    def test_inside_a_range_the_nearest_word(self):
        f = 14_200_000.0
        self.assertLessEqual(abs(p2.word_hz(p2.phase(f)) - f), p2.DSP_CLOCK / 2**32 / 2)

    def test_outside_every_range_unchanged(self):
        f = 13_999_999.0
        self.assertEqual(p2.phase(f), round(f * 2**32 / p2.DSP_CLOCK))


if __name__ == "__main__":
    unittest.main()
