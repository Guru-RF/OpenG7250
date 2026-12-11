"""The signal helpers of t_radio_bodies (T-B6-09, -11, -12, -28): 24-bit two's complement, the DDC0 packet's
samples, the DFT bin's sign, sequence gaps. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import math
import unittest

from testbench.t_radio_bodies import ddc_iq, dft_db, s24, seq_gaps


def s24b(v: int) -> bytes:
    return (v & 0xFFFFFF).to_bytes(3, "big")


def packet(seq: int, iq) -> bytes:
    b = seq.to_bytes(4, "big") + bytes(8) + (24).to_bytes(2, "big") + len(iq).to_bytes(2, "big")
    for i, q in iq:
        b += s24b(i) + s24b(q)
    return b + bytes(1444 - len(b))


class Samples(unittest.TestCase):
    def test_two_s_complement_msb_first(self):
        self.assertEqual(s24(s24b(-1), 0), -1)
        self.assertEqual(s24(s24b(-(1 << 23)), 0), -(1 << 23))
        self.assertEqual(s24(s24b((1 << 23) - 1), 0), (1 << 23) - 1)

    def test_packet_samples(self):
        self.assertEqual(ddc_iq([packet(1, [(5, -7), (-(1 << 23), (1 << 23) - 1)])]),
                         [(5, -7), (-(1 << 23), (1 << 23) - 1)])


class Tone(unittest.TestCase):
    def test_a_tone_above_the_centre_shows_at_plus_delta_not_minus(self):
        n, rate, f = 4800, 48_000, 1000
        iq = [(round(1e6 * math.cos(2 * math.pi * f * k / rate)), round(1e6 * math.sin(2 * math.pi * f * k / rate)))
              for k in range(n)]
        self.assertGreater(dft_db(iq, rate, f) - dft_db(iq, rate, -f), 30)

    def test_swapped_i_and_q_show_below(self):
        n, rate, f = 4800, 48_000, 1000
        iq = [(round(1e6 * math.sin(2 * math.pi * f * k / rate)), round(1e6 * math.cos(2 * math.pi * f * k / rate)))
              for k in range(n)]
        self.assertGreater(dft_db(iq, rate, -f) - dft_db(iq, rate, f), 30)


class Gaps(unittest.TestCase):
    def test_gaps_and_wrap(self):
        self.assertEqual(seq_gaps([packet(s, []) for s in (1, 2, 3)]), [])
        self.assertEqual(seq_gaps([packet(s, []) for s in (1, 3)]), [(1, 3)])
        self.assertEqual(seq_gaps([packet(s, []) for s in (0xFFFFFFFF, 0)]), [])


class SpecAb602bcc(unittest.TestCase):
    """spec 841a3f4d (in ab602bcc): T-A1-52 names the foreign UPDATE_BEGIN, RETURN_TO_STOCK and ENTER_VENDOR_RECOVERY
    only (A1.8a item 6); T-A1-80's third case is after the restart an activation causes."""
    def test_a1_52_sends_no_update_activate(self):
        import inspect
        from testbench import t_radio_bodies
        src = inspect.getsource(t_radio_bodies.t_a1_52)
        self.assertNotIn('"UPDATE_ACTIVATE"', src)
        for cmd in ("RETURN_TO_STOCK", "ENTER_VENDOR_RECOVERY"):
            self.assertIn(cmd, src)

    def test_a1_80_label(self):
        import inspect
        from testbench import t_update
        self.assertIn("after the restart that an activation causes", inspect.getsource(t_update.t_a1_80))


if __name__ == "__main__":
    unittest.main()
