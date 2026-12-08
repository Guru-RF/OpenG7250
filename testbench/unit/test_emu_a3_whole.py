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


if __name__ == "__main__":
    unittest.main()
