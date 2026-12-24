"""T-B7-01, -02, -06: the ignored rows (no honoured byte among them), the field setter, the snapshot's time strip and
diff. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_b7
from testbench.p2 import PORT_DISC, PORT_DUC, PORT_HP

# honoured or conditional bytes that must never be set as "ignored" (Tables B7-1, B7-2, B10-1)
HONOURED = {PORT_DISC: {4, 23, 37, 38, 39} | set(range(5, 13)) | set(range(15, 23)) | set(range(24, 33)),
            PORT_HP: {5, 345, 1443} | set(range(9, 13)) | set(range(329, 333)),
            PORT_DUC: {5, 59} | set(range(9, 18))}


class Rows(unittest.TestCase):
    def test_no_honoured_byte_is_set(self):
        for label, port, sets in t_b7.IGNORED:
            self.assertFalse({i for i, _ in sets} & HONOURED[port], label)

    def test_run_and_ptt_bits_stay(self):
        for label, port, sets in t_b7.IGNORED + [(n, PORT_HP, s) for n, s in t_b7.NEVER_KEY]:
            for i, m in sets:
                if port == PORT_HP and i == 4:
                    self.assertEqual(m & 0x03, 0, label)  # run [0] and PTT0 [1] untouched


class Helpers(unittest.TestCase):
    def test_with_bytes(self):
        self.assertEqual(t_b7.with_bytes(bytes(4), [(1, 0x0F), (3, 0xF0)]), b"\x00\x0f\x00\xf0")

    def test_strip_time_and_diff(self):
        a = {"t_us": 5, "pins": {"PF4": {"level": 1, "t_us": 9}}, "x": [{"t_us": 1, "v": 2}]}
        b = {"t_us": 7, "pins": {"PF4": {"level": 1, "t_us": 3}}, "x": [{"t_us": 4, "v": 2}]}
        self.assertEqual(t_b7.strip_time(a), t_b7.strip_time(b))
        self.assertEqual(t_b7.diff({"a": 1, "b": 2}, {"a": 1, "b": 3, "c": 0}), ["b", "c"])


if __name__ == "__main__":
    unittest.main()
