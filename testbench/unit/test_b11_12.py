"""T-B11-12's address handling (B11.15): judged on a static address, a link-local radio moved to the static start
first and put back into DHCP mode after; the link-local case always a named part. Fakes only, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_b5_more as M
from testbench.core import Ctx, Skip

FX = ["net.outside", "power.cycle", "net.endpoint"]


def ctx_at(ip, fixtures=FX):
    return Ctx(dict(radio=dict(ip=ip), fixtures=list(fixtures),
                    hosts=[dict(ip="192.168.73.20", in_subnet=True), dict(ip="10.99.0.20", in_subnet=False)]))


class T(unittest.TestCase):
    def run_it(self, ctx, base_ok=True):
        calls = []
        with mock.patch.object(M, "outside_case", lambda c: calls.append("judged")), \
                mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s"), \
                mock.patch("testbench.t_setip.base", lambda c, s: calls.append("static") or base_ok), \
                mock.patch("testbench.t_stored.dhcp_back", lambda c, s: calls.append("dhcp back")):
            M.t_b11_12(ctx)
        return calls

    def test_static_address_judged_as_it_is(self):
        ctx = ctx_at("192.168.73.60")
        self.assertEqual(self.run_it(ctx), ["judged"])
        self.assertEqual(ctx.parts, [M.LINK_LOCAL_OPEN])

    def test_link_local_moved_to_static_and_back(self):
        ctx = ctx_at("169.254.10.20")
        self.assertEqual(self.run_it(ctx), ["static", "judged", "dhcp back"])
        self.assertEqual(ctx.parts, [M.LINK_LOCAL_OPEN])

    def test_link_local_static_not_reached_not_judged_but_put_back(self):
        ctx = ctx_at("169.254.10.20")
        self.assertEqual(self.run_it(ctx, base_ok=False), ["static", "dhcp back"])

    def test_link_local_without_power_cycle_is_a_skip(self):
        with self.assertRaises(Skip):
            self.run_it(ctx_at("169.254.10.20", ["net.outside", "net.endpoint"]))


if __name__ == "__main__":
    unittest.main()
