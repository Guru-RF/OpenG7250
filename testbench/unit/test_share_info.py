"""Spec 654ad96f: T-B6-09's 18 % share is for DDC0 with no DUC stream; beside an armed DUC stream (T-B10-55's 192
half, T-B6-09's armed sub-run) the marks alone, the share lost recorded as information. No network. MIT, Copyright (c)
2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_0142 as Z


class ShareInfo(unittest.TestCase):
    def test_recorded_not_judged(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        Z.share_info(c, [(0.1, 30), (0.2, 20)], 150, 0.18, "[t]")
        k = c.checks[-1]
        self.assertTrue(k["ok"])
        self.assertIn("information (not judged)", k["name"])
        self.assertIn("50 of 200 lost (25.0%)", k["detail"])
        self.assertIn("18%", k["detail"])

    def test_no_share_on_the_radio(self):
        c = core.Ctx({"kind": "radio", "radio": {"ip": "x"}, "fixtures": []})
        Z.share_info(c, [], 100, None, "[t]")
        self.assertIn("0 of 100 lost", c.checks[-1]["detail"])


if __name__ == "__main__":
    unittest.main()
