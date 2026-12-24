"""link.set and the renegotiation (emulator a33fd61): after a speed change the bench waits for LINK_STATUS to show the
new speed before it judges anything (t_b5_more.link, link_up). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_b5_more as B


class FakeCtx:
    net = "net"
    endpoint: dict = {}  # tb/proposed's T-B5-12 reads the switches (0110)

    def __init__(self):
        self.calls, self.notes = [], []

    def fixture(self, name, **kw):
        self.calls.append((name, kw))


def fake_host(answers):
    """A Host whose LINK_STATUS reads give `answers` in turn (None: no reply), the last one after that."""
    seq = list(answers)

    class H:
        def __init__(self, net):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            pass

        def write(self, pairs, timeout=0.1):
            v = seq.pop(0) if len(seq) > 1 else seq[0]
            return [] if v is None else [(B.LINK_STATUS, v)]
    return H


class LinkSet(unittest.TestCase):
    def run_link(self, answers, mbit, up_s=None):
        ctx = FakeCtx()
        with mock.patch.object(B, "Host", fake_host(answers)), \
                mock.patch("testbench.p2.radio_pause", lambda s: None), \
                mock.patch.object(B, "LINK_UP_S", up_s or B.LINK_UP_S):
            B.link(ctx, mbit)
        return ctx

    def test_waits_through_the_renegotiation(self):
        # down (no reply), then up at the old speed, then at the new one
        ctx = self.run_link([None, None, 0, 100 | 1 << 16, 10 | 1 << 16], 10)
        self.assertEqual(ctx.calls, [("link.set", {"speed": 10})])
        self.assertEqual(ctx.notes, [])

    def test_link_down_needs_no_wait(self):
        ctx = FakeCtx()
        with mock.patch.object(B, "Host", side_effect=AssertionError("no read for a link down")):
            B.link(ctx, 0)
        self.assertEqual(ctx.calls, [("link.set", {"speed": 0})])

    def test_never_up_is_noted(self):
        ctx = self.run_link([None], 100, up_s=0.05)
        self.assertTrue(ctx.notes and "not up at that speed" in ctx.notes[0], ctx.notes)


class T_B5_12(unittest.TestCase):
    def test_the_burst_starts_after_the_link_is_up(self):
        """T-B5-12 (a quiet timing test): link.set 10 and the wait for the link up come before the first run request
        of the timed burst."""
        order = []

        class Stop(Exception):
            pass

        class H:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                pass

            def send(self, port, data):
                order.append("burst")
                raise Stop

        ctx = FakeCtx()
        ctx.need = lambda f: None
        with mock.patch.object(B, "link", lambda c, m: order.append(f"link {m}")), mock.patch.object(B, "Host", H), \
                mock.patch("testbench.p2.radio_pause", lambda s: order.append("pause")), \
                mock.patch.object(B, "run_bit_9s", lambda c: order.append("9s")):  # its 100 Mbit/s part comes first
            with self.assertRaises(Stop):
                B.t_b5_12(ctx)
        self.assertEqual(order[:4], ["9s", "link 10", "pause", "burst"])
        self.assertEqual(order[-1], "link 100")


class PacedRequests(unittest.TestCase):
    """openg7250, 16 Dec (emu's 1c2f46b2 count, T-B4-16: 7 status answers for 8 to 11): requests 20 ms apart in radio
    time where the bench offers it (net.inject, else time.wait), host-paced elsewhere."""

    def go(self, fixtures):
        ctx = FakeCtx()
        ctx.endpoint = {"fixtures": list(fixtures)}
        h = mock.MagicMock()
        h.port = 50001
        h.recv.return_value = [(1024, b"a", 0.0)]
        got, how = B.paced_requests(ctx, h, 1024, b"\x01\x02", 0.02, 1.0)
        return ctx, h, got, how

    def test_net_inject_places_50_requests_20_ms_apart(self):
        ctx, h, got, how = self.go(["net.inject", "time.wait"])
        inj = next(kw for name, kw in ctx.calls if name == "net.inject")
        self.assertEqual(len(inj["at_us"]), 50)
        self.assertEqual({b - a for a, b in zip(inj["at_us"], inj["at_us"][1:])}, {20_000})
        self.assertEqual((inj["from_port"], inj["to_port"], inj["payloads"][0]), (50001, 1024, "0102"))
        wait = next(kw for name, kw in ctx.calls if name == "time.wait")
        self.assertGreaterEqual(wait["us"], inj["at_us"][-1])
        h.send.assert_not_called()
        self.assertIn("net.inject", how)

    def test_time_wait_alone_waits_20_ms_of_radio_time_after_each(self):
        ctx, h, got, how = self.go(["time.wait"])
        self.assertEqual(h.send.call_count, 50)
        waits = [kw["us"] for name, kw in ctx.calls if name == "time.wait"]
        self.assertEqual(waits, [20_000] * 50)
        self.assertIn("time.wait", how)

    def test_elsewhere_host_paced(self):
        t = [0.0]

        def recv(s):
            t[0] += s
            return []
        ctx = FakeCtx()
        ctx.endpoint = {"fixtures": []}
        h = mock.MagicMock()
        h.recv.side_effect = recv

        class E:
            def __init__(self, s):
                self.s = s

            def more(self):
                return t[0] < self.s - 1e-9

            def left(self):
                return self.s - t[0]
        with mock.patch("testbench.p2.Elapsed", E):
            got, how = B.paced_requests(ctx, h, 1024, b"x", 0.02, 1.0)
        self.assertEqual(h.send.call_count, 50)
        self.assertEqual(ctx.calls, [])
        self.assertEqual(how, "host time")


class T_B4_16(unittest.TestCase):
    def test_runs_through_both_parts(self):
        # the model's run of 16 Dec: the 20-source part's Elapsed was no longer imported (NameError)
        ctx = FakeCtx()
        ctx.need = lambda f: None
        ctx.endpoint = {"fixtures": []}
        ctx.check = mock.MagicMock()
        h = mock.MagicMock()
        h.__enter__.return_value = h
        h.recv.return_value = []

        class E:
            def __init__(self, s):
                self.n = 2

            def more(self):
                self.n -= 1
                return self.n >= 0

            def left(self):
                return 0.01
        with mock.patch.object(B, "Host", lambda net: h), mock.patch.object(B, "link", lambda c, m: None), \
                mock.patch.object(B, "radio_wait", lambda c, s: None), mock.patch("testbench.p2.Elapsed", E), \
                mock.patch("testbench.t_a2.netlog_start", lambda c: False), \
                mock.patch("testbench.t_a2.send_times", lambda *a: None):
            B.t_b4_16(ctx)
        self.assertGreaterEqual(h.send.call_count, 20)


class LinkDownSpeed0(unittest.TestCase):
    """B5.8, spec b57999f: a link down for any cause, a CH394 reset by the firmware included, is LINK_STATUS speed 0
    with refusal reason 1: accepted, not a speed fault."""

    def test_speed_10_reason_1(self):
        self.assertTrue(B.slow_link_status_ok(10 | 1 << 24, 10))

    def test_speed_0_reason_1_is_a_link_down(self):
        self.assertTrue(B.slow_link_status_ok(0 | 1 << 24, 10))

    def test_another_speed_or_reason_fails(self):
        self.assertFalse(B.slow_link_status_ok(100 | 1 << 24, 10))
        self.assertFalse(B.slow_link_status_ok(10, 10))  # reason 0
        self.assertFalse(B.slow_link_status_ok(None, 10))


if __name__ == "__main__":
    unittest.main()
