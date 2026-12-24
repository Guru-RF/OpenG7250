"""core.Ctx.need: a fixture listed by its group name or by its operation name (testlist-format
section 4). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench.core import Ctx, Skip


def ctx(fixtures):
    return Ctx(dict(radio=dict(ip="127.0.0.1"), fixtures=fixtures))


class NeedTest(unittest.TestCase):
    def test_group_listed_offers_its_operations(self):
        c = ctx(["dhcp.server", "net.endpoint"])
        for op in ("dhcp.start", "dhcp.stop", "dhcp.offer", "dhcp.nak", "dhcp.expire", "dhcp.log", "dhcp.server", "net.endpoint"):
            c.need(op)

    def test_operations_listed_offer_the_group(self):
        c = ctx(["dhcp.start", "dhcp.stop", "dhcp.log"])
        c.need("dhcp.server")
        c.need("dhcp.stop")

    def test_missing_skips(self):
        c = ctx(["hw.observe"])
        for op in ("dhcp.stop", "dhcp.server", "net.endpoint", "hw.trace"):
            with self.assertRaises(Skip):
                c.need(op)


class FixedPorts(unittest.TestCase):
    """v1.12: the need fixed_ports is met by the flag or by hosts[i].fixed_ports (endpoints of v1.4-v1.11)."""

    def ctx(self, fixtures, hosts):
        return Ctx({"fixtures": fixtures, "hosts": hosts, "radio": {"ip": "192.0.2.1"}})

    def test_the_flag(self):
        self.ctx(["fixed_ports"], [{"ip": "192.0.2.9"}]).need("fixed_ports")

    def test_an_older_endpoint_with_fixed_ports(self):
        self.ctx([], [{"ip": "192.0.2.9", "fixed_ports": [1024, 7250]}]).need("fixed_ports")

    def test_neither_skips(self):
        with self.assertRaises(Skip) as e:
            self.ctx([], [{"ip": "192.0.2.9", "ports": [20000, 20099]}]).need("fixed_ports")
        self.assertEqual(str(e.exception), "fixture:fixed_ports")


if __name__ == "__main__":
    unittest.main()
