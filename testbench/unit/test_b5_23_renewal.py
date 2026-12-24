"""T-B5-23's DHCP case (fw-m4; openg7250, 21 Dec): a lease of 20 s, then in each case 20 High Priority packets placed
1 ms after the image's next renewal R (its last DHCPREQUEST plus T1), judged where at least one arrives from the
radio's DHCPREQUEST until sock.log shows the socket back on 7251 (spec, 21 Dec), else a part naming both times; the
fixtures missing, a part. Fake fixtures on
a fake radio clock. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_dhcp_keyed, t_p2 as P

S = 1_000_000


def req(t_us, approx=False):
    return {"type": "DHCPREQUEST", "t_us": t_us, **({"t_us_approx": True} if approx else {})}


class Helpers(unittest.TestCase):
    def test_radio_requests_exact_only(self):
        msgs = [req(5 * S), {"type": "ACK", "t_us": 5 * S + 10}, req(15 * S, approx=True), {"type": "DISCOVER", "t_us": 1}]
        self.assertEqual(P.radio_requests(msgs), [5 * S])

    def test_next_renewal_from_the_last_request(self):
        self.assertEqual(P.next_renewal_us([2 * S, 5 * S], 6 * S), 15 * S)

    def test_r_from_the_earliest_phase(self):
        """emu's b523: REQUESTs 0.611186, 10.617423, 20.635056 s: R stays on 0.611186 s plus T1 steps."""
        reqs = [611_186, 10_617_423, 20_635_056]
        self.assertEqual(P.next_renewal_us(reqs, 21 * S), 30_611_186)

    def test_a_request_off_the_series_is_not_a_phase(self):
        self.assertEqual(P.next_renewal_us([2 * S, 5 * S], 6 * S), 15 * S)

    def test_a_renewal_too_near_is_passed_over(self):
        self.assertEqual(P.next_renewal_us([5 * S], 14_500_000), 25 * S)
        self.assertEqual(P.next_renewal_us([5 * S], 40 * S), 45 * S)

    def test_no_request_no_renewal(self):
        self.assertIsNone(P.next_renewal_us([], 1))

    def test_cover_inside_a_borrow_with_its_request(self):
        ok, d = P.renewal_cover([(15 * S, 15 * S + 800_000)], [15_100_000, 15_119_000], [5 * S, 15 * S + 50])
        self.assertTrue(ok)
        self.assertIn("with the renewal DHCPREQUEST at 15.000050 s", d)

    def test_cover_not_inside(self):
        ok, d = P.renewal_cover([(15 * S, 15_100_500)], [15_100_000, 15_119_000], [15 * S + 50], P.RENEW_BURST_IN_BORROW)
        self.assertFalse(ok)
        self.assertIn("burst placed 15.100000 to 15.119000 s", d)
        self.assertIn("borrows 15.000000 to 15.100500 s", d)

    def test_both_cases_take_spec_s_rule_from_r_plus_1_ms(self):
        self.assertEqual(P.RENEW_A, (P.RENEW_PACKET_HELD, 1_000))
        self.assertEqual(P.RENEW_B, (P.RENEW_PACKET_HELD, 1_000))

    def test_window_starts_at_the_request(self):
        """A packet in the borrow before the DHCPREQUEST does not count under spec's rule."""
        self.assertFalse(P.renewal_cover([(100, 200)], [120], [150])[0])
        self.assertTrue(P.renewal_cover([(100, 200)], [160], [150])[0])
        self.assertTrue(P.renewal_cover([(100, 200)], [120], [150], P.RENEW_PACKET_IN_BORROW)[0])

    def test_emu_b523_a_from_r_plus_1_ms(self):
        """emu's b523 (a): REQUESTs 0.611186 and 10.617423 s, borrow 10.617256 to 10.635736 s; R = 10.611186 s."""
        reqs = [611_186, 10_617_423]
        placed = [10_611_186 + 1_000 + k * 1_000 for k in range(20)]
        ok, d = P.renewal_cover([(10_617_256, 10_635_736)], placed, reqs)
        self.assertTrue(ok, d)
        self.assertIn("14 of 20 packets from 10.617423 s to its end", d)

    def test_emu_b523_b_from_r_plus_1_ms_misses_its_2_ms_window(self):
        """(b): REQUEST 20.635056 s, socket back at 20.636972 s, R = 20.617423 s: 10 ms apart from R + 1 ms the packets
        fall at 20.628423 and 20.638423 s, either side of the 1.9 ms window: a part."""
        reqs = [611_186, 10_617_423, 20_635_056]
        placed = [20_617_423 + 1_000 + k * 10_000 for k in range(20)]
        ok, d = P.renewal_cover([(20_634_889, 20_636_972)], placed, reqs)
        self.assertFalse(ok)
        self.assertIn("no borrow meets the rule", d)

    def test_a_borrow_without_a_request_before_the_renewal_s_own(self):
        """gate 217: a covering borrow with no REQUEST is passed over for the renewal's own."""
        ok, d = P.renewal_cover([(100, 200), (300, 400)], [150, 350], [320])
        self.assertTrue(ok, d)
        self.assertIn("DHCPREQUEST at 0.000320 s", d)

    def test_cover_a_borrow_without_a_request(self):
        ok, d = P.renewal_cover([(15 * S, 16 * S)], [15_100_000], [5 * S])
        self.assertFalse(ok)
        self.assertIn("no DHCPREQUEST in it", d)


