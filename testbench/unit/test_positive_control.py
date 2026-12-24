"""The positive control run where the image keys (T-B10-49, T-B10-52: CONTROL a part only where TX stays locked),
and T-B4-09's duc_format keyed (the review of rows that end on a part, group 2). Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_b5_more as B5, t_emu_a3 as E


def ctx_for():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe"]})


class PositiveControl(unittest.TestCase):
    def go(self, unlocked=True, armed=1, keys=True):
        ctx = ctx_for()
        h = mock.MagicMock()
        h.__enter__.return_value = h
        steps = []
        with mock.patch.object(E, "Host", lambda net: h), mock.patch.object(E, "tx_path", lambda c, hh: unlocked), \
                mock.patch.object(E, "up", lambda hh, **k: steps.append(("up", k)) or []), \
                mock.patch.object(E, "arm", lambda c, hh, p: steps.append("arm") or (armed, 0)), \
                mock.patch.object(E, "radio_wait", lambda c, s: None), \
                mock.patch.object(E, "ptt_edge", lambda c, hh: steps.append("edge")), \
                mock.patch.object(E, "release", lambda hh: steps.append("release")), \
                mock.patch.object(E, "sends", lambda c, hh, label: steps.append("sends") or keys):
            r = E.positive_control(ctx, "pc")
        return r, steps, ctx

    def test_locked_none_and_nothing_sent(self):
        r, steps, _ = self.go(unlocked=False)
        self.assertEqual((r, steps), (None, []))

    def test_keys_true_in_order(self):
        r, steps, _ = self.go()
        self.assertTrue(r)
        self.assertEqual(steps, [("up", {"pa": True, "mode_class": 1}), "arm", "edge", "sends", "release"])

    def test_no_key_false(self):
        r, _, _ = self.go(keys=False)
        self.assertFalse(r)

    def test_arm_refused_false_and_no_edge(self):
        r, steps, ctx = self.go(armed=0)
        self.assertFalse(r)
        self.assertNotIn("edge", steps)
        self.assertFalse(ctx.checks[-1]["ok"])


class Wiring(unittest.TestCase):
    def test_control_a_part_only_where_locked(self):
        import inspect
        from testbench import t_emu_b10 as B
        for fn in (B.t_b10_e01, B.t_b10_e04):
            src = inspect.getsource(fn)
            self.assertIn("if positive_control(ctx,", src)
            self.assertIn(") is None:\n        ctx.part(CONTROL)", src)


class DucFormatKeyed(unittest.TestCase):
    def go(self, unlocked=True, status=(1, 0), key=True):
        ctx = ctx_for()
        h = mock.MagicMock()
        h.__enter__.return_value = h
        o = mock.MagicMock()

        def keyed(c, hh):
            if not key:
                raise core.Skip("the key did not come")
            return o
        with mock.patch.object(B5, "Host", lambda net: h), mock.patch("testbench.t_radio_bodies.keyed_owner", keyed), \
                mock.patch("testbench.t_b10_more.duc0_status", lambda hh: status):
            B5.duc_format_keyed(ctx, unlocked)
        return ctx, o

    def test_locked_a_part(self):
        ctx, _ = self.go(unlocked=False)
        self.assertEqual((len(ctx.parts), ctx.checks), (1, []))

    def test_keyed_running_no_reason_passes(self):
        ctx, o = self.go()
        self.assertEqual((ctx.parts, [c["ok"] for c in ctx.checks]), ([], [True]))
        o.set.assert_called_with(ptt=False)

    def test_a_refusal_reason_fails(self):
        ctx, _ = self.go(status=(0, 3))
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_no_key_a_part(self):
        ctx, _ = self.go(key=False)
        self.assertIn("did not come", ctx.parts[0])


if __name__ == "__main__":
    unittest.main()
