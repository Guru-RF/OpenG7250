"""The simulated calibration set (t_mgmt.simulated_set): P-RX-2 in the encoding of Table P-1 (0060), every
parameter of the freeze rule present. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import struct
import unittest

from testbench.mgmt import FREEZE_SET
from testbench.t_mgmt import simulated_prx2, simulated_set


def entries(p: bytes) -> dict:
    sl = p[4]
    i, out = 5 + sl, {}
    while i < len(p):
        il = p[i]
        k = p[i + 1:i + 1 + il].decode()
        i += 1 + il
        vl = struct.unpack_from(">H", p, i)[0]
        out[k] = p[i + 2:i + 2 + vl]
        i += 2 + vl
    return out


class SimulatedSet(unittest.TestCase):
    def test_p_rx_2_decodes_per_table_p_1(self):
        v = simulated_prx2()
        self.assertEqual((len(v) - 10) % 12, 0)  # flags, offset, 2 x u32, then 12 bytes per rate
        self.assertIn(v[1], (1, 5))  # tuning-word offset
        self.assertEqual([v[10 + 12 * i] for i in range((len(v) - 10) // 12)], [0, 1, 2])

    def test_the_set_holds_every_freeze_parameter_and_that_p_rx_2(self):
        """0094 (b), accepted 5 Dec 2026: a set holds the unit values only (Table P-4's board values are the build's);
        it holds every unit id of the freeze rule."""
        from testbench.t_mgmt import UNIT_IDS
        e = entries(simulated_set())
        self.assertEqual(sorted(e), sorted(p for p in FREEZE_SET if p in UNIT_IDS))
        self.assertFalse(set(e) - set(UNIT_IDS), "no board id in a set")
        self.assertEqual(e["P-RX-2"], simulated_prx2())


class PutBack(unittest.TestCase):
    """T-A1-105 (tb/proposed) puts the instance's set back: the tests after it in one run (T-A3-01's power cycle,
    DDC0's P-RX-2) ran on its last write before (the rebase's all-switches run, 2 Dec)."""

    def fake(self, status=0, reread=None):
        from unittest import mock
        u = mock.Mock()
        u.req.return_value = {"status": status}
        return u

    def payload(self, entries):
        from testbench.mgmt import calibration_payload
        return b"\x11" * 32 + calibration_payload(entries, 7, "src")

    def test_the_set_read_before_is_written_back(self):
        from unittest import mock
        from testbench import t_proposed as P
        before = self.payload({"P-RX-2": b"\x01", "P-SEN-1": b"\x02"})
        u, ctx = self.fake(), mock.Mock(notes=[])
        reread = b"\x22" * 32 + before[32:]  # another set id, the same content: no note
        with mock.patch.object(P, "cal_read", lambda u: reread):
            P.put_back_calibration(ctx, u, before)
        cmd, body = u.req.call_args[0]
        self.assertEqual(cmd, "SET_CALIBRATION")
        self.assertIn(b"P-RX-2", body)
        self.assertEqual(ctx.notes, [])

    def test_no_set_before_is_a_clear_and_a_refusal_a_note(self):
        from unittest import mock
        from testbench import t_proposed as P
        u, ctx = self.fake(), mock.Mock(notes=[])
        with mock.patch.object(P, "cal_read", lambda u: bytes(32)):
            P.put_back_calibration(ctx, u, bytes(32) + b"\x00\x00\x00\x00\x00")
        self.assertEqual(u.req.call_args[0][0], "CLEAR_CALIBRATION")
        u2, ctx2 = self.fake(status=48), mock.Mock(notes=[])
        P.put_back_calibration(ctx2, u2, self.payload({"P-RX-2": b"\x01"}))
        self.assertIn("not put back: 48", ctx2.notes[0])


class CalWrite57(unittest.TestCase):
    def test_57_is_retried(self):
        from unittest import mock
        from testbench import t_proposed as P
        u = mock.Mock()
        u.req.side_effect = [{"status": 57}, {"status": 57}, {"status": 0}]
        with mock.patch("testbench.p2.radio_pause", lambda s: None):
            self.assertEqual(P.cal_write(mock.Mock(), u, {"P-RX-2": b"\x01"}), 0)
        self.assertEqual(u.req.call_count, 3)

    def test_48_is_not_retried(self):
        from unittest import mock
        from testbench import t_proposed as P
        u = mock.Mock()
        u.req.return_value = {"status": 48}
        self.assertEqual(P.cal_write(mock.Mock(), u, {"P-RX-2": b"\x01"}), 48)
        self.assertEqual(u.req.call_count, 1)


if __name__ == "__main__":
    unittest.main()
