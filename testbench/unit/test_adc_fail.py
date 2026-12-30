"""The failed-reading row (t_adc_fail; openg7250, 30 Dec; emu c06551d6's adc.stall): its points and its blocking. No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest

from testbench import core, t_adc_fail as A


def ctx(fixtures=(), **params):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    c.params = dict(params)
    return c


class Points(unittest.TestCase):
    def test_held(self):
        rec = {"state": "held", "held_signal": "forward", "held_at_us": 5_000_000, "sticky": False, "holds": 1}
        self.assertTrue(A.held_point(rec, False)[0])
        self.assertFalse(A.held_point(rec, True)[0], "sticky not as asked")
        self.assertTrue(A.held_point(dict(rec, state="ended", end_by="clear"), False)[0])
        for kw in (dict(state="armed"), dict(state="none"), dict(held_at_us=None), dict(held_signal="supply")):
            self.assertFalse(A.held_point(dict(rec, **kw), False)[0], kw)

    def test_reaction(self):
        regs = {"safety": 1, "code": 9, "class": 2}
        ts = A.UNKEY_FAULT << 16
        r = A.reaction_point(1_000_000, 1_008_000, "rf.log rf 0", regs, ts, 9)
        self.assertTrue(all(ok for _, ok, _ in r), r)
        r = A.reaction_point(1_000_000, 1_010_001, "rf.log rf 0", regs, ts, 9)
        self.assertEqual([ok for _, ok, _ in r], [False, True, True], "10.001 ms: over the bound")
        self.assertFalse(A.reaction_point(1_000_000, None, "none", regs, ts, 9)[0][1])
        self.assertFalse(A.reaction_point(1_000_000, 999_000, "x", regs, ts, 9)[0][1], "RF off before the hold")
        self.assertFalse(A.reaction_point(1_000_000, 1_001_000, "x", dict(regs, code=19), ts, 9)[1][1])
        self.assertFalse(A.reaction_point(1_000_000, 1_001_000, "x", dict(regs, **{"class": 1}), ts, 9)[1][1])
        self.assertFalse(A.reaction_point(1_000_000, 1_001_000, "x", regs, ts | 1, 9)[2][1], "still keyed")
        self.assertFalse(A.reaction_point(1_000_000, 1_001_000, "x", regs, 2 << 16, 9)[2][1], "reason 2")
        self.assertTrue(A.reaction_point(1_000_000, 1_001_000, "x", dict(regs, code=11), ts, 11)[1][1], "spec's code")

    def test_unkey_by_limit_sensor_or_fault(self):
        """openg7250, 30 Dec (spec 604f2bc3, 2205d4bd; T-A3-84 (a)'s rule): reason 4 with limit id 9 and LIMIT_STATUS
        bit 25, or reason 5; reason 4 with another id or without the bit fails."""
        lim = (A.LIMIT_SENSOR_ID << 24) | (A.UNKEY_LIMIT << 16)
        bit = 1 << A.LIMIT_SENSOR_BIT
        self.assertEqual(A.LIMIT_SENSOR_BIT, 25)
        self.assertTrue(A.unkey_by(lim, bit)[0])
        self.assertTrue(A.unkey_by(A.UNKEY_FAULT << 16, 0)[0])
        self.assertFalse(A.unkey_by(lim, 0)[0], "the bit not set")
        self.assertFalse(A.unkey_by(lim, None)[0], "LIMIT_STATUS not read")
        self.assertFalse(A.unkey_by((2 << 24) | (A.UNKEY_LIMIT << 16), bit)[0], "the SWR limit, not LIMIT_SENSOR")
        self.assertFalse(A.unkey_by(lim | 1, bit)[0], "still keyed")
        self.assertFalse(A.unkey_by(2 << 16, bit)[0], "the keyed timeout")
        r = A.reaction_point(1_000_000, 1_001_000, "x", {"safety": 1, "code": 9, "class": 2}, lim, 9, ls=bit)
        self.assertTrue(r[2][1], r[2])

    def test_refused_and_keyed(self):
        self.assertTrue(A.refused_point(0x00050000)[0])
        self.assertFalse(A.refused_point(0x00050001)[0])
        self.assertFalse(A.refused_point(None)[0])
        self.assertTrue(A.keyed_point(1)[0])
        self.assertFalse(A.keyed_point(0)[0])
        self.assertFalse(A.keyed_point(None)[0])

    def test_fail_code_param(self):
        self.assertEqual(A.fail_code(ctx()), 9)
        self.assertEqual(A.fail_code(ctx(adc_fail_code=11)), 11)


class Body(unittest.TestCase):
    def test_blocked_without_the_fixture(self):
        with self.assertRaises(core.Blocked) as e:
            A.adc_fail_body(ctx(("hw.trace", "rf.log")))
        self.assertIn("needs adc.stall", str(e.exception))

    def test_the_arm_in_emus_form(self):
        """emu c06551d6: {signal: forward, keyed: true} (sticky as the case), {read: true}, {clear: true}; no
        provisional channel or at_us form."""
        src = inspect.getsource(A.one_case)
        self.assertIn('ctx.fixture(ADC_STALL, signal="forward", keyed=True, sticky=sticky)', src)
        self.assertIn("ctx.fixture(ADC_STALL, read=True)", src)
        self.assertIn("ctx.fixture(ADC_STALL, clear=True)", src)
        self.assertNotIn("channel=", src)

    def test_order(self):
        """RF on before the arm; the reaction read after the bound; the next key, (sticky) still refused later, the
        clear, still refused; the RESTART; keyed again."""
        src = inspect.getsource(A.one_case)
        self.assertIn("regs, ts, ls = state(h), read(h, TX_STATE), read(h, LIMIT_STATUS)", src)
        self.assertIn("reaction_point(held_us, off, how, regs, ts, code, ls=ls)", src)
        keys = ("wait_rf_on(ctx, p)", "ctx.fixture(ADC_STALL, signal=", "p.o.idle(FAIL_BOUND_MS / 1000 + 0.05)",
                "refused = edge()", "still = (edge(), state(h).get(\"code\"))", "ctx.fixture(ADC_STALL, clear=True)",
                "after_clear = edge()", "restart(ctx,", "ok, d = keyed_point(read(h, TX_STATE))")
        i = [src.index(k) for k in keys]
        self.assertEqual(i, sorted(i), list(zip(keys, i)))
        self.assertEqual(inspect.getsource(A.adc_fail_body).count("for sticky in (False, True):"), 1)

    def test_not_registered_yet(self):
        from testbench.core import REGISTRY
        self.assertFalse(any(getattr(f, "__module__", "") == "testbench.t_adc_fail" for f in REGISTRY.values()))


if __name__ == "__main__":
    unittest.main()
