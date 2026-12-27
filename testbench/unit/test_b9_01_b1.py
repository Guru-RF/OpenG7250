"""T-B9-01 under 0152 (b1): keyed beside a DUC stream the status every 2 ms (100 gaps 200 ms +- 1 %, each at most 3 ms,
the first within 3 ms of the key); keyed with CW the radio forms or no DUC stream, every 1 ms. The 0cec9687 count's
fail (the largest gap 2.25 ms against 2 ms) was the 1 ms rule applied beside the bench's DUC feed. No network. MIT,
Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_b9 as B


def ok(gaps, rule):
    cap_ok, _, mean_ok, _ = B.judge_periodic(gaps, rule)
    return cap_ok and mean_ok is not False


class B1(unittest.TestCase):
    def test_2_ms_gaps_pass_beside_fail_the_1_ms_rule(self):
        gaps = [2_000] * 150
        self.assertTrue(ok(gaps, B.KEYED_DUC))
        self.assertFalse(ok(gaps, B.KEYED))

    def test_a_2_25_ms_gap_beside_is_inside_the_3_ms_cap(self):  # 0cec9687: 380 gaps over, largest 2.25 ms
        gaps = [2_000] * 60 + [2_250, 1_750] * 20 + [2_000] * 50
        self.assertTrue(ok(gaps, B.KEYED_DUC))
        self.assertFalse(ok([2_000] * 60 + [3_100] + [2_000] * 60, B.KEYED_DUC), "over 3 ms")

    def test_the_rules(self):
        self.assertEqual(B.KEYED_DUC, (2_000, 100, 0.01, 3_000))
        self.assertEqual(B.FIRST_AFTER_KEY_DUC_US, 3_000)


class FakeCtx:
    def __init__(self):
        self.checks, self.parts, self.notes, self.no_pass = [], [], [], False
        self.endpoint = {"kind": "model", "fixtures": ["rf.log", "hw.observe", "net.log"]}

    def check(self, name, ok, detail=""):
        self.checks.append((name, bool(ok), detail))
        return ok

    def part(self, what):
        self.parts.append(what)


class FakeHost:
    feed_iq, ask_iq, port = True, False, 50000

    def recv_alive(self, secs, port):
        return []

    def mute(self):
        self.feed_iq = False


class StreamEnd(unittest.TestCase):
    """spec 347b464f, gate 474 N1: the end case under PTT, judged from 4 ms after the end until the unkey."""

    def run_end(self, ts, unkey, stop_s=1.0):
        ctx = FakeCtx()
        with mock.patch("testbench.t_0142.radio_us", lambda c: int(stop_s * 1e6)), \
                mock.patch.object(B, "status_times", lambda *a: list(ts)), \
                mock.patch.object(B, "rf_unkey_after", lambda c, t: unkey), \
                mock.patch.object(B, "is_model", lambda e: True):
            B.stream_end_case(ctx, FakeHost(), True)
        return ctx

    def test_judged_to_the_unkey_with_its_length(self):
        ts = [0.98 + i * 0.001 for i in range(120)]  # 1 ms status from before the end (1.025 s) past the unkey
        ctx = self.run_end(ts, unkey=1.09)
        names = [c[0] for c in ctx.checks]
        self.assertTrue(all(c[1] for c in ctx.checks), ctx.checks)
        self.assertTrue(any("61.0 ms long" in n for n in names), names)
        self.assertFalse(ctx.parts)
        self.assertFalse(ctx.no_pass)
        self.assertTrue(any("does not apply" in n for n in ctx.notes))

    def test_an_empty_window_is_a_part_with_no_pass(self):  # the unkey before end + 4 ms
        ts = [0.98 + i * 0.001 for i in range(60)]
        ctx = self.run_end(ts, unkey=1.027)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("empty" in p for p in ctx.parts), ctx.parts)

    def test_a_gap_over_the_cap_past_the_end_fails(self):  # over 2 ms + the model's host slack (10 ms)
        ts = [t for t in (0.98 + i * 0.001 for i in range(120)) if not 1.0495 < t < 1.0635]
        ctx = self.run_end(ts, unkey=1.09)
        self.assertFalse(all(c[1] for c in ctx.checks))

    def test_gap_across(self):
        self.assertEqual(B.gap_across([1.0, 1.002, 1.004], 1.003), 2000)
        self.assertIsNone(B.gap_across([1.0], 1.003))


if __name__ == "__main__":
    unittest.main()
