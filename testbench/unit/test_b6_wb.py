import struct
import unittest

from testbench import t_b6_wb as W


def frames(n, seq_start=0, length=1028):
    out, t = [], 0.0
    for f in range(n):
        for i in range(8):
            out.append((struct.pack(">I", (seq_start + i) % 8) + bytes(length - 4), t + i * 0.005))
        t += 0.05
    return out


class Wideband(unittest.TestCase):
    def test_twenty_good_frames(self):
        self.assertEqual(W.judge_wideband(frames(20), 1.0), [])

    def test_starting_mid_frame_is_fine(self):
        self.assertEqual(W.judge_wideband(frames(21)[5:165], 1.0), [])

    def test_wrong_length(self):
        self.assertTrue(any("lengths" in b for b in W.judge_wideband(frames(20, length=1024), 1.0)))

    def test_a_lost_packet_breaks_the_sequence(self):
        p = frames(20)
        del p[11]
        self.assertTrue(any("sequence" in b for b in W.judge_wideband(p, 1.0)))

    def test_too_few_frames(self):
        self.assertTrue(any("frames" in b for b in W.judge_wideband(frames(10), 1.0)))

    def test_nothing(self):
        self.assertEqual(W.judge_wideband([], 1.0), ["no wideband packet"])

    def test_the_enable_packet(self):
        g = W.wideband_general()
        self.assertEqual((len(g), g[23], g[24:29]), (60, 1, b"\x00" * 5))


if __name__ == "__main__":
    unittest.main()
