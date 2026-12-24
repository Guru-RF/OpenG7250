"""The simulated calibration set (t_mgmt.simulated_set): P-RX-2 in the encoding of Table P-1 (0060), every
parameter of the freeze rule present. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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
        self.assertEqual([v[10 + 12 * i] for i in range((len(v) - 10) // 12)], [0, 1, 2, 3])  # byte 23, as captured
        # spec 9b27f505: an entry's rate is byte 18 bits 7:6 (the entry's last byte); d62e87bf: each offered rate
        # exactly one entry, so the simulated value names each of the four rates once
        self.assertEqual([v[10 + 12 * i + 11] >> 6 for i in range((len(v) - 10) // 12)], [0, 1, 2, 3])

    def test_the_set_holds_every_freeze_parameter_and_that_p_rx_2(self):
        """0094 (b), accepted 5 Dec 2026: a set holds the unit values only (Table P-4's board values are the build's);
        it holds every unit id of the freeze rule."""
        from testbench.t_mgmt import UNIT_IDS
        e = entries(simulated_set())
        # spec d65c131 (point 7), 0122: every unit id of the rule, each encoded; P-ATU-1 is a board value
        self.assertNotIn("P-ATU-1", UNIT_IDS)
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


class EncodedOnly(unittest.TestCase):
    """Spec d65c131 (point 7): a value with no encoding in Annex P does not decode, whatever its bytes, so the
    simulated set holds encoded entries only, P-SEN-6 in its Table P-4 form; the freeze rule names P-SEN-6, not P-SEN-5."""

    def test_every_entry_has_its_encoding(self):
        from testbench.encodings import sen6_law, simulated
        e = entries(simulated_set())
        self.assertNotIn("P-ATU-1", e)
        for k, v in e.items():
            if k != "P-RX-2":
                self.assertEqual(v, simulated(k), k)
        self.assertEqual(sen6_law(e["P-SEN-6"])(1000), 0, "1000 counts x 50 m degC - 50 degC")
        self.assertIn("P-SEN-6", FREEZE_SET)
        self.assertNotIn("P-SEN-5", FREEZE_SET)

    def test_the_p_sen_6_law_reads_both_forms(self):
        from testbench.encodings import sen6_law, u32
        table = bytes([1, 2, 0, 1, 2]) + (0).to_bytes(2, "big") + u32(-40_000) + (4000).to_bytes(2, "big") + u32(160_000)
        self.assertEqual(sen6_law(table)(2000), 60_000)
        self.assertEqual(sen6_law(table)(5000), 160_000, "held at the last point")
        self.assertIsNone(sen6_law(table, kind=5), "no law for the PA current")
        self.assertIsNone(sen6_law(b"\x01"), "one byte does not decode")
        self.assertIsNone(sen6_law(bytes([1, 2, 0, 0]) + u32(5) + u32(0)), "a linear scale of 0 (spec dcfccb3)")


class StoredSets(unittest.TestCase):
    """0119, 0120 (T-A1-107, T-A1-108): the entries the bench writes or plants, and the planted payload."""

    def test_encoded_entries_and_their_replacements(self):
        from unittest import mock
        from testbench import t_proposed
        from testbench.encodings import simulated
        e = t_proposed.encoded_entries()
        self.assertEqual(e, entries(simulated_set()))
        e = t_proposed.encoded_entries(sen3_mw=600, sen6=b"\x01")
        self.assertEqual(int.from_bytes(e["P-SEN-3"][:4], "big"), 600)
        self.assertEqual(e["P-SEN-3"][4:], simulated("P-SEN-3")[4:])
        self.assertEqual(e["P-SEN-6"], b"\x01")
        calls = []

        class C:
            def fixture(self, op, **a):
                calls.append((op, a))
        with mock.patch("testbench.p2.wait_reachable", lambda *a, **k: 0.0):
            t_proposed.plant(C(), {"P-RX-2": b"\x00\x01"})
        self.assertEqual([op for op, _ in calls], ["cal.plant", "power.cycle"])
        payload = bytes.fromhex(calls[0][1]["set"])
        self.assertIn(b"earlier build", payload)


class AtuBoardValue(unittest.TestCase):
    """0122 (accepted 6 Dec 2026): P-ATU-1 is a board value. Whether a set completes the rule, and whether the ATU's
    NOT_CALIBRATED rows are judged, follow the build: the model's build_patu1, an emulator's board_values (unknown:
    judged as a build without it, as every firmware build until HIS-08 is confirmed)."""

    def ctx(self, ep):
        from testbench.core import Ctx
        return Ctx(dict({"radio": {"ip": "192.0.2.1"}}, **ep))

    def test_set_completes_and_board_held(self):
        from testbench.t_mgmt import set_completes
        from testbench.t_proposed import board_held
        model = {"kind": "refmodel", "model": {"build_pwr2": True}}
        self.assertTrue(set_completes(self.ctx(model)))
        self.assertFalse(set_completes(self.ctx({"kind": "refmodel", "model": {"build_patu1": False}})))
        self.assertIs(board_held(self.ctx({"kind": "refmodel", "model": {"build_patu1": False}}), "P-ATU-1"), False)
        self.assertIs(board_held(self.ctx({"kind": "refmodel", "model": {"build_patu1": False}}), "P-ANT-1"), True)
        self.assertIs(board_held(self.ctx({"emulator": {}}), "P-ATU-1"), None)
        self.assertFalse(set_completes(self.ctx({"emulator": {}})))
        self.assertTrue(set_completes(self.ctx({"emulator": {"board_values": ["P-ATU-1"]}})))

    def test_atu_rows_judged_without_p_atu_1(self):
        from testbench.t_tx_locked import atu_not_held
        c = self.ctx({"kind": "refmodel", "model": {}})
        self.assertFalse(atu_not_held(c))
        self.assertIn("needs a build without P-ATU-1", c.parts[-1])
        self.assertTrue(atu_not_held(self.ctx({"kind": "refmodel", "model": {"build_patu1": False}})))
        c = self.ctx({"emulator": {}})
        self.assertTrue(atu_not_held(c))
        self.assertIn("judged as a build without it", c.notes[-1])


if __name__ == "__main__":
    unittest.main()
