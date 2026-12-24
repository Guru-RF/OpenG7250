"""T-B4-05, -08, -14, -15: the record and CAP_REQUEST helpers (an answer, an unasked record, parts merged, the busiest
window) and the spacing period. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest

from testbench import t_a2, t_p2
from testbench.p2 import CAP_REQUEST


def regpkt(seq, pairs):
    return seq.to_bytes(4, "big") + b"".join(struct.pack(">HI", a, v) for a, v in pairs)


class Helpers(unittest.TestCase):
    def test_answer_and_record(self):
        ans = regpkt(1, [(CAP_REQUEST, 1), (0, t_p2.CAP_MAGIC), (1, 0x10001)])
        part1 = regpkt(2, [(0, t_p2.CAP_MAGIC), (1, 0x10001)])
        part2 = regpkt(4, [(2, 207), (0x0202, 5)])
        push = regpkt(3, [(0x0202, 5)])
        self.assertTrue(t_p2.is_cap_answer(ans) and t_p2.is_record(ans))
        self.assertTrue(t_p2.is_record(part1) and not t_p2.is_cap_answer(part1))
        self.assertFalse(t_p2.is_record(push) or t_p2.is_cap_answer(push))
        self.assertEqual(t_p2.record_regs([part1, push, part2]), {0: t_p2.CAP_MAGIC, 1: 0x10001, 2: 207})

    def test_most_in_window(self):
        self.assertEqual(t_p2.most_in_window([0, 0.1, 0.2, 1.05, 1.1], 0.999), 3)
        self.assertEqual(t_p2.most_in_window([0.0, 1.0, 2.0], 0.999), 1)
        self.assertEqual(t_p2.most_in_window([], 1.0), 0)

    def test_floor_per_basis_and_period(self):
        self.assertAlmostEqual(t_a2.floor_of("net.log send times, emulated clock", 1.0), 0.999)
        self.assertAlmostEqual(t_a2.floor_of("host receive times = radio clock", 1.0), 0.9)
        self.assertAlmostEqual(t_a2.floor_of("net.log send times, emulated clock", 0.1), 0.099)

    def test_registered(self):
        from testbench.core import REGISTRY
        for tid in ("T-B4-05", "T-B4-08", "T-B4-14", "T-B4-15"):
            self.assertIn(tid, REGISTRY)


class B4_09(unittest.TestCase):
    """T-B4-09: the arm a mode class gets by record tx (B10.2 item 3; Table B8-3 order)."""

    def test_arm_reason_by_tx(self):
        from testbench.t_b5_more import arm_reason_for
        self.assertEqual(arm_reason_for(0b01101, False), (0, 11))  # no bit 1: TX_NOT_IMPLEMENTED
        self.assertEqual(arm_reason_for(0b01111, False), (0, 12))  # no bit 4: NOT_CALIBRATED
        self.assertEqual(arm_reason_for(0b01111, True), (1, 0))  # measurement build under the flag: armed
        self.assertEqual(arm_reason_for(0b11111, False), (1, 0))

    def test_registered(self):
        from testbench.core import REGISTRY
        self.assertTrue(REGISTRY["T-B4-09"].whole)
        self.assertIn("T-B4-16", REGISTRY)


class A1Update(unittest.TestCase):
    def test_registered(self):
        import testbench.__main__  # noqa: F401  (registers every module's tests)
        from testbench.core import REGISTRY
        for tid in ("T-A1-06", "T-A1-07", "T-A1-31", "T-A1-17", "T-A1-21", "T-A1-44", "T-A1-11", "T-A1-48",
                    "T-A1-50", "T-A1-42", "T-A1-10", "T-A1-56", "T-A1-08", "T-A1-57", "T-A3-79"):
            self.assertIn(tid, REGISTRY)

    def test_advance_wall_scales(self):
        from testbench.t_update import ADVANCE_WALL
        self.assertGreaterEqual(ADVANCE_WALL(11), 136.6 + 30)  # count of fw 9b9011f: 136.6 s for 11 s, with margin
        self.assertEqual(ADVANCE_WALL(600), 1380)

    def test_the_downgrade_flag_is_bit_1(self):
        from testbench.update import FLAG_DOWNGRADE, FLAG_FOREIGN
        self.assertEqual((FLAG_FOREIGN, FLAG_DOWNGRADE), (0x01, 0x02))  # Table M-1 UPDATE_BEGIN flags


if __name__ == "__main__":
    unittest.main()
