"""Gate (j4): A3.9a's RF off is the FPGA write that turns RF off; the drive DAC's 0 comes before it, a lower bound.
Where hw.trace has an fpga_frame 0x01 with the transmit bit clear, that is the reference; the detail names which. No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_a3_81 as A, t_emu_a3 as E, trace as T


def frame(t, b0, cmd=1):
    return dict(kind="fpga_frame", t_us=t, cmd=cmd, data=f"{b0:02x}0000")


class Ref(unittest.TestCase):
    def test_tx_off_frames(self):
        ev = [frame(100, 0x05), frame(200, 0x01), frame(300, 0x01, cmd=2), dict(kind="fpga_frame", t_us=400)]
        self.assertEqual(T.fpga_tx_off(ev), [200], "0x01 with bit 2 going clear only")

    def test_gate_418_a_transition_only(self):  # a receive retune's frame that never set bit 2 is no RF off
        self.assertEqual(T.fpga_tx_off([frame(100, 0x01), frame(200, 0x01)]), [])
        self.assertEqual(T.fpga_tx_off([frame(100, 0x01), frame(150, 0x05), frame(200, 0x01), frame(300, 0x01)]),
                         [200])
        self.assertIn("HIS 80, PROBABLE", T.RF_OFF_FPGA_NOTE)

    def test_ref_or_lower_bound(self):
        self.assertEqual(T.rf_off_ref([1_500], 1_000), (1_500, T.RF_OFF_FPGA_NOTE))
        self.assertEqual(T.rf_off_ref([], 1_000), (1_000, T.RF_OFF_DRIVE_NOTE))
        self.assertEqual(T.rf_off_ref([30_000], 1_000), (1_000, T.RF_OFF_DRIVE_NOTE), "too late: another RF off's")


class Rows(unittest.TestCase):
    def ctx(self):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})

    def trials(self):
        return [dict(inj_us=1_000_000 * i, rf_off_us=1_000_000 * i + 3_000, off_us=None, has_rf=True,
                     ts=(A.REASON_LIMIT << 16) | (A.LIMIT_SWR_ID << 24)) for i in range(3)]

    def test_b_named_lower_bound_without_frames(self):
        c = self.ctx()
        A.judge_unkey(c, [], self.trials(), 0)
        self.assertIn(T.RF_OFF_DRIVE_NOTE, c.checks[0]["detail"])

    def test_b_from_the_fpga_write(self):
        c = self.ctx()
        tr = self.trials()
        ev = []
        for i in range(3):
            ev += [frame(1_000_000 * i + 500, 0x05), frame(1_000_000 * i + 4_200, 0x01)]
        A.judge_unkey(c, ev, tr, 0)
        self.assertIn(T.RF_OFF_FPGA_NOTE, c.checks[0]["detail"])
        self.assertEqual([t["rf_off_us"] - t["inj_us"] for t in tr], [4_200] * 3)
        self.assertEqual(tr[0]["rf_drive0_us"], 3_000)

    def test_band_order_counts_t_rf_off_from_the_fpga_write(self):
        tr = [frame(50, 0x05), frame(19_890_000, 0x01)]  # 10 ms after the drive's 0: SEND 25 ms after it is early
        for i, p in enumerate(("PF6", "PC7", "PH11")):
            tr += [dict(kind="gpio", seq=i + 1, t_us=100, pin=p, level=1),
                   dict(kind="gpio", seq=i + 10, t_us=19_915_000, pin=p, level=0)]
        ev = [dict(kind="key", t_us=90, value=1), dict(kind="rf", t_us=19_880_000, value=0)]
        lines = T.send_line_changes(sorted(tr, key=lambda e: e.get("seq", 0)), with_seq=True)
        bad, _ = E.band_change_order_lines(ev, lines, 30_000, 500, tr)
        self.assertTrue(any("after RF off (t_rf_off)" in b for b in bad), bad)
        bad, _ = E.band_change_order_lines(ev, lines, 30_000, 500, [])
        self.assertFalse(any("after RF off (t_rf_off)" in b for b in bad), "35 ms from the drive's 0: fine")


if __name__ == "__main__":
    unittest.main()
