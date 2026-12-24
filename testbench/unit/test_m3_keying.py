"""T-A3-08 and T-A3-16 (A3.1a) against a fake owner session that keys only on a PTT 0->1 edge under every condition:
each passes on it and fails on a broken one. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, t_m3_atu as A, t_m3_keying as K
from testbench.p2 import PORT_DISC, PORT_DUC, TX_ARM, TX_ARM_STATE, TX_ARM_TOKEN, TX_MODE_CLASS, TX_STATE

ARM_REJECT_PTT = 6


class Radio:
    """`broken`: "latch" (a held PTT keys once its condition clears), "retune" (a retune inside the band unkeys),
    "arm" (an arm with the PTT held is accepted)."""

    def __init__(self, broken=None):
        self.broken = broken
        self.armed, self.pa, self.eer, self.rate, self.f = False, True, False, 192, K.F_TX
        self.ptt, self.keyed, self.reason = False, False, 0

    def ok(self):
        inside = 14.0e6 <= self.f <= 14.35e6
        return self.armed and self.pa and not self.eer and self.rate in (0, 192) and inside

    def hp(self, ptt=False, duc0_hz=K.F_TX, **_):
        edge = ptt and not self.ptt
        if self.keyed and duc0_hz != self.f and self.broken == "retune":
            self.keyed, self.reason = False, 6
        self.f, self.ptt = duc0_hz, ptt
        if self.keyed and (not ptt or not self.ok()):
            self.keyed, self.reason = False, 1
        elif not self.keyed and ptt and self.ok() and (edge or self.broken == "latch"):
            self.keyed, self.reason = True, 0

    def packet(self, port, data):
        if port == PORT_DISC and data[4] == 0:
            self.pa = bool(data[58] & 1)
        elif port == PORT_DUC:
            self.eer, self.rate = bool(data[5] & 1), struct.unpack_from(">H", data, 14)[0]
        self.hp(self.ptt, self.f)

    def write(self, pairs):
        out = []
        for a, v in pairs:
            if a == TX_ARM:
                if self.ptt and self.broken != "arm":
                    out.append((TX_ARM_STATE, ARM_REJECT_PTT << 8))
                else:
                    self.armed = True
                    out.append((TX_ARM_STATE, 1))
            elif a == TX_MODE_CLASS:
                out.append((a, v))
            elif a == TX_STATE:
                out.append((a, int(self.keyed) | (A.SRC_PTT if self.keyed else 0) << 8 | self.reason << 16))
            elif a == TX_ARM_TOKEN:
                out.append((a, 5))
        return out


class FakeHost:
    def __init__(self, radio):
        self.r, self.running, self.hp_kw = radio, False, {}

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, port, data, kind="unicast"):
        self.r.packet(port, data)

    def recv(self, timeout=0.5, from_port=None):
        return []

    def drain(self, t=0.05):
        pass

    def keepalive(self, **kw):
        self.r.hp(**kw)

    def write(self, pairs, timeout=0.3, radio=False):
        return self.r.write(pairs)

    def stop(self, *a, **k):
        self.r.hp()
        self.r.armed = False  # a session end drops the arm (Table A3-1 event 2)


def run(fn, broken=None):
    radio = Radio(broken)
    ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
    mk = lambda net: FakeHost(radio)
    with mock.patch.object(K, "Host", mk), mock.patch.object(A, "Host", mk), \
            mock.patch.object(A, "need_record", lambda c, h: {0x20: 1 << 4}), \
            mock.patch.object(A, "need_token", lambda c, h, p=None: 5), \
            mock.patch.object(K, "need_token", lambda c, h, p=None: 5), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx), radio


def failed(r):
    return [c["name"] for c in r["checks"] if not c["ok"]]


class A3_08(unittest.TestCase):
    def test_follows_the_retune(self):
        r = run(K.t_a3_08)[0]
        self.assertEqual(failed(r), [])
        self.assertEqual(r["status"], "skip")  # whole: "followed" (the frequency in use) is a part

    def test_an_unkey_on_retune_fails(self):
        self.assertEqual(run(K.t_a3_08, "retune")[0]["status"], "fail")


class A3_16(unittest.TestCase):
    def test_edge_only_radio_has_no_failed_check_and_is_whole(self):
        r, _ = run(K.t_a3_16)
        self.assertEqual(failed(r), [])
        self.assertEqual(r["status"], "skip")  # the inhibit part
        self.assertIn("inhibit", r["reason"])

    def test_a_latching_radio_fails_every_condition(self):
        f = failed(run(K.t_a3_16, "latch")[0])
        for label in ("PA enable 0", "DUC0 outside", "EER standing", "a DUC rate refusal"):
            self.assertTrue(any(x.startswith(label) and "no key" in x for x in f), (label, f))

    def test_an_arm_with_the_ptt_held_fails(self):
        f = failed(run(K.t_a3_16, "arm")[0])
        self.assertTrue(any("PTT_ACTIVE" in x for x in f), f)


if __name__ == "__main__":
    unittest.main()
