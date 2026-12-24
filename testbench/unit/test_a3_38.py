"""T-A3-38 on the emulator (the A3 re-audit, 12 Dec): the RESTART while armed needs an arm, so on an image with TX
locked tb's simulated set is written first (tx_path), before the arm, as the keyed rows do. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_a3_emu as A, t_emu_a3 as E


class ArmedRestart(unittest.TestCase):
    def go(self, arm_state):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["power.cycle", "reset.wdt"]})
        order = []
        h = mock.MagicMock()
        h.__enter__.return_value = h
        h.write.side_effect = lambda pairs, *a: order.append(("write", pairs[0][0])) or []
        patches = [mock.patch.object(A, n, f) for n, f in (
            ("cycle", lambda *a: None), ("drop_is", lambda *a: None), ("arm_state", lambda c: 0),
            ("wait_reachable", lambda *a, **k: None), ("Host", lambda net: h), ("session", lambda h: []),
            ("read", lambda h, r: 0), ("need_token", lambda *a: 1), ("value", lambda ans, r: arm_state),
            ("pushed", lambda *a: order.append(("pushed",))))]
        patches += [mock.patch.object(E, "tx_path", lambda c, hh: order.append(("tx_path",)) or True),
                    mock.patch("testbench.t_update.secret", lambda c: b"s"),
                    mock.patch("testbench.t_update.updating", lambda c, s: contextlib.nullcontext()),
                    mock.patch.object(ctx, "fixture", lambda *a, **k: {})]
        with contextlib.ExitStack() as st:
            for p in patches:
                st.enter_context(p)
            A.t_a3_38(ctx)
        return ctx, order

    def test_the_set_written_before_the_arm(self):
        ctx, order = self.go(1)
        self.assertEqual(order[0], ("tx_path",))
        self.assertIn(("write", A.TX_ARM), order)
        self.assertLess(order.index(("tx_path",)), order.index(("write", A.TX_ARM)))
        self.assertIn(("pushed",), order)
        self.assertEqual(ctx.parts, [])

    def test_an_arm_still_refused_is_a_part(self):
        ctx, order = self.go(0)
        self.assertTrue(any("arm was refused" in p for p in ctx.parts))


if __name__ == "__main__":
    unittest.main()
