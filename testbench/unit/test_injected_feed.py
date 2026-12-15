"""T-A3-72's DUC0 I&Q placed in emulated time with net.inject (openg7250, 15 Dec, ek35: a host-paced feed reached the
slower emulator in bursts, half dropped for a full receive buffer, the gaps starved the FIFO). No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import threading
import time
import unittest

from testbench import core, t_m3_caps as M


class FakeH:
    port, _own_iq = 50321, False

    def __init__(self):
        self.stopped = 0

    def _stop_feed(self):
        self.stopped += 1


def ctx_for(fail_at=None):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.inject", "hw.observe"]})
    st = {"now": 1_000_000, "placed": [], "calls": 0}
    lock = threading.Lock()

    def fix(op, **a):
        with lock:
            if op == "hw.observe":
                st["now"] += 40_000  # the radio advances 40 ms between reads
                return {"t_us": st["now"]}
            st["calls"] += 1
            if fail_at is not None and st["calls"] >= fail_at:
                return {"t_us": []}
            ts = [st["now"] + us for us in a["at_us"]]
            st["placed"] += list(zip(ts, [int(p[:8], 16) for p in a["payloads"]]))
            return {"t_us": ts}
    ctx.fixture = fix
    return ctx, st


class Feed(unittest.TestCase):
    def test_continuous_in_radio_time(self):
        ctx, st = ctx_for()
        h = FakeH()
        with M.InjectedFeed(ctx, h, 0.05):
            time.sleep(0.3)
        self.assertTrue(h._own_iq and h.stopped == 1, "the host's own feed stopped and kept off")
        ts = [t for t, _ in st["placed"]]
        seqs = [s for _, s in st["placed"]]
        self.assertGreater(len(ts), 400)
        self.assertEqual({b - a for a, b in zip(ts, ts[1:])}, {M.IQ_PERIOD_US}, "one packet every 1250 us, no gap")
        self.assertEqual(seqs, list(range(1, len(seqs) + 1)), "sequence numbers go on across calls")

    def test_a_placing_failure_is_reported(self):
        ctx, _ = ctx_for(fail_at=2)
        with self.assertRaises(core.RunnerFault):
            with M.InjectedFeed(ctx, FakeH(), 0.05):
                time.sleep(0.2)

    def test_duc_feed_first(self):
        calls = []
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed", "net.inject", "hw.observe"]})
        ctx.fixture = lambda op, **a: calls.append((op, a)) or {"count": 9}
        h = FakeH()
        f = M.iq_feed(ctx, h, 0.05)
        self.assertIsInstance(f, M.DucFeed)
        with f:
            pass
        self.assertEqual(calls[0], ("duc.feed", {"host": 0, "from_port": FakeH.port, "to_port": 1029, "rate_ksps": 192,
                                                 "amp": 0.05, "seq_start": 1}))
        self.assertEqual(calls[1], ("duc.feed", {"stop": True}))
        self.assertTrue(h._own_iq and h.stopped == 1)

    def test_host_paced_without_net_inject(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsInstance(M.iq_feed(ctx, FakeH(), 0.05), M.Load)


if __name__ == "__main__":
    unittest.main()
