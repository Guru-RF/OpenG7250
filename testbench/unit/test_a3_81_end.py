"""T-A3-81's diagnostic ending (gate i4, 27 Dec): params t_a3_81_end or G7250_T_A3_81_END, 'feed' or 'run', none by
default; one (a)-style trial at the end ends with duc.feed stop alone, or one High Priority datagram with run 0 and
PTT still 1; a part, never a pass. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import os
import unittest
from unittest import mock

from testbench import core, t_a3_81 as A, t_m3_caps as M
from testbench.core import Skip
from testbench.p2 import PORT_HP


def ctx(params=None):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed"]})
    c.params = params or {}
    return c


class Mode(unittest.TestCase):
    def test_default_none_and_the_two_modes(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertIsNone(A.end_mode(ctx()))
            self.assertEqual(A.end_mode(ctx({A.END_PARAM: "feed"})), "feed")
        with mock.patch.dict(os.environ, {A.END_ENV: "run"}):
            self.assertEqual(A.end_mode(ctx()), "run")
        with self.assertRaises(Skip):
            A.end_mode(ctx({A.END_PARAM: "both"}))


class Probe(unittest.TestCase):
    def session(self, c):
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = c, mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.o.hp = {"ddc0_hz": 7.1e6, "duc0_hz": 14.2e6, "ptt": True}
        s.ka_on = []
        s.keepalives = lambda on: s.ka_on.append(on)
        s.key = lambda: True
        return s

    def run_(self, mode, feed):
        c = ctx()
        calls = []
        c.fixture = lambda op, **a: calls.append((op, a)) or {"t_us": 5}
        s = self.session(c)
        with mock.patch.object(A, "wait_ms", lambda c_, ms: None), mock.patch.object(A, "read", lambda h, a: 0x20001):
            out = A.end_probe(c, s, feed, mode)
        return c, s, calls, out

    def test_feed_stops_the_feed_alone(self):
        feed = M.DucFeed.__new__(M.DucFeed)
        feed.start = mock.MagicMock()
        c, s, calls, out = self.run_("feed", feed)
        self.assertIn(("duc.feed", {"stop": True}), calls)
        self.assertEqual(s.ka_on, [True], "the keepalives held through it")
        self.assertFalse(s.h.send.called, "no run 0 datagram")
        feed.start.assert_called_once()
        self.assertTrue(c.no_pass and any("duc.feed stop alone" in p for p in c.parts), c.parts)
        self.assertEqual(out["t_us"], 5)

    def test_run_sends_one_run_0_with_ptt_1(self):
        c, s, calls, out = self.run_("run", None)
        self.assertEqual(s.ka_on, [True, False], "the keepalives stopped first")
        port, data = s.h.send.call_args.args
        self.assertEqual(port, PORT_HP)
        self.assertEqual(data[4] & 0b11, 0b10, "run 0, PTT 1")
        self.assertNotIn(("duc.feed", {"stop": True}), calls)
        self.assertTrue(c.no_pass and any("run 0 and PTT still 1" in p for p in c.parts), c.parts)

    def test_feed_without_duc_feed_a_part(self):
        c, s, calls, out = self.run_("feed", object())
        self.assertIn("skipped", out)
        self.assertTrue(any("not run" in p for p in c.parts))


if __name__ == "__main__":
    unittest.main()
