"""Five rows that skipped on the emulator in the 660a2a4e count, judged with emu's fixtures (openg7250's go, 27 Dec):
T-A3-13's keyed timeout from key.log, T-A3-51's SEND by seq, T-B11-13's edges from key.log hp, and the LIMIT_INHIBIT
push of T-B8-01 and T-B9-04 by sensor.set. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import os
import struct
import tempfile
import unittest
from unittest import mock

from testbench import core, p2, t_b5_more as B5, t_cw as CW, t_m3_caps as M, t_p2 as P


def ctx(fx=()):
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fx)})


class A3_13(unittest.TestCase):
    def run_(self, log):
        c = ctx(["key.log"])
        c.fixture = lambda op, **a: {}
        with mock.patch("testbench.t_a3_81.keylog_read", lambda c_: log), \
                mock.patch("testbench.t_reset_rf.rf_off_guard_us", lambda c_: 30_000):
            M.keyed_timeout_from_keylog(c, 1_000_000)
        return c

    def test_from_the_last_taken_and_the_key_off(self):
        log = dict(hp=[dict(t_us=995_000), dict(t_us=1_040_000)], rf=[], has_rf=False,
                   key=[dict(t_us=1_575_000, on=0)])
        k = self.run_(log).checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("age 505.0 ms", k["detail"])
        self.assertIn("lag 40.0 ms", k["detail"])

    def test_late_fails_and_no_hp_is_a_part(self):
        log = dict(hp=[dict(t_us=995_000)], rf=[], has_rf=False, key=[dict(t_us=1_560_000, on=0)])
        self.assertFalse(self.run_(log).checks[-1]["ok"], "535 ms")
        c = self.run_(dict(hp=[], rf=[], key=[], has_rf=False))
        self.assertTrue(c.no_pass and c.parts)


class A3_51(unittest.TestCase):
    def trace(self, d, tr_same_us_after=True):
        ev, q = [], 0
        for p in ("PF6", "PC7", "PH11"):
            q += 1
            ev.append(dict(seq=q, t_us=100, kind="gpio", pin=p, level=1))
        for p in ("PF6", "PC7", "PH11"):
            q += 1
            ev.append(dict(seq=q, t_us=530_000, kind="gpio", pin=p, level=0))
        ev.append(dict(seq=q + (1 if tr_same_us_after else -3), t_us=530_000, kind="gpio", pin="PA10", level=1))
        f = os.path.join(d, "t.jsonl")
        with open(f, "w") as fh:
            fh.write("\n".join(json.dumps(e) for e in ev))
        return f

    def test_send_then_tr_by_seq(self):
        with tempfile.TemporaryDirectory() as d:
            c = ctx()
            c.trace_file = self.trace(d)
            CW.send_by_seq(c, [dict(kind="tr", t_us=530_000, value=0)], 500_000)
            self.assertEqual([k["ok"] for k in c.checks], [True, True], c.checks)
            c = ctx()
            c.trace_file = self.trace(d, tr_same_us_after=False)
            CW.send_by_seq(c, [dict(kind="tr", t_us=530_000, value=0)], 500_000)
            self.assertFalse(c.checks[0]["ok"], "the T/R write before the release's last line")

    def test_without_trace_a_part(self):
        c = ctx()
        CW.send_by_seq(c, [], 0)
        self.assertTrue(c.parts)


class B11_13(unittest.TestCase):
    def hp(self, vector):
        return [dict(t_us=1_000_000 + t * 1000, b4=1 | (b << 1)) for t, b in [(0, 0)] + vector]

    def test_judged_from_the_arrivals(self):
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="tr", t_us=1_070_000, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertTrue(any("28, 42 and 50" in p for p in c.parts))

    def test_a_bunched_delivery_is_the_benchs_part(self):
        c = ctx()
        v = [(t if t != 28 else 31, b) for t, b in B5.VECTOR]  # 28 arrived 11 ms after 20: accepted on arrival
        B5.b11_13_from_keylog(c, self.hp(v), [])
        self.assertTrue(c.no_pass and any("bench delivery" in p for p in c.parts), c.parts)

    def test_a_key_between_fails(self):
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="key", t_us=1_043_000, value=1),
              dict(kind="tr", t_us=1_070_000, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertFalse(next(k for k in c.checks if k["name"].startswith("nothing keys"))["ok"])


class Inhibit(unittest.TestCase):
    def test_the_push_found_and_the_supply_put_back(self):
        from testbench.t_proposed import LIMIT_INHIBIT
        c = ctx(["sensor.set"])
        sets = []
        c.fixture = lambda op, **a: sets.append(a["value"]) or {"t_us": 5_000}
        h = mock.MagicMock()
        push = struct.pack(">I", 7) + struct.pack(">HI", LIMIT_INHIBIT, 1 << P.LIMIT_SUPPLY_VOLTAGE_ID)
        h.recv.return_value = [(p2.PORT_REG, push, 0.0)]
        with mock.patch.object(P, "parse_regs", lambda d: [(LIMIT_INHIBIT, 1 << P.LIMIT_SUPPLY_VOLTAGE_ID)]):
            t, got, _ = P.supply_inhibit_push(c, h)
        self.assertEqual((t, got), (5_000, push))
        self.assertEqual(sets, [P.SUPPLY_LOW_MV, P.SUPPLY_OK_MV])


if __name__ == "__main__":
    unittest.main()
