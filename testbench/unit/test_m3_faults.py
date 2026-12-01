"""T-A3-04 and T-A3-23 (A3.5 "Clearing") against a fake radio with a fake clock: each passes on a radio that follows
A3.5 and fails on one that ignores the hold-off, clears while the condition stands, or re-arms at a clear.
No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
