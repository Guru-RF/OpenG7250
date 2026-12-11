import unittest

from testbench import t_b6_ddc as D


class Helpers(unittest.TestCase):
    def test_rate_from_sequence_and_time(self):
        pk = [(100 + i, i * 238 / 192000) for i in range(50)]
        self.assertAlmostEqual(D.rate_of(pk), 192.0, places=3)

    def test_rate_counts_lost_packets_by_sequence(self):
        pk = [(i, i * 238 / 96000) for i in range(0, 40, 2)]
        self.assertAlmostEqual(D.rate_of(pk), 96.0, places=3)

    def test_seq_breaks_and_wrap(self):
        self.assertEqual(D.seq_breaks([5, 6, 7, 0, 1]), [(7, 0)])
        self.assertEqual(D.seq_breaks([0xFFFFFFFF, 0, 1]), [])

    def test_offered_rates(self):
        self.assertEqual(D.offered_rates({D.DDC_RATES: 0x07}), [48, 96, 192])

    def test_ignored_rows_leave_the_honoured_bytes(self):
        b = D.ddc_with(192, [s for _, sets in D.IGNORED_B6 for s in sets])
        self.assertEqual((b[7] & 1, int.from_bytes(b[18:20], "big"), b[22], b[17]), (1, 192, 24, 1))

    def test_registered(self):
        import testbench.__main__  # noqa: F401
        from testbench import core
        self.assertTrue({"T-B6-14", "T-B6-15", "T-B6-16"} <= set(core.REGISTRY))


class Rollover(unittest.TestCase):
    """T-B6-07: the run from 0xFFFFFFFD wraps to 0 by one (B2.7); off the model a part."""

    def test_wrap_run(self):
        from testbench import t_b6_ddc as D
        self.assertEqual(D.wrap_run(0xFFFF_FFFD), [0xFFFF_FFFD, 0xFFFF_FFFE, 0xFFFF_FFFF, 0, 1])

    def test_rolls_over(self):
        from testbench import t_b6_ddc as D
        seqs = [7, 0xFFFF_FFFD, 0xFFFF_FFFE, 0xFFFF_FFFF, 0, 1, 2]
        self.assertEqual(D.rolls_over(seqs, 0xFFFF_FFFD), D.wrap_run(0xFFFF_FFFD))
        self.assertNotEqual(D.rolls_over([0xFFFF_FFFD, 0xFFFF_FFFE, 0, 1, 2], 0xFFFF_FFFD), D.wrap_run(0xFFFF_FFFD))
        self.assertIsNone(D.rolls_over([1, 2, 3], 0xFFFF_FFFD))

    def test_off_the_model_a_part(self):
        from testbench import core, t_b6_ddc as D
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with self.assertRaises(core.PartSkip) as e:
            D.t_b6_07(ctx)
        self.assertIn("reference model only", str(e.exception))


if __name__ == "__main__":
    unittest.main()
