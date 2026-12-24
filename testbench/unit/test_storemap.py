"""The store map's parser (proposed 0104; testbench/storemap.py), against the map fw-m2's prep/0104 writes (c1634c5,
copied into this test) and a begin record built here by the map's own rules. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
import zlib

from testbench.storemap import MapError, StoreMap, parse

MAP = """# G7250 store map (proposed 0104). For the emulator's fixtures only; the radio never reads it.
# Addresses are absolute; offsets in bytes; numbers little-endian unless said.

[sectors]
sector0 = 0x080C0000-0x080E0000  (flash sector 6)
sector1 = 0x080E0000-0x08100000  (flash sector 7)
flash_word = 32  (programmed once, whole and aligned; erased = 0xFF)

[record]
# A record is a 16-byte header and its payload, padded with 0xFF to whole flash words.
magic = 0  u32 0x54533747 ("G7ST")
kind = 4  u8
version = 5  u8 (payload format version)
length = 6  u16 (payload bytes)
sequence = 8  u32 (+1 per record written)
crc = 12  u32 (CRC-32 of header bytes 0-11, then the payload)
payload = 16

[kinds]
1 = boot record
6 = commit: payload the generation number u32 (the commit word)
9 = begin: payload the generation number u32, then the commit word's address u32; version 2 = a first generation
10 = C-3 record of a generation

[generation]
begin = sector start  (kind 9)
number_second_place = sector start + 16  u32 (the begin record's payload, bytes 0-3)
commit_address = sector start + 20  u32 (the begin record's payload, bytes 4-7)
c3_record = commit_address - 64  (kind 10; payload 41 bytes)
commit = commit_address  (kind 6)
commit_word = commit_address + 16  u32 (the generation number, its first place)
a_later_key = 7  (ignored)
"""
S1 = 0x080E0000


def begin_record(gen: int, commit: int, crc_ok: bool = True) -> bytes:
    payload = struct.pack("<II", gen, commit)
    head = struct.pack("<IBBHI", 0x54533747, 9, 1, 8, 42)
    crc = zlib.crc32(head + payload) & 0xFFFFFFFF
    return head + struct.pack("<I", crc if crc_ok else crc ^ 1) + payload + b"\xff" * 8


class Parse(unittest.TestCase):
    def test_values_without_remarks_and_unknown_keys_kept_aside(self):
        m = parse(MAP)
        self.assertEqual(m["sectors"]["flash_word"], "32")
        self.assertEqual(m["generation"]["c3_record"], "commit_address - 64")
        self.assertEqual(m["generation"]["a_later_key"], "7")

    def test_a_missing_needed_key_refuses_the_file(self):
        with self.assertRaises(MapError):
            StoreMap(MAP.replace("commit_word = commit_address + 16", "x = 1"))

    def test_the_numbers_the_bench_uses(self):
        sm = StoreMap(MAP)
        self.assertEqual(sm.sectors, [(0x080C0000, 0x080E0000), (0x080E0000, 0x08100000)])
        self.assertEqual((sm.magic, sm.header, sm.flash_word), (0x54533747, 16, 32))
        self.assertEqual(sm.sector_of(0x080E1234), 1)


class Places(unittest.TestCase):
    def test_a_begin_record_gives_every_place_and_its_flash_word(self):
        sm = StoreMap(MAP)
        commit = S1 + 0x2A0
        b = sm.begin(S1, begin_record(7, commit))
        self.assertEqual((b["generation"], b["commit_address"], b["commit_word"]), (7, commit, commit + 16))
        self.assertEqual(b["words"], {"second_place": S1, "commit_word": commit,
                                      "c3_record": [commit - 64, commit - 32]})

    def test_a_torn_begin_record_is_no_generation(self):
        sm = StoreMap(MAP)
        self.assertIsNone(sm.begin(S1, begin_record(7, S1 + 0x2A0, crc_ok=False)))
        self.assertIsNone(sm.begin(S1, b"\xff" * 32))


if __name__ == "__main__":
    unittest.main()
