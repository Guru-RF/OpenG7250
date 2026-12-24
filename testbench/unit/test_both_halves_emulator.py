"""T-B9-07 and T-A3-66: both halves in one emulator run (the review of rows ending on a part, 13 Dec). The emulator's
store is empty at a test's start, so the half without the set runs first; then tb's simulated set is written and the
other half runs. Elsewhere one half and the other a part, as before. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_proposed as P


def ctx_for(kind):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set", "power.cycle"]})


class B9_07(unittest.TestCase):
    def go(self, kind, first, cal=0):
        ctx = ctx_for(kind)
        seq = [first, "with"]
        calls = []
        with mock.patch.object(P, "b9_07_half", lambda c: seq.pop(0)), mock.patch.object(P, "sensors", lambda c, **k: None), \
                mock.patch("testbench.t_emu_a3.emu_calibrate", lambda c: calls.append("cal") or cal):
            P.t_b9_07(ctx)
        return ctx, calls

    def test_emulator_without_then_with_no_part(self):
        ctx, calls = self.go("emulator", "without")
        self.assertEqual((ctx.parts, calls), ([], ["cal"]))

    def test_emulator_set_refused_the_with_half_a_part(self):
        ctx, _ = self.go("emulator", "without", cal=57)
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("with P-SEN-6", ctx.parts[0])

    def test_a_set_already_stored_one_half(self):
        ctx, calls = self.go("emulator", "with")
        self.assertEqual(calls, [])
        self.assertIn("without P-SEN-6", ctx.parts[0])

    def test_the_model_one_half_as_before(self):
        ctx, calls = self.go("refmodel", "without")
        self.assertEqual(calls, [])
        self.assertIn("with P-SEN-6", ctx.parts[0])


class A3_66(unittest.TestCase):
    def go(self, kind, bit4, unlocks=True):
        ctx = ctx_for(kind)
        halves, leaves = [], []
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(P, "Host", lambda net: h), mock.patch.object(P, "fresh", lambda c: None), \
                mock.patch.object(P, "leave", lambda c: leaves.append(1)), \
                mock.patch("testbench.t_mgmt.tx_bit4", lambda hh: bit4), \
                mock.patch.object(P, "a3_66_half", lambda c, b: halves.append(b) or (1 if b == 1 else 0)), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c, hh: unlocks):
            P.t_a3_66(ctx)
        return ctx, halves, leaves

    def test_emu_keys_both_halves_no_part(self):
        ctx, halves, leaves = self.go("emulator", 0)
        self.assertEqual((halves, ctx.parts), ([0, 1], []))
        self.assertEqual(len(leaves), 2)  # between the halves and at the end

    def test_emulator_that_stays_locked_one_half(self):
        ctx, halves, _ = self.go("emulator", 0, unlocks=False)
        self.assertEqual(halves, [0])
        self.assertIn("tx bit 4 = 1", ctx.parts[0])

    def test_the_model_one_half_as_before(self):
        ctx, halves, _ = self.go("refmodel", 1)
        self.assertEqual(halves, [1])
        self.assertIn("tx bit 4 = 0", ctx.parts[0])


if __name__ == "__main__":
    unittest.main()
