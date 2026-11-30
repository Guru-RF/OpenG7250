"""Negative checks held in radio time (core.judge_silent; T-A1-90, T-A1-101): on an emulator at a quarter of host
speed the window lasts four times as long on the host, an answer inside it fails, and a window the wall cap ends
early is a part, never a pass. A fake radio clock; no network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core
from testbench import t_stored
from testbench.core import Ctx


class SlowClock:
    """Radio time advancing `rate` radio s per probe step of 1 host s (rate 0.25: the emulator at a quarter)."""

    def __init__(self, rate):
        self.rate, self.host, self.radio = rate, 0.0, 0.0

    def step(self):
        self.host += 1.0
        self.radio += self.rate

    def now(self, *_):
        return self.radio


def run(clock, probe_answers_at=None, cap=False):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
    calls = []

    def probe():
        clock.step()
        calls.append(clock.radio)
        return "a discovery answer" if probe_answers_at is not None and clock.radio >= probe_answers_at else None
    mono = iter(range(0, 10 ** 6, 1000 if cap else 1))
    with mock.patch.object(core.RadioClock, "now", lambda self: clock.now()), \
            mock.patch.object(core.time, "monotonic", lambda: float(next(mono))), \
            mock.patch.object(core.time, "sleep", lambda s: None):
        ok = core.judge_silent(ctx, "silent", 5.0, probe)
    return ctx, ok, calls


class JudgeSilent(unittest.TestCase):
    def test_the_window_is_radio_time(self):
        clock = SlowClock(0.25)
        ctx, ok, calls = run(clock)
        self.assertTrue(ok)
        self.assertEqual(ctx.checks[0]["ok"], True)
        self.assertGreaterEqual(clock.radio, 5.0)
        self.assertGreaterEqual(clock.host, 20.0)  # four times the window on the host
        self.assertIn("s of radio time", ctx.checks[0]["detail"])

    def test_an_answer_late_in_the_scaled_window_fails(self):
        # 4.5 radio s in: a host-clock window of 5 s would have ended long before (at 1.25 radio s)
        ctx, ok, _ = run(SlowClock(0.25), probe_answers_at=4.5)
        self.assertFalse(ok)
        self.assertFalse(ctx.checks[0]["ok"])
        self.assertIn("a discovery answer", ctx.checks[0]["detail"])

    def test_the_wall_cap_is_a_part_not_a_pass(self):
        ctx, ok, _ = run(SlowClock(0.0), cap=True)  # radio time stands still; the wall cap ends it
        self.assertEqual(ctx.checks, [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("not judged" in p for p in ctx.parts))


class FormerAddress(unittest.TestCase):
    def test_silent_at_probes_discovery_and_identify_for_the_radio_window(self):
        sent = []

        class H:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def discover(self, t):
                sent.append("discovery")
                return []

        class M(H):
            def req(self, cmd, timeout=None):
                sent.append(cmd)
                return None
        seen = {}

        def judge(ctx, name, radio_s, probe, every=0.0):
            seen.update(name=name, radio_s=radio_s, got=probe())
            return True
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(t_stored, "Host", H), mock.patch.object(t_stored, "Mgmt", M), \
                mock.patch.object(core, "judge_silent", judge):
            t_stored.silent_at(ctx, object(), "former silent")
        self.assertEqual(seen, dict(name="former silent", radio_s=t_stored.FORMER_S, got=[]))
        self.assertEqual(sent, ["discovery", "IDENTIFY"])


if __name__ == "__main__":
    unittest.main()
