"""0128 in T-A1-104: under the measurement flag 50 MHz keys at the flag's cap, and the record's 50 MHz entry stays
0 W. Judged on made-up readings: a build that keys there within the cap passes; one that does not key (0105 item 4
as before 0128), one above the cap, and a record with a 50 MHz maximum fail. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_proposed as tp
from testbench.core import Ctx


def record(max50_w10: int = 0) -> list[int]:
    rec = [0] * 0x40
    rec[0x22 + 3 * 9 + 2] = max50_w10 << 16
    return rec


def judge(ts, peps, rec):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": []})
    tp.keyed_50(ctx, ts, [{"pep_mw": p} for p in peps], rec, 5_000)
    return [c["name"] for c in ctx.checks if not c["ok"]], ctx.checks


class Keyed50(unittest.TestCase):
    def test_keyed_within_the_cap_passes(self):
        bad, checks = judge(0x10101, [1442.0] * 10, record())
        self.assertEqual(bad, [])
        self.assertEqual(len(checks), 3)

    def test_not_keyed_fails(self):  # the model before 0128: TX_STATE bit 3 (outside the ranges), no power
        bad, _ = judge(0x10008, [], record())
        self.assertTrue(any("keyed at 50.1 MHz" in n for n in bad), bad)
        self.assertTrue(any("within the flag's cap" in n for n in bad), bad)

    def test_above_the_cap_fails(self):
        bad, _ = judge(0x10101, [1442.0] * 9 + [6_000.0], record())
        self.assertEqual(bad, ["0128: at 50.1 MHz the highest window PEP within the flag's cap (5 W)"])

    def test_a_record_with_a_50_mhz_maximum_fails(self):
        bad, _ = judge(0x10101, [1442.0] * 10, record(500))
        self.assertEqual(bad, ["0128: the record's 50 MHz tx_band maximum stays 0 W"])


if __name__ == "__main__":
    unittest.main()
