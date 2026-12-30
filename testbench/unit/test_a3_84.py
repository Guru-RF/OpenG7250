"""T-A3-84 (spec 877b8d44; the reference model's sensor.reader and sen2.set): its points, halves and wiring. No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest
from unittest import mock

from testbench import core, t_a3_84 as A


def ls_of(*ns):
    return sum(1 << (16 + n) for n in ns)


SENSOR_TS = (A.LIMIT_SENSOR << 24) | (A.UNKEY_LIMIT << 16)


class Points(unittest.TestCase):
    def test_reader_unkey(self):
        all_rows = ls_of(9, *A.ADC1_ROWS)
        self.assertTrue(A.reader_unkey_point(SENSOR_TS, all_rows)[0])
        self.assertFalse(A.reader_unkey_point(SENSOR_TS, ls_of(9, 2))[0], "every row ADC1 serves with reason 4")
        self.assertTrue(A.reader_unkey_point(A.UNKEY_FAULT << 16, ls_of(9))[0], "reason 5 with bit 16 + 9")
        self.assertFalse(A.reader_unkey_point(A.UNKEY_FAULT << 16, 0)[0], "reason 5 without bit 16 + 9")
        self.assertFalse(A.reader_unkey_point((A.LIMIT_SWR << 24) | (A.UNKEY_LIMIT << 16), all_rows)[0], "LIMIT_SWR")
        self.assertFalse(A.reader_unkey_point(SENSOR_TS | 1, all_rows)[0], "keyed")
        self.assertFalse(A.reader_unkey_point(None, all_rows)[0])
        ok, d = A.reader_unkey_point(A.UNKEY_FAULT << 16, ls_of(9), need_limit=True)
        self.assertFalse(ok, "(e): reason 5 fails")
        self.assertIn("reason 4 with LIMIT_SENSOR required", d)
        self.assertTrue(A.reader_unkey_point(SENSOR_TS, all_rows, need_limit=True)[0])

    def test_supply(self):
        ts = (A.LIMIT_SUPPLY << 24) | (A.UNKEY_LIMIT << 16)
        self.assertTrue(A.supply_point(ts, ls_of(5))[0])
        self.assertFalse(A.supply_point(ts, ls_of(5, 9))[0], "bit 16 + 9 set")
        self.assertFalse(A.supply_point(ts, 0)[0], "bit 16 + 5 clear")
        self.assertFalse(A.supply_point(SENSOR_TS, ls_of(5))[0], "LIMIT_SENSOR, not id 5")

    def test_fwd_alone(self):
        """(f), spec edb77ad1: reason 4 with any of 2, 4 or 10; bits 18, 20, 26 set; 25 clear."""
        for lid in A.FWD_ROWS:
            self.assertTrue(A.fwd_point((lid << 24) | (A.UNKEY_LIMIT << 16), ls_of(2, 4, 10))[0], lid)
        ts = (2 << 24) | (A.UNKEY_LIMIT << 16)
        self.assertFalse(A.fwd_point(ts, ls_of(2, 4))[0], "bit 26 clear")
        self.assertFalse(A.fwd_point(ts, ls_of(2, 4, 10, 9))[0], "bit 25 set")
        self.assertFalse(A.fwd_point((5 << 24) | (A.UNKEY_LIMIT << 16), ls_of(2, 4, 10))[0], "id 5")
        self.assertFalse(A.fwd_point(A.UNKEY_FAULT << 16, ls_of(2, 4, 10))[0], "reason 5")

    def test_off(self):
        ev = [{"kind": "rf", "t_us": 900, "value": 0}, {"kind": "rf", "t_us": 5_000, "value": 1},
              {"kind": "rf", "t_us": 11_000, "value": 0}]
        self.assertTrue(A.off_point(1_000, ev)[0])
        self.assertFalse(A.off_point(1_000, ev[:1] + [{"kind": "rf", "t_us": 11_001, "value": 0}])[0])
        self.assertFalse(A.off_point(None, ev)[0])
        self.assertFalse(A.off_point(1_000, [])[0])


class Row(unittest.TestCase):
    def ctx(self):
        return core.Ctx({"kind": "model", "radio": {"ip": "x"},
                         "fixtures": ["sensor.set", "sensor.reader", "sen2.set", "rf.log", "power.cycle"]})

    def run_(self, bit4):
        c, got = self.ctx(), []
        names = ("case_a", "case_b", "case_c", "case_e", "case_f", "case_d")
        with mock.patch.object(A, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_mgmt.tx_bit4", lambda h: bit4), \
                mock.patch("testbench.t_m3_faults.fresh", lambda c_: got.append("fresh")), \
                mock.patch("testbench.t_m3_faults.leave", lambda c_: got.append("leave")), \
                mock.patch.object(c, "fixture", lambda name, **kw: got.append((name, kw)) or {}), \
                mock.patch.multiple(A, **{n: (lambda n: lambda c_: got.append(n))(n) for n in names}):
            A.t_a3_84(c)
        return c, got

    def test_unlocked_runs_a_b_c_e(self):
        c, got = self.run_(1)
        cases = [g for g in got if isinstance(g, str) and g.startswith("case_")]
        self.assertEqual(cases, ["case_a", "case_b", "case_c", "case_e", "case_f"])
        self.assertTrue(any("(d)" in p for p in c.parts))
        self.assertEqual(got[-1], "leave")
        self.assertIn(("sen2.set", {"entries": None}), got, "the simulated P-SEN-2 restored")
        self.assertIn(("sensor.reader", {"failed": False}), got)

    def test_locked_runs_d(self):
        c, got = self.run_(0)
        self.assertEqual([g for g in got if isinstance(g, str) and g.startswith("case_")], ["case_d"])
        self.assertTrue(any("(a) to (c), (e) and (f)" in p for p in c.parts))

    def test_registered(self):
        self.assertIs(core.REGISTRY.get("T-A3-84"), A.t_a3_84)

    def test_case_e_lists_only_the_second_reader(self):
        src = inspect.getsource(A.case_e)
        self.assertIn('ctx.fixture("sen2.set", entries=SECOND_READER_ONLY)', src)
        self.assertIn('ctx.fixture("sen2.set", entries=None)', src)
        self.assertIn("need_limit=True", src)
        self.assertEqual(A.SECOND_READER_ONLY[0][:2], [2, 1])

    def test_not_latched_checked_before_a_new_edge(self):
        for f in (A.case_a, A.case_b, A.case_e):
            src = inspect.getsource(f)
            i = src.index("fail_reader(ctx, False)")
            self.assertLess(i, src.index("not latched"), f.__name__)
