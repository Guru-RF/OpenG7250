"""T-A3-69 to -77 on the emulator (coordinator, 8 Dec): T-A3-74 and T-A3-77 pass with their keyed halves as parts;
T-A3-69 (no SEND only, lock evidence) and T-A3-71 (A3.6's safe state, not its A3.4 claim) stay whole and skip with a
part. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_emu_a3  # noqa: F401  (registers the tests)


def run_like(tid):
    """A stand-in with the registered test's `whole`: one passing check and one named part, as on a TX-locked image."""
    def stub(ctx):
        ctx.check("an unkeyed check", True, "")
        ctx.part("the keyed half: " + t_emu_a3.M4)
    stub.whole = getattr(core.REGISTRY[tid], "whole", False)
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
    with mock.patch.dict(core.REGISTRY, {"T-X": stub}):
        return core.run_one("T-X", ctx)


class Whole(unittest.TestCase):
    def test_register_halves_pass_with_parts(self):
        for tid in ("T-A3-74", "T-A3-77"):
            r = run_like(tid)
            self.assertEqual(r["status"], "pass", (tid, r))
            self.assertTrue(r.get("parts"), (tid, r))

    def test_no_send_only_and_the_safe_state_stay_whole(self):
        for tid in ("T-A3-69", "T-A3-71"):
            self.assertEqual(run_like(tid)["status"], "skip", tid)


class NoSendBias(unittest.TestCase):
    """no_send reads bias channels 2, 7, 8 at hw.observe pa_dac.ch index channel - 1 (format v1.3)."""

    def bias_check(self, ch):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe"]})
        obs = {"pins": {}, "tr_lines": dict(t_emu_a3.RX_TR), "pa_dac": {"ch": ch}}
        with mock.patch.object(ctx, "fixture", lambda op, **a: obs), mock.patch.object(t_emu_a3, "read", lambda h, r: 0), \
                mock.patch.object(t_emu_a3, "tx_path", lambda c, h: True):
            t_emu_a3.no_send(ctx, None, "x", False)
        return next(c for c in ctx.checks if "bias" in c["name"])["ok"]

    def test_channel_3_is_not_a_bias_channel(self):
        self.assertTrue(self.bias_check([0, 0, 500, 0, 0, 0, 0, 0]))

    def test_channels_2_7_8(self):
        for idx in (1, 6, 7):
            ch = [0] * 8
            ch[idx] = 9
            self.assertFalse(self.bias_check(ch), idx)


if __name__ == "__main__":
    unittest.main()
