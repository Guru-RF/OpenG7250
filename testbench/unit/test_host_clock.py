"""The host-clock audit (2 Dec): Host.recv, Host.recv_alive, p2.Elapsed, p2.radio_pause and Mgmt.listen hold their
windows in host time and, where a test sets a radio clock, in radio time too; on a clock that keeps host time the
window is unchanged. Fake clocks and sockets, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import mgmt, p2


class Fake:
    """Host time advances in the fake waits; the radio's clock runs at `ratio` of it."""

    def __init__(self, ratio, at=None):
        self.w, self.ratio, self.at, self.sent = 0.0, ratio, at, False

    def monotonic(self):
        return self.w

    def clock(self):
        return self.w * self.ratio

    def wait(self, timeout):
        start, self.w = self.w, self.w + timeout
        return self.at is not None and not self.sent and start <= self.at < self.w


class T(unittest.TestCase):
    def host(self, fake):
        h = p2.Host.__new__(p2.Host)

        def recv_host(timeout, from_port=None, until=None):
            if fake.wait(timeout):
                fake.sent = True
                return [(p2.PORT_REG, b"x", fake.w)]
            return []
        h._recv_host = recv_host
        return h

    def patched(self, fake, clock=True):
        return [mock.patch.object(p2.Host, "radio_clock", (lambda: fake.clock) if clock else None),
                mock.patch.object(p2.time, "monotonic", fake.monotonic),
                mock.patch.object(p2.time, "sleep", lambda s: fake.wait(s))]

    def run_in(self, fake, fn, clock=True):
        ps = self.patched(fake, clock)
        for p in ps:
            p.start()
        try:
            return fn()
        finally:
            for p in ps:
                p.stop()

    def test_recv_on_a_slow_clock_catches_a_late_datagram(self):
        fake = Fake(0.1, at=2.0)  # radio at a tenth of host speed; the datagram 2 s of host time later
        got = self.run_in(fake, lambda: self.host(fake).recv(0.3))
        self.assertEqual(len(got), 1)
        self.assertGreaterEqual(fake.w, 2.0)

    def test_recv_on_host_time_is_the_timeout(self):
        fake = Fake(1.0, at=2.0)
        got = self.run_in(fake, lambda: self.host(fake).recv(0.3))
        self.assertEqual(got, [])
        self.assertAlmostEqual(fake.w, 0.3, places=6)

    def test_recv_until_stops_early(self):
        fake = Fake(0.1, at=0.01)
        got = self.run_in(fake, lambda: self.host(fake).recv(0.3, until=lambda g: bool(g)))
        self.assertEqual(len(got), 1)
        self.assertLess(fake.w, 0.1)

    def test_elapsed_and_radio_pause(self):
        fake = Fake(0.5)

        def loop():
            e, n = p2.Elapsed(1.0), 0
            while e.more():
                fake.wait(min(0.1, e.left()))
                n += 1
            return n
        self.run_in(fake, loop)
        self.assertGreaterEqual(fake.clock(), 1.0)  # a radio second passed
        fake2 = Fake(0.5)
        self.run_in(fake2, lambda: p2.radio_pause(0.4))
        self.assertGreaterEqual(fake2.clock(), 0.4)
        fake3 = Fake(1.0)
        self.run_in(fake3, lambda: p2.radio_pause(0.4))
        self.assertAlmostEqual(fake3.w, 0.4, places=6)  # host time kept: the pause unchanged

    def test_mgmt_listen_holds_in_radio_time(self):
        fake = Fake(0.1, at=1.5)

        class S:
            def recvfrom(self, n):
                return mgmt.build(1, b"", 7), ("127.0.0.1", 7251)

        c = mgmt.Mgmt.__new__(mgmt.Mgmt)
        c.s, c.net = S(), mock.Mock(radio_port=lambda src: 7251, ep=None)

        def select(r, w, x, t):
            return ([c.s] if fake.wait(t) and not fake.sent else [], [], [])
        with mock.patch.object(mgmt.select, "select", select), mock.patch.object(mgmt.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.Host, "radio_clock", lambda: fake.clock):
            got = c.listen(mgmt.build(1, b"", 7), 0.5)
        self.assertEqual(len(got), 1)  # the reply 1.5 s of host time later, 0.15 s of radio time: inside 0.5 s


class CostlyClock:
    """An emulator's radio clock (core.RadioClock.now with emu set): each reading is a fixture round trip that costs
    1.5 ms of host time (hw.observe), and the radio runs at `ratio` of host time."""

    def __init__(self, fake, ratio=1.0):
        self.fake, self.ratio, self.emu, self.calls = fake, ratio, True, []

    def now(self):
        self.calls.append(self.fake.w)
        self.fake.w += 0.0015
        return self.fake.w * self.ratio


