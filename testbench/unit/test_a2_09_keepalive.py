"""T-A2-09 on emu's count (8fd028c8, bench 45951218: 'GET_STATS takeovers + 41: got 40'): between A's first turn and
B's first, the bench read the log and GET_STATS baselines with nothing sent from A, so on a slow emulator A's watchdog
could end its session and B's first turn was a start, not a takeover. Now the log baseline before A's turn and A kept
alive (KeptAlive) across GET_STATS. Fakes, no network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
