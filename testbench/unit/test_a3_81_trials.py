"""T-A3-81's trial count by parameter (openg7250, 27 Dec, for emu's diagnostic run): params t_a3_81_trials, else
G7250_T_A3_81_TRIALS, else 100; a count below 100 names itself and gives a part, never a pass. No network. MIT,
Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import os
import unittest
from unittest import mock

from testbench import core, t_a3_81 as A
from testbench.core import Skip


def ctx(params=None):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
    c.params = params or {}
    return c


class Trials(unittest.TestCase):
    def test_default_100(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(A.trials_of(ctx()), 100)

    def test_param_then_environment(self):
        with mock.patch.dict(os.environ, {A.TRIALS_ENV: "20"}):
            self.assertEqual(A.trials_of(ctx()), 20)
            self.assertEqual(A.trials_of(ctx({A.TRIALS_PARAM: "7"})), 7, "the parameter first")

    def test_a_bad_count_skips(self):
        for v in ("x", "0", "-3"):
            with self.assertRaises(Skip):
                A.trials_of(ctx({A.TRIALS_PARAM: v}))

    def test_below_100_a_part_and_no_pass(self):
        c = ctx()
        A.trials_note(c, 20)
        self.assertTrue(c.no_pass)
        self.assertTrue(any("20 trials per case" in p and "diagnostic" in p for p in c.parts), c.parts)
        self.assertTrue(any("20 trials" in n for n in c.notes))

    def test_more_named_no_part(self):
        c = ctx()
        A.trials_note(c, 150)
        self.assertFalse(c.parts)
        self.assertTrue(any("150 trials" in n for n in c.notes))
        c = ctx()
        A.trials_note(c, 100)
        self.assertEqual((c.parts, c.notes), ([], []))

    def test_the_loops_run_the_count(self):
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx({A.TRIALS_PARAM: 3}), mock.MagicMock(), None, [], 0
        s.o, s.keepalives, s.ptt = mock.MagicMock(), lambda on: None, lambda on: None
        keys = []
        s.key = lambda: keys.append(1) or True
        s.ctx.fixture = lambda op, **a: {"t_us": 0}
        with mock.patch.object(A, "wait_ms", lambda c_, ms: None), mock.patch.object(A, "read", lambda h, a: 0x02040000):
            out = A.run_swr(s.ctx, s, __import__("random").Random(1), A.REV_S1_S2_MW)
        self.assertEqual((len(keys), len(out)), (3, 3))


if __name__ == "__main__":
    unittest.main()