ALL = list(P.RENEW_FIXTURES)


class Radio:
    """The fixtures renewal_burst calls: a radio clock that time.wait moves, a borrow from each renewal (R to
    R + borrow_us), hp_rx counting the injected packets the radio took."""

    def __init__(self, now=6 * S, reqs=(5 * S,), borrow_us=900_000, lose=0, renews=True, delay_us=0):
        self.now, self.reqs, self.borrow_us, self.lose, self.renews = now, list(reqs), borrow_us, lose, renews
        self.delay_us = delay_us  # the borrow's start after R (emu's b523 (b): 17.6 ms to the REQUEST)
        self.injects = []
        self.hp, self.calls, self.sock = 0, [], []
        self.r_next = self.reqs[-1] + 10 * S if self.reqs else 1 << 62

    def fixture(self, name, **kw):
        self.calls.append((name, kw.get("action")))
        if name == "hw.observe":
            return {"t_us": self.now}
        if name == "dhcp.log":
            return {"messages": [req(t) for t in self.reqs]}
        if name == "sock.log":
            if kw.get("action") == "read":
                return {"entries": self.sock, "count": len(self.sock)}
            return {"t_us": self.now}
        if name == "net.inject":
            placed = [self.now + o for o in kw["at_us"]]
            self.injects.append(placed)
            self.hp += len(placed) - self.lose
            return {"t_us": placed}
        if name == "time.wait":
            end = self.now + kw["us"]
            r = self.r_next
            while r <= end:  # each renewal on the way: its REQUEST and its borrow (R from the last R, not the REQUEST)
                b = r + self.delay_us
                if self.renews:
                    self.reqs.append(b + 50)
                self.sock += [{"t_us": b, "action": "CLOSE", "socket": 7, "port": 7251},
                              {"t_us": b + 40, "action": "OPEN", "socket": 7, "port": 68},
                              {"t_us": b + self.borrow_us, "action": "OPEN", "socket": 7, "port": 7251}]
                r += 10 * S
            self.r_next = r
            self.now = end
            return {"t_us": end}
        return {}


def ctx_for(radio, fixtures=ALL):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
    ctx.fixture = radio.fixture
    return ctx


