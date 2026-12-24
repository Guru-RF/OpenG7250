"""The review of emu's count on 8fd028c8 (group D): rows that gated on record tx bit 4 bare never wrote tb's
simulated set, and the emulator's store is cleared at each test's end, so on an emu-keys image they stayed 'TX
locked'. Their gates go through t_emu_a3.tx_path (t_atu.setup through route_or_block), before any session starts
(SET_CALIBRATION gets 57 while one runs). Fakes and source order, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest
from unittest import mock

from testbench import core, t_atu, t_b5_more, t_b7, t_b9, t_m3_caps, t_mgmt, t_p2, t_radio_bodies, t_setip

BARE = (">> 4 & 1", ">> 4) & 1", "tx_bit4(")


def body(fn):
    return inspect.getsource(fn)


class Helpers(unittest.TestCase):
    def test_tx_unlocked_is_tx_path(self):
        seen = []
        with mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: seen.append(h) or True):
            self.assertTrue(t_b5_more.tx_unlocked("ctx", "h"))
        self.assertEqual(seen, ["h"])

    def test_atu_setup_gates_through_route_or_block(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        calls = []

        def rob(c, rec, h):
            calls.append((rec, h))
            raise core.Blocked("pending")
        with mock.patch("testbench.t_b10_more.route_or_block", rob), \
                mock.patch.object(t_atu, "need_record", lambda c, h: {0x20: 0}):
            with self.assertRaises(core.Blocked):
                t_atu.setup(ctx, "h")
        self.assertEqual(calls, [({0x20: 0}, "h")])


class GatesBeforeTheSession(unittest.TestCase):
    """Each row's gate is tx_path (or tx_unlocked), called before its session starts; no bare bit-4 gate is left."""

    def order(self, fn, gate, start):
        src = body(fn)
        self.assertIn(gate, src, fn.__name__)
        self.assertLess(src.index(gate), src.index(start), fn.__name__)

    def test_b7_02_and_06(self):
        self.order(t_b7.t_b7_02, "tx_path(ctx, h)", "up(h, mode_class=1)")
        self.order(t_b7.t_b7_06, "tx_path(ctx, h)", "up(h, mode_class=1)")

    def test_b9_01(self):
        self.order(t_b9.t_b9_01, "tx_path(ctx, h)", "up(h, mode_class=1)")

    def test_b8_01_and_03(self):
        self.order(t_p2.t_b8_01, "unlocked = tx_path(ctx, h)", "h.start()")
        self.order(t_p2.t_b8_03, "unlocked = tx_path(ctx, h)", "up(h, mode_class=1)")

    def test_b5_21_before_the_management_socket(self):
        fn = next(f for f in vars(t_mgmt).values() if getattr(f, "__name__", "") == "t_b5_21")
        self.order(fn, "tx_path(ctx, h)", "with m(ctx) as c, Host(ctx.net) as h:")

    def test_b4_09(self):
        self.order(t_b5_more.t_b4_09, "tx_unlocked(ctx, h)", "rec = need_record(ctx, h)")

    def test_the_single_gate_rows(self):
        for fn, gate in ((t_m3_caps.t_a3_13, "tx_path(ctx, h)"), (t_setip.armed_case, "tx_path(ctx, a)"),
                         (t_radio_bodies.t_a1_24, "tx_path(ctx, h)"), (t_radio_bodies.t_a1_25, "tx_path(ctx, h)")):
            self.assertIn(gate, body(fn), fn.__name__)

    def test_no_bare_bit_4_gate_left_in_them(self):
        fns = [t_b7.t_b7_02, t_b7.t_b7_06, t_b9.t_b9_01, t_p2.t_b8_01, t_p2.t_b8_03, t_m3_caps.t_a3_13,
               t_setip.armed_case, t_radio_bodies.t_a1_24, t_radio_bodies.t_a1_25, t_atu.setup, t_b5_more.tx_unlocked]
        for fn in fns:
            src = body(fn)
            gates = [line for line in src.split("\n") if line.strip().startswith(("if ", "unlocked =", "locked ="))
                     and any(b in line for b in BARE)]
            self.assertEqual(gates, [], fn.__name__)

    def test_b7_06_keeps_its_session_alive_across_the_log_read(self):
        self.assertIn("with KeptAlive(h), Mgmt(ctx.net) as c:", body(t_b7.t_b7_06))


if __name__ == "__main__":
    unittest.main()
