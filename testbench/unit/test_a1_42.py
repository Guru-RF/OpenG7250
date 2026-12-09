"""T-A1-42's outside phase: the requests from the outside host counted in net.log before the reply cap is judged
(count of 3f4508ed: 0 replies from 20 outside sources, the host saw 0). No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import t_mgmt as M

E = lambda d, port, peer, t: {"dir": d, "radio_port": port, "peer": peer, "t_us": t}


class Arrivals(unittest.TestCase):
    def test_counts_only_the_outside_ip_on_7251_from_since(self):
        ent = [E("to_radio", 7251, "10.9.0.5:40001", 100), E("to_radio", 7251, "10.9.0.5:40002", 200),
               E("to_radio", 7251, "10.9.0.50:40001", 200), E("to_radio", 1024, "10.9.0.5:40001", 200),
               E("from_radio", 7251, "10.9.0.5:40001", 200), E("to_radio", 7251, "192.168.1.9:40001", 200)]
        self.assertEqual(M.arrivals(ent, "10.9.0.5", 150), 1)
        self.assertEqual(M.arrivals(ent, "10.9.0.5", 0), 2)

    def test_none_reached(self):
        self.assertEqual(M.arrivals([E("to_radio", 7251, "192.168.1.9:40001", 200)], "10.9.0.5", 0), 0)


class Phases(unittest.TestCase):
    """Count of c6aaa53c: the radio link-local the whole test, so by 0111 item 3 every source is inside and the 10 per
    second outside cap does not apply. Link-local: the outside sources judged against the 50 per second total, then
    the 10 per second cap on a static address (base), DHCP mode put back (dhcp_back) whatever happens."""

    def go(self, ip="169.254.109.173", fixtures=("net.outside", "power.cycle", "net.endpoint"), base_ok=True):
        from unittest import mock
        from testbench import core, t_linklocal, t_setip, t_stored, t_a2
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": ip}, "fixtures": list(fixtures),
                        "hosts": [{"ip": "10.0.0.2", "in_subnet": True}, {"ip": "10.9.0.5", "in_subnet": False}]})
        caps, calls, drops = [], [], iter(range(0, 1000, 7))

        def peak(ctx, label, logged, t, cap, n):
            caps.append(cap)
            ctx.check(label, True, "")
        with mock.patch.object(M, "open_sources", lambda ctx, idx, most: [mock.Mock() for _ in range(most)]), \
                mock.patch.object(M, "flood", lambda socks, cmd: 0), \
                mock.patch.object(M, "flood_per", lambda socks, cmd: [0] * len(socks)), mock.patch.object(M, "reply_peak", peak), \
                mock.patch.object(M, "cap_drops", lambda ctx: next(drops)), mock.patch.object(M, "radio_pause", lambda s: None), \
                mock.patch.object(M, "secret_of", lambda ctx: b"s"), mock.patch.object(t_a2, "netlog_start", lambda ctx: False), \
                mock.patch.object(t_setip, "base", lambda ctx, s: calls.append("base") or base_ok), \
                mock.patch.object(t_stored, "dhcp_back", lambda ctx, s: calls.append("dhcp_back")):
            M.t_a1_42(ctx)
        return ctx, caps, calls

    def test_link_local_total_then_static_outside_cap(self):
        ctx, caps, calls = self.go()
        self.assertEqual(caps, [50, 100, 50, 10])
        self.assertEqual(calls, ["base", "dhcp_back"])
        self.assertNotIn(False, [c["ok"] for c in ctx.checks])
        self.assertTrue(any("0111 item 3" in c["name"] for c in ctx.checks))

    def test_static_radio_judges_the_outside_cap_at_once(self):
        ctx, caps, calls = self.go(ip="192.168.73.60")
        self.assertEqual((caps, calls), ([50, 100, 10], []))

    def test_link_local_without_power_cycle_is_a_part(self):
        ctx, caps, calls = self.go(fixtures=("net.outside",))
        self.assertEqual((caps, calls), ([50, 100, 50], []))
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("static address needs" in p for p in ctx.parts))

    def test_dhcp_put_back_when_the_static_address_fails(self):
        ctx, caps, calls = self.go(base_ok=False)
        self.assertEqual((caps, calls), ([50, 100, 50], ["base", "dhcp_back"]))

    def test_no_net_outside(self):
        ctx, caps, calls = self.go(fixtures=())
        self.assertEqual((caps, calls), ([50, 100], []))
        self.assertTrue(any("needs net.outside" in p for p in ctx.parts))


if __name__ == "__main__":
    unittest.main()
