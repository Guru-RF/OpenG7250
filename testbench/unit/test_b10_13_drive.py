"""T-B10-13 (count of dedd9601, emu): rf.log's rf 1 needs the key and a non-zero PA drive word. The bench keyed with
High Priority byte 345 at 0, the image wrote drive 0 (rightly), and no RF came; its keys now ask a drive of 255. Fakes,
no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest
from unittest import mock

from testbench import t_b10_more as B


class FakeOwner:
    def __init__(self, ctx, h):
        self.hp = {}

    def setup(self, mode_class, **k):
        self.sent = dict(self.hp)


class Drive(unittest.TestCase):
    def test_armed_owner_carries_the_drive(self):
        from testbench import t_m3_atu
        with mock.patch.object(t_m3_atu, "Owner", FakeOwner):
            o = B.armed_owner(None, None, drive=B.TEST_DRIVE)
        self.assertEqual(o.sent.get("drive"), 255, "the drive in the packets from the set-up on")

    def test_every_key_of_the_row_asks_it(self):
        src = inspect.getsource(B.t_b10_13)
        self.assertIn("armed_owner(ctx, h, drive=TEST_DRIVE)", src)
        self.assertIn('o.hp["drive"] = TEST_DRIVE', src)
        self.assertNotIn("o = armed_owner(ctx, h)\n", src)


if __name__ == "__main__":
    unittest.main()
