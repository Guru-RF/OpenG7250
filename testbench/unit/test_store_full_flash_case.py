"""T-A1-88's store-full case on an emulator (fw, 7 Dec 2026): the image reserves the transfer's room at UPDATE_BEGIN, so no
bench route makes a first block find the store full: a part, nothing sent; the model keeps its store.full flow. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_update as U


class Case(unittest.TestCase):
    def test_the_emulator_case_is_a_part_and_sends_nothing(self):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.map", "flash.dump", "flash.fill"]})
        with mock.patch.object(U, "updating") as up, mock.patch.object(U, "make_store_full") as fill:
            U.store_full_case(ctx, b"s" * 32, 1, [])
        up.assert_not_called()
        fill.assert_not_called()
        self.assertEqual(ctx.checks, [])
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("reserves the transfer's room at UPDATE_BEGIN", ctx.parts[0])
        self.assertIn("A part is not a pass", ctx.parts[0])

    def test_the_model_keeps_its_own_flow(self):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.full"]})
        with mock.patch.object(U, "store_full_case_model") as m, mock.patch.object(U, "store_full_case_flash") as f:
            U.store_full_case(ctx, b"s", 1, [])
        m.assert_called_once()
        f.assert_not_called()


if __name__ == "__main__":
    unittest.main()
