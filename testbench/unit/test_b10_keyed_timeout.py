"""T-B10-16 on an emulator whose rf.log has no keyed_timeout event (fw-m3, 14 Dec, ek32 on 5a33f2a7-emu-keys: that
event is the reference model's own): the age of the last High Priority packet at the unkey from rf.log's key 0 and
net.log's last High Priority arrival, both on the radio's clock. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench.p2 import PORT_HP
from testbench.t_b10_more import keyed_timeout_age


def hp(t):
    return {"dir": "to_radio", "radio_port": PORT_HP, "t_us": t}


class KeyedTimeoutAge(unittest.TestCase):
    RF = [{"kind": "key", "value": 1, "t_us": 1_000_000}, {"kind": "key", "value": 0, "t_us": 1_305_000}]

    def test_the_age_at_the_unkey(self):
        net = [hp(900_000), hp(1_100_000), {"dir": "to_radio", "radio_port": 1024, "t_us": 1_200_000},
               hp(1_400_000)]  # a later one (the release) does not count
        age, why = keyed_timeout_age(self.RF, net)
        self.assertEqual(age, 205_000)
        self.assertIn("205.000 ms", why)

    def test_no_unkey_or_no_packet(self):
        self.assertIsNone(keyed_timeout_age(self.RF[:1], [hp(900_000)])[0])
        self.assertIsNone(keyed_timeout_age(self.RF, [])[0])

    def test_a_key_0_before_the_key_1_is_not_the_unkey(self):
        rf = [{"kind": "key", "value": 0, "t_us": 500_000}] + self.RF
        self.assertEqual(keyed_timeout_age(rf, [hp(1_100_000)])[0], 205_000)


if __name__ == "__main__":
    unittest.main()
