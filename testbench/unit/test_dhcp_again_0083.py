"""0083, T-A1-73: the first DHCPDISCOVER after the DHCPDECLINE no earlier than 10 s and no later than 12 s after it,
or within 2 s of the end of a later probe, with ciaddr 0.0.0.0, BROADCAST and the link-local source. Synthetic
dhcp.log, eth.log and sock.log. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_linklocal as L
from testbench.core import Ctx

LL = "169.254.40.50"


def msg(kind, t_s, src=LL, ciaddr="0.0.0.0", broadcast=True):
    return dict(type="DHCP" + kind, t_us=int(t_s * 1e6), src=f"{src}:68", ciaddr=ciaddr, broadcast=broadcast)


def judged(msgs, end_s=None, ll=LL):
    ctx = Ctx(dict(radio=dict(ip=LL), fixtures=[]))
    L.judge_dhcp_again(ctx, msgs, end_s, ll)
    return ctx


def fails(ctx):
    return [c["name"] for c in ctx.checks if not c["ok"]]


class Window(unittest.TestCase):
    def test_10_to_12_s_passes(self):
        for dt in (10.0, 11.2, 12.0):
            ctx = judged([msg("DECLINE", 5.0, src="10.0.0.9"), msg("DISCOVER", 5.0 + dt)])
            self.assertEqual(fails(ctx), [], dt)
            self.assertEqual(len(ctx.checks), 2)
            self.assertFalse(ctx.no_pass)

    def test_sooner_than_10_s_fails(self):
        ctx = judged([msg("DECLINE", 5.0), msg("DISCOVER", 14.9)])
        self.assertEqual(len(fails(ctx)), 1)
        self.assertIn("no earlier than 10 s", fails(ctx)[0])

    def test_later_than_12_s_fails_unless_the_probe_ended_later(self):
        self.assertEqual(len(fails(judged([msg("DECLINE", 5.0), msg("DISCOVER", 17.5)], end_s=13.0))), 1)
        self.assertEqual(fails(judged([msg("DECLINE", 5.0), msg("DISCOVER", 17.5)], end_s=16.0)), [])
        self.assertEqual(len(fails(judged([msg("DECLINE", 5.0), msg("DISCOVER", 18.1)], end_s=16.0))), 1)

    def test_late_with_the_probe_end_unknown_is_not_judged(self):
        ctx = judged([msg("DECLINE", 5.0), msg("DISCOVER", 17.5)])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("not judged" in p for p in ctx.parts))
        self.assertEqual(fails(ctx), [])

    def test_none_fails_and_no_decline_judges_nothing(self):
        self.assertEqual(len(fails(judged([msg("DECLINE", 5.0), msg("OFFER", 6.0)]))), 1)
        ctx = judged([msg("DISCOVER", 1.0)])
        self.assertEqual((ctx.checks, ctx.parts), ([], []))

    def test_no_time_in_dhcp_log_is_a_part(self):
        d = msg("DECLINE", 5.0)
        del d["t_us"]
        ctx = judged([d, msg("DISCOVER", 16.0)])
        self.assertTrue(ctx.no_pass)
        self.assertEqual(fails(ctx), [])


class Fields(unittest.TestCase):
    def test_source_ciaddr_flag(self):
        for bad in (dict(src="10.0.0.9"), dict(ciaddr="10.0.0.9"), dict(broadcast=False)):
            ctx = judged([msg("DECLINE", 5.0), msg("DISCOVER", 16.0, **bad)])
            self.assertEqual(len(fails(ctx)), 1, bad)
            self.assertIn("IP source", fails(ctx)[0])

    def test_link_local_unknown(self):
        ctx = judged([msg("DECLINE", 5.0), msg("DISCOVER", 16.0, src="0.0.0.0")], ll=None)
        self.assertEqual(fails(ctx), [])
        self.assertTrue(ctx.no_pass)


class ProbeEnd(unittest.TestCase):
    def test_announcement_then_sock_log(self):
        frames = [(7.0, 1, L.ZERO, LL), (8.5, 1, L.ZERO, LL), (10.0, 1, L.ZERO, LL), (12.0, 1, LL, LL), (14.0, 1, LL, LL)]
        self.assertEqual(L.probe_end(frames, None, LL), 12.0)
        sock = [dict(t_us=6_000_000, action="CLOSE", port=1024), dict(t_us=12_100_000, action="OPEN", port=1024)]
        self.assertEqual(L.probe_end(None, sock, LL), 12.1)
        self.assertIsNone(L.probe_end(None, None, LL))


if __name__ == "__main__":
    unittest.main()
