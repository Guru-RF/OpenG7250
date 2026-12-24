"""t_update.advance on the emulator with sensor.set: an advance longer than ALIVE_STEP_S goes in steps, with one
sensors_alive call between them, outside the steps, and its radio time noted. So no PA temperature or supply word reads
stuck past P-SEN-2's detection time (Table A3-2). emu run a381f (1594966a-emu-keys, tb 1c2995dd): T-A3-81's code 9
came 602.8 s after the words were set once. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_emu_a3 as E, t_update as U


def ctx_for(kind="emulator", fixtures=("sensor.set", "hw.observe", "time.advance")):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures),
                     "control": {"address": "127.0.0.1:1"}})


class Steps(unittest.TestCase):
    def go(self, ctx, s):
        log, clock = [], [1_000_000]

        def fixture(op, **a):
            if op == "time.advance":
                log.append(("advance", a["us"] / 1e6))
                clock[0] += a["us"]
            elif op == "sensor.set":
                log.append(("set", a["name"], a["raw"]))
                clock[0] += 500  # a fixture call passes a little radio time
            elif op == "hw.observe":
                return {"t_us": clock[0]}
            return {}
        ctx.fixture = fixture
        with mock.patch.object(U.time, "sleep", lambda x: None):
            U.advance(ctx, s)
        return log

    def test_700_s_in_three_steps_with_the_words_moved_between(self):
        ctx = ctx_for()
        log = self.go(ctx, 700)
        self.assertEqual([e for e in log if e[0] == "advance"], [("advance", 300), ("advance", 300), ("advance", 100)])
        kinds = [e[0] for e in log]
        self.assertEqual(kinds, ["advance", "set", "set", "advance", "set", "set", "advance"],
                         "one sensors_alive between the steps, none inside or after the last")
        temps = [e[2] for e in log if e[0] == "set" and e[1] == "pa_temp_mc"]
        self.assertEqual(temps, [1501, 1500])
        note = [n for n in ctx.notes if n.startswith("time.advance 700 s in 3 steps")]
        self.assertEqual(len(note), 1, ctx.notes)
        self.assertIn("(300, 300, 100 s)", note[0])
        self.assertIn("301000000 to 301001000 us", note[0])

    def test_an_exact_multiple_has_no_empty_last_step(self):
        log = self.go(ctx_for(), 600)
        self.assertEqual([e for e in log if e[0] == "advance"], [("advance", 300), ("advance", 300)])

    def test_short_advance_in_one_go(self):
        ctx = ctx_for()
        log = self.go(ctx, 300)
        self.assertEqual(log, [("advance", 300)])
        self.assertFalse(any("steps" in n for n in ctx.notes))

    def test_model_or_no_sensor_set_in_one_go(self):
        for c in (ctx_for(kind="refmodel"), ctx_for(fixtures=("hw.observe", "time.advance"))):
            self.assertEqual(self.go(c, 700), [("advance", 700)])

    def test_the_tests_own_sensor_left_alone(self):
        ctx = ctx_for()
        ctx.__dict__["_sensors_test"] = {"pa_temp_mc"}
        log = self.go(ctx, 700)
        self.assertEqual({e[1] for e in log if e[0] == "set"}, {"supply_mv"})


if __name__ == "__main__":
    unittest.main()
