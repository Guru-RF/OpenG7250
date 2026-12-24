"""T-A1-84's aborted-staging part (count of f5e9e47, emulator 4a5336e: tag 9 of the other slot read 1 and ROLLBACK
replied 0): the staging's start and its abort are checked first, so that a refused UPDATE_BEGIN fails as itself and
the tag 9 and ROLLBACK checks do not run on a slot that was never staged. A fake updater; no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_update as U
from testbench.core import Ctx


class Radio:
    def __init__(self, begin_status=0, abort_erases=True):
        self.begin_status, self.abort_erases = begin_status, abort_erases
        self.other_tag9, self.sent = 1, []

    def identify(self):
        return {23: b"\x01", 10: b"\x02", 9: bytes([1, self.other_tag9])}

    def begin(self, package):
        self.sent.append("UPDATE_BEGIN")
        return {"status": self.begin_status}

    def req(self, cmd, payload=b""):
        self.sent.append(cmd)
        if cmd == "UPDATE_ABORT" and self.abort_erases:
            self.other_tag9 = 0
        if cmd == "ROLLBACK":
            return {"status": 55 if self.other_tag9 == 0 else 0}
        return {"status": 0}


def run(radio):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": []})

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield radio

    with mock.patch.object(U, "updating", updating), \
            mock.patch.object(U, "facts", lambda c, u: (1, 2, (1, 0, 0), None)), \
            mock.patch.object(U, "pkg", lambda *a, **k: b"p"), mock.patch.object(U, "image", lambda *a, **k: b"i"):
        U.aborted_staging_part(ctx, b"s" * 32)
    return ctx, [c["name"] for c in ctx.checks if not c["ok"]]


class AbortedStaging(unittest.TestCase):
    def test_a_staging_aborted_leaves_0_and_rollback_55(self):
        r = Radio()
        ctx, bad = run(r)
        self.assertEqual(bad, [])
        self.assertEqual(r.sent, ["UPDATE_BEGIN", "UPDATE_BLOCK", "UPDATE_ABORT", "ROLLBACK"])

    def test_a_refused_begin_fails_as_itself_and_stops(self):
        r = Radio(begin_status=58)
        ctx, bad = run(r)
        self.assertEqual(bad, ["the staging into the other slot starts: UPDATE_BEGIN replies 0"])
        self.assertNotIn("ROLLBACK", r.sent, "no ROLLBACK onto a slot that was never staged")
        detail = [c for c in ctx.checks if not c["ok"]][0]
        self.assertIn("got 58", str(detail))
        self.assertIn("tag 10", str(detail))

    def test_an_abort_that_leaves_tag_9_at_1_fails_there(self):
        ctx, bad = run(Radio(abort_erases=False))
        self.assertEqual(bad, ["after an aborted staging the other slot reports tag 9 = 0",
                               "with the other slot at 0: 55 and nothing changes"])



class BlockBeforeAbort(unittest.TestCase):
    """Count of fw 02e69e16 (emulator ec5c28c): tag 9 stayed 1 after a begin and an abort. A1.8: 0 "from the first
    erase of UPDATE_BEGIN"; one block is written first, so that the slot has had its first erase."""

    def test_a_refused_block_fails_as_itself_and_stops(self):
        class NoBlock(Radio):
            def req(self, cmd, payload=b""):
                if cmd == "UPDATE_BLOCK":
                    self.sent.append(cmd)
                    return {"status": 53}
                return super().req(cmd, payload)
        r = NoBlock()
        ctx, bad = run(r)
        self.assertEqual(bad, ["the first block written into the other slot: UPDATE_BLOCK replies 0"])
        self.assertNotIn("UPDATE_ABORT", r.sent)


if __name__ == "__main__":
    unittest.main()
