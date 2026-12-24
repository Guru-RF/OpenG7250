"""T-B5-12's 100 Mbit/s part (fw's bench proposal B8-SS-d, 6 Dec 2026): with no session a STREAM_STATUS write is
answered 0x09090909 with NOT_OWNER; a session (General, run, no DDC-specific) gives DDC0 reason 1 and no byte 9; after
the run bit is cleared 9s again. A fake radio; no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_b5_more as B
from testbench.core import Ctx
from testbench.p2 import PORT_DISC, PORT_HP, PORT_REG, WRITE_STATUS, parse_regs, regs

SESSION = 0x02020001  # DDC0 reason 1, DUC0 and the microphone 2, wideband 2


class Radio:
    def __init__(self, broken=None):
        self.broken, self.run, self.out = broken, False, []

    def value(self):
        if self.broken == "no9":
            return 0x01010101 if not self.run else SESSION
        return SESSION if self.run else B.ALL_9

    def packet(self, port, data):
        if port == PORT_DISC:
            return
        if port == PORT_HP:
            self.run = bool(data[4] & 1)
            return
        if port == PORT_REG:
            reason = 2 if self.run else (2 if self.broken == "readonly" else 3)
            self.out.append((PORT_REG, regs([(B.STREAM_STATUS, self.value()),
                                             (WRITE_STATUS, B.STREAM_STATUS << 16 | 1 << 8 | reason)]), 0.0))


class FakeHost:
    def __init__(self, radio):
        self.r, self.running = radio, False

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, port, data, kind="unicast"):
        self.r.packet(port, data)

    def recv(self, secs, port=None):
        out, self.r.out = self.r.out, []
        return [x for x in out if port is None or x[0] == port]

    def recv_alive(self, secs, port=None):
        return self.recv(secs, port)

    def stop(self, settle=0.05):
        self.send(PORT_HP, B.high_priority(run=False))
        self.running = False


def run(radio):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": []})
    with mock.patch.object(B, "Host", lambda net: FakeHost(radio)):
        B.run_bit_9s(ctx)
    return [c["name"] for c in ctx.checks if not c["ok"]], ctx


class RunBit9s(unittest.TestCase):
    def test_the_parse_of_the_fake(self):
        self.assertEqual(parse_regs(regs([(B.STREAM_STATUS, B.ALL_9)]))[0], (B.STREAM_STATUS, B.ALL_9))

    def test_a_correct_radio_passes(self):
        bad, ctx = run(Radio())
        self.assertEqual(bad, [])
        self.assertEqual(len(ctx.checks), 4)

    def test_no_9s_fails_both_ends(self):
        bad, _ = run(Radio("no9"))
        self.assertEqual(bad, ["100 Mbit/s, no session: a STREAM_STATUS write is answered 0x09090909 (run bit clear; "
                               "Table B8-3)",
                               "after the run bit is cleared: a STREAM_STATUS write is answered 0x09090909 again"])

    def test_read_only_before_not_owner_fails(self):
        bad, _ = run(Radio("readonly"))
        self.assertEqual(bad, ["100 Mbit/s, no session: the write gets WRITE_STATUS NOT_OWNER (no owner; B8.4)"])


class Recomputed9s(unittest.TestCase):
    """fw-m4's B8-SS-d: back at 100 Mbit/s with no run, after the slow link's 8s, STREAM_STATUS reads 9s again."""

    def go(self, radio):
        ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": []})
        with mock.patch.object(B, "Host", lambda net: FakeHost(radio)):
            B.recomputed_9s(ctx)
        return ctx

    def test_9s_pass(self):
        ctx = self.go(Radio())
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        self.assertIn("reason order 10, 8, 9", ctx.checks[0]["name"])
        self.assertTrue(any("reason 10" in n for n in ctx.notes))

    def test_still_8s_fail(self):
        class Stuck8(Radio):
            def value(self):
                return B.ALL_8
        self.assertEqual([c["ok"] for c in self.go(Stuck8()).checks], [False])


if __name__ == "__main__":
    unittest.main()
