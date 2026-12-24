"""T-B10-04 (B10.2 item 4; spec 7c8cb34's relabel): the PTT crossing the arm confirmation, judged on a fake radio whose
confirmation comes `delay` after the arm write (the model's --arm-confirm-delay-ms); without the option a part.
Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b10_more as b10
from testbench.core import Ctx
from testbench.p2 import PORT_REG, TX_ARM, TX_ARM_STATE, regs


class Radio:
    """Armed state, keyed state and a PTT edge rule; `keys_at_confirmation`: a broken radio that keys on a PTT already
    1 when the confirmation comes."""

    def __init__(self, delayed=True, keys_at_confirmation=False):
        self.armed, self.keyed, self.ptt, self.pending = False, False, False, False
        self.delayed, self.bad = delayed, keys_at_confirmation

    def arm(self, v):
        if v == 0:
            self.armed = self.pending = False
            return 0
        if self.ptt:
            return 6 << 8  # PTT_ACTIVE
        if self.delayed:
            self.pending = True
            return 0
        self.armed = True
        return 1

    def confirm(self):
        if self.pending:
            self.pending, self.armed = False, True
            if self.ptt and self.bad:
                self.keyed = True
            return [1]
        return []

    def set_ptt(self, p):
        if p and not self.ptt and self.armed:
            self.keyed = True
        if not p:
            self.keyed = False
        self.ptt = p


def run(delay_ms, radio):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "kind": "refmodel", "model": {"arm_confirm_delay_ms": delay_ms}})

    class O:
        hp = {}

        def set(self, ptt=False, **k):
            radio.set_ptt(ptt)

        def idle(self, s):
            radio.confirm()

    class H:
        def __init__(self, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def stop(self, *a, **k):
            pass

        def send(self, port, data, kind="unicast"):
            self.answer = radio.arm(int.from_bytes(data[6:10], "big"))

        def recv(self, t, port=None):
            return [(PORT_REG, regs([(TX_ARM_STATE, v)]), 0.0) for v in [self.answer] + radio.confirm()]
    with mock.patch.object(b10, "Host", H), mock.patch.object(b10, "unarmed_owner", lambda c, h: O()), \
            mock.patch.object(b10, "token", lambda h: 0), mock.patch.object(b10, "arm", lambda h, v: radio.arm(v)), \
            mock.patch.object(b10, "arm_state", lambda h: int(radio.armed)), \
            mock.patch("testbench.t_atu.tx_state", lambda h: int(radio.keyed)), \
            mock.patch.dict(core.REGISTRY, {"T-X": b10.t_b10_04}):
        return core.run_one("T-X", ctx)


class B10_04(unittest.TestCase):
    def test_the_crossing_judged_with_the_delay(self):
        r = run(50, Radio())
        self.assertEqual(r["status"], "pass", r)

    def test_a_radio_that_keys_at_confirmation_fails(self):
        self.assertEqual(run(50, Radio(keys_at_confirmation=True))["status"], "fail")

    def test_without_the_delay_a_part(self):
        r = run(0, Radio(delayed=False))
        self.assertEqual(r["status"], "skip")
        self.assertIn("--arm-confirm-delay-ms", r["reason"])


if __name__ == "__main__":
    unittest.main()
