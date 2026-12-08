"""T-B4-05, -08, -14, -15: the record and CAP_REQUEST helpers (an answer, an unasked record, parts merged, the busiest
window) and the spacing period. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
