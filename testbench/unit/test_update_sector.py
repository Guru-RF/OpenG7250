"""T-A1-56: the sector of a flash.log entry. flash.log gives the address as a hex string ("0x080E0060"), as
t_flash reads it; a number and a sector field also. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_update as U


class SectorOf(unittest.TestCase):
    def test_hex_string_address(self):
        self.assertEqual(U.sector_of({"op": "program", "address": "0x080E0060"}), 7)

    def test_sector_1_hex(self):
        self.assertEqual(U.sector_of({"op": "erase", "address": "0x08020000"}), 1)

    def test_number_address(self):
        self.assertEqual(U.sector_of({"op": "program", "address": 0x0804_0010}), 2)

    def test_sector_field(self):
        self.assertEqual(U.sector_of({"op": "erase", "sector": 5}), 5)

    def test_neither(self):
        self.assertIsNone(U.sector_of({"op": "erase"}))


if __name__ == "__main__":
    unittest.main()
