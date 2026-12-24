"""A radio faster than the host (emu's speed study: the emulator block's time_scale 2 or 4): the waits end on radio
time with a host floor of timeout / time_scale; the stimuli the bench paces in host time are sped up by it; host
intervals that are judged are turned into radio time. At time_scale 1 nothing changes. Fast fake clocks, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, mgmt, p2
from unit.test_host_clock import CostlyClock, Fake


class Scaled(unittest.TestCase):
    def setUp(self):
        self.saved = (p2.Host.radio_clock, p2.Host.time_scale)

    def tearDown(self):
        p2.Host.radio_clock, p2.Host.time_scale = self.saved

    def host(self, fake, at=None):
        h = p2.Host.__new__(p2.Host)

        def recv_host(timeout, from_port=None, until=None):
            if fake.wait(timeout):
                fake.sent = True
                return [(p2.PORT_REG, b"x", fake.w)]
            return []
        h._recv_host = recv_host
        return h

    def run_in(self, fake, fn, k, clock=None):
        with mock.patch.object(p2.Host, "radio_clock", lambda: clock or fake.clock), \
                mock.patch.object(p2.Host, "time_scale", k), \
                mock.patch.object(p2.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.time, "sleep", lambda s: fake.wait(s)):
            return fn()

    def test_the_scale_from_the_endpoint(self):
        self.assertEqual(core.time_scale({"emulator": {"time_scale": 4}}), 4.0)
        self.assertEqual(core.time_scale({"time_scale": "2"}), 2.0)
        self.assertEqual(core.time_scale({"emulator": {"time_scale": 2}, "time_scale": 4}), 2.0, "the block first")
        for ep in ({}, {"emulator": {}}, {"time_scale": "x"}, {"time_scale": 0}, {"time_scale": None}):
            self.assertEqual(core.time_scale(ep), 1.0, ep)

    def test_recv_ends_on_radio_time_at_scale_4(self):
        fake = Fake(4.0)  # the radio four times faster than the host
        self.run_in(fake, lambda: self.host(fake).recv(0.3), 4.0)
        self.assertGreaterEqual(fake.clock(), 0.3 - 1e-9, "the full timeout of radio time")
        self.assertLessEqual(fake.w, 0.3 / 4 + 0.0126, "not the timeout of host time (0.3 s = 1.2 s of radio)")

    def test_recv_keeps_the_host_floor(self):
        fake = Fake(400.0)  # a clock far ahead: the host floor of timeout / scale still holds
        self.run_in(fake, lambda: self.host(fake).recv(0.3), 4.0)
        self.assertGreaterEqual(fake.w, 0.3 / 4 - 1e-9)

    def test_recv_catches_a_datagram_inside_the_radio_window(self):
        fake = Fake(4.0, at=0.06)  # 0.24 s of radio time: inside a 0.3 s radio window
        got = self.run_in(fake, lambda: self.host(fake).recv(0.3), 4.0)
        self.assertEqual(len(got), 1)

    def test_a_costly_clock_is_first_read_after_5_ms(self):
        fake = Fake(4.0)
        clock = CostlyClock(fake, ratio=4.0)
        self.run_in(fake, lambda: self.host(fake).recv(0.3), 4.0, clock=clock.now)
        self.assertTrue(clock.calls and clock.calls[0] <= 0.0051, clock.calls[:2])

    def test_elapsed_and_radio_pause_at_scale_4(self):
        fake = Fake(4.0)

        def loop():
            e = p2.Elapsed(0.4)
            while e.more():
                fake.wait(min(0.01, e.left()))
        self.run_in(fake, loop, 4.0)
        self.assertGreaterEqual(fake.clock(), 0.4 - 1e-9)
        self.assertLessEqual(fake.w, 0.1 + 0.011)
        fake2 = Fake(4.0)
        self.run_in(fake2, lambda: p2.radio_pause(0.4), 4.0)
        self.assertGreaterEqual(fake2.clock(), 0.4 - 1e-9)
        self.assertLessEqual(fake2.w, 0.1 + 0.006)

    def test_mgmt_listen_at_scale_4(self):
        fake = Fake(4.0)

        class S:
            def recvfrom(self, n):
                raise AssertionError("nothing arrives")
        c = mgmt.Mgmt.__new__(mgmt.Mgmt)
        c.s, c.net = S(), mock.Mock(radio_port=lambda src: 7251, ep=None)
        with mock.patch.object(mgmt.select, "select", lambda r, w, x, t: (fake.wait(t) and [], [], [])), \
                mock.patch.object(mgmt.time, "monotonic", fake.monotonic), \
                mock.patch.object(p2.Host, "radio_clock", lambda: fake.clock), \
                mock.patch.object(p2.Host, "time_scale", 4.0):
            got = c.listen(mgmt.build(1, b"", 7), 0.5)
        self.assertEqual(got, [])
        self.assertGreaterEqual(fake.clock(), 0.5 - 1e-9)
        self.assertLessEqual(fake.w, 0.5 / 4 + 0.0126)

    def test_at_scale_1_the_windows_are_unchanged(self):
        fake = Fake(1.0)
        self.run_in(fake, lambda: self.host(fake).recv(0.3), 1.0)
        self.assertAlmostEqual(fake.w, 0.3, places=6)
        fake2 = Fake(1.0)
        self.run_in(fake2, lambda: p2.radio_pause(0.4), 1.0)
        self.assertAlmostEqual(fake2.w, 0.4, places=6)

    def test_radio_s_and_the_paced_stimuli(self):
        with mock.patch.object(p2.Host, "time_scale", 4.0):
            self.assertEqual(p2.radio_s(0.025), 0.1)
        with mock.patch.object(p2.Host, "time_scale", 1.0):
            self.assertEqual(p2.radio_s(0.025), 0.025)

    def test_load_paced_in_radio_time(self):
        from testbench import t_m3_caps
        sent = []
        h = mock.Mock(send=lambda port, data: sent.append(1))
        ticks = iter([i * 0.0003125 for i in range(2000)])
        load = t_m3_caps.Load(h, 0.5)
        with mock.patch.object(p2.Host, "time_scale", 4.0), \
                mock.patch.object(t_m3_caps.time, "perf_counter", lambda: next(ticks)), \
                mock.patch.object(t_m3_caps.time, "sleep", lambda s: None):
            stop = iter(range(200))
            load.stop_ev = mock.Mock(is_set=lambda: next(stop, None) is None)
            load.run()
        # 200 polls at a quarter of 1.25 ms each: one packet per poll, 800 per radio second
        self.assertGreaterEqual(len(sent), 190)

    def test_the_scale_is_read_on_p2_host_even_where_a_module_host_is_patched(self):
        """319ba8c read Host.time_scale through each module's own Host name; unit fakes patch that name (test_m3_b11)
        and the tests then errored. p2.scale() reads the class itself."""
        from testbench import t_m3_b11
        sent = []
        o = mock.Mock()
        o.h.send = lambda port, data: sent.append(port)
        o.hp = {}
        with mock.patch.object(t_m3_b11, "Host", lambda *a, **k: None), mock.patch.object(p2.Host, "time_scale", 2.0):
            t_m3_b11.play(o, [(0.0, 1, 1), (0.5, 0, 2)])
        self.assertEqual(len(sent), 2)

    def test_t_b5_12_is_a_named_skip_above_scale_1(self):
        from testbench import t_b5_more
        ctx = mock.Mock(endpoint={})  # T-B5-12 reads the 0110 switch from the endpoint
        with mock.patch.object(p2.Host, "time_scale", 2.0):
            with self.assertRaises(core.Skip) as e:
                t_b5_more.t_b5_12(ctx)
        self.assertIn("time_scale 1", str(e.exception))


if __name__ == "__main__":
    unittest.main()
