"""T-B5-23's catalogue timeout covers its DHCP case's bench bounds in radio time, and its budget guard turns a run-out
into a part, not an error (openg7250, 26 Dec: the 660a2a4e count's quiet part cut it at the default 30 s, 37.3 s
emulated; emu: 13 time.wait calls, 46.4 s in all, and a power cycle). No network. MIT, Copyright (c) 2026 Joeri Van
Dooren (Guru-RF) and ON8ST."""
import json
import os
import unittest

from testbench import t_p2
from testbench.core import Ctx

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def bound_s() -> float:
    reach = 60  # t_dhcp_keyed.leased: the power cycle's wait_reachable bound
    per_case = 2 + t_p2.RENEW_TRIES * (t_p2.RENEW_LEASE_S / 2 + 0.2)  # bursts, then a renewal per try at T1
    return reach + 2 * per_case


class Timeout(unittest.TestCase):
    def catalogue_timeout(self):
        with open(os.path.join(HERE, "catalogue", "catalogue.json")) as f:
            cat = json.load(f)
        return next(x for x in cat["tests"] if x["id"] == "T-B5-23").get("timeout_s", 30)

    def test_catalogue_covers_the_bound_with_margin(self):
        self.assertGreaterEqual(self.catalogue_timeout(), 1.25 * bound_s())

    def test_guard_budget_is_the_catalogue_timeout(self):
        self.assertEqual(t_p2.B5_23_BUDGET_S, self.catalogue_timeout())

    def test_emu_s_waits_fit(self):  # 46.4 s of time.wait and a power cycle of about 13 s
        self.assertTrue(t_p2.b5_23_fits(46.4 + 13, 0))


class Clock:
    def __init__(self, t):
        self.t = t

    def now(self):
        return self.t


class Guard(unittest.TestCase):
    def test_pure(self):
        b, m = t_p2.B5_23_BUDGET_S, t_p2.B5_23_MARGIN_S
        self.assertTrue(t_p2.b5_23_fits(b - m - 10, 10))
        self.assertFalse(t_p2.b5_23_fits(b - m - 10, 10.1))

    def test_run_out_is_a_part_with_no_pass(self):
        ctx, clock = Ctx({"fixtures": []}), Clock(0.0)
        fits = t_p2.b5_23_guard(ctx, clock, 0.0)
        self.assertTrue(fits("case (a)", 12))
        self.assertEqual((ctx.parts, ctx.no_pass), ([], False))
        clock.t = t_p2.B5_23_BUDGET_S - 8
        self.assertFalse(fits("case (b)", 12))
        self.assertTrue(ctx.no_pass)
        self.assertIn("case (b): not run, the row's budget of 300 s of radio time", ctx.parts[0])
        self.assertIn("no verdict on the image", ctx.parts[0])

    def test_renewal_burst_stops_at_the_guard(self):
        ctx = Ctx({"fixtures": []})
        calls = []

        def fixture(op, /, _timeout=30.0, **a):
            calls.append(op)
            if op == "hw.observe":
                return {"t_us": 1_000_000}
            return {}
        ctx.fixture = fixture
        saved = (t_p2.radio_requests, t_p2.next_renewal_us)
        import testbench.t_mgmt as tm
        saved_dm = tm.dhcp_messages
        try:
            tm.dhcp_messages = lambda c: []
            t_p2.radio_requests = lambda m: []
            t_p2.next_renewal_us = lambda q, now: 9_000_000
            asked = []
            t_p2.renewal_burst(ctx, 5000, lambda: 0, "(a)", 1000, t_p2.RENEW_A,
                               fits=lambda what, cost: asked.append((what, cost)) and False)
        finally:
            t_p2.radio_requests, t_p2.next_renewal_us = saved
            tm.dhcp_messages = saved_dm
        self.assertEqual(len(asked), 1)
        self.assertIn("burst 1", asked[0][0])
        self.assertAlmostEqual(asked[0][1], (8_000_000 + 1_000 + 19_000) / 1e6 + 1.0, places=3)
        self.assertNotIn("net.inject", calls)
        self.assertEqual(calls[-1], "sock.log")  # stopped in the finally


if __name__ == "__main__":
    unittest.main()
