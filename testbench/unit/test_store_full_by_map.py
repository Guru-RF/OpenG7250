"""store.full built on the bench for the emulator (openg7250, 6 Dec 2026; T-A1-88): the live store sector's free tail
filled with programmed words that hold no record (flash.fill), placed by the build's store map (0104), and erased
again after the case where no compaction took it. A fake flash of the two store sectors. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import hashlib
import unittest

from testbench import t_update as U
from testbench.core import Ctx
from unit.test_storemap import MAP, begin_record

S0, S1, SEC = 0x080C0000, 0x080E0000, 0x20000
FX = ["store.map", "flash.dump", "flash.fill"]


class Flash:
    def __init__(self):
        self.mem = {S0: bytearray(b"\xff" * SEC), S1: bytearray(b"\xff" * SEC)}
        self.fills = []

    def put(self, address, data):
        sec = S0 if address < S1 else S1
        self.mem[sec][address - sec:address - sec + len(data)] = data

    def get(self, address, n):
        sec = S0 if address < S1 else S1
        return bytes(self.mem[sec][address - sec:address - sec + n])

    def gen(self, sector, number, used):
        """A generation whose records end at `used` bytes from the sector start, its commit word programmed."""
        commit = sector + used - 32
        self.put(sector, begin_record(number, commit))
        self.put(sector + 32, bytes(range(1, 33)) * ((used - 64) // 32))
        self.put(commit, bytes(16) + number.to_bytes(4, "little") + b"\xff" * 12)

    def fixture(self, op, /, **a):
        if op == "store.map":
            return {"file": "store.map", "text": MAP, "sha256": hashlib.sha256(MAP.encode()).hexdigest()}
        if op == "flash.dump":
            return {"hex": self.get(a["address"], a["len"]).hex()}
        if op == "flash.fill":
            data = bytes.fromhex(a["data"]) if "data" in a else b"\xff"
            self.fills.append((a["address"], a["len"], "data" in a))
            self.put(a["address"], data * (a["len"] // len(data)))
            return {"address": a["address"], "len": a["len"]}
        raise AssertionError(op)


def ctx_for(fl, fixtures=FX):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
    ctx.fixture = fl.fixture
    return ctx


class FreeTail(unittest.TestCase):
    def test_pure(self):
        self.assertEqual(U.free_tail(b"\x01" * 64 + b"\xff" * 64), 64)
        self.assertEqual(U.free_tail(b"\xff" * 128), 0)
        self.assertIsNone(U.free_tail(b"\xff" * 96 + b"\x01" * 32))
        self.assertEqual(U.free_tail(b"\x01" * 32 + b"\xff" * 32 + b"\x02" * 32 + b"\xff" * 32), 96, "the tail only")


class MakeFull(unittest.TestCase):
    def test_the_live_sectors_tail_filled_and_put_back(self):
        fl = Flash()
        fl.gen(S0, 7, 0x400)
        fl.gen(S1, 8, 0x800)  # the live one
        ctx = ctx_for(fl)
        got = U.make_store_full(ctx, "store full")
        self.assertEqual(got, (S1 + 0x800, SEC - 0x800))
        self.assertEqual(fl.fills, [(S1 + 0x800, SEC - 0x800, True)])
        self.assertIsNone(U.free_tail(bytes(fl.mem[S1])), "no free word left in the live sector")
        self.assertEqual(U.free_tail(bytes(fl.mem[S0])), 0x400, "the other sector untouched")
        self.assertTrue(any("assumes it finds its free space from flash" in n for n in ctx.notes))
        U.put_back_fill(ctx, got)  # no compaction came: erased again
        self.assertEqual(fl.fills[-1], (S1 + 0x800, SEC - 0x800, False))
        self.assertEqual(U.free_tail(bytes(fl.mem[S1])), 0x800)

    def test_after_a_compaction_the_put_back_leaves_flash_alone(self):
        fl = Flash()
        fl.gen(S1, 8, 0x800)
        ctx = ctx_for(fl)
        got = U.make_store_full(ctx, "store full")
        fl.mem[S1] = bytearray(b"\xff" * SEC)  # the room made: the sector erased by a compaction
        n = len(fl.fills)
        U.put_back_fill(ctx, got)
        self.assertEqual(len(fl.fills), n)

    def test_the_model_uses_store_full(self):
        calls = []
        ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": ["store.full", *FX]})
        ctx.fixture = lambda op, **a: calls.append(op)
        self.assertIs(U.make_store_full(ctx, "store full"), True)
        self.assertEqual(calls, ["store.full"])

    def test_no_live_generation_fails(self):
        ctx = ctx_for(Flash())
        self.assertIsNone(U.make_store_full(ctx, "store full"))
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]],
                         ["store full: the live store sector found by the store map (0104)"])

    def test_neither_way(self):
        self.assertIsNone(U.store_full_way(ctx_for(Flash(), ["flash.dump"])))
        ctx = ctx_for(Flash(), ["flash.dump"])
        self.assertIsNone(U.make_store_full(ctx, "store full"))
        self.assertTrue(ctx.parts)


if __name__ == "__main__":
    unittest.main()
