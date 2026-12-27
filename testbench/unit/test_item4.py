"""A3.9a item 4 at the unkey by hw.trace's seq (gate, 27 Dec, on emu's finding at f3857a77): no chain A write between
RF off and SEND's release, then PA10 high before the first chain A byte; judged only while rf.log hooks the SEND lines'
ports. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, item4 as I, trace as T


class Seq:
    def __init__(self):
        self.ev, self.q = [], 0

    def add(self, t, **e):
        self.q += 1
        self.ev.append(dict(seq=self.q, t_us=t, **e))
        return self

    def gpio(self, t, pin, level):
        return self.add(t, kind="gpio", pin=pin, level=level)

    def byte(self, t, latch="PA11"):
        self.add(t, kind="spi_byte", bus="SPI1", data="81")
        return self.gpio(t, latch, 0).gpio(t, latch, 1)

    def key(self, t):  # chain A leaves its safe level (PA10 low, a frame), then the lines to TX
        self.gpio(t, "PA10", 0).byte(t)
        for p in ("PF6", "PC7", "PH11"):
            self.gpio(t + 20, p, 1)
        return self

    def rf_off(self, t):
        return self.add(t, kind="pa_dac", channel=1, value=0)

    def lines_rx(self, t):
        for p in ("PF6", "PC7", "PH11"):
            self.gpio(t, p, 0)
        return self


def good(s, t):
    return s.key(t).rf_off(t + 50_000).lines_rx(t + 80_000).gpio(t + 80_000, "PA10", 1).byte(t + 80_013)


class Order(unittest.TestCase):
    def test_the_order_holds(self):
        s = good(good(Seq(), 0), 200_000)
        self.assertEqual(T.unkey_order_item4(s.ev), ([], 2, 0))

    def test_pa10_before_the_release(self):  # the finding: chain A back before SEND
        s = Seq().key(0).rf_off(50_000).gpio(70_000, "PA10", 1).lines_rx(80_000).byte(80_013)
        bad, n, _ = T.unkey_order_item4(s.ev)
        self.assertEqual(n, 1)
        self.assertTrue(any("PA10 high" in b and "before SEND's release" in b for b in bad), bad)

    def test_same_us_judged_by_seq(self):  # PA10 written in the release's us but before PH11's write
        s = Seq().key(0).rf_off(50_000).gpio(80_000, "PF6", 0).gpio(80_000, "PC7", 0).gpio(80_000, "PA10", 1)
        s.gpio(80_000, "PH11", 0).byte(80_013)
        self.assertEqual(len(T.unkey_order_item4(s.ev)[0]), 1)

    def test_a_chain_a_byte_before_pa10(self):
        s = Seq().key(0).rf_off(50_000).lines_rx(80_000).byte(80_005).gpio(80_010, "PA10", 1)
        bad = T.unkey_order_item4(s.ev)[0]
        self.assertTrue(bad and "a chain A byte" in bad[0] and "before PA10" in bad[0], bad)

    def test_a_chain_b_byte_is_not_chain_as(self):
        s = Seq().key(0).rf_off(50_000).lines_rx(80_000).byte(80_005, latch="PH12").gpio(80_010, "PA10", 1)
        self.assertEqual(T.unkey_order_item4(s.ev)[0], [])

    def test_pa10_never_back(self):
        s = Seq().key(0).rf_off(50_000).lines_rx(80_000)
        good(s, 200_000)
        bad = T.unkey_order_item4(s.ev)[0]
        self.assertTrue(bad and "before the next key" in bad[0], bad)

    def test_the_keys_own_latch_after_send_is_not_the_unkeys(self):  # emu: SEND 0 to 21 us before the latch
        s = Seq()
        for p in ("PF6", "PC7", "PH11"):
            s.gpio(0, p, 1)
        s.gpio(21, "PA10", 0).byte(21).lines_rx(80_000).gpio(80_000, "PA10", 1).byte(80_013)  # no RF off in it
        self.assertEqual(T.unkey_order_item4(s.ev)[0], [])

    def test_sampled_unkeys_not_judged(self):
        s = Seq().key(0).rf_off(50_000).gpio(70_000, "PA10", 1).lines_rx(80_000)
        self.assertEqual(T.unkey_order_item4(s.ev, hooked=lambda t: False), ([], 0, 1))


class Rows(unittest.TestCase):
    def ctx(self, runs=None):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        if runs is not None:
            c.__dict__["_rf_log_runs"] = runs
        return c

    def test_judged_while_rf_log_runs(self):
        bad_ev = Seq().key(0).rf_off(50_000).gpio(70_000, "PA10", 1).lines_rx(80_000).byte(80_013).ev
        c = self.ctx([[0, None]])
        self.assertEqual(I.item4_unkeys(c, "row", events=bad_ev), 1)
        self.assertFalse(c.checks[-1]["ok"])
        c = self.ctx()
        I.item4_unkeys(c, "row", events=bad_ev)
        self.assertTrue(c.checks[-1]["ok"] and "sampled" in c.checks[-1]["name"], c.checks)
        self.assertFalse(c.parts, "information, not a part")

    def test_hooked(self):
        self.assertTrue(I.hooked([[10, 20]], 15))
        self.assertFalse(I.hooked([[10, 20]], 25))
        self.assertTrue(I.hooked([[None, None]], 5))
        self.assertFalse(I.hooked([[10, -1]], 15), "a stop of unknown time: not hooked")

    def test_rf_log_runs_marked(self):
        c = self.ctx()
        c.endpoint["fixtures"] = ["hw.observe"]
        with mock.patch.object(c, "fixture", lambda op, **a: {"t_us": 777}):
            c.rf_log_mark("start", {"t_us": 100})
            c.rf_log_mark("stop", None)
        self.assertEqual(c.__dict__["_rf_log_runs"], [[100, 777]])

    def test_the_decorator_keeps_the_body_reachable(self):
        def body(ctx):
            return "ran"
        wrapped = I.item4_after("row")(body)
        self.assertIs(wrapped.__wrapped__, body)
        self.assertEqual(wrapped(self.ctx()), "ran")


class StopOrder(unittest.TestCase):
    """Gate 383 N1 (T-A3-62): the stop path from the fault handler's entry, PB14 first (only where store-exact), the
    T/R lines before PA10 high in a later write, within 20 us."""

    def stop(self, pa10_seq_late=True, pb14_store=None, pa10_dt=12):
        s = Seq()
        e = dict(store=pb14_store) if pb14_store is not None else {}
        s.add(1000, kind="gpio", pin="PB14", level=0, **e)
        if not pa10_seq_late:
            s.gpio(1000 + pa10_dt, "PA10", 1)
        for p in ("PF6", "PC7", "PH11"):
            s.gpio(1005, p, 0)
        if pa10_seq_late:
            s.gpio(1000 + pa10_dt, "PA10", 1)
        return s.ev

    def test_the_order_and_pb14_sampled(self):
        r = T.stop_pin_order(self.stop(), 1000)
        self.assertTrue(r["ok"], r)
        self.assertIsNone(r["pb14"], "sampled: not judged")
        self.assertTrue(T.stop_pin_order(self.stop(pb14_store=True), 1000)["pb14"])

    def test_unkeyed_lines_and_pa10_already_safe(self):  # gate 393 N1: the hook logs level changes only
        s = Seq()
        for p in ("PF6", "PC7", "PH11"):
            s.gpio(10, p, 0)
        s.gpio(10, "PA10", 1).add(1000, kind="gpio", pin="PB14", level=0)
        self.assertTrue(T.stop_pin_order(s.ev, 1000)["ok"], "nothing to write: in order")
        s.gpio(1005, "PC7", 1)  # a write after PA10 (already high): out of order
        self.assertFalse(T.stop_pin_order(s.ev, 1000)["ok"])

    def test_pa10_before_the_lines_or_late_fails(self):
        self.assertFalse(T.stop_pin_order(self.stop(pa10_seq_late=False), 1000)["ok"])
        self.assertFalse(T.stop_pin_order(self.stop(pa10_dt=25), 1000)["ok"], "past 20 us")


if __name__ == "__main__":
    unittest.main()
