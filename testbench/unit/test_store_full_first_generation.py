"""T-A1-88's store-full part on a store that never compacted (count of f5e9e47, emulator 4a5336e: 'the live
store sector found by the store map (0104): no begin record with a programmed commit word'). A1.10: "the store's first
generation (which has no commit word)"; the map's begin record of version 2. The live sector is then that first
generation's. A fake flash of the two store sectors. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
import zlib

from testbench import t_flash
from testbench import t_update as U
from testbench.storemap import StoreMap
from unit.test_storemap import MAP
from unit.test_store_full_by_map import S0, S1, SEC, Flash, ctx_for


def first_begin(commit: int = 0xFFFFFFFF) -> bytes:
    """A begin record of version 2 (a first generation), number 0."""
    payload = struct.pack("<II", 0, commit)
    head = struct.pack("<IBBHI", 0x54533747, 9, 2, 8, 1)
    return head + struct.pack("<I", zlib.crc32(head + payload) & 0xFFFFFFFF) + payload + b"\xff" * 8


def first_gen(fl: Flash, sector: int, used: int) -> None:
    fl.put(sector, first_begin())
    fl.put(sector + 32, bytes(range(1, 33)) * ((used - 32) // 32))


class FirstGeneration(unittest.TestCase):
    def test_begin_marks_version_2_as_first(self):
        sm = StoreMap(MAP)
        self.assertTrue(sm.begin(S0, first_begin())["first"])
        from unit.test_storemap import begin_record
        self.assertFalse(sm.begin(S0, begin_record(7, S0 + 0x2A0))["first"])

    def test_the_first_generation_is_the_live_sector_where_none_is_committed(self):
        fl = Flash()
        first_gen(fl, S0, 0x300)
        ctx = ctx_for(fl)
        self.assertIsNone(t_flash.live_generation(ctx, StoreMap(MAP)), "c3.lose still needs a committed one")
        self.assertEqual(t_flash.live_sector(ctx, StoreMap(MAP))["sector"], S0)

    def test_a_committed_generation_wins_over_a_first_one(self):
        fl = Flash()
        first_gen(fl, S0, 0x300)
        fl.gen(S1, 3, 0x400)
        self.assertEqual(t_flash.live_sector(ctx_for(fl), StoreMap(MAP))["sector"], S1)

    def test_two_first_generations_are_not_guessed(self):
        fl = Flash()
        first_gen(fl, S0, 0x300)
        first_gen(fl, S1, 0x200)
        self.assertIsNone(t_flash.live_sector(ctx_for(fl), StoreMap(MAP)))

    def test_store_full_fills_the_first_generations_tail(self):
        fl = Flash()
        first_gen(fl, S1, 0x300)
        ctx = ctx_for(fl)
        got = U.make_store_full(ctx, "store full")
        self.assertEqual(got, (S1 + 0x300, SEC - 0x300))
        self.assertIsNone(U.free_tail(bytes(fl.mem[S1])))
        self.assertEqual(U.free_tail(bytes(fl.mem[S0])), 0, "the erased sector untouched")
        self.assertFalse([c for c in ctx.checks if not c["ok"]])


    def test_room_bytes_stay_free_below_the_kept_tail(self):
        fl = Flash()
        first_gen(fl, S1, 0x300)
        ctx = ctx_for(fl)
        got = U.make_store_full(ctx, "store full", room=64)
        self.assertEqual(got, (S1 + 0x300, SEC - 0x300 - 64))
        self.assertEqual(U.free_tail(bytes(fl.mem[S1])), SEC - 64, "the last 64 bytes stay erased")

    def test_no_fill_where_the_room_is_already_smaller(self):
        fl = Flash()
        first_gen(fl, S1, SEC - 40)  # 40 bytes free: less than the 64 to be left
        ctx = ctx_for(fl)
        self.assertEqual(U.make_store_full(ctx, "store full", room=64)[1], 0)


class WhyNoLiveSector(unittest.TestCase):
    """Count of fw 02e69e16 (emulator ec5c28c): no live sector again. The failed check now says what each sector start
    holds, in header fields only (a sector may start with the secret record)."""

    def test_header_fields_only(self):
        from testbench.storemap import why_not_begin
        sm = StoreMap(MAP)
        self.assertEqual(why_not_begin(sm, b"\xff" * 32), "erased")
        secret_like = struct.pack("<IBBHII", 0x54533747, 3, 1, 32, 5, 0) + bytes(range(16))
        why = why_not_begin(sm, secret_like)
        self.assertEqual(why, "magic ok, kind 3, version 1, length 32, crc not checked")
        self.assertNotIn("000102", why)
        torn = bytearray(first_begin())
        torn[16] ^= 1
        self.assertIn("kind 9, version 2, length 8, crc bad", why_not_begin(sm, bytes(torn)))

    def test_the_failed_check_names_both_sectors(self):
        fl = Flash()
        fl.put(S0, struct.pack("<IBBHII", 0x11223344, 9, 3, 8, 1, 0))
        fl.put(S1, struct.pack("<IBBHII", 0x54533747, 1, 1, 8, 1, 0))  # both hold records: no generation 0 either
        ctx = ctx_for(fl)
        self.assertIsNone(U.make_store_full(ctx, "store full"))
        d = [c for c in ctx.checks if not c["ok"]][0]["detail"]
        self.assertIn(f"{S0:#x}: no begin record (magic other, kind 9, version 3", d)
        self.assertIn(f"{S1:#x}: no begin record (magic ok, kind 1", d)
        fl.gen(S1, 4, 0x200)
        fl.put(S1 + 0x200 - 32, b"\xff" * 32)  # its commit word erased
        self.assertIn(f"{S1:#x}: begin record, number 4, commit word erased", t_flash.sectors_seen(ctx, StoreMap(MAP)))



MAP_ROOM = MAP + """
[room]
kept_at_end = 160  bytes (32 for the factory-reset mark, 128 for C-3 state records)
"""


class GenerationZero(unittest.TestCase):
    """fw, 7 Dec 2026 (T-A1-88): a store that never compacted is generation 0: records from the start of one sector,
    no begin record, the other sector erased. And [room] kept_at_end: the store is full that many bytes before the
    sector's end."""

    def ordinary(self, fl, sector, used):
        fl.put(sector, struct.pack("<IBBHII", 0x54533747, 1, 1, 8, 1, 0) + bytes(16))
        fl.put(sector + 32, bytes(range(1, 33)) * ((used - 32) // 32))

    def test_generation_0_is_the_live_sector(self):
        fl = Flash()
        self.ordinary(fl, S1, 0x300)
        g = t_flash.live_sector(ctx_for(fl), StoreMap(MAP))
        self.assertEqual((g["sector"], g["generation"], g["zero"]), (S1, 0, True))

    def test_a_committed_generation_wins_over_generation_0(self):
        fl = Flash()
        self.ordinary(fl, S1, 0x300)
        fl.gen(S0, 1, 0x400)
        self.assertEqual(t_flash.live_sector(ctx_for(fl), StoreMap(MAP))["sector"], S0)

    def test_kept_at_end_read_and_absent_is_0(self):
        self.assertEqual(StoreMap(MAP_ROOM).kept_at_end, 160)
        self.assertEqual(StoreMap(MAP).kept_at_end, 0)

    def test_the_fill_stops_kept_at_end_before_the_sector_end(self):
        fl = Flash()
        self.ordinary(fl, S1, 0x300)
        fl.fixture_map = MAP_ROOM
        orig = fl.fixture

        def fixture(op, /, **a):
            if op == "store.map":
                import hashlib
                return {"file": "m", "text": MAP_ROOM, "sha256": hashlib.sha256(MAP_ROOM.encode()).hexdigest()}
            return orig(op, **a)
        ctx = ctx_for(fl)
        ctx.fixture = fixture
        got = U.make_store_full(ctx, "store full")
        self.assertEqual(got, (S1 + 0x300, SEC - 160 - 0x300))
        self.assertEqual(bytes(fl.mem[S1][SEC - 160:]), b"\xff" * 160, "the kept tail left erased")
        self.assertIsNone(U.free_tail(bytes(fl.mem[S1][:SEC - 160])), "no free word before it")


if __name__ == "__main__":
    unittest.main()
