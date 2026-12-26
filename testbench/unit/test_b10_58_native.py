"""T-B10-58's feed steering by duc.feed's pause_us and ahead where offered (emu's fields, 26 Dec): the drain one pause
of (level - LOW_LEAD_MS), the top-up one ahead, no stop and start; probed once, the stop and start path where not
offered; 'busy' and 'not running' raised. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_0142 as Z
from testbench.core import Skip


class Emu:
    """duc.feed on a radio clock; native: pause_us and ahead offered, else they err as an unknown field."""

    def __init__(self, native=True, error=None):
        self.c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed", "time.wait"]})
        self.native, self.error, self.t, self.calls = native, error, 1_000_000, []
        self.c.fixture = self.fixture
        h = mock.MagicMock()
        h.port = 48800
        self.feed = Z.DucGapFeed(self.c, h, 0.05)

    def fixture(self, op, **a):
        self.calls.append((op, a))
        if op == "time.wait":
            self.t += a["us"]
        if op == "hw.observe":
            return {"t_us": self.t}
        if op != "duc.feed":
            return {}
        if "pause_us" in a or "ahead" in a:
            if self.error:
                raise Skip(self.error)
            if not self.native:
                raise Skip("duc.feed: unknown field")
            if "pause_us" in a:
                return {"t_us": self.t, "resume_us": self.t + a["pause_us"], "next_seq": 500, "period_us": 1250}
            return {"t_us": self.t, "last_us": self.t + (a["ahead"] - 1) * a["spacing_us"], "first_seq": 500,
                    "last_seq": 499 + a["ahead"], "period_us": 1250}
        if a.get("stop"):
            return {"last_seq": 466, "t_us": self.t}
        return {"t_us": self.t, "period_us": 1250}

    def ops(self):
        return [("stop" if a.get("stop") else "pause" if "pause_us" in a else "ahead" if "ahead" in a else "start")
                for op, a in self.calls if op == "duc.feed"]


class Native(unittest.TestCase):
    def test_drain_is_one_pause(self):
        e = Emu()
        levels = iter([9.0, 3.1])
        w = mock.MagicMock()
        with e.feed:
            self.assertEqual(Z.drain_emu(e.c, w, e.feed, level=lambda: next(levels)), 3.1)
        self.assertEqual(e.ops(), ["start", "pause", "stop"], "no stop and start for the drain")
        self.assertEqual([a["pause_us"] for op, a in e.calls if "pause_us" in a], [6000])
        self.assertEqual(e.feed.gaps, [6000])
        self.assertFalse([1 for op, a in e.calls if op == "time.wait"])
        self.assertGreaterEqual(w.run.call_args_list[0].args[0], 0.006, "watched through the pause (no radio clock)")

    def test_watched_until_the_radio_clock_passes_resume(self):  # gate 355 N1
        e = Emu()
        e.c.endpoint["fixtures"].append("hw.observe")
        w = mock.MagicMock()
        w.run.side_effect = lambda sec: setattr(e, "t", e.t + 1_000)  # each watch step 1 ms of radio time
        levels = iter([9.0, 3.1])
        with e.feed:
            Z.drain_emu(e.c, w, e.feed, level=lambda: next(levels))
        resume = next(a for op, a in e.calls if "pause_us" in a)["pause_us"] + 1_000_000
        self.assertGreaterEqual(e.t, resume, "the radio clock past resume_us before the level read")
        self.assertTrue(all(c.args[0] == Z.PAST_STEP_S for c in w.run.call_args_list[:-1]), w.run.call_args_list)

    def test_top_up_is_one_ahead(self):
        e = Emu()
        with e.feed:
            e.feed.top_up(3)
            e.feed.top_up(100)
        self.assertEqual(e.ops(), ["start", "ahead", "ahead", "stop"])
        self.assertEqual([(a["ahead"], a["spacing_us"]) for op, a in e.calls if "ahead" in a],
                         [(3, Z.TOPUP_SPACING_US), (64, Z.TOPUP_SPACING_US)])
        self.assertEqual(e.feed.sent, [3, 64])

    def test_probed_once_then_stop_and_start(self):
        e = Emu(native=False)
        levels = iter([9.0, 9.0, 3.0])
        with e.feed:
            Z.drain_emu(e.c, mock.MagicMock(), e.feed, level=lambda: next(levels))
        self.assertIs(e.feed.native, False)
        self.assertEqual(e.ops().count("pause"), 1, "probed once")
        self.assertEqual(e.ops().count("stop"), 3, "two drains by stop and start, and the end")

    def test_busy_and_not_running_raised(self):
        for err in ("busy: a pause or ahead in progress", "not running"):
            e = Emu(error=err)
            with e.feed:
                with self.assertRaises(Skip):
                    e.feed.pause_for(5000)
            self.assertIsNot(e.feed.native, False, err)


if __name__ == "__main__":
    unittest.main()
