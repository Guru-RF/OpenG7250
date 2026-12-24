"""t_atu.read holds its 50 ms window in radio time (Host.recv_radio): on a slow emulator a register answer that comes
0.8 ms of radio time after the request but 59 ms of host time later (T-A3-38's SAFETY_STATE in the prep trial) is
read; the window ends on the host cap where the radio's clock stands still. Fake clocks and a fake socket, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import p2, t_atu
from testbench.core import WALL_CAP

SAFETY_STATE = 0x0300  # any register address: the fake answers whatever is asked


class Fake:
    """Host time advances only in recv; the radio's clock runs at `ratio` of host time (0: stands still)."""

    def __init__(self, answer_at_host_s, ratio):
        self.w, self.ratio, self.at, self.sent = 0.0, ratio, answer_at_host_s, False

    def monotonic(self):
        return self.w

    def clock(self):
        return self.w * self.ratio

    def recv(self, timeout, from_port=None, until=None):
        start, self.w = self.w, self.w + timeout
        if not self.sent and start <= self.at < self.w:
            self.sent = True
            return [(p2.PORT_REG, p2.regs([(SAFETY_STATE, 1)]), self.w)]
        return []


def read_with(fake, clock=True):
    h = p2.Host.__new__(p2.Host)
    h.running = False
    h.send = lambda port, data: None
    h._recv_host = fake.recv  # the host-clock layer under recv's radio-time hold (the host-clock audit, 2 Dec)
    with mock.patch.object(p2.Host, "radio_clock", (lambda: fake.clock) if clock else None), \
            mock.patch.object(p2.time, "monotonic", fake.monotonic):
        return t_atu.read(h, SAFETY_STATE), fake.w


class T(unittest.TestCase):
    def test_slow_emulator_late_answer_read(self):
        # 0.8 ms of radio per 59 ms of host: the radio runs at about 1/74 of host time
        v, waited = read_with(Fake(0.059, 0.0008 / 0.059))
        self.assertEqual(v, 1)
        self.assertGreaterEqual(waited, 0.05)

    def test_host_time_window_would_miss_it(self):
        v, _ = read_with(Fake(0.059, 1.0), clock=False)
        self.assertIsNone(v)

    def test_real_time_window_is_about_50_ms(self):
        v, waited = read_with(Fake(1.0, 1.0))
        self.assertIsNone(v)
        self.assertLess(waited, 0.08)

    def test_fast_clock_still_at_least_50_ms_of_host_time(self):
        v, waited = read_with(Fake(0.04, 10.0))
        self.assertEqual(v, 1)
        self.assertGreaterEqual(waited, 0.05)

    def test_clock_standing_still_ends_on_the_host_cap(self):
        v, waited = read_with(Fake(10.0, 0.0))
        self.assertEqual(v, 1)  # an answer within the cap is still read
        cap = WALL_CAP[0] * 0.05 + WALL_CAP[1]
        self.assertGreater(waited, cap)
        self.assertLess(waited, cap + 0.05)


if __name__ == "__main__":
    unittest.main()
