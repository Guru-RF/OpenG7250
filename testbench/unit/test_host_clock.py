"""The host-clock audit (2 Dec): Host.recv, Host.recv_alive, p2.Elapsed, p2.radio_pause and Mgmt.listen hold their
windows in host time and, where a test sets a radio clock, in radio time too; on a clock that keeps host time the
window is unchanged. Fake clocks and sockets, no network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
