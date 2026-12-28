"""The --relays settle --t-rf-off-ms 10 variant (openg7250, 13 Dec): T-A3-52 judged by A3.9a item 3a's bound
(item_3a_outcome); T-A3-30's edge and change at 5 ms, or a quarter of t_rf_off where shorter. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_rfpath as R


def ctx(relays="redirect", t_rf_off_ms=30):
    return core.Ctx({"kind": "model", "radio": {"ip": "x"}, "model": {"relays": relays, "t_rf_off_ms": t_rf_off_ms}})


class Item3a(unittest.TestCase):
    def test_redirect_always_keys(self):
        self.assertEqual(R.item_3a_outcome(ctx("redirect", 10), 10_000, 12_000), "keys")

    def test_settle_at_30_ms_keys(self):
        # return at 30 ms, edge at 32: earliest key 70, bound 32 + 30 + 20 = 82
        self.assertEqual(R.item_3a_outcome(ctx("settle", 30), 30_000, 32_000), "keys")

    def test_settle_at_10_ms_is_refused(self):
        # return at 10 ms, edge at 12: earliest key 50, bound 12 + 10 + 20 = 42 (A3.9a item 3a, last sentence)
        self.assertEqual(R.item_3a_outcome(ctx("settle", 10), 10_000, 12_000), "refused")

    def test_at_the_bound_either(self):
        # earliest 50, bound edge + 30: an edge at 20 puts the bound at 50
        self.assertEqual(R.item_3a_outcome(ctx("settle", 10), 10_000, 20_000), "either")

    def test_no_return_seen_keys(self):
        self.assertEqual(R.item_3a_outcome(ctx("settle", 10), None, 12_000), "keys")


class A3_52(unittest.TestCase):
    """T-A3-52 on a fake rf.log: the return to 7 MHz at 10 ms, the edge at 12 ms."""

    def run_it(self, c, keyed, ddc_applied_at):
        ev = {("relay", R.S7): 10_000, ("relay", R.S14): 30_000 if keyed else None, ("key", 1): 50_000 if keyed else None,
              ("relay", 2): None if keyed else ddc_applied_at}
        p = mock.MagicMock()
        if keyed:  # the deferred DDC0 change lands only with the unkey after the edge (the second ptt False)
            offs = []

            def set_(**k):
                if k.get("ptt") is False:
                    offs.append(1)
                    if len(offs) == 2:
                        ev[("relay", 2)] = ddc_applied_at
            p.o.set.side_effect = set_
        p.at.side_effect = lambda kind, v, since: (lambda t: t if t is not None and t >= since else None)(ev.get((kind, v)))
        p.events.return_value = []
        h = mock.MagicMock()
        h.__enter__.return_value = h
        marks = iter([0, 12_000, 60_000])
        with mock.patch.object(R, "Path", lambda *a, **k: p), mock.patch.object(R, "Host", lambda net: h), \
                mock.patch.object(R, "mark", lambda c: next(marks)), mock.patch.object(R, "radio_wait", lambda *a, **k: None):
            R.t_a3_52(c)
        return {k["name"]: k["ok"] for k in c.checks}

    def test_settle_at_10_ms_refused_then_the_ddc0_change_applies_unkeyed(self):
        res = self.run_it(ctx("settle", 10), keyed=False, ddc_applied_at=13_000)
        self.assertTrue(all(res.values()), res)
        self.assertTrue(any("refused, not latched" in k for k in res))
        self.assertTrue(any("DDC0-only change applied" in k for k in res))

    def test_settle_at_10_ms_a_key_fails(self):
        res = self.run_it(ctx("settle", 10), keyed=True, ddc_applied_at=None)
        self.assertFalse(all(res.values()), res)

    def test_redirect_keys_and_defers_the_ddc0_change(self):
        res = self.run_it(ctx("redirect", 30), keyed=True, ddc_applied_at=70_000)
        self.assertTrue(all(res.values()), res)
        self.assertTrue(any(k == "the edge keys" for k in res))


class QuarterOfTRfOff(unittest.TestCase):
    def waits(self, t_rf_off_ms):
        c, w = ctx("redirect", t_rf_off_ms), []
        p = mock.MagicMock()
        p.at.return_value = 1
        p.emu.return_value = False  # the model's waits (the emulator's RF-gone path is t_m3_rfpath.Path.rf_gone)
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(R, "Path", lambda *a, **k: p), mock.patch.object(R, "Host", lambda net: h), \
                mock.patch.object(R, "mark", lambda c: 0), \
                mock.patch.object(R, "radio_wait", lambda c, s, every=None: w.append(round(s, 5))):
            R.t_a3_30(c)
        return w

    def test_5_ms_at_30_and_2_5_ms_at_10(self):
        self.assertEqual(self.waits(30), [0.005, 0.005, 0.005], "the default variant as before")
        self.assertEqual(self.waits(10), [0.0025, 0.0025, 0.0025])


if __name__ == "__main__":
    unittest.main()
