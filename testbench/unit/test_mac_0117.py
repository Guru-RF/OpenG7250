"""T-B3-35 (0117): the MAC fallback, judged on a fake model: a fallback that is not locally administered unicast,
one that changes at a RESTART, or one not logged with the rejected value fails; a usable address must be used as
it is. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import core, t_setip
from testbench.core import Ctx

START = bytes.fromhex("020000007250")
FALLBACK = bytes.fromhex("02a1b2c3d4e5")


class Model:
    def __init__(self, fallback=FALLBACK, moves=False, logs=True):
        self.chip, self.mac, self.log, self.starts = START, START, [], 0
        self.fallback, self.moves, self.logs = fallback, moves, logs

    def start(self):
        self.starts += 1
        c = self.chip
        if c in (bytes(6), b"\xff" * 6) or c[0] & 1:
            self.mac = bytes([self.fallback[0]]) + self.fallback[1:5] + bytes([self.fallback[5] ^ (self.starts if self.moves else 0)])
            if self.logs:
                self.log.append(f"network: CH394 MAC {c.hex(':')} not usable, fallback {self.mac.hex(':')} used (0117)")
        else:
            self.mac = c


def run(model):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["ch394.mac"]})

    def fixture(op, /, **a):
        assert op == "ch394.mac", op
        model.chip = bytes.fromhex(a["mac"])
        return {}
    ctx.fixture = fixture

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield None
        model.start()
    with mock.patch.object(t_setip, "mac_of", lambda c: model.mac), \
            mock.patch.object(t_setip, "log_mark", lambda c, s: len(model.log)), \
            mock.patch.object(t_setip, "log_since", lambda c, s, n: model.log[n:]), \
            mock.patch.object(t_setip, "wait_reachable", lambda *a, **k: 0.0), \
            mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
            mock.patch("testbench.t_update.updating", updating), \
            mock.patch.dict(core.REGISTRY, {"T-X": t_setip.t_b3_35}):
        return core.run_one("T-X", ctx)


class B3_35(unittest.TestCase):
    def test_a_model_of_0117_passes(self):
        r = run(Model())
        self.assertEqual(r["status"], "pass", r)

    def test_a_group_or_universal_fallback_fails(self):
        self.assertEqual(run(Model(fallback=bytes.fromhex("03a1b2c3d4e5")))["status"], "fail")
        self.assertEqual(run(Model(fallback=bytes.fromhex("00a1b2c3d4e5")))["status"], "fail")

    def test_a_fallback_that_moves_or_is_not_logged_fails(self):
        self.assertEqual(run(Model(moves=True))["status"], "fail")
        self.assertEqual(run(Model(logs=False))["status"], "fail")


if __name__ == "__main__":
    unittest.main()
