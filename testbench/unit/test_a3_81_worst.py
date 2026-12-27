"""T-A3-81's timing details name the worst trial (openg7250, 26 Dec: emu could not place (a)'s 535.08 ms from its net
log): its index and radio times, the earliest's where early, the unmeasured; the verdicts unchanged. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_a3_81 as A


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})


def a_trials(late=None, early=None, missing=()):
    out = []
    for i in range(100):
        hp = 10_000_000 * (i + 1)
        off = hp + (535_080 if i == late else 499_000 if i == early else 502_000)
        out.append(dict(last_hp_us=hp, stop_us=hp + 15_000, rf_off_us=None if i in missing else off,
                        off_us=off + 31_000, ts_us=hp + 620_000, ts=A.REASON_TIMEOUT << 16, arm=1, has_rf=True))
    return out


def check(c, start):
    return next(k for k in c.checks if k["name"].startswith(start))


class Worst(unittest.TestCase):
    def test_a_late_trial_named_with_its_times(self):
        c = ctx()
        tr = a_trials(late=37)
        A.judge_timeout(c, [], [], 0, tr, 500, 0)
        k = check(c, "(a) RF off 500 to 510 ms")
        self.assertFalse(k["ok"], "the verdict unchanged: a fail")
        d = k["detail"]
        self.assertIn("latest 535.08 ms", d)
        self.assertIn("latest in trial 37 (", d)
        for v in (tr[37]["last_hp_us"], tr[37]["stop_us"], tr[37]["rf_off_us"], tr[37]["off_us"], tr[37]["ts_us"]):
            self.assertIn(str(v), d)
        self.assertIn("stop less last packet 15.00 ms", d)
        self.assertIn("earliest in trial 0", d)
        self.assertNotIn("not measured", d)

    def test_all_in_bounds_still_passes(self):
        c = ctx()
        A.judge_timeout(c, [], [], 0, a_trials(), 500, 0)
        self.assertTrue(check(c, "(a) RF off 500 to 510 ms")["ok"])

    def test_an_early_trial_named_too(self):
        c = ctx()
        tr = a_trials(late=37, early=12)
        A.judge_timeout(c, [], [], 0, tr, 500, 0)
        d = check(c, "(a) RF off 500 to 510 ms")["detail"]
        self.assertIn(f"earliest in trial 12 (last High Priority packet in {tr[12]['last_hp_us']}", d)

    def test_unmeasured_named_up_to_five(self):
        c = ctx()
        A.judge_timeout(c, [], [], 0, a_trials(missing=(3, 5, 7, 9, 11, 13)), 500, 0)
        k = check(c, "(a) RF off 500 to 510 ms")
        self.assertFalse(k["ok"])
        self.assertIn("not measured: trials [3, 5, 7, 9, 11] and more", k["detail"])

    def test_b_names_the_injection(self):
        c = ctx()
        tr = [dict(inj_us=1_000_000 * i, rf_off_us=1_000_000 * i + (9_500 if i == 4 else 3_000), off_us=None,
                   ts_us=1_000_000 * i + 70_000, ts=(A.REASON_LIMIT << 16) | (A.LIMIT_SWR_ID << 24), has_rf=True)
              for i in range(10)]
        A.judge_unkey(c, [], tr, 0)
        k = check(c, "(b) reverse power above S2")
        self.assertTrue(k["ok"])
        self.assertIn("latest in trial 4 (injected 4000000, drive DAC 0 4009500, RF off 4009500, TX_STATE read 4070000)", k["detail"])

    def test_worst_without_any_measured_is_latest(self):
        self.assertEqual(A.worst([{}, {}], [None, None], A.A_KEYS), A.latest([None, None]))


if __name__ == "__main__":
    unittest.main()
