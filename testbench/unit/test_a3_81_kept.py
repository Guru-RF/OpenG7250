"""T-A3-81 (a): a trial whose key.log answer kept no hp list is not judged, a part naming it, not timed from the
bench's send; the judged trials named, with their own indices (openg7250, 27 Dec). No network. MIT, Copyright (c) 2026
Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_a3_81 as A


def trials(unkept=()):
    out = []
    for i in range(6):
        hp = 10_000_000 * (i + 1)
        kept = i not in unkept
        out.append(dict(last_hp_us=hp if kept else None, stop_us=hp, rf_off_us=hp + (503_000 if i != 4 else 512_000)
                        if kept else None, ts=A.REASON_TIMEOUT << 16, arm=1, has_rf=True, hp_kept=kept))
    return out


class Kept(unittest.TestCase):
    def ctx(self):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})

    def test_unkept_trials_a_part_the_rest_judged(self):
        c = self.ctx()
        A.judge_timeout(c, [], [], 0, trials(unkept=(1, 3)), 500, 0)
        self.assertTrue(any("2 of 6 trials not judged: key.log answers not kept" in p and "[1, 3]" in p
                            for p in c.parts), c.parts)
        k = next(k for k in c.checks if k["name"].startswith("(a) RF off 500 to 510 ms"))
        self.assertIn("4 of 6", k["name"])
        self.assertFalse(k["ok"], "trial 4 at 512 ms still fails")
        self.assertIn("latest in trial 4 (", k["detail"], "its own index, not its place among the judged")
        self.assertNotIn("not measured", k["detail"])
        self.assertTrue(c.no_pass, "gate 424 F1: unjudged trials, no pass")

    def test_gate_424_one_judged_in_bound_is_no_pass(self):
        c = self.ctx()
        tr = trials(unkept=(0, 1, 2, 3, 5))  # trial 4 alone judged
        tr[4]["rf_off_us"] = tr[4]["last_hp_us"] + 503_000
        A.judge_timeout(c, [], [], 0, tr, 500, 0)
        self.assertTrue(next(k for k in c.checks if k["name"].startswith("(a) RF off"))["ok"])
        self.assertTrue(c.no_pass, "1 of 6 judged in bound: still no pass")

    def test_all_kept_as_before(self):
        c = self.ctx()
        A.judge_timeout(c, [], [], 0, trials(), 500, 0)
        self.assertFalse([p for p in c.parts if "not kept" in p], "the SEND part (rf_off_us 0) is another matter")
        self.assertFalse(getattr(c, "no_pass", False), "all kept: the part's no_pass not set")
        self.assertIn("6 of 6", next(k for k in c.checks if k["name"].startswith("(a) RF off"))["name"])

    def test_none_kept_no_timing_check(self):
        c = self.ctx()
        A.judge_timeout(c, [], [], 0, trials(unkept=range(6)), 500, 0)
        self.assertFalse([k for k in c.checks if k["name"].startswith("(a) RF off")])
        self.assertTrue(c.parts)


if __name__ == "__main__":
    unittest.main()
