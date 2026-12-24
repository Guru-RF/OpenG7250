"""A trial that cannot confirm itself, on an emulator without trial.sim (emu's fixture plan, 6 Dec 2026): T-A1-68's
class 2 case takes gpio.force where offered, trial.sim's class2_fault only without it; T-A1-84's failed trial after a
second ROLLBACK, and every network-down trial (activate_new), take ch394.silent for the next start only wherever it is
offered, trial.sim {network_down} only without it. A fake slot pair; no
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_update as U
from testbench.core import Ctx


class Slots:
    """Slot 1 runs; slot 2 holds a confirmed image. ROLLBACK starts slot 2 as a trial; a trial whose network stays
    down (trial.sim) or whose CH394 is silent for that start does not confirm, and 60 s later slot 1 runs again."""

    def __init__(self, fixtures, broken=False):
        self.fixtures, self.broken = fixtures, broken
        self.running, self.trial, self.down, self.silent_boots = 1, False, False, 0
        self.t, self.started_at, self.calls = 0.0, None, []

    def fixture(self, op, /, **a):
        self.calls.append(op)
        if op == "trial.sim":
            self.down = True
        elif op == "ch394.silent":
            self.silent_boots = a["boots"]
        elif op == "time.advance":
            self.t += a["us"] / 1e6
            if self.trial and self.t - self.started_at >= 60:
                self.running, self.trial = 3 - self.running, False
                self.rolled = True
        return {}

    def rollback(self):
        self.running, self.trial, self.started_at, self.rolled = 3 - self.running, True, self.t, False
        silent = self.silent_boots > 0
        self.silent_boots = max(self.silent_boots - 1, 0)
        if not (self.down or silent) or self.broken:  # confirms itself (broken: in spite of the fixture)
            self.trial = False

    def reachable(self):
        return not (self.trial and self.silent_boots == 0 and "ch394.silent" in self.calls and not self.down)


def run(fixtures, broken=False):
    sl = Slots(fixtures, broken)
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
    ctx.fixture = sl.fixture

    class Up:
        def identify(self):
            rolled = getattr(sl, "rolled", False)
            return {23: bytes([sl.running]), 10: b"\x02" if rolled else (b"\x01" if sl.trial else b"\x00"),
                    9: bytes([1, 1])}

        def req(self, cmd, payload=b""):
            assert cmd == "ROLLBACK"
            sl.rollback()
            return {"status": 0}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield Up()

    waits = []
    with mock.patch.object(U, "updating", updating), \
            mock.patch.object(U, "facts", lambda c, u: (sl.running, 3 - sl.running, 1, None)), \
            mock.patch.object(U, "wait_reachable", lambda c, what, limit_s=40: waits.append(what) or 0.0), \
            mock.patch.object(U.time, "sleep", lambda s: None):
        done = U.failed_trial_after_rollback(ctx, b"s" * 32)
    return done, ctx, sl, waits


class Class2Way(unittest.TestCase):
    def test_gpio_force_first(self):
        self.assertEqual(U.class2_way(["trial.sim", "gpio.force"]), "gpio.force")
        self.assertEqual(U.class2_way(["gpio.force"]), "gpio.force")
        self.assertEqual(U.class2_way(["trial.sim"]), "trial.sim")
        self.assertIsNone(U.class2_way(["hw.observe"]))


class FailedTrialAfterRollback(unittest.TestCase):
    def test_on_an_emulator_with_ch394_silent(self):
        done, ctx, sl, waits = run(["ch394.silent", "time.advance"])
        self.assertTrue(done)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertIn("ch394.silent", sl.calls)
        self.assertNotIn("trial.sim", sl.calls)
        self.assertEqual(waits, ["trial rollback after ROLLBACK"], "no wait for the silent trial itself")

    def test_both_offered_ch394_silent_first(self):
        self.assertEqual(U.net_down_way(["trial.sim", "ch394.silent"]), "ch394.silent")
        self.assertEqual(U.net_down_way(["trial.sim"]), "trial.sim")
        self.assertIsNone(U.net_down_way(["time.advance"]))
        done, ctx, sl, waits = run(["trial.sim", "ch394.silent", "time.advance"])
        self.assertTrue(done)
        self.assertNotIn("trial.sim", sl.calls)
        self.assertIn("ch394.silent", sl.calls)

    def test_on_the_model_with_trial_sim(self):
        done, ctx, sl, waits = run(["trial.sim", "time.advance"])
        self.assertTrue(done)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertNotIn("ch394.silent", sl.calls)
        self.assertEqual(waits, ["ROLLBACK", "trial rollback after ROLLBACK"])

    def test_a_trial_that_confirms_anyway_fails(self):
        done, ctx, _, _ = run(["ch394.silent", "time.advance"], broken=True)
        bad = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertTrue(any("did not confirm" in n for n in bad), bad)

    def test_neither_fixture_a_note(self):
        done, ctx, _, _ = run(["time.advance"])
        self.assertFalse(done)
        self.assertEqual(ctx.checks, [])
        self.assertIn("failed-trial part not run: no trial.sim or ch394.silent", ctx.notes)


if __name__ == "__main__":
    unittest.main()
