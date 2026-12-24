"""Keyed rows on the emulator write tb's simulated calibration set first (fw-m3: the emu-keys image's unit values come
only from a stored set, A1.12 item 3) and clear it at the test end; a build that refuses it is not asked again. No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b10_more, t_emu_a3 as E


def ctx_of(kind="emulator"):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": []})


def rec(tx4):
    r = bytearray(0x40)
    r[0x20] = tx4 << 4
    return bytes(r)


class Calibrate(unittest.TestCase):
    def test_not_on_the_model(self):
        with mock.patch.object(E, "cal_write") as w:
            self.assertIsNone(E.emu_calibrate(ctx_of("refmodel")))
        w.assert_not_called()

    def test_written_once_per_test_and_cleared(self):
        ctx, calls = ctx_of(), []
        with mock.patch.object(E, "cal_write", lambda c, cmd: calls.append(cmd) or 0):
            self.assertEqual((E.emu_calibrate(ctx), E.emu_calibrate(ctx)), (0, 0))
            E.emu_uncalibrate(ctx)
            E.emu_uncalibrate(ctx)
        self.assertEqual(calls, ["SET_CALIBRATION", "CLEAR_CALIBRATION"])

    def test_refused_not_asked_again(self):
        ctx, calls = ctx_of(), []
        with mock.patch.object(E, "cal_write", lambda c, cmd: calls.append(cmd) or 48):
            E.emu_calibrate(ctx)
            later = core.Ctx(ctx.endpoint)  # the next test of the run: the same endpoint
            self.assertEqual(E.emu_calibrate(later), 48)
            E.emu_uncalibrate(ctx)
        self.assertEqual(calls, ["SET_CALIBRATION"])
        self.assertTrue(any("stays locked" in n for n in ctx.notes))


class TxPath(unittest.TestCase):
    def test_record_read_again_after_the_write(self):
        recs = iter([rec(0), rec(1)])
        with mock.patch.object(E, "need_record", lambda c, h: next(recs)), mock.patch.object(E, "emu_calibrate", lambda c: 0):
            self.assertTrue(E.tx_path(ctx_of(), None))

    def test_refused_stays_locked(self):
        with mock.patch.object(E, "need_record", lambda c, h: rec(0)), mock.patch.object(E, "emu_calibrate", lambda c: 48):
            self.assertFalse(E.tx_path(ctx_of(), None))

    def test_route_or_block_returns_once_unlocked(self):
        from testbench import p2
        with mock.patch.object(p2, "need_record", lambda c, h: rec(1)), mock.patch.object(E, "emu_calibrate", lambda c: 0):
            self.assertIsNone(t_b10_more.route_or_block(ctx_of(), rec(0), h=object()))

    def test_route_or_block_still_blocked_when_refused(self):
        with mock.patch.object(E, "emu_calibrate", lambda c: 48), \
                mock.patch("testbench.t_cw.pending_reason", lambda c: "pending"):
            with self.assertRaises(core.Blocked):
                t_b10_more.route_or_block(ctx_of(), rec(0), h=object())


if __name__ == "__main__":
    unittest.main()
