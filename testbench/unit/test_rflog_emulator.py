"""The emulator's rf.log (emu 6c6ade2d): paged answers are joined, and a judgement on a kind it does not offer is a
part, never a pass. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b10_more, t_m3_rfpath as R


def page(frm, n, count=None):
    ev = [{"t_us": frm + i, "kind": "key", "value": i % 2} for i in range(n)]
    return {"t_us": 9, "count": count if count is not None else frm + n, "dropped": 0, "from": frm, "next": frm + n, "events": ev}


class Paging(unittest.TestCase):
    def ctx(self, answers):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
        calls = []

        def fx(op, **a):
            calls.append(a)
            return answers.pop(0)
        return ctx, calls, fx

    def pages(self, answers, action="read"):
        ctx, calls, fx = self.ctx(answers)
        first = answers.pop(0)
        with mock.patch.object(ctx, "fixture", fx):
            out = ctx.rf_log_pages(first, action)
        return ctx, calls, out

    def test_two_pages_joined_and_from_is_next(self):
        ctx, calls, out = self.pages([page(0, 5000), page(5000, 7)])
        self.assertEqual(len(out["events"]), 5007)
        self.assertEqual(calls, [{"action": "read", "from": 5000}])
        self.assertTrue(any("5007 events" in n for n in ctx.notes))

    def test_a_short_first_page_is_the_only_one(self):
        ctx, calls, out = self.pages([page(0, 12)])
        self.assertEqual((len(out["events"]), calls), (12, []))

    def test_model_answer_without_next_is_unchanged(self):
        ctx, calls, out = self.pages([{"t_us": 1, "events": [{"t_us": 1, "kind": "tr", "value": 1}]}])
        self.assertEqual((len(out["events"]), calls), (1, []))

    def test_a_full_last_page_ends_on_an_empty_one(self):
        ctx, calls, out = self.pages([page(0, 5000), page(5000, 0)])
        self.assertEqual((len(out["events"]), len(calls)), (5000, 1))

    def test_a_page_that_does_not_move_on_ends(self):
        stuck = page(0, 5000)
        stuck["next"] = 0
        ctx, calls, out = self.pages([stuck])
        self.assertEqual((len(out["events"]), calls), (5000, []))


class Offers(unittest.TestCase):
    def ctx(self, kind):
        c = mock.Mock()
        c.kind, c.operator = kind, False
        return c

    def test_emulator_kinds(self):
        c = self.ctx("emulator")
        self.assertTrue(all(R.rf_offers(c, k) for k in ("key", "tr", "tr_lines", "rf")))
        self.assertFalse(any(R.rf_offers(c, k) for k in ("send", "relay", "keyed_timeout", "standby", "ptt_edge")))

    def test_model_offers_all(self):
        self.assertTrue(R.rf_offers(self.ctx("refmodel"), "send"))

    def test_b10_13_judges_nothing_without_send(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        with mock.patch.object(t_b10_more, "Host", mock.MagicMock()), \
                mock.patch.object(t_b10_more, "unarmed_owner") as un, mock.patch.object(t_b10_more, "armed_owner") as ar:
            t_b10_more.t_b10_13(c)
        un.assert_not_called()
        ar.assert_not_called()
        self.assertEqual((len(c.parts), c.checks), (3, []))


if __name__ == "__main__":
    unittest.main()
