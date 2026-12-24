"""c3.lose built on the bench for the emulator (openg7250, 6 Dec 2026): the C-3 record of the live committed generation
made unreadable by a double ECC error in its flash words, placed by the build's store map (0104; store.map,
flash.dump, flash.ecc). Judged on a fake flash with two store sectors. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import hashlib
import unittest

from testbench import t_flash
from testbench.core import Ctx
from unit.test_storemap import MAP, begin_record

S0, S1 = 0x080C0000, 0x080E0000
EMU_FX = ["store.map", "flash.dump", "flash.ecc", "flash.log"]


class Flash:
    def __init__(self):
        self.mem: dict[int, bytes] = {}
        self.ecc: list[int] = []

    def gen(self, sector: int, number: int, committed: bool = True, at: int = 0x2A0):
        commit = sector + at
        self.mem[sector] = begin_record(number, commit)
        if committed:
            self.mem[commit] = bytes(16) + number.to_bytes(4, "little") + b"\xff" * 12

    def fixture(self, op, /, **a):
        if op == "store.map":
            return {"file": "store.map", "text": MAP, "sha256": hashlib.sha256(MAP.encode()).hexdigest()}
        if op == "flash.dump":
            return {"hex": self.mem.get(a["address"], b"\xff" * a["len"])[:a["len"]].hex()}
        if op == "flash.ecc":
            self.ecc.append(a["address"])
            return {"address": a["address"], "type": a["type"], "in_force": True}
        raise AssertionError(op)


def ctx_for(fl, fixtures=EMU_FX):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
    ctx.fixture = fl.fixture
    return ctx


class LiveGeneration(unittest.TestCase):
    def test_the_higher_committed_generation(self):
        from testbench.storemap import StoreMap
        fl = Flash()
        fl.gen(S0, 7)
        fl.gen(S1, 8)
        g = t_flash.live_generation(ctx_for(fl), StoreMap(MAP))
        self.assertEqual((g["generation"], g["sector"]), (8, S1))

    def test_an_uncommitted_newer_generation_is_not_live(self):
        from testbench.storemap import StoreMap
        fl = Flash()
        fl.gen(S0, 7)
        fl.gen(S1, 8, committed=False)  # a compaction cut before its commit word
        self.assertEqual(t_flash.live_generation(ctx_for(fl), StoreMap(MAP))["generation"], 7)

    def test_none_in_an_erased_store(self):
        from testbench.storemap import StoreMap
        self.assertIsNone(t_flash.live_generation(ctx_for(Flash()), StoreMap(MAP)))


class LoseC3(unittest.TestCase):
    def test_the_way(self):
        self.assertEqual(t_flash.c3_lose_way(ctx_for(Flash(), ["c3.lose", *EMU_FX])), "c3.lose")
        self.assertEqual(t_flash.c3_lose_way(ctx_for(Flash())), "store.map")
        self.assertIsNone(t_flash.c3_lose_way(ctx_for(Flash(), ["flash.ecc", "flash.dump"])))

    def test_both_words_of_the_live_c3_record_marked(self):
        fl = Flash()
        fl.gen(S0, 7)
        fl.gen(S1, 8, at=0x2A0)
        ctx = ctx_for(fl)
        self.assertTrue(t_flash.lose_c3(ctx, "lost"))
        commit = S1 + 0x2A0
        self.assertEqual(fl.ecc, [commit - 64, commit - 32])  # the C-3 record: commit_address - 64, two flash words
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)
        self.assertTrue(any("generation 8" in n for n in ctx.notes), ctx.notes)

    def test_no_live_generation_fails_and_marks_nothing(self):
        fl = Flash()
        ctx = ctx_for(fl)
        self.assertFalse(t_flash.lose_c3(ctx, "lost"))
        self.assertEqual(fl.ecc, [])
        self.assertEqual([c["name"] for c in ctx.checks if not c["ok"]],
                         ["lost: the live committed generation found by the store map (0104)"])

    def test_neither_way_a_part(self):
        ctx = ctx_for(Flash(), ["flash.log"])
        self.assertFalse(t_flash.lose_c3(ctx, "lost"))
        self.assertTrue(ctx.parts and "needs c3.lose or store.map" in ctx.parts[0])


if __name__ == "__main__":
    unittest.main()
