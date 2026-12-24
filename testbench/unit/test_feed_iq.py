"""p2.Host's quiet DUC I&Q while it holds PTT (B10.5): it starts with a High Priority packet with run and PTT,
stops with PTT 0, with run 0 and at close; a host that sends its own DUC I&Q takes over for good; feed_iq False
keeps it off. A fake socket; no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import time
import unittest

from testbench import p2


class Sock:
    def __init__(self):
        self.sent = []

    def sendto(self, data, dest):
        self.sent.append((dest[1], bytes(data)))

    def close(self):
        pass


class Net:
    radio_ip = "192.0.2.1"

    def dest(self, port, kind="unicast"):
        return ("192.0.2.1", port)


def host():
    h = p2.Host.__new__(p2.Host)
    h.net, h.radio, h.s, h.port = Net(), "192.0.2.1", Sock(), 1
    return h


def iq(h):
    return [d for p, d in h.s.sent if p == p2.PORT_DUCIQ]


class Feed(unittest.TestCase):
    def test_ptt_starts_quiet_iq_and_ptt_0_stops_it(self):
        h = host()
        h.keepalive(ptt=True)
        time.sleep(0.05)
        n = len(iq(h))
        self.assertGreater(n, 10)  # about 40 in 50 ms
        self.assertTrue(all(len(d) == 1444 and d[4:] == p2.QUIET_IQ for d in iq(h)))
        self.assertTrue(any(d[4:] != bytes(1440) for d in iq(h)), "quiet, not zero")
        h.keepalive(ptt=False)
        k = len(iq(h))
        time.sleep(0.03)
        self.assertEqual(len(iq(h)), k)
        h.close()

    def test_run_0_and_close_stop_it(self):
        h = host()
        h.keepalive(ptt=True)
        time.sleep(0.01)
        h.stop(settle=0)
        k = len(iq(h))
        time.sleep(0.02)
        self.assertEqual(len(iq(h)), k)
        h2 = host()
        h2.keepalive(ptt=True)
        h2.close()
        k = len(iq(h2))
        time.sleep(0.02)
        self.assertEqual(len(iq(h2)), k)

    def test_own_iq_takes_over_for_good(self):
        h = host()
        h.keepalive(ptt=True)
        time.sleep(0.01)
        h.send(p2.PORT_DUCIQ, b"\x00\x00\x00\x01" + bytes(1440))
        k = len(iq(h))
        h.keepalive(ptt=True)
        time.sleep(0.02)
        self.assertEqual(len(iq(h)), k, "no quiet I&Q after the test's own")
        h.close()

    def test_feed_iq_false_keeps_it_off(self):
        h = host()
        h.feed_iq = False
        h.keepalive(ptt=True)
        time.sleep(0.02)
        self.assertEqual(iq(h), [])
        h.close()


class RadioTarget(unittest.TestCase):
    def test_the_guard_turns_the_automatic_feed_off_and_back(self):
        from testbench import radio
        g = radio.Guard({"radio": {"ip": "192.0.2.1"}})
        with g:
            h = host()
            h.keepalive(ptt=True)
            time.sleep(0.02)
            self.assertEqual(iq(h), [], "no automatic I&Q on the radio target")
            h2 = host()
            h2.ask_iq = True  # a test that asks for it (the drill)
            h2.keepalive(ptt=True)
            time.sleep(0.02)
            self.assertTrue(iq(h2))
            h.close()
            h2.close()
        self.assertTrue(p2.Host.feed_iq, "back on after the guard")

    def test_the_constant_is_quiet_and_not_zero(self):
        self.assertEqual(p2.QUIET_IQ[:6], bytes([0, 0, p2.QUIET_IQ_LSB, 0, 0, 0]))
        self.assertEqual(len(p2.QUIET_IQ), 1440)


class Paced(unittest.TestCase):
    def test_paced_in_radio_time_on_a_quarter_speed_emulator(self):
        t0 = time.perf_counter()
        p2.Host.radio_clock = lambda: (lambda: 0.25 * (time.perf_counter() - t0))
        try:
            h = host()
            h.keepalive(ptt=True)
            time.sleep(0.4)  # 0.1 s of radio time: 80 packets, not the 320 of host time
            h.close()
        finally:
            p2.Host.radio_clock = None
        n = len(iq(h))
        self.assertTrue(60 <= n <= 100, n)

    def test_a_jump_of_radio_time_sends_no_burst(self):
        state = {"r": 0.0}
        p2.Host.radio_clock = lambda: (lambda: state["r"])
        try:
            h = host()
            h.keepalive(ptt=True)
            time.sleep(0.03)
            state["r"] = 10.0  # time.advance 10 s
            time.sleep(0.05)
            h.close()
        finally:
            p2.Host.radio_clock = None
        self.assertLess(len(iq(h)), 60, "not 8000 packets for the jump")

    def test_run_one_hands_its_clock_and_takes_it_back(self):
        from testbench import core
        from testbench.core import Ctx
        from unittest import mock
        seen = []
        with mock.patch.dict(core.REGISTRY, {"T-X": lambda ctx: seen.append(p2.Host.radio_clock)}):
            core.run_one("T-X", Ctx({"radio": {"ip": "192.0.2.1"}}))
        self.assertIsNotNone(seen[0])
        self.assertIsNone(p2.Host.radio_clock)


class RecvAlive(unittest.TestCase):
    """Host.recv_alive keeps the host's own High Priority state (the coordinator, 1 Dec): no default packet."""

    def hp(self, h):
        return [d for p, d in h.s.sent if p == p2.PORT_HP]

    def test_the_keepalives_carry_the_state_last_sent(self):
        h = host()
        h.recv = lambda timeout, port=None: (time.sleep(min(timeout, 0.01)), [])[1]
        h.keepalive(ddc0_hz=21.2e6, duc0_hz=21.25e6, drive=40)
        n = len(self.hp(h))
        h.recv_alive(0.05)
        sent = self.hp(h)[n:]
        want = p2.high_priority(run=True, ddc0_hz=21.2e6, duc0_hz=21.25e6, drive=40)
        self.assertTrue(sent, "no keepalive")
        self.assertTrue(all(d == want for d in sent), "a keepalive other than the state last sent")
        h.close()

    def test_a_held_ptt_stays_held(self):
        h = host()
        h.recv = lambda timeout, port=None: (time.sleep(min(timeout, 0.01)), [])[1]
        h.keepalive(ptt=True)
        n = len(self.hp(h))
        h.recv_alive(0.03)
        self.assertTrue(all(d[4] & 0b10 for d in self.hp(h)[n:]), "PTT released by a keepalive")
        h.keepalive(ptt=False)
        h.close()

    def test_a_fresh_host_sends_the_defaults(self):
        h = host()
        h.recv = lambda timeout, port=None: (time.sleep(min(timeout, 0.01)), [])[1]
        h.recv_alive(0.02)
        self.assertTrue(all(d == p2.high_priority(run=True) for d in self.hp(h)))
        h.close()


if __name__ == "__main__":
    unittest.main()
