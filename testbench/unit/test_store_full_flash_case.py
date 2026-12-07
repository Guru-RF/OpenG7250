"""T-A1-88's store-full case on an emulator (fw, 7 Dec 2026): flash.fill under a running firmware does not make its store
full (it keeps the next free address in RAM, taken from flash at the store's open): fill, RESTART, then a new transfer whose
first UPDATE_BLOCK gets 64; the verify's half is a part. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_update as U


class Case(unittest.TestCase):
    def run_case(self, first_status=64):
        order = []
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.map", "flash.dump", "flash.fill"]})

        class Up:
            def begin(self, hdr):
                order.append("begin")
                return {"status": 0}

            def status(self):
                return {"state": 1, "received": 0}

            def post(self, cmd, payload=b""):
                order.append(cmd)
                return b"d"

            def collect(self, data, what="request"):
                order.append(what)
                return {"status": first_status if what == "UPDATE_BLOCK 0" else 64}

            def blocks(self, img, block=512, start=0, bad_crc=None):
                order.append(f"blocks from {start}")
                return 0, None

        @contextlib.contextmanager
        def updating(c, s, restart_at_end=True):
            order.append("session")
            try:
                yield Up()
            finally:
                order.append("RESTART")

        fills = []
        with mock.patch.object(U, "updating", updating), mock.patch.object(U, "facts", lambda c, u: (1, 2, (1, 0, 0), None)), \
                mock.patch.object(U, "good_package", lambda c, o, v, seed: (bytes(2048), b"hdr", None)), \
                mock.patch.object(U, "make_store_full", lambda c, label, room=0: order.append(f"fill room {room}") or (0x1000, 64)), \
                mock.patch.object(U, "last_log_seq", lambda u: 0), mock.patch.object(U, "logs_since", lambda u, n: []), \
                mock.patch.object(U, "judge_64", lambda *a: order.append("judge_64")):
            U.store_full_case(ctx, b"s" * 32, 1, fills)
        return ctx, order, fills

    def test_fill_then_restart_then_a_new_transfer(self):
        ctx, order, fills = self.run_case()
        self.assertEqual(order, ["session", "fill room 64", "RESTART", "session", "begin", "UPDATE_BLOCK", "UPDATE_BLOCK 0",
                                 "UPDATE_BLOCK 0 repeated", "judge_64", "blocks from 1", "RESTART"])
        self.assertEqual(fills, [(0x1000, 64)])
        self.assertTrue(all(k["ok"] for k in ctx.checks), ctx.checks)
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("not judged on the emulator", ctx.parts[0])
        self.assertIn("a part is not a pass", ctx.parts[0])

    def test_a_first_block_that_gets_0_fails_and_stops(self):
        ctx, order, fills = self.run_case(first_status=0)
        bad = [k["name"] for k in ctx.checks if not k["ok"]]
        self.assertEqual(bad, ["store full: the first UPDATE_BLOCK gets 64"])
        self.assertNotIn("UPDATE_BLOCK 0 repeated", order)
        self.assertEqual(ctx.parts, [])

    def test_the_model_keeps_its_own_flow(self):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.full"]})
        with mock.patch.object(U, "store_full_case_model") as m, mock.patch.object(U, "store_full_case_flash") as f:
            U.store_full_case(ctx, b"s", 1, [])
        m.assert_called_once()
        f.assert_not_called()


if __name__ == "__main__":
    unittest.main()
