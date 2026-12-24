"""The TX-locked rows (T-B10-41, -42, -L01, -L11) skip with the reason where TX is calibrated (record tx bit 4 = 1):
they failed on the model with --tx unlocked in every full run. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest
from unittest import mock

from testbench import core, t_tx_locked as L


class Guard(unittest.TestCase):
    def ctx(self):
        return core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})

    def test_calibrated_skips(self):
        with mock.patch.object(L, "record", lambda c, h: {0x20: 0b1_1111}):
            with self.assertRaises(core.Skip) as e:
                L.need_locked(self.ctx(), None)
        self.assertIn("--tx locked", str(e.exception))

    def test_locked_goes_on(self):
        with mock.patch.object(L, "record", lambda c, h: {0x20: 0b0_1111}):
            self.assertIsNone(L.need_locked(self.ctx(), None))

    def test_the_four_rows_guard_first(self):
        for fn in (L.t_l01, L.t_b10_41, L.t_b10_42, L.t_l11):
            self.assertIn("need_locked(ctx, h)", inspect.getsource(fn), fn.__name__)

    def test_a_row_skips_on_a_calibrated_radio(self):
        host = mock.MagicMock()
        host.__enter__.return_value = host
        with mock.patch.object(L, "host", lambda c: host), mock.patch.object(L, "record", lambda c, h: {0x20: 0b1_1111}):
            with self.assertRaises(core.Skip):
                L.t_b10_42(self.ctx())


if __name__ == "__main__":
    unittest.main()
