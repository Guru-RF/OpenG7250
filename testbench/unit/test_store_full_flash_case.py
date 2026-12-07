"""T-A1-88's store-full case on an emulator (fw, 7 Dec 2026): UPDATE_BEGIN reserves 4096 bytes for the staging marks, so
the bench fills the store to leave a little more, RESTARTs, and cycles a good verify and block 0 sent again until a block
finds less than 64 bytes and gets 64. A fake store counts the bytes as fw described. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_update as U

SECTOR = 128 * 1024


class Store:
    """free() in bytes and the staging mark, as fw's answers of 7 Dec give them."""

    def __init__(self, free):
        self.free, self.marked, self.log = free, False, []

    def compact(self, line):
        self.free = SECTOR - 4096
        self.log.append(line)


class Up:
    def __init__(self, st: Store):
        self.st, self.sent, self.sent_blocks = st, [], []

    def begin(self, hdr):
        self.st.log.append("update begun")
        if self.st.free < U.BEGIN_RESERVE:
            self.st.compact("store: compaction (sector full)")
        return {"status": 0}

    def blocks(self, img, block=512, start=0, bad_crc=None):
        self.st.free -= 32
        self.st.marked = True
        return 0, None

    def req(self, cmd, payload=b""):
        assert cmd == "UPDATE_VERIFY"
        if self.sent_blocks and self.sent_blocks[-1] % 256 == 0:  # the first block of a sector sent again: 255 missing
            return {"status": 55}
        self.st.free -= 32
        self.st.marked = False
        return {"status": 0}

    def status(self):
        return {"state": 1, "received": 5}

    def post(self, cmd, payload=b""):
        import struct
        self.sent.append(cmd)
        self.sent_blocks.append(struct.unpack(">I", payload[:4])[0])
        return b"d"

    def collect(self, data, what="request"):
        if "repeated" in what:
            return {"status": 64}
        if not self.st.marked and self.st.free < 64:
            self.st.compact(U.ROOM_MADE)
            return {"status": 64}
        self.st.free -= 32
        self.st.marked = True
        return {"status": 0}


class Case(unittest.TestCase):
    def run_case(self, free_at_begin):
        st = Store(free_at_begin)
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.map", "flash.dump", "flash.fill"]})
        order, judged = [], []

        @contextlib.contextmanager
        def updating(c, s, restart_at_end=True):
            order.append("session")
            yield Up(st)
            order.append("RESTART")

        fills = []
        with mock.patch.object(U, "updating", updating), mock.patch.object(U, "facts", lambda c, u: (1, 2, (1, 0, 0), None)), \
                mock.patch.object(U, "good_package", lambda c, o, v, seed: (bytes(2048), b"hdr", None)), \
                mock.patch.object(U, "make_store_full", lambda c, label, room=0: order.append(f"fill room {room}") or (0x1000, 64)), \
                mock.patch.object(U, "last_log_seq", lambda u: len(st.log)), \
                mock.patch.object(U, "logs_since", lambda u, n: st.log[n:]), \
                mock.patch.object(U, "judge_64", lambda c, u, k, p, n0, b: judged.append((k, st.log[n0:]))):
            U.store_full_case(ctx, b"s" * 32, 1, fills)
        return ctx, order, judged, fills

    def test_the_fill_leaves_the_loop_room_then_a_restart(self):
        ctx, order, judged, fills = self.run_case(U.LOOP_ROOM - 32)
        self.assertEqual(order[:3], ["session", f"fill room {U.LOOP_ROOM}", "RESTART"])
        self.assertEqual(fills, [(0x1000, 64)])

    def test_a_block_gets_64_within_the_cycles_and_is_judged(self):
        ctx, order, judged, fills = self.run_case(U.LOOP_ROOM - 32)  # the restart's boot counter took 32
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertEqual(len(judged), 1)
        self.assertIn(U.ROOM_MADE, judged[0][1])
        cycle = int(next(n for n in ctx.notes if "got 64" in n).split("cycle ")[1].split(" ")[0])
        self.assertLessEqual(cycle, U.MAX_CYCLES)
        self.assertGreater(cycle, 50)
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("store full at the verify: not reached", ctx.parts[0])
        self.assertIn("a part is not a pass", ctx.parts[0])

    def test_a_begin_that_compacts_is_a_part_with_no_pass(self):
        ctx, order, judged, fills = self.run_case(1000)
        self.assertEqual(judged, [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("the begin compacted" in p for p in ctx.parts), ctx.parts)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])

    def test_no_64_within_the_cycles_fails_with_the_count(self):
        ctx, order, judged, fills = self.run_case(U.BEGIN_RESERVE + 20 * 1024)  # far more room than 80 cycles use
        bad = [c for c in ctx.checks if not c["ok"]]
        self.assertEqual(len(bad), 1)
        self.assertIn(f"within {U.MAX_CYCLES} cycles", bad[0]["name"])
        self.assertIn(f"{U.MAX_CYCLES} cycles, each block 1 sent again answered 0", bad[0]["detail"])

    def test_the_block_sent_again_is_block_1_not_the_first_of_its_sector(self):
        ctx, order, judged, fills = self.run_case(U.LOOP_ROOM - 32)
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]], [])
        self.assertEqual(judged[0][0], 1)

    def test_a_failed_verify_shows_the_status_and_the_log(self):
        with mock.patch.object(Up, "req", lambda self, cmd, payload=b"": (self.st.log.append(
                "update verify failed: missing-blocks"), {"status": 55})[1]):
            ctx, order, judged, fills = self.run_case(U.LOOP_ROOM - 32)
        bad = [c for c in ctx.checks if not c["ok"]]
        self.assertEqual([c["name"] for c in bad], ["store full: cycle 1: UPDATE_VERIFY 0"])
        self.assertIn("status 55", bad[0]["detail"])
        self.assertIn("UPDATE_STATUS {'state': 1, 'received': 5}", bad[0]["detail"])
        self.assertIn("missing-blocks", bad[0]["detail"])

    def test_the_model_keeps_its_own_flow(self):
        ctx = core.Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.full"]})
        with mock.patch.object(U, "store_full_case_model") as m, mock.patch.object(U, "store_full_case_flash") as f:
            U.store_full_case(ctx, b"s", 1, [])
        m.assert_called_once()
        f.assert_not_called()


if __name__ == "__main__":
    unittest.main()
