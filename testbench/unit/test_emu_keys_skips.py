"""spec b4b9290: ten rows say 'on the emu-keys build until a release build keys' (T-A3-70, -72, -73, -75, -76, -79,
-80, T-B10-50, -51, -53); off such an image their skip reasons name the emu-keys build. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

import testbench.__main__  # noqa: F401  (registers every test)
from testbench import core, t_emu_a3 as A, t_m3_faults as F
from testbench.core import REGISTRY


class Reasons(unittest.TestCase):
    def ctx(self, fixtures=()):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})

    def skip_reason(self, tid, ctx):
        with self.assertRaises(core.Skip) as e:
            REGISTRY[tid](ctx)
        return str(e.exception)

    def test_the_keyed_only_a3_rows(self):
        # T-A3-70 and -76 written for the emu-keys path (12 Dec): off an image that keys, the reason names the build
        host = mock.MagicMock()
        with mock.patch.object(A, "Host", lambda net: host), mock.patch.object(A, "tx_path", lambda c, h: False):
            for tid in ("T-A3-70", "T-A3-76"):
                self.assertIn("emu-keys build", self.skip_reason(tid, self.ctx(["rf.log"])), tid)

    def test_t_a3_79_and_80_on_an_image_that_does_not_key(self):
        host = mock.MagicMock()
        with mock.patch.object(F, "Host", lambda net: host), mock.patch.object(A, "tx_path", lambda c, h: False):
            self.assertIn("emu-keys build", self.skip_reason("T-A3-79", self.ctx(["pa_dac.fail", "hw.observe"])))
            self.assertIn("emu-keys build", self.skip_reason("T-A3-80", self.ctx(["rf_off.fail", "hw.observe"])))
        with mock.patch.object(A, "Host", lambda net: host), mock.patch.object(A, "tx_path", lambda c, h: False):
            # T-A3-73 written for the emu-keys path (12 Dec): off an image that keys, the same reason
            self.assertIn("emu-keys build", self.skip_reason("T-A3-73", self.ctx(["hw.observe", "sensor.set"])))
            # T-A3-72 and -75 written for the emu-keys path (12 Dec, the A3 re-audit's area 2): the same reason
            self.assertIn("emu-keys build", self.skip_reason("T-A3-72", self.ctx(["hw.observe", "sensor.set"])))
            self.assertIn("emu-keys build", self.skip_reason("T-A3-75", self.ctx(["rf.log"])))

    def test_the_b10_rows_through_keyed_owner(self):
        from testbench import t_emu_b10 as B
        with mock.patch("testbench.t_m3_atu.Owner.setup", side_effect=core.Blocked("TX locked")):
            with self.assertRaises(core.Skip) as e:
                B.keyed_owner(self.ctx(), mock.MagicMock(), "what")
        self.assertIn("emu-keys build", str(e.exception))

    def test_the_text(self):
        self.assertIn("until a release build keys", A.EMU_KEYS)
        # the rows whose keyed half is not written yet skip everywhere: they claim no locked image (the model keys)
        self.assertNotIn("does not key", A.EMU_KEYS)
        self.assertIn("does not key", A.LOCKED)


if __name__ == "__main__":
    unittest.main()
