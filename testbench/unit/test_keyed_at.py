"""T-A1-65's key probe (keyed_at): the TX_STATE push in 40 ms, else a read with the PTT held, so a late push under
host load is no false "not keyed" (run ca49d18). Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_mgmt
from testbench.p2 import PORT_REG, TX_STATE, regs


class H:
    def __init__(self, push):
        self.push, self.sent = push, []

    def keepalive(self, **k):
        self.sent.append(k.get("ptt"))

    def recv(self, t, port=None):
        if port == PORT_REG and self.push is not None:
            v, self.push = self.push, None
            return [(PORT_REG, regs([(TX_STATE, v)]), 0.0)]
        return []


class KeyedAt(unittest.TestCase):
    def test_the_push(self):
        with mock.patch("testbench.t_atu.tx_state", lambda h: self.fail("no read where the push came")):
            self.assertTrue(t_mgmt.keyed_at(H(1), 14.2e6))

    def test_no_push_a_read_with_the_ptt_held(self):
        h = H(None)
        with mock.patch("testbench.t_atu.tx_state", lambda h_: 1 if h_.sent[-1] else 0):
            self.assertTrue(t_mgmt.keyed_at(h, 14.35e6))
        self.assertEqual(h.sent, [True, True, False])
        with mock.patch("testbench.t_atu.tx_state", lambda h_: 0):
            self.assertFalse(t_mgmt.keyed_at(H(None), 14.35e6))


if __name__ == "__main__":
    unittest.main()
