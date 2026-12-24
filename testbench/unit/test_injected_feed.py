"""T-A3-72's DUC0 I&Q placed in emulated time with net.inject (openg7250, 15 Dec, ek35: a host-paced feed reached the
slower emulator in bursts, half dropped for a full receive buffer, the gaps starved the FIFO). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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

    def test_chunks_join_despite_the_call_latency(self):
        # the model's run of 19 Dec: net.inject places from its own receipt time, 6 ms after the clock the offsets
        # were taken from, so each chunk began 6 ms late and the stream ran below 192 ksps
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.inject", "hw.observe"]})
        placed = []
        clock = {"now": 1_000_000}

        def fix(op, **a):
            t0 = clock["now"] + 6_000  # the call's latency
            ts = [t0 + us for us in a["at_us"]]
            placed.extend(ts)
            return {"t_us": ts}
        ctx.fixture = fix
        f = M.InjectedFeed(ctx, FakeH(), 0.05)
        for k in range(4):
            f.chunk(clock["now"])
            clock["now"] += 200_000
        # the mean rate 192 ksps: the lateness made up by extra packets (one per 1.25 ms of it)
        span = placed[-1] - placed[0]
        self.assertLessEqual(abs(span / (len(placed) - 1) - M.IQ_PERIOD_US), 20, (len(placed), span))
        self.assertTrue(all(b > a for a, b in zip(placed, placed[1:])), "in order")
        self.assertGreaterEqual(min(b - a for a, b in zip(placed, placed[1:])), 1_000, "never closer than 1 ms")

    def test_jittery_latency_never_overlaps(self):
        # the model's full run of 20 Dec (T-B10-55 keyed, gap_1029 +1): a chunk placed early overlapped the last one's
        # tail; with the smallest recent latency as the lead no chunk lands before the last one's end
        import random as R
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.inject", "hw.observe"]})
        placed, clock, rng = [], {"now": 1_000_000}, R.Random(7)

        def fix(op, **a):
            t0 = clock["now"] + rng.randint(1_000, 9_000)
            ts = [t0 + us for us in a["at_us"]]
            placed.extend(ts)
            return {"t_us": ts}
        ctx.fixture = fix
        f = M.InjectedFeed(ctx, FakeH(), 0.05)
        for _ in range(40):
            f.chunk(clock["now"])
            clock["now"] += 200_000
        self.assertTrue(all(b > a for a, b in zip(placed, placed[1:])), "in order: no chunk lands in the last one's tail")
        span = placed[-1] - placed[0]
        self.assertLessEqual(abs(span / (len(placed) - 1) - M.IQ_PERIOD_US), 40, "the mean rate kept")

    def test_a_placing_failure_is_reported(self):
        ctx, _ = ctx_for(fail_at=2)
        with self.assertRaises(core.RunnerFault):
            with M.InjectedFeed(ctx, FakeH(), 0.05):
                time.sleep(0.2)

    def test_keepalives_in_radio_time_and_the_stop_last(self):
        """openg7250, 15 Dec (ek42): host-sent keepalives came 57 s of wall time apart at 0.04 of real time."""
        ctx, st = ctx_for()
        runs, plain = [], ctx.fixture

        def fix(op, **a):
            if op == "net.inject":
                runs.extend(bytes.fromhex(p)[4] & 1 for p in a["payloads"])
            return plain(op, **a)
        ctx.fixture = fix
        h = FakeH()
        h.running = False
        with M.InjectedKeepalive(ctx, h):
            self.assertTrue(h.running)
            time.sleep(0.3)
        self.assertFalse(h.running)
        ts = [t for t, _ in st["placed"]]
        self.assertGreater(len(ts), 10)
        self.assertEqual({b - a for a, b in zip(ts, ts[1:])}, {M.InjectedKeepalive.EVERY_US})
        heads = [s for _, s in st["placed"]]  # the first 4 bytes: sequence 0 in every High Priority packet
        self.assertEqual(set(heads), {0})
        self.assertEqual(runs[-1], 0, "the stop (run 0) placed last")
        self.assertEqual(set(runs[:-1]), {1})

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
