"""T-A1-32's first half (A1.6 C-6, A3.2): a region change while a P2 session runs and TX is armed gets 57, the arm and
the region stay; the level-2 half a part (after G6). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, p2, t_atu, t_b10_more, t_dhcpmode, t_mgmt, t_store


class RegionWhileArmed(unittest.TestCase):
    def go(self, status, arm_word):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        host = mock.MagicMock()
        host.__enter__.return_value = host
        mg = mock.MagicMock()
        mg.__enter__.return_value = mg
        with mock.patch.object(p2, "Host", return_value=host), mock.patch.object(t_mgmt, "m", return_value=mg), \
                mock.patch.object(t_mgmt, "secret_of", return_value=b"s"), \
                mock.patch.object(t_b10_more, "armed_owner", return_value=mock.Mock(hp={})), \
                mock.patch.object(t_dhcpmode, "set_config", return_value=status), \
                mock.patch.object(t_atu, "read", return_value=arm_word), \
                mock.patch.object(t_store, "get_config", return_value={6: b"\x00"}):
            t_mgmt.t_a1_32(ctx)
        return ctx

    def test_57_and_still_armed(self):
        ctx = self.go(57, 0x0001)
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("after G6" in p for p in ctx.parts), ctx.parts)

    def test_accepted_fails(self):
        self.assertFalse(all(c["ok"] for c in self.go(0, 0x0001).checks))

    def test_disarmed_fails(self):
        self.assertFalse(all(c["ok"] for c in self.go(57, 0).checks))


if __name__ == "__main__":
    unittest.main()
