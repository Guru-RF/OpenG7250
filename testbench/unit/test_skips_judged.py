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

    def test_rf_log_rf_0_preferred(self):  # gate 451: the rf lists before the key off less t_rf_off
        c = ctx(["key.log"])
        c.fixture = lambda op, **a: {}
        log = dict(hp=[dict(t_us=995_000)], rf=[], has_rf=False, key=[dict(t_us=1_575_000, on=0)])
        with mock.patch("testbench.t_a3_81.keylog_read", lambda c_: log), \
                mock.patch("testbench.t_reset_rf.rf_off_guard_us", lambda c_: 30_000):
            M.keyed_timeout_from_keylog(c, 1_000_000, [dict(kind="rf", t_us=1_501_000, value=0)])
        self.assertIn("age 506.0 ms (RF off from rf.log rf 0)", c.checks[-1]["detail"])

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
        # chain A's frame with the T/R bit cleared (emu 0b86cc4f: 0x10, 42 us after the release; or before it)
        t_frame = 530_042 if tr_same_us_after else 529_990
        ev.append(dict(seq=q + 2, t_us=t_frame, kind="gpio", pin="PA11", level=0))
        ev.append(dict(seq=q + 3, t_us=t_frame, kind="spi_byte", bus="SPI1", data="10"))
        ev.append(dict(seq=q + 4, t_us=t_frame, kind="gpio", pin="PA11", level=1))
        f = os.path.join(d, "t.jsonl")
        with open(f, "w") as fh:
            fh.write("\n".join(json.dumps(e) for e in ev))
        return f

    def test_send_then_tr_by_seq(self):
        with tempfile.TemporaryDirectory() as d:
            c = ctx()
            c.trace_file = self.trace(d)
            ev = [dict(kind="rf", t_us=500_000, value=0), dict(kind="tr", t_us=530_000, value=0)]
            CW.send_by_seq(c, ev, 0)
            self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
            self.assertIn("chain A's T/R bit cleared at 530042", c.checks[0]["detail"])
            self.assertIn("from the drive DAC 0, a lower bound", c.checks[2]["detail"])
            info = c.checks[1]
            self.assertTrue(info["name"].startswith("information (not judged)") and "P-SYS-8" in info["name"], info)
            self.assertIn("'PH11'", info["detail"])
            self.assertFalse(c.no_pass, "gate 518 N1: information, not a part")
            c = ctx()
            c.trace_file = self.trace(d, tr_same_us_after=False)
            CW.send_by_seq(c, ev, 0)
            self.assertFalse(c.checks[0]["ok"], "chain A's T/R frame before the release: none after it")
            c = ctx()
            c.trace_file = self.trace(d)
            CW.send_by_seq(c, [dict(kind="rf", t_us=501_000, value=0), dict(kind="tr", t_us=530_000, value=0)], 0)
            self.assertFalse(next(k for k in c.checks if "no earlier than t_rf_off" in k["name"])["ok"],
                             "29 ms after RF off: no tolerance (gate 451 F2)")
            c = ctx()
            c.trace_file = self.trace(d)
            CW.send_by_seq(c, [dict(kind="tr", t_us=530_000, value=0)], 0)
            self.assertTrue(c.no_pass and c.parts, "no RF off traced: a part")

    def test_without_trace_a_part(self):
        c = ctx()
        CW.send_by_seq(c, [], 0)
        self.assertTrue(c.parts)


class B11_13(unittest.TestCase):
    def hp(self, vector, shift=None):
        """The vector's arrivals in us from 1 s on (the first packet with the bit at 0); shift moves one packet."""
        out = [dict(t_us=1_000_000, b4=1)]
        for t, b in vector:
            us = 1_000_000 + t * 1000 + ((shift or {}).get(t, 0))
            out.append(dict(t_us=us, b4=1 | (b << 1)))
        return out

    def test_judged_in_us_and_the_60_edge_free(self):
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="rf", t_us=1_023_000, value=1),
              dict(kind="tr", t_us=1_070_000, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        info = [k for k in c.checks if "free band" in k["name"]]
        self.assertTrue(info and "distance 10000 us" in info[0]["detail"], c.checks)
        self.assertTrue(any("28, 42 and 50" in p for p in c.parts))

    def test_the_60_edge_judged_at_11_ms_or_more(self):
        c = ctx()
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR, {60: 1_200}), [dict(kind="tr", t_us=1_021_000, value=1)])
        k = next(k for k in c.checks if k["name"].startswith("the 60 ms edge keys"))
        self.assertFalse(k["ok"], "11.2 ms: accepted, and no key start after it")

    def test_a_start_at_the_release_us_is_outside(self):  # in us, no rounded 24.5 to 25.5 gap
        c = ctx()
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), [dict(kind="tr", t_us=1_025_000, value=1),
                                                     dict(kind="rf", t_us=1_024_000, value=1)])
        self.assertFalse(next(k for k in c.checks if k["name"].startswith("the 20 ms edge"))["ok"])
        self.assertFalse(next(k for k in c.checks if k["name"].startswith("nothing starts"))["ok"])

    def test_no_rf_before_the_25_release_the_42_edge_keys(self):  # fw-m4, 08e38ede: start 17.4 ms after the release
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="tr", t_us=1_042_400, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertTrue(any(k["name"].startswith("no RF on from the 25 ms release") for k in c.checks))
        self.assertFalse(any(k["name"].startswith("nothing starts") for k in c.checks))

    def test_no_rf_before_the_25_release_rf_on_after_fails(self):
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="tr", t_us=1_042_400, value=1),
              dict(kind="rf", t_us=1_044_000, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertFalse(next(k for k in c.checks if k["name"].startswith("no RF on"))["ok"])

    def test_no_rf_before_the_25_release_a_start_outside_the_42_press_fails(self):
        c = ctx()
        ev = [dict(kind="tr", t_us=1_021_000, value=1), dict(kind="tr", t_us=1_052_000, value=1)]
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR), ev)
        self.assertFalse(next(k for k in c.checks if k["name"].startswith("the 20 ms key did not reach RF"))["ok"])

    def test_a_bunched_delivery_is_the_benchs_part(self):
        c = ctx()
        B5.b11_13_from_keylog(c, self.hp(B5.VECTOR, {28: 2_500}), [])  # 28 at 10.5 ms: not ignored for sure
        self.assertTrue(c.no_pass and any("bench delivery" in p for p in c.parts), c.parts)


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