class FirstStamp(unittest.TestCase):
    """emu (2 Dec): since the host-clock audit the radio clock was read before the first select, so a reply that
    came during that round trip was stamped late (T-B8-04: 1.7 ms -> 3.0 and 3.5 ms)."""

    def test_a_waiting_reply_is_stamped_before_any_clock_round_trip(self):
        fake = Fake(1.0)
        clock = CostlyClock(fake)
        h = p2.Host.__new__(p2.Host)
        entered = []

        def recv_host(timeout, from_port=None, until=None):
            entered.append(fake.w)
            return [(p2.PORT_REG, b"x", fake.w)]  # the reply already waiting: stamped as it is read
        h._recv_host = recv_host
        with mock.patch.object(p2.Host, "radio_clock", lambda: clock.now), \
                mock.patch.object(p2.time, "monotonic", fake.monotonic):
            got = h.recv(0.3, until=lambda g: bool(g))
        self.assertEqual(got[0][2], 0.0, "stamped at once, not after a clock round trip")
        self.assertEqual(entered, [0.0])
        self.assertEqual(clock.calls, [], "no clock reading before the first host step")

    def test_the_radio_window_is_never_shorter(self):
        fake = Fake(0.1)  # a slow emulator
        clock = CostlyClock(fake, ratio=0.1)
        h = p2.Host.__new__(p2.Host)

        def recv_host(timeout, from_port=None, until=None):
            fake.wait(timeout)
            return []
        h._recv_host = recv_host
        with mock.patch.object(p2.Host, "radio_clock", lambda: clock.now), \
                mock.patch.object(p2.time, "monotonic", fake.monotonic):
            h.recv(0.3)
        self.assertTrue(clock.calls and clock.calls[0] > 0, "the radio start read after the first step")
        self.assertGreaterEqual(fake.w * 0.1 - (clock.calls[0] + 0.0015) * 0.1, 0.3 - 1e-9,
                                "at least the timeout of radio time from that start")

    def test_mgmt_listen_reads_the_reply_before_the_clock(self):
        fake = Fake(1.0)
        clock = CostlyClock(fake)
        order = []

        class S:
            def recvfrom(self, n):
                order.append(("reply", fake.w))
                return mgmt.build(1, b"", 7), ("127.0.0.1", 7251)

        c = mgmt.Mgmt.__new__(mgmt.Mgmt)
        c.s, c.net = S(), mock.Mock(radio_port=lambda src: 7251, ep=None)
        with mock.patch.object(mgmt.select, "select", lambda r, w, x, t: ([c.s], [], [])), \
                mock.patch.object(mgmt.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.Host, "radio_clock", lambda: clock.now):
            got = c.listen(mgmt.build(1, b"", 7), 0.5)
        self.assertEqual(len(got), 1)
        self.assertEqual(order, [("reply", 0.0)])
        self.assertEqual(clock.calls, [])


class HostTimeLoad(unittest.TestCase):
    """T-B5-23 (count of dedd9601): the load thread's management reads wait in host time and call no fixture, so they
    never wait behind the main thread's time.wait (its hw.observe waited 19.5 s wall)."""

    def mgmt(self, host_time):
        c = mgmt.Mgmt.__new__(mgmt.Mgmt)
        c.s, c.net, c.host_time = object(), mock.Mock(radio_port=lambda src: 7251, ep=None), host_time
        return c

    def test_no_clock_reading_and_a_host_window(self):
        fake = Fake(0.0)  # a radio clock that stands still (blocked behind time.wait)
        read = []

        def clock():
            read.append(fake.w)
            return 0.0

        def select(r, w, x, t):
            fake.wait(t)
            return ([], [], [])
        c = self.mgmt(True)
        with mock.patch.object(mgmt.select, "select", select), mock.patch.object(mgmt.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.Host, "radio_clock", lambda: clock):
            got = c.listen(mgmt.build(1, b"", 7), 0.5)
        self.assertEqual((got, read), ([], []))
        self.assertAlmostEqual(fake.w, 0.5, places=6, msg="the host window only")

    def test_default_still_waits_in_radio_time(self):
        fake = Fake(0.0)
        read = []

        def clock():
            read.append(fake.w)
            return 0.0

        def select(r, w, x, t):
            fake.wait(t)
            return ([], [], [])
        c = self.mgmt(False)
        with mock.patch.object(mgmt.select, "select", select), mock.patch.object(mgmt.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.Host, "radio_clock", lambda: clock):
            c.listen(mgmt.build(1, b"", 7), 0.5)
        self.assertTrue(read, "a test's own reads keep the radio clock")

    def test_t_b5_23_load_thread_uses_it(self):
        import inspect
        from testbench import t_p2
        self.assertIn("m2.pace, m2.host_time = 10, True", inspect.getsource(t_p2.t_b5_23))


if __name__ == "__main__":
    unittest.main()
