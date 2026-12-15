"""The 0142 rows (T-B5-25, T-B10-55, -56, -57): the skip finder, the counter deltas, the path report and the skips
for images that cannot run them, against fakes. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_0142 as Z


def ctx(fixtures=(), kind="emulator"):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})


class Helpers(unittest.TestCase):
    def test_skips(self):
        self.assertEqual(Z.skips([1, 2, 3, 4]), [])
        self.assertEqual(Z.skips([1, 2, 1709, 1710]), [(2, 1707)])
        self.assertEqual(Z.skips([0xFFFFFFFF, 0, 1]), [], "across the wrap")

    def test_period(self):
        self.assertAlmostEqual(Z.period_s(192) * 1e3, 1.2396, places=3)
        self.assertAlmostEqual(Z.period_s(48) * 1e3, 4.9583, places=3)

    def test_delta_and_flat(self):
        self.assertEqual(Z.delta({"a": 1}, {"a": 4}, "a"), 3)
        self.assertIsNone(Z.delta(None, {"a": 4}, "a"))
        self.assertIsNone(Z.delta({}, {"a": 4}, "a"))
        c = ctx()
        Z.flat(c, "x", {"rx_lost": 2, "rx_late": 0}, {"rx_lost": 2, "rx_late": 0}, "rx_lost", "rx_late")
        Z.flat(c, "y", {"gap_1029": 2}, {"gap_1029": 3}, "gap_1029")
        Z.flat(c, "z", None, {"gap_1029": 3}, "gap_1029")
        self.assertEqual([k["ok"] for k in c.checks], [True, False, False])
        self.assertIn("not read", c.checks[2]["detail"])

    def test_the_path_of_item_3(self):
        c = ctx()
        Z.unkeyed_info(c, {"duc_not_tx": 0}, {"duc_not_tx": 7990}, 8000, "[t]")
        Z.unkeyed_info(c, {"duc_not_tx": 0}, {"duc_not_tx": 120}, 8000, "[t]")
        paths = [k["detail"] for k in c.checks if "path" in k["name"]]
        self.assertIn("read and discarded", paths[0])
        self.assertIn("left unread", paths[1])


class Waiting(unittest.TestCase):
    """The keyed DDC0 rows wait for the combined emulator build: skipped, not failed."""

    def test_t_b10_55_skips_without_ddc0(self):
        with mock.patch.object(Z, "keyed_record", lambda c: (0, 0)):
            with self.assertRaises(core.Skip) as e:
                Z.t_b10_55(ctx())
        self.assertIn("emulator keying and DDC0 build", str(e.exception))

    def test_t_b10_55_needs_the_rate_above_the_field(self):
        with mock.patch.object(Z, "keyed_record", lambda c: (1, 192)):
            with self.assertRaises(core.Skip):
                Z.t_b10_55(ctx())

    def test_t_b10_55_the_48_case_only_where_the_field_is_48(self):
        cases = []
        c = ctx()
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 0)), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused: cases.append((r, paused))):
            Z.t_b10_55(c)
        self.assertEqual(cases, [(192, True)])
        self.assertTrue(any("48 ksps" in p for p in c.parts))
        cases.clear()
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 48)), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused: cases.append((r, paused))):
            Z.t_b10_55(ctx())
        self.assertEqual(cases, [(192, True), (48, False)])

    def test_an_emulator_that_cannot_key_waits(self):
        c = ctx()
        h = mock.MagicMock()
        with mock.patch("testbench.t_m3_atu.Owner.setup", side_effect=core.Blocked("pending:P-RF-1")):
            with self.assertRaises(core.Skip) as e:
                Z.owner(c, h, 192, arm=True)
        self.assertIn("emulator keying and DDC0 build", str(e.exception))
        self.assertIn("pending:P-RF-1", str(e.exception))


if __name__ == "__main__":
    unittest.main()
