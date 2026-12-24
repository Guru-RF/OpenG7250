"""0138 (accepted 13 Dec): T-A3-03's case, a LIMIT_PA_TEMP below T2 lowers T2 and T1 in force (t3_below_t2). A fake
radio with the PA temperature rows, with and without 0138. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_a3_emu as A


class Radio:
    """T1 50, T2 60, T3 persistent 70 degC; follow: T2 and T1 follow a lower T3 (0138)."""

    def __init__(self, follow=True, arm_ok=True, tau=0.0, reduce_from_t1=False):
        self.follow, self.arm_ok, self.tau, self.reduce_from_t1 = follow, arm_ok, tau, reduce_from_t1
        self.t3, self.temp, self.ptt, self.keyed, self.tripped = 70_000, 25_000, False, False, False
        self.f, self.t = 25_000.0, 0.0  # the filtered temperature (first order, tau s; 0: none), radio seconds

    def advance(self, s):
        import math
        self.t += s
        self.f = self.temp if not self.tau else self.temp + (self.f - self.temp) * math.exp(-s / self.tau)

    def filt(self):
        return self.temp if not self.tau else self.f

    def rows(self):
        t2 = min(60_000, self.t3) if self.follow else 60_000
        t1 = min(50_000, t2) if self.follow else 50_000
        f = self.filt()
        if f >= self.t3:
            self.keyed, self.tripped = False, True
        reduce = f >= (t1 if self.reduce_from_t1 else t2)
        return reduce, int(f >= t1 or reduce)

    def tx_state(self):
        reduce, _ = self.rows()
        return int(self.keyed) | int(reduce) << 2 | (A.PA_TEMP_ID if self.tripped else 0) << 24

    def write(self, pairs, *a):
        reg, v = pairs[0]
        self.t3 = v or 70_000
        return [("ans", self.t3)]

    def set_ptt(self, on):
        if on and not self.ptt and self.filt() < self.t3 - 5_000:
            self.keyed, self.tripped = True, False
        if not on:
            self.keyed = False
        self.ptt = on


def run(radio, fixtures=("sensor.set",), kind="refmodel"):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    h = mock.MagicMock()
    h.__enter__.return_value = h
    h.write.side_effect = radio.write

    class Owner:
        def __init__(self, c, hh):
            pass

        def setup(self, mc):
            if not radio.arm_ok:
                raise core.Skip("arm not accepted")

        def set(self, ptt=False, **k):
            radio.set_ptt(ptt)

        def idle(self, s):
            radio.advance(s)
            radio.rows()

    def sensors(c, pa_temp_mc):
        radio.temp = pa_temp_mc

    def read(hh, r):
        return radio.rows()[1] << A.PA_TEMP_ID if r == A.LIMIT_STATUS else 0

    with contextlib.ExitStack() as st:
        for p in (mock.patch.object(A, "Host", lambda net: h), mock.patch.object(A, "read", read),
                  mock.patch.object(A, "value", lambda ans, r: ans[0][1]),
                  mock.patch("testbench.t_m3_atu.Owner", Owner), mock.patch("testbench.t_m3_faults.sensors", sensors),
                  mock.patch("testbench.t_atu.tx_state", lambda hh: radio.tx_state())):
            st.enter_context(p)
        A.t3_below_t2(ctx, 70_000)
    return ctx


def failed(ctx):
    return [c["name"] for c in ctx.checks if not c["ok"]]


class T3BelowT2(unittest.TestCase):
    def test_a_radio_following_0138_passes(self):
        ctx = run(Radio())
        self.assertEqual((failed(ctx), ctx.parts), ([], []))
        self.assertGreaterEqual(len(ctx.checks), 6)

    def test_a_radio_that_skips_the_reduce_row_fails_at_t3(self):
        ctx = run(Radio(follow=False))
        self.assertTrue(any("no row skipped" in n for n in failed(ctx)), failed(ctx))

    def test_without_sensor_set_a_part(self):
        ctx = run(Radio(), fixtures=())
        self.assertTrue(ctx.parts and "sensor.set" in ctx.parts[0])
        self.assertEqual(ctx.checks, [])

    def test_not_armed_a_part(self):
        ctx = run(Radio(arm_ok=False))
        self.assertTrue(ctx.parts and "not armed" in ctx.parts[0])

    def test_a_persistent_t3_not_above_the_case_s_t3_is_a_part(self):
        ctx = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": ["sensor.set"]})
        A.t3_below_t2(ctx, 55_000)
        self.assertTrue(ctx.parts and "not above" in ctx.parts[0])


class Filtered(unittest.TestCase):
    """fw-m3 (13 Dec, emu's run on 736638d5): the image acts on the filtered PA temperature (P-SEN-4 5000 ms): from
    25 degC, 52.5 degC reaches T1 50 after 12 s; the old 0.15 s steps saw no WARN. On the emulator each step is held up
    to a first-order bound (x 1.5)."""

    def test_the_emulator_s_5_s_filter_passes_and_takes_its_time(self):
        r = Radio(tau=5.0)
        ctx = run(r, kind="emulator")
        self.assertEqual((failed(ctx), ctx.parts), ([], []))
        self.assertGreater(r.t, 12.0 + 15.0)  # the rise to T1, the hold, the rise past T3, the restored hold
        self.assertTrue(any("time constant 5 s" in n for n in ctx.notes), ctx.notes)

    def test_the_first_order_times_fw_m3_gave(self):
        self.assertAlmostEqual(A.cross_s(5.0, 25_000, 52_500, 50_000), 12.0, places=1)
        self.assertAlmostEqual(A.cross_s(5.0, 25_000, 55_000, 50_000), 9.0, places=1)
        self.assertEqual(A.cross_s(0.0, 25_000, 52_500, 50_000), 0.0)
        self.assertEqual(A.cross_s(5.0, 25_000, 55_000, 55_000), float("inf"))
        self.assertAlmostEqual(A.bound_s(5.0, 25_000, 52_500, 50_000), 1.5 * 11.99 + A.ROW_S, places=1)

    def test_a_reduce_between_t1_and_t3_fails_on_the_emulator(self):
        ctx = run(Radio(tau=5.0, reduce_from_t1=True), kind="emulator")
        self.assertTrue(any("no REDUCE" in n for n in failed(ctx)), failed(ctx))

    def test_a_filter_slower_than_the_bound_fails_not_hangs(self):
        r = Radio(tau=20.0)
        ctx = run(r, kind="emulator")
        self.assertTrue(any("WARN (LIMIT_STATUS bit 3) within" in n for n in failed(ctx)), failed(ctx))
        self.assertLess(r.t, 200)

    def test_the_old_follow_fault_still_fails_on_the_emulator(self):
        ctx = run(Radio(tau=5.0, follow=False), kind="emulator")
        self.assertTrue(any("no row skipped" in n for n in failed(ctx)), failed(ctx))

    def test_the_model_has_no_filter_no_long_holds(self):
        r = Radio()
        run(r)
        self.assertLess(r.t, 3.0)

    def test_p_sen4_ms_in_params(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        ctx.params = {"p_sen4_ms": 2000}
        self.assertEqual(A.filter_tau_s(ctx), 2.0)


class Timeout(unittest.TestCase):
    def test_the_rows_radio_time_fits_its_timeout(self):
        # emu's 1aa884f7 run: the default 30 s of emulated time ended the row 11.85 s into the WARN step
        import json
        from pathlib import Path as P
        from testbench.t_m3_faults import NORMAL
        cat = json.loads((P(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        rows = cat["tests"] if isinstance(cat, dict) else cat
        timeout = next(x for x in rows if x.get("id") == "T-A3-03").get("timeout_s", 30)
        tau, cold, t1, t2 = 5.0, NORMAL["pa_temp_mc"], A.T1_MC, A.T2_MC
        t3 = (t1 + t2) // 2
        warm, mid = (t1 + t3) // 2, (t3 + t2) // 2
        hot = t3 + (t3 - warm)
        need = (A.bound_s(tau, cold, warm, t1) + 3 * tau + A.bound_s(tau, t1, hot, t3) + A.bound_s(tau, hot, cold, t1)
                + A.bound_s(tau, cold, mid, t3))
        self.assertGreater(need, 30)
        self.assertGreaterEqual(timeout, 2 * need)


if __name__ == "__main__":
    unittest.main()
