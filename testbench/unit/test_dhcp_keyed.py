"""T-A1-35 (A1.11a): the drop order judged from the owner's pushes, the cases, and the skip without the emulator's DHCP
server (the reference model has none). No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import core, t_dhcp_keyed as D
from testbench.p2 import TX_ARM_STATE, TX_STATE

ARMED_KEYED = [(TX_STATE, 1), (TX_ARM_STATE, 1)]


class Drop(unittest.TestCase):
    def test_unkey_then_drop_session_changed(self):
        ok, reason, _ = D.judge_drop(ARMED_KEYED + [(TX_STATE, 0), (TX_ARM_STATE, 9 << 16)])
        self.assertEqual((ok, reason), (True, 9))

    def test_drop_before_unkey_fails(self):
        self.assertFalse(D.judge_drop([(TX_ARM_STATE, 9 << 16), (TX_STATE, 0)])[0])

    def test_no_drop(self):
        self.assertEqual(D.judge_drop(ARMED_KEYED)[:2], (False, None))

    def test_cases(self):
        self.assertEqual([t for _, _, t in D.CASES], ["moves", "stops", "stops", "stops", "kept"])
        self.assertGreater(D.EVENT_S, D.LEASE_S)  # the lease's end shows within the watch


class Skips(unittest.TestCase):
    def test_no_dhcp_server(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["power.cycle", "net.endpoint"]})
        with self.assertRaises(core.Skip) as e:
            D.t_a1_35(ctx)
        self.assertIn("dhcp.server", str(e.exception))

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        self.assertTrue(core.REGISTRY["T-A1-35"].whole)


if __name__ == "__main__":
    unittest.main()
