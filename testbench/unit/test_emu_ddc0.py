"""T-B11-05, -17 and -18 on the emu-ddc0 build (spec ad7bb34, 0134): where DDC0 is offered (record streams bit 0)
they run their way; on an emulator that does not offer it the skip names the emu-ddc0 build, before any fixture; on
the radio blocked on P-RX-2 as before. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

import testbench.__main__  # noqa: F401  (registers every test)
from testbench import core, p2
from testbench.core import REGISTRY


class H:
    def __init__(self, *a):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


def run(tid, kind, offered, fixtures=("rx.overrun", "rx.late", "power.cycle", "rx.signal")):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    calls = []
    with mock.patch.object(p2, "Host", H), mock.patch.object(p2, "ddc0_offered", lambda c, h: offered), \
            mock.patch("testbench.t_b5_more.Host", H), mock.patch("testbench.t_rx_loss.Host", H), \
            mock.patch.object(ctx, "fixture", lambda op, **a: calls.append(op) or {}):
        try:
            REGISTRY[tid](ctx)
            return None, calls
        except (core.Skip, core.Blocked) as e:
            return e, calls


class NotOffered(unittest.TestCase):
    def test_emulator_skip_names_the_build(self):
        for tid in ("T-B11-05", "T-B11-17", "T-B11-18"):
            e, calls = run(tid, "emulator", False)
            self.assertIsInstance(e, core.Skip, tid)
            self.assertNotIsInstance(e, core.Blocked, tid)
            self.assertIn("emu-ddc0 build", str(e), tid)
            self.assertEqual(calls, [], f"{tid}: no fixture before the check ({calls})")

    def test_radio_stays_blocked_on_p_rx_2(self):
        for tid in ("T-B11-17", "T-B11-18"):
            e, _ = run(tid, "radio", False)
            self.assertIsInstance(e, core.Blocked, tid)
            self.assertIn("P-RX-2", str(e), tid)

    def test_other_rows_keep_blocked_on_the_emulator(self):
        with mock.patch.object(p2, "ddc0_offered", lambda c, h: False):
            ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
            with self.assertRaises(core.Blocked):
                p2.need_ddc0(ctx, None)


class Offered(unittest.TestCase):
    def test_need_passes_when_offered(self):
        with mock.patch.object(p2, "ddc0_offered", lambda c, h: True):
            ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
            self.assertIsNone(p2.need_ddc0(ctx, None, emu_build=True))


if __name__ == "__main__":
    unittest.main()
