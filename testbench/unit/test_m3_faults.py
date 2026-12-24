"""T-A3-04 and T-A3-23 (A3.5 "Clearing") against a fake radio with a fake clock: each passes on a radio that follows
A3.5 and fails on one that ignores the hold-off, clears while the condition stands, or re-arms at a clear.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_atu as A, t_m3_faults as F
from testbench.p2 import TX_ARM, TX_ARM_STATE, TX_MODE_CLASS, TX_STATE, WR_CODE, WRITE_STATUS


class Radio:
    def __init__(self, broken=None):
        self.broken, self.now = broken, 0.0
        self.temp, self.armed, self.drop = 25_000, False, 0
        self.flags, self.code, self.entry = 0, 0, None
        self.ptt = False

    def sensor(self, name, value, **_):
        if name == "pa_temp_mc" and value is not None:
            self.temp = value
        if self.temp >= 100_000 and not self.flags:
            self.flags, self.code, self.entry = 1 << F.PA_OVERTEMP, F.PA_OVERTEMP, self.now
            if self.armed:
                self.armed, self.drop = False, 0x43 if self.broken == "dropid" else 6

    def write(self, pairs):
        out = []
        for a, v in pairs:
            if a == TX_ARM:
                self.armed = not self.flags
                out.append((TX_ARM_STATE, int(self.armed)))
            elif a == TX_MODE_CLASS:
                out.append((a, v))
            elif a == F.FAULT_CLEAR:
                gone = self.temp < 75_000 or self.broken == "standing"
                hold = self.now < (self.entry or 0) + 10 and self.broken != "hold"
                if v != self.code or not self.code:
                    out.append((WRITE_STATUS, a << 16 | WR_CODE["BAD_VALUE"]))
                elif hold or not gone:
                    out.append((WRITE_STATUS, a << 16 | WR_CODE["NOT_CLEARABLE"]))
                else:
                    self.flags = self.code = 0
                    if self.broken == "rearm":
                        self.armed = True
                    out.append((a, 0))
            else:
                val = {F.SAFETY_STATE: int(bool(self.flags)), F.FAULT_CODE: self.code, F.FAULT_FLAGS: self.flags,
                       F.FAULT_CLASS: 1 if self.flags else 0, TX_STATE: int(self.armed and self.ptt),
                       TX_ARM_STATE: int(self.armed) | self.drop << 16}.get(a)
                if val is not None:
                    out.append((a, val))
        return out


class FakeHost:
    def __init__(self, radio):
        self.r, self.running, self.hp_kw = radio, False, {}

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, *a, **k):
        pass

    def recv(self, *a, **k):
        return []

    def keepalive(self, **k):
        self.r.ptt = bool(k.get("ptt"))

    def write(self, pairs, timeout=0.3, radio=False):
        return self.r.write(pairs)

    def stop(self, *a, **k):
        pass


def run(fn, broken=None):
    radio = Radio(broken)
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["sensor.set", "power.cycle"]})

    def fixture(op, /, **a):
        if op == "sensor.set":
            radio.sensor(**a)
        return {}

    def wait_radio(o, s):
        radio.now += s
    ctx.fixture = fixture
    with mock.patch.object(F, "Host", lambda net: FakeHost(radio)), mock.patch.object(A, "Host", lambda net: FakeHost(radio)), \
            mock.patch.object(F, "wait_reachable", lambda *a, **k: 0.0), mock.patch.object(F, "wait_radio", wait_radio), \
            mock.patch.object(A, "need_record", lambda c, h: {0x20: 1 << 4}), \
            mock.patch.object(A, "need_token", lambda c, h, p=None: 5), \
            mock.patch.object(A.Owner, "idle", lambda self, s: None), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


class Clearing(unittest.TestCase):
    def test_a3_04(self):
        self.assertEqual(run(F.t_a3_04)["status"], "pass", run(F.t_a3_04))
        for b in ("standing", "rearm"):
            self.assertEqual(run(F.t_a3_04, b)["status"], "fail", b)

    def test_a3_23(self):
        self.assertEqual(run(F.t_a3_23)["status"], "pass")
        self.assertEqual(run(F.t_a3_23, "hold")["status"], "fail")


    def test_a3_31(self):
        self.assertEqual(run(F.t_a3_31)["status"], "pass")
        self.assertEqual(run(F.t_a3_31, "dropid")["status"], "fail")


class PaFilterTimes(unittest.TestCase):
    """fw-m3, 14 Dec (ek32): T1-T4 act on the filtered PA temperature (Table A3-2, P-SEN-4 = 5 s in tb's simulated
    set): from 25 degC, T3 (70) is crossed after about 15.8 s, T2 (60) at 65 degC after about 10.4 s."""

    def ctx(self, kind):
        from testbench import core
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": []})

    def test_the_crossings_on_the_emulator(self):
        from testbench.t_m3_faults import PaFilter
        f = PaFilter(self.ctx("emulator"), 25_000)
        self.assertEqual(f.tau, 5.0)
        self.assertAlmostEqual(f.to(72_000, 70_000), 15.8, delta=0.1)
        self.assertAlmostEqual(f.to(65_000, 60_000), 10.4, delta=0.1)
        self.assertIsNone(f.to(65_000, 70_000), "never reached")
        f.move(65_000, 1e6)
        self.assertAlmostEqual(f.v, 65_000)
        self.assertEqual(f.to(57_000, 70_000), 0.0, "already beyond on the way")

    def test_t_a3_68_keyed_case_a_part_with_the_filter(self):
        """fw-m3, 15 Dec (ek35): with P-SEN-4 filtering T3 is crossed keyed before T4: (2, 1) is right there."""
        import inspect
        from testbench import t_proposed
        src = inspect.getsource(t_proposed.t_a3_68)
        self.assertIn("if filter_tau_s(ctx) > 0:", src)
        self.assertLess(src.index("if filter_tau_s(ctx) > 0:"), src.index("one sample below T3 to above T4 while keyed: TRIP"))

    def test_off_on_the_model(self):
        from testbench.t_m3_faults import PaFilter
        f = PaFilter(self.ctx("refmodel"), 25_000)
        self.assertEqual((f.tau, f.to(72_000, 70_000)), (0.0, 0.0))
        f.move(72_000, 0.05)
        self.assertEqual(f.v, 72_000)


if __name__ == "__main__":
    unittest.main()
