"""The emulator's rf.log (emu 6c6ade2d): paged answers are joined, and a judgement on a kind it does not offer is a
part, never a pass. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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
        self.assertTrue(all(R.rf_offers(c, k) for k in ("key", "tr", "tr_lines", "rf", "relay_word", "standby")))
        self.assertFalse(any(R.rf_offers(c, k) for k in ("send", "relay", "keyed_timeout", "ptt_edge")))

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

    def test_parts_only_is_a_skip_not_a_fail(self):
        # count of fw 9b9011f: T-B10-13 on the emulator ('no checks recorded', a fail); parts only now give a skip
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        with mock.patch.object(t_b10_more, "Host", mock.MagicMock()), \
                mock.patch.object(t_b10_more, "unarmed_owner"), mock.patch.object(t_b10_more, "armed_owner"), \
                mock.patch.dict(core.REGISTRY, {"T-X": t_b10_more.t_b10_13}):
            r = core.run_one("T-X", c)
        self.assertEqual(r["status"], "skip", r)
        self.assertIn("parts only", r["reason"])

    def test_no_checks_and_no_parts_still_fails(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.dict(core.REGISTRY, {"T-X": lambda ctx: None}):
            self.assertEqual(core.run_one("T-X", c)["status"], "fail")


class RelayWord(unittest.TestCase):
    """relay_word (emu, 8 Dec): on the emulator a band relay move counts, but a band's state (P-RF-1) is a part."""

    def path(self, kind, events):
        ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}})
        p = R.Path.__new__(R.Path)
        p.ctx, p.h, p.radio = ctx, None, False
        p.events = lambda: events
        return ctx, p

    def test_offered_on_the_emulator_but_not_the_band_entry(self):
        c = Offers.ctx(None, "emulator")
        self.assertTrue(R.rf_offers(c, "relay_word"))
        self.assertFalse(R.rf_offers(c, "relay"))

    def test_a_band_state_on_the_emulator_is_a_part_with_no_pass(self):
        ctx, p = self.path("emulator", [{"t_us": 5, "kind": "relay_word", "value": 3}])
        for ask in (lambda: p.at("relay", R.S7), p.state):
            ctx.no_pass = False
            with self.assertRaises(core.PartSkip) as e:
                ask()
            self.assertIn("P-RF-1", str(e.exception))
            self.assertTrue(ctx.no_pass)

    def test_other_kinds_and_the_model_are_unchanged(self):
        ctx, p = self.path("emulator", [{"t_us": 5, "kind": "key", "value": 1}])
        self.assertEqual(p.at("key", 1), 5)
        ctx, p = self.path("refmodel", [{"t_us": 7, "kind": "relay", "value": R.S7}])
        self.assertEqual((p.at("relay", R.S7), p.state()), (7, R.S7))

    def test_a_word_change_is_a_relay_move(self):
        self.assertIn("relay_word", R.RELAY_MOVES)
        ev = [{"t_us": 9, "kind": "relay_word", "value": 4}, {"t_us": 3, "kind": "relay_word", "value": 2}]
        from testbench.t_m3_caps import first_after
        self.assertEqual(min(x for x in (first_after(ev, 0, k, lambda v: True) for k in R.RELAY_MOVES) if x), 9)


if __name__ == "__main__":
    unittest.main()
