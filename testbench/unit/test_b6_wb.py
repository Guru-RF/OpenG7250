import struct
import unittest

from testbench import t_b6_wb as W


def stream(n, period_us=50_000, spacing_us=500, start_us=10_000, drop=(), jitter=None):
    """(sequence number, send time us) of n frames; drop: (frame, number) pairs not sent."""
    out = []
    for f in range(n):
        t0 = start_us + f * period_us + (jitter(f) if jitter else 0)
        out += [(i, t0 + i * spacing_us) for i in range(8) if (f, i) not in drop]
    return out


class Ctx:
    def __init__(self):
        self.checks, self.notes, self.parts, self.no_pass = [], [], [], False

    def check(self, name, ok, detail=""):
        self.checks.append((name, bool(ok), detail))
        return ok

    def eq(self, name, got, want):
        return self.check(name, got == want, f"{got} / {want}")

    def part(self, what):
        self.parts.append(what)

    def bad(self):
        return [c for c in self.checks if not c[1]]


def judge(pk, enable_us=0, flags=(), slack=2):
    c = Ctx()
    W.judge_frames(c, "wb", pk, enable_us, list(flags), slack)
    return c


class Wideband0140(unittest.TestCase):
    """B6.10 with 0140 items 3 and 4 (spec 86825544): measured at sequence number 0, any 20 frame gaps 1 s +- 2 %,
    every frame gap at most 55 ms, a frame's packets in order and before the next frame's first, the first frame within
    55 ms of the enable; a gap over a drop under B11.7 not judged."""

    def test_25_good_frames_pass(self):
        c = judge(stream(25))
        self.assertEqual((c.bad(), c.parts), ([], []))

    def test_no_bound_inside_a_frame(self):
        # the processor hands packets on as space frees (B6.10): 8 packets spread over 40 ms
        self.assertEqual(judge(stream(25, spacing_us=5_000)).bad(), [])

    def test_a_frame_gap_over_55_ms_fails(self):
        pk = stream(25, jitter=lambda f: 6_000 if f == 10 else 0)  # gap 9-10 is 56 ms
        self.assertTrue(any("at most 55 ms" in b[0] for b in judge(pk).bad()))

    def test_a_drifting_period_fails_the_mean(self):
        bad = judge(stream(25, period_us=51_100)).bad()  # 1.022 s per 20 gaps
        self.assertTrue(any("any 20" in b[0] for b in bad), bad)

    def test_jitter_at_frame_starts_passes(self):
        self.assertEqual(judge(stream(25, jitter=lambda f: 4_000 * (f % 2))).bad(), [])

    def test_a_dropped_packet_is_a_counted_loss(self):
        pk = stream(25, drop={(5, 3)}, jitter=lambda f: 8_000 if f == 6 else 0)  # frame 6 late: spans the drop
        c = judge(pk)
        self.assertEqual(c.bad(), [])
        self.assertTrue(any("1 packets dropped" in n for n in c.notes), c.notes)

    def test_a_dropped_first_packet_starts_its_frame_late(self):
        c = judge(stream(25, drop={(7, 0)}))
        self.assertEqual(c.bad(), [])

    def test_a_whole_frame_dropped_with_the_status_flag_is_excused(self):
        pk = [x for x in stream(25) if not 60_000 <= x[1] < 60_000 + 8 * 500]  # frame 1 (t0 60 ms) gone whole
        self.assertTrue(judge(pk).bad())  # 100 ms gap without a flag fails
        self.assertEqual(judge(pk, flags=[70_000]).bad(), [])

    def test_out_of_order_packets_fail(self):
        pk = stream(25)
        pk[10], pk[11] = pk[11], pk[10]
        self.assertTrue(any("in order" in b[0] for b in judge(pk).bad()))

    def test_a_number_above_7_fails(self):
        pk = stream(25)
        pk[3] = (9, pk[3][1])
        self.assertTrue(any("in order" in b[0] for b in judge(pk).bad()))

    def test_first_frame_within_55_ms_of_the_enable(self):
        self.assertEqual(judge(stream(25, start_us=55_000)).bad(), [])
        self.assertTrue(any("of the enable" in b[0] for b in judge(stream(25, start_us=56_000)).bad()))

    def test_fewer_than_21_frames_leave_the_mean_a_part(self):
        c = judge(stream(15))
        self.assertEqual(c.bad(), [])
        self.assertTrue(c.no_pass and any("not judged" in p for p in c.parts))

    def test_no_enable_time_is_a_part(self):
        c = judge(stream(25), enable_us=None)
        self.assertTrue(c.no_pass)

    def test_frames_and_gaps(self):
        frames, bad = W.wb_frames(stream(3, drop={(2, 7)}))
        gaps, ex, drops = W.frame_gaps(frames)
        self.assertEqual((bad, gaps, ex, drops), ([], [50_000, 50_000], set(), 0))  # the last frame counted to its last

    def test_lengths(self):
        # B6.10 fixes 1028 bytes (the old units' frames(20, length=1024) case)
        good = [struct.pack(">I", i % 8) + bytes(W.WB_LEN - 4) for i in range(16)]
        self.assertEqual(W.wb_lengths(good), [W.WB_LEN])
        self.assertEqual(W.wb_lengths(good[:5] + [bytes(1024)] + good[5:]), [1024, W.WB_LEN])
        self.assertNotEqual(W.wb_lengths([bytes(1024)] * 8), [W.WB_LEN])
        self.assertEqual(W.wb_lengths([]), [])

    def test_t_b6_21_is_not_whole(self):
        # before M2 its judged half passes with the from-M2 half a part (as before 0140); an unjudged mean or enable
        # sets no_pass instead
        from testbench.core import REGISTRY
        self.assertFalse(REGISTRY["T-B6-21"].whole)

    def test_seq_of(self):
        self.assertEqual(W.seq_of(struct.pack(">I", 5) + bytes(4)), 5)


class Wideband(unittest.TestCase):
    def test_the_enable_packet(self):
        g = W.wideband_general()
        self.assertEqual((len(g), g[23], g[24:29]), (60, 1, b"\x00" * 5))


if __name__ == "__main__":
    unittest.main()
