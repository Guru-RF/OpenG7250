"""t_m3_b11.connected_wait (T-B11-08): the connected-socket wait is radio time. On an emulator at a quarter of host
speed it lasts four times as long on the host, and a reply late in that window is still seen. A fake radio clock
and a fake socket; no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import socket
import unittest
from unittest import mock

from testbench import core, t_m3_b11
from testbench.core import Ctx


class Clock:
    def __init__(self, rate):
        self.rate, self.host, self.radio = rate, 0.0, 0.0


class Sock:
    """Each recv() is one 0.05 s host step; from radio time `at` on it gives `what`."""

    def __init__(self, clock, at=None, what="datagram"):
        self.c, self.at, self.what, self.calls = clock, at, what, 0

    def settimeout(self, s):
        pass

    def recv(self, n):
        self.calls += 1
        self.c.host += 0.05
        self.c.radio += 0.05 * self.c.rate
        if self.at is not None and self.c.radio >= self.at:
            if self.what == "icmp":
                raise ConnectionRefusedError()
            return b"x"
        raise socket.timeout()


def wait(clock, s, radio_s=0.3):
    with mock.patch.object(core.RadioClock, "now", lambda self: clock.radio):
        return t_m3_b11.connected_wait(Ctx({"radio": {"ip": "192.0.2.1"}}), s, radio_s)


class ConnectedWait(unittest.TestCase):
    def test_nothing_waits_the_whole_radio_window(self):
        c = Clock(0.25)
        self.assertEqual(wait(c, Sock(c)), "nothing")
        self.assertGreaterEqual(c.radio, 0.3 - 1e-9)
        self.assertGreaterEqual(c.host, 1.2 - 1e-9)  # four times 0.3 s on the host

    def test_a_reply_late_in_the_scaled_window_is_seen(self):
        # at 0.25 radio s: a 0.3 s host-clock wait would have ended at 0.075 radio s
        c = Clock(0.25)
        self.assertEqual(wait(c, Sock(c, at=0.25)), "a datagram")

    def test_icmp_is_recorded(self):
        c = Clock(1.0)
        self.assertEqual(wait(c, Sock(c, at=0.1, what="icmp")), "ICMP port unreachable")


if __name__ == "__main__":
    unittest.main()
