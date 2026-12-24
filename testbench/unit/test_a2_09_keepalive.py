"""T-A2-09 on emu's count (8fd028c8, bench 45951218: 'GET_STATS takeovers + 41: got 40'): between A's first turn and
B's first, the bench read the log and GET_STATS baselines with nothing sent from A, so on a slow emulator A's watchdog
could end its session and B's first turn was a start, not a takeover. Now the log baseline before A's turn and A kept
alive (KeptAlive) across GET_STATS. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import time
import unittest
from unittest import mock

from testbench import p2, t_a2


class Sends:
    def __init__(self):
        self.hp, self.hp_kw = [], {"duc0_hz": 14_050_000}

    def send(self, port, data):
        self.hp.append((port, time.monotonic()))


class KeptAliveCase(unittest.TestCase):
    def test_keepalives_every_100_ms_while_the_block_runs_none_after(self):
        h = Sends()
        with t_a2.KeptAlive(h, every=0.02) as k:
            time.sleep(0.11)
        n = len(h.hp)
        time.sleep(0.05)
        self.assertEqual(len(h.hp), n)
        self.assertGreaterEqual(n, 4)
        self.assertEqual(k.sent, n)
        self.assertTrue(all(p == p2.PORT_HP for p, _ in h.hp))

    def test_carries_the_hosts_high_priority_state(self):
        h, seen = Sends(), []
        with mock.patch.object(p2, "high_priority", lambda **kw: seen.append(kw) or b"x"):
            with t_a2.KeptAlive(h, every=0.01):
                time.sleep(0.03)
        self.assertTrue(seen)
        self.assertTrue(all(kw == {"run": True, "duc0_hz": 14_050_000} for kw in seen))

    def test_a_faster_radio_shortens_the_interval(self):
        with mock.patch.object(p2.Host, "time_scale", 10.0):
            self.assertAlmostEqual(t_a2.KeptAlive(Sends()).every, 0.01)
        with mock.patch.object(p2.Host, "time_scale", 0.5):
            self.assertAlmostEqual(t_a2.KeptAlive(Sends()).every, 0.1)


class Order(unittest.TestCase):
    """The log baseline before A's first turn; GET_STATS after it under KeptAlive."""

    def test_baselines_around_as_first_turn(self):
        import inspect
        src = inspect.getsource(t_a2.t_a2_09)
        i_seq, i_turn = src.index("n0 = last_seq(c)"), src.index("pp_turn(ctx, a)")
        i_alive, i_stats = src.index("with KeptAlive(a), Mgmt(ctx.net) as c:"), src.index('t0 = (stats(c) or {})')
        self.assertLess(i_seq, i_turn)
        self.assertLess(i_turn, i_alive)
        self.assertLess(i_alive, i_stats)
        self.assertNotIn("last_seq(c)", src[i_turn:i_stats])


class TakeoverLines(unittest.TestCase):
    """openg7250, 14 Dec (emu's ek32): the radio logged 7 takeover entries for the pair, about 1.07 s apart, and the
    row counted 0 (READ_LOG from the baseline sequence gave none). The run's uptime window counts them as well."""

    E = "p2: takeover: session of 169.254.0.20:20500 taken over by 169.254.0.20:20501 (3 more takeovers of this pair " \
        "since the last entry)"

    def test_the_uptime_window_finds_what_the_baseline_read_missed(self):
        from testbench.t_a2 import takeover_lines
        whole = [(5, 19_000, "start"), (6, 20_110, self.E), (7, 21_180, self.E), (8, 26_630, self.E),
                 (9, 30_000, self.E)]  # the last after the run
        lines, how = takeover_lines([], whole, 20.0, 27.0)
        self.assertEqual(len(lines), 3)
        self.assertIn("from the baseline sequence 0 takeover entries", how)

    def test_both_reads_agreeing_note_nothing_and_count_once(self):
        from testbench.t_a2 import takeover_lines
        es = [(6, 20_110, self.E), (7, 21_180, self.E)]
        self.assertEqual(takeover_lines(es, es + [(4, 1_000, self.E)], 20.0, 22.0), ([self.E, self.E], ""))

    def test_without_uptime_the_baseline_read_alone(self):
        from testbench.t_a2 import takeover_lines
        es = [(6, 20_110, self.E), (7, 21_180, "other")]
        self.assertEqual(takeover_lines(es, [], None, None), ([self.E], ""))


class LogDuringTurns(unittest.TestCase):
    """fw-m3, 15 Dec: on emu-keys each unkey logs 8 step lines in a 64-entry READ_LOG window; T-A2-09's 41 arm drops
    would push its takeover entries out before a read at the end. The log is read every LOG_EVERY_TURNS turns."""

    def test_read_into_goes_on_from_the_last_seen(self):
        from unittest import mock
        from testbench import t_a2, mgmt
        asked = []
        ring = [(n, n * 10, "TEST emu-keys step: rf-off" if n % 3 else "p2: takeover: x") for n in range(100)]

        def read_log(c, first=0, complete=False):
            asked.append(first)
            return [e for e in ring[-64:] if e[0] >= first]
        seen = {}
        with mock.patch.object(mgmt, "read_log", read_log):
            t_a2.read_into(None, seen, 40)
            t_a2.read_into(None, seen, 40)
        self.assertEqual(asked, [41, 100])
        self.assertEqual(min(seen), 41)

    def test_the_window_holds_a_reads_worth(self):
        from testbench import t_a2
        self.assertLessEqual(t_a2.LOG_EVERY_TURNS * 8, 64 - 8, "four drops' step lines and a margin inside 64")

    def test_read_during_the_turns(self):
        import inspect
        from testbench import t_a2
        src = inspect.getsource(t_a2.t_a2_09)
        loop = src[src.index("for i in range(PING_PONG_TURNS)"):src.index("last = hosts[")]
        self.assertIn("read_into(lc, seen, n0)", loop)
        self.assertIn("by_seq + list(seen.values())", src)


if __name__ == "__main__":
    unittest.main()
