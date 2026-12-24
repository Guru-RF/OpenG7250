"""fw-m2 (5 Dec, relayed by openg7250): the owner gets a register snapshot every 1 s and pushes on change (token, arm
state, link, watchdog). The checks that judged "no register packet" or "no token push" in a running session tell
a snapshot from what they judge: T-B8-07 (an answer names the written addresses), the RUN-cleared stream check
(stream ports only), T-A3-47's TX_ARM = 0 and C-3 cases (a new token is another value). Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_p2, t_unarmed
from testbench.core import Ctx
from testbench.p2 import KEYED_TIMEOUT, PORT_REG, TX_ARM_STATE, TX_ARM_TOKEN, WATCHDOG_STATE, regs

TOK = 0x12345678
SNAPSHOT = regs([(TX_ARM_TOKEN, TOK), (TX_ARM_STATE, 0), (WATCHDOG_STATE, 2)])


class H:
    """An owner whose register port carries the 1 s snapshot in every window, and answers what `answers` says."""

    def __init__(self, answer_padding=False, new_token=False):
        self.answer_padding, self.new_token = answer_padding, new_token

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def start(self, *a, **k):
        pass

    def stop(self, *a, **k):
        pass

    def drain(self, *a):
        pass

    def keepalive(self, **k):
        pass

    def send(self, port, data, kind="unicast"):
        pass

    def recv(self, timeout=0.5, from_port=None, until=None):
        got = [(PORT_REG, SNAPSHOT, 0.0)]
        if self.answer_padding:
            got.append((PORT_REG, regs([(0xFFFF, 5)]), 0.0))
        return [g for g in got if from_port in (None, g[0])]

    def recv_alive(self, timeout, from_port=None, every=0.1):
        snap = regs([(TX_ARM_TOKEN, TOK + 1 if self.new_token else TOK)])
        return [(PORT_REG, snap, 0.0)]

    def write(self, pairs, timeout=0.3, radio=False):
        a = pairs[0][0]
        return [(KEYED_TIMEOUT, pairs[0][1])] if a == KEYED_TIMEOUT else [(TX_ARM_STATE, 0)] if a == 0x0201 else []


def run_b8_07(h):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
    with mock.patch.object(t_p2, "host", lambda c: h), mock.patch.object(t_p2, "idle", lambda h: None), \
            mock.patch.dict(core.REGISTRY, {"T-X": t_p2.t_b8_07}):
        return core.run_one("T-X", ctx)


class B8_07(unittest.TestCase):
    def test_a_snapshot_is_no_answer(self):
        self.assertEqual(run_b8_07(H())["status"], "pass")

    def test_an_answer_naming_the_padding_fails(self):
        self.assertEqual(run_b8_07(H(answer_padding=True))["status"], "fail")


class ArmZero(unittest.TestCase):
    def go(self, new_token):
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(t_unarmed, "state", lambda a: 0), mock.patch.object(t_unarmed, "token", lambda a: TOK):
            t_unarmed.arm_zero(ctx, H(new_token=new_token), 0, TOK)
        return {c["name"]: c["ok"] for c in ctx.checks}

    def test_the_snapshot_repeating_the_token_is_no_push(self):
        got = self.go(False)
        self.assertTrue(all(got.values()), got)

    def test_a_new_token_is_one(self):
        got = self.go(True)
        self.assertFalse(got["TX_ARM = 0 while not armed: no TX_ARM_TOKEN push of a new token"])


if __name__ == "__main__":
    unittest.main()
