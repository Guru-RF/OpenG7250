"""T-A3-13's standby check (rf.log standby, emu 8 Dec): the age of the owner's last C&C packet at most 1100 ms, plus
1 ms on the emulator for its console stamp; a null age is a part, not a pass; no event fails. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import core
from testbench.t_m3_caps import judge_standby


def run(kind, ages):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}})
    judge_standby(ctx, ages)
    return ctx


class Standby(unittest.TestCase):
    def test_emulator_allows_its_1_ms_stamp(self):
        ctx = run("emulator", [1_101_000])
        self.assertEqual([k["ok"] for k in ctx.checks], [True])
        self.assertIn("1101 ms", ctx.checks[0]["name"])

    def test_emulator_beyond_the_stamp_fails(self):
        self.assertEqual([k["ok"] for k in run("emulator", [1_101_001]).checks], [False])

    def test_model_keeps_the_spec_limit(self):
        self.assertEqual([k["ok"] for k in run("refmodel", [1_100_000]).checks], [True])
        self.assertEqual([k["ok"] for k in run("refmodel", [1_100_001]).checks], [False])

    def test_null_age_is_a_part_not_a_pass(self):
        ctx = run("emulator", [None])
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))
        self.assertIn("null", ctx.parts[0])

    def test_no_event_fails(self):
        self.assertEqual([k["ok"] for k in run("emulator", []).checks], [False])


if __name__ == "__main__":
    unittest.main()
