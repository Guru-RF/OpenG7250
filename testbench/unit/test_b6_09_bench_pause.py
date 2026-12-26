"""T-B6-09's two odd repeats on 660a2a4e-kd (emu's rA): one CAP_REQUEST for the record (a second within 1 s rested on
its retry, B4.4 item 4), and a stream that stopped told apart from a bench pause (the keepalives' radio-time gaps
against B5.6's 1000 ms). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_radio_bodies as R
from testbench.p2 import PORT_DDC0


class Stamps(unittest.TestCase):
    def stamps(self, pairs):
        s = R.KeepaliveStamps(lambda: 0.0)
        s.at = list(pairs)
        return s

    def test_the_longest_gap_before_the_last_packet(self):
        s = self.stamps([(0.0, 0.0), (0.1, 0.1), (0.2, 1.4), (0.3, 1.5), (5.0, 9.0)])
        self.assertEqual(s.gap_before(0.15), (1.2999999999999998, 0.1), "gaps begun by the last packet's time")
        self.assertEqual(s.gap_before(1.0), (7.5, 1.5), "begun before it, whatever their end")
        self.assertEqual(s.gap_before(None)[0], 7.5, "every gap where no packet time is given")

    def test_a_pause_under_the_watchdog_is_no_bench_part(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertFalse(R.bench_paused(c, self.stamps([(0, 0.0), (0.1, 0.95)]), None, "x"))
        self.assertFalse(c.parts)
        self.assertTrue(R.bench_paused(c, self.stamps([(0, 0.0), (0.1, 1.0)]), None, "x"))
        self.assertTrue(c.no_pass)
        self.assertIn("B5.6's watchdog", c.parts[0])
        self.assertFalse(R.bench_paused(c, None, None, "x"), "no stamps: judged as before")


class Row(unittest.TestCase):
    """t_b6_09 at 48 ksps with a stream that stops after 155 packets: a fail, or the bench's part after a pause."""

    def run_(self, jump_s):
        c = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": []})
        clock, calls = [0.0], []

        def alive(h, secs, port=None, stamps=None):
            if stamps is not None:
                stamps.note()
                clock[0] += jump_s if secs > 1 else 0.1  # the main window: a pause of jump_s between keepalives
                stamps.note()
            t = __import__("time").monotonic() + 100  # received after the keepalives noted
            return [(PORT_DDC0, n.to_bytes(4, "big") + b"\0" * 4, t) for n in range(1, 156)] if secs > 1 else []

        class Clock:
            def __init__(self, ctx):
                pass

            def now(self):
                return clock[0]
        H = mock.MagicMock()
        H.return_value.__enter__.return_value.recv_ready.return_value = []
        with mock.patch.object(R, "Host", H), mock.patch("testbench.core.RadioClock", Clock), \
                mock.patch("testbench.p2.need_record", lambda c_, h: calls.append(1) or {0xCF: 0, 0x0C: 1, 0x10: 1}), \
                mock.patch.object(R, "offered_rates", lambda c_, h, rec=None: calls.append("rates" if rec is None
                                                                                          else "rec") or [48]), \
                mock.patch.object(R, "ddc_session", lambda c_, h, rate: None), \
                mock.patch.object(R, "armed_at", lambda *a: mock.MagicMock()), \
                mock.patch.object(R, "disarm_before_stop", lambda *a: None), \
                mock.patch("testbench.t_m3_caps.iq_feed", lambda c_, h, amp: R.nullcontext()), \
                mock.patch.object(R, "alive", alive), mock.patch.object(R, "tail_until", lambda *a, **k: []), \
                mock.patch.object(R, "ddc0_status", lambda h: 0x00), \
                mock.patch.object(R, "stats_of", lambda c_: {"rx_lost": 0, "rx_late": 0}), \
                mock.patch.object(R, "loss_share", lambda c_: None), \
                mock.patch("testbench.p2.Host.time_scale", 1.0):
            R.t_b6_09(c)
        return c, calls

    def test_one_cap_request(self):
        c, calls = self.run_(0.1)
        self.assertEqual(calls[:2], [1, "rec"], "the record read once and handed to offered_rates")

    def test_a_stop_with_no_bench_pause_fails(self):
        c, _ = self.run_(0.1)
        bad = [k for k in c.checks if not k["ok"]]
        self.assertTrue(bad and "155 of 403" in bad[0]["detail"], c.checks)

    def test_a_stop_after_a_keepalive_pause_is_the_benchs_part(self):
        c, _ = self.run_(1.6)
        self.assertFalse([k for k in c.checks if not k["ok"] and "without loss" in k["name"]], c.checks)
        self.assertTrue(any("1.60 s of radio time" in p and "B5.6" in p for p in c.parts), c.parts)


if __name__ == "__main__":
    unittest.main()
