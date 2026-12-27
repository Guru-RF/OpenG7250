"""T-A1-26's tracked-sources round (0cec9687: two sources got 3 of 4; fw-m4 and gate: a round can meet a DHCP lease
renewal's 2 s borrow of port 7251, A1.11, 0041): placed after a reply (port_open), run once more if a source came
short, judged on the rounds the host sent. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_mgmt as T


class Rounds(unittest.TestCase):
    def go(self, rounds):
        """rounds: per call of flood_per, (requests sent a source, replies per source)."""
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        it = iter(rounds)
        calls = []

        def flood(socks, cmd, secs, every, sends=None):
            k, per = next(it)
            calls.append(k)
            if sends is not None:
                sends.append(k)
            return list(per)
        m = mock.MagicMock()
        m.__enter__.return_value = mock.MagicMock()
        with mock.patch.object(T, "open_sources", lambda c, i, n: [mock.MagicMock() for _ in range(n)]), \
                mock.patch.object(T, "port_open", lambda c: True), mock.patch.object(T, "flood_per", flood), \
                mock.patch.object(T, "drain_per", lambda c, s, counts, want: 0), \
                mock.patch.object(T, "radio_pause", lambda s: None), mock.patch.object(T, "m", lambda c: m), \
                mock.patch("testbench.mgmt.stats", lambda c: {"mg_rate_drop": 0}):
            T.tracked_sources(ctx)
        return ctx, calls

    def test_a_short_round_run_once_more_and_the_second_judged(self):
        short = [5] * 14 + [4, 4]
        ctx, calls = self.go([(5, short), (5, [5] * 16)])
        self.assertEqual(len(calls), 2)
        self.assertTrue(ctx.checks[0]["ok"], ctx.checks)
        self.assertTrue(any("round 1" in n for n in ctx.notes))

    def test_short_twice_fails(self):
        short = [5] * 14 + [4, 4]
        ctx, _ = self.go([(5, short), (5, short)])
        self.assertFalse(ctx.checks[0]["ok"])

    def test_judged_on_the_rounds_sent(self):  # a loaded host sent 4 rounds: 4 replies each is every request answered
        ctx, calls = self.go([(4, [4] * 16)])
        self.assertEqual(len(calls), 1)
        self.assertTrue(ctx.checks[0]["ok"] and "4 per second" in ctx.checks[0]["name"], ctx.checks)


if __name__ == "__main__":
    unittest.main()
