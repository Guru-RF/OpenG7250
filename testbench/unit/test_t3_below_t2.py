"""0138 (accepted 13 Dec): T-A3-03's case, a LIMIT_PA_TEMP below T2 lowers T2 and T1 in force (t3_below_t2). A fake
radio with the PA temperature rows, with and without 0138. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_a3_emu as A


class Radio:
    """T1 50, T2 60, T3 persistent 70 degC; follow: T2 and T1 follow a lower T3 (0138)."""

    def __init__(self, follow=True, arm_ok=True):
        self.follow, self.arm_ok = follow, arm_ok
        self.t3, self.temp, self.ptt, self.keyed, self.tripped = 70_000, 25_000, False, False, False

    def rows(self):
        t2 = min(60_000, self.t3) if self.follow else 60_000
        t1 = min(50_000, t2) if self.follow else 50_000
        if self.temp >= self.t3:
            self.keyed, self.tripped = False, True
        reduce = self.temp >= t2
        return reduce, int(self.temp >= t1 or reduce)

    def tx_state(self):
        reduce, _ = self.rows()
        return int(self.keyed) | int(reduce) << 2 | (A.PA_TEMP_ID if self.tripped else 0) << 24

    def write(self, pairs, *a):
        reg, v = pairs[0]
        self.t3 = v or 70_000
        return [("ans", self.t3)]

    def set_ptt(self, on):
        if on and not self.ptt and self.temp < self.t3 - 5_000:
            self.keyed, self.tripped = True, False
        if not on:
            self.keyed = False
        self.ptt = on


def run(radio, fixtures=("sensor.set",)):
    ctx = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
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


if __name__ == "__main__":
    unittest.main()
