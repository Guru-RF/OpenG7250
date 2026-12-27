"""T-A1-26's tracked-sources round (0cec9687: two sources got 3 of 4; fw-m4 and gate: a round can meet a DHCP lease
renewal's 2 s borrow of port 7251, A1.11, 0041): placed after a reply (port_open), run once more if a source came
short, judged on the rounds the host sent. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_mgmt as T


class Rounds(unittest.TestCase):
    def go(self, rounds, sock=None):
        """rounds: per call of flood_per, (requests sent a source, replies per source); sock: sock.log's entries (None:
        not offered)."""
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": [] if sock is None else ["sock.log"]})
        ctx.fixture = lambda name, **kw: {}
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
                mock.patch("testbench.mgmt.stats", lambda c: {"mg_rate_drop": 0}), \
                mock.patch.object(T, "sock_log_read", lambda c, judge=True: list(sock or [])), \
                mock.patch.object(T, "round_clock_us", lambda c: None):
            T.tracked_sources(ctx)
        return ctx, calls

    BORROW = [dict(t_us=100, action="CLOSE", socket=7), dict(t_us=110, action="OPEN", socket=7, port=68),
              dict(t_us=1_790_000, action="OPEN", socket=7, port=7251)]

    def test_a_short_round_with_a_borrow_on_record_run_once_more(self):  # gate 475 F1
        short = [5] * 14 + [4, 4]
        ctx, calls = self.go([(5, short), (5, [5] * 16)], sock=self.BORROW)
        self.assertEqual(len(calls), 2)
        self.assertTrue(ctx.checks[0]["ok"], ctx.checks)
        d = ctx.checks[0]["detail"]
        self.assertIn("round 2", d)
        self.assertIn("port 68 from 110 to 1790000", d)
        self.assertIn("short [(14, 4), (15, 4)]", d, "round 1's figures kept")

    def test_a_short_round_without_a_borrow_fails(self):  # gate 475 F1: a dropped reply is not excused
        short = [5] * 14 + [4, 4]
        ctx, calls = self.go([(5, short), (5, [5] * 16)], sock=[])
        self.assertEqual(len(calls), 1)
        self.assertFalse(ctx.checks[0]["ok"])
        self.assertIn("round 1", ctx.checks[0]["detail"])

    def test_no_record_the_first_round_judged(self):  # the model: no sock.log
        short = [5] * 14 + [4, 4]
        ctx, calls = self.go([(5, short), (5, [5] * 16)])
        self.assertEqual(len(calls), 1)
        self.assertFalse(ctx.checks[0]["ok"])
        self.assertIn("no sock.log", ctx.checks[0]["detail"])

    def test_short_twice_with_a_borrow_fails(self):
        short = [5] * 14 + [4, 4]
        ctx, _ = self.go([(5, short), (5, short)], sock=self.BORROW)
        self.assertFalse(ctx.checks[0]["ok"])

    def test_sock_log_read_after_every_round(self):  # emu: start before the flood, read after, even a full round
        ctx, calls = self.go([(5, [5] * 16)], sock=[])
        self.assertTrue(ctx.checks[0]["ok"])
        self.assertTrue(any("round 1: sock.log shows 0 borrow" in n for n in ctx.notes), ctx.notes)

    def test_borrows_in(self):
        self.assertEqual(T.borrows_in(self.BORROW, 0, 2_000_000), [(110, 1_790_000)])
        self.assertEqual(T.borrows_in(self.BORROW, 1_800_000, 2_000_000), [])
        self.assertEqual(T.borrows_in(self.BORROW[:2], 50, 200), [(110, None)])

    def test_judged_on_the_rounds_sent(self):  # a loaded host sent 4 rounds: 4 replies each is every request answered
        ctx, calls = self.go([(4, [4] * 16)])
        self.assertEqual(len(calls), 1)
        self.assertTrue(ctx.checks[0]["ok"] and "4 per second" in ctx.checks[0]["name"], ctx.checks)


if __name__ == "__main__":
    unittest.main()