class Burst(unittest.TestCase):
    def run_burst(self, radio, spacing_us=1000):
        ctx = ctx_for(radio)
        P.renewal_burst(ctx, 4321, lambda: radio.hp, "(a)", spacing_us)
        return ctx

    def test_covered_and_all_taken_passes(self):
        radio = Radio()
        ctx = self.run_burst(radio)
        self.assertEqual([(c["name"].split(": ")[-1], c["ok"]) for c in ctx.checks], [("hp_rx +20", True)])
        self.assertIn("during a DHCP renewal's borrow", ctx.checks[0]["name"])
        self.assertTrue(any("with the renewal DHCPREQUEST at 15.000050 s" in n for n in ctx.notes), ctx.notes)
        self.assertEqual(radio.calls[-1], ("sock.log", "stop"))
        self.assertEqual(ctx.parts, [])

    def test_placed_1_ms_after_the_renewal(self):
        # the burst at R + 1 ms: 15.001 s to 15.191 s, from the DHCPREQUEST (15.00005 s) to the borrow's end 15.9 s
        ctx = self.run_burst(Radio(), 10_000)
        self.assertTrue(any("burst placed 15.001000 to 15.191000 s" in n for n in ctx.notes), ctx.notes)

    def test_rule_b_is_passed_through(self):
        ctx = ctx_for(Radio(borrow_us=900))
        with mock.patch.object(P, "renewal_cover", wraps=P.renewal_cover) as rc:
            P.renewal_burst(ctx, 4321, lambda: 0, "(b)", 10_000, P.RENEW_B)
        self.assertEqual(rc.call_args.args[3], P.RENEW_PACKET_HELD)

    def test_emu_b_timing_hits_on_the_sixth_burst(self):
        """emu's b523 (b): the REQUEST 17.65 ms after R, the socket back 1.9 ms later; 10 ms apart, the first packet at
        R + 1, 2.5, 4, 5.5, 7 ms misses, at R + 8.5 ms the second packet (R + 18.5 ms) is inside."""
        radio = Radio(borrow_us=1_950, delay_us=17_600)
        ctx = self.run_burst(radio, 10_000)
        self.assertEqual(len(radio.injects), 6)
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 6)
        self.assertEqual(ctx.parts, [])
        n = [n for n in ctx.notes if "burst 6 (R + 8.5 ms)" in n]
        self.assertTrue(n, ctx.notes)
        self.assertIn("1 of 20 packets", n[0])
        self.assertIn("earlier bursts missed: burst 1 (R + 1 ms)", n[0])

    def test_first_burst_covered_no_retry(self):
        radio = Radio()
        self.run_burst(radio)
        self.assertEqual(len(radio.injects), 1)

    def test_a_lost_packet_fails(self):
        ctx = self.run_burst(Radio(lose=1))
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_a_borrow_too_short_is_a_part_naming_both_times(self):
        radio = Radio(borrow_us=900)  # the socket back at R + 0.9 ms, before the first packet of every burst
        ctx = self.run_burst(radio)
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * P.RENEW_TRIES)  # hp_rx +20 for each burst
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn(f"did not cover any of {P.RENEW_TRIES} bursts", ctx.parts[0])
        self.assertIn("burst 1 (R + 1 ms): burst placed 15.001000", ctx.parts[0])
        self.assertIn("borrows 15.000000 to 15.000900 s", ctx.parts[0])
        self.assertIn("burst 7 (R + 10 ms): burst placed 75.010000", ctx.parts[0])
        self.assertEqual(ctx.parts[0].count("15.000900"), 1)  # each burst names only its own renewal
        self.assertEqual(radio.calls[-1], ("sock.log", "stop"))

    def test_no_request_in_the_borrow_is_a_part(self):
        ctx = self.run_burst(Radio(renews=False))
        self.assertEqual(len(ctx.checks), P.RENEW_TRIES)
        self.assertIn("no DHCPREQUEST in it", ctx.parts[-1])

    def test_no_request_at_all_is_a_part(self):
        ctx = self.run_burst(Radio(reqs=()))
        self.assertIn("no DHCPREQUEST from the radio", ctx.parts[0])
        self.assertEqual(ctx.checks, [])


class Lease(unittest.TestCase):
    def test_missing_fixtures_a_part(self):
        ctx = ctx_for(Radio(), fixtures=["net.inject"])
        self.assertFalse(P.renewal_lease(ctx))
        self.assertIn("needs dhcp.server", ctx.parts[0])

    def test_lease_with_20_s(self):
        seen = []

        def leased(ctx):
            seen.append(t_dhcp_keyed.LEASE_S)
            return "192.168.73.10"
        ctx = ctx_for(Radio())
        before = t_dhcp_keyed.LEASE_S
        with mock.patch.object(t_dhcp_keyed, "leased", leased):
            self.assertTrue(P.renewal_lease(ctx))
        self.assertEqual((seen, t_dhcp_keyed.LEASE_S), ([20], before))
        self.assertTrue(any("leased 192.168.73.10 for 20 s" in n for n in ctx.notes))

    def test_no_lease_a_part(self):
        ctx = ctx_for(Radio())
        with mock.patch.object(t_dhcp_keyed, "leased", lambda ctx: None):
            self.assertFalse(P.renewal_lease(ctx))
        self.assertIn("no lease", ctx.parts[0])


if __name__ == "__main__":
    unittest.main()
