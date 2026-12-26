"""wait_reachable counts in radio time where a radio clock is offered (openg7250, after emu's soft trial of 660a2a4e
at m5 load 90 to 112): limit_s of host time and of radio time, as Elapsed; the wall cap run out first a runner fault
naming the load, not an image fail. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, p2
from testbench.core import Ctx, Missing, RunnerFault

CAP = core.WALL_CAP[0] * 20 + core.WALL_CAP[1]


class State(unittest.TestCase):
    def test_model_host_time_only(self):
        self.assertEqual(p2.reach_state(19.9, 0.0, 20, False), "wait")
        self.assertEqual(p2.reach_state(20.0, 0.0, 20, False), "missing")

    def test_emulator_both_floors(self):
        self.assertEqual(p2.reach_state(25, 5, 20, True), "wait")  # slow emulator: the wait goes on
        self.assertEqual(p2.reach_state(10, 25, 20, True), "wait")  # host floor not reached
        self.assertEqual(p2.reach_state(20, 20, 20, True), "missing")
        self.assertEqual(p2.reach_state(180, 21, 20, True), "missing")  # the image had its 20 s of radio time

    def test_emulator_wall_cap(self):
        self.assertEqual(p2.reach_state(CAP, 19.9, 20, True), "wait")
        self.assertEqual(p2.reach_state(CAP + 0.1, 19.9, 20, True), "capped")

    def test_fast_radio_host_floor_scaled(self):
        self.assertEqual(p2.reach_state(5, 20, 20, True, k=4), "missing")
        self.assertEqual(p2.reach_state(4.9, 20, 20, True, k=4), "wait")


class Clock:
    def __init__(self, steps):
        self.steps, self.emu = list(steps), True

    def now(self):
        return self.steps.pop(0) if len(self.steps) > 1 else self.steps[0]


def host(answer_at=None):
    calls = []

    class H:
        time_scale = 1.0
        def __init__(self, net): pass
        def __enter__(self): return self
        def __exit__(self, *a): pass
        def discover(self, t):
            calls.append(1)
            return answer_at is not None and len(calls) >= answer_at
    return H


class Flow(unittest.TestCase):
    def run_wait(self, radio, walls, answer_at=None):
        ctx = Ctx(dict(radio=dict(ip="10.0.0.5"), fixtures=[]))
        wall = iter(walls)
        last = [0.0]

        def mono():
            last[0] = next(wall, last[0])
            return last[0]
        with mock.patch.object(p2, "Host", host(answer_at)), \
                mock.patch.object(core, "RadioClock", lambda c: Clock(radio)), \
                mock.patch.object(p2.time, "monotonic", mono), mock.patch.object(p2.time, "sleep", lambda s: None):
            return ctx, p2.wait_reachable(ctx, "RESTART", 20)

    def test_slow_emulator_reached_after_host_limit(self):
        # 100 s wall, only 8 s of radio time: on host time alone a fail; now the wait goes on and the reply counts
        ctx, took = self.run_wait([0, 4, 8, 8], [0, 50, 100, 100, 100], answer_at=3)
        self.assertEqual(took, 100)
        self.assertTrue(any("reachable 100.0 s after RESTART" in n and "radio time" in n for n in ctx.notes))

    def test_wall_cap_is_a_runner_fault_naming_the_load(self):
        with self.assertRaises(RunnerFault) as e:
            self.run_wait([0, 5], [0, CAP + 1])
        self.assertIn("host load", str(e.exception))
        self.assertIn("not an image error", str(e.exception))
        self.assertIn("5.0 of 20 s of radio time", str(e.exception))

    def test_no_reply_in_both_floors_is_the_image(self):
        with self.assertRaises(Missing) as e:
            self.run_wait([0, 21], [0, 25])
        self.assertIn("no discovery reply within 20 s after RESTART", str(e.exception))


if __name__ == "__main__":
    unittest.main()
