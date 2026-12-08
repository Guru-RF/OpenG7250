"""T-B11-17 (spec 192bc8d, B11.7 at a host's command): with the counter signal (I = n mod 2^24, Q = 2^24 - 1 - I)
a stream is contiguous with consecutive numbers or skips by ceil(lost / 238); no packet mixes samples across a gap;
byte 30 bit [0] stays clear. No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core
from testbench.t_b5_more import COUNTER_MOD, SAMPLES, judge_b11_17


def pkt(seq, first, jump_at=None, jump=0):
    head = seq.to_bytes(4, "big") + b"\0" * 8 + (24).to_bytes(2, "big") + (238).to_bytes(2, "big")
    body = b""
    for k in range(SAMPLES):
        i = (first + k + (jump if jump_at is not None and k >= jump_at else 0)) % COUNTER_MOD
        body += i.to_bytes(3, "big") + (COUNTER_MOD - 1 - i).to_bytes(3, "big")
    return head + body


def status(b30=0):
    return b"\0" * 30 + bytes([b30]) + b"\0" * 29


def stream(steps):
    """steps: (seq skip, samples lost) between packets; 150 packets in all."""
    out, seq, n = [], 0, 0
    for i in range(150):
        out.append(pkt(seq, n))
        skip, lost = steps.get(i, (0, 0))
        seq += 1 + skip
        n += SAMPLES + lost
    return out


def run(ddc, st=None, counter=True):
    ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})
    judge_b11_17(ctx, ddc, st if st is not None else [status()] * 10, counter)
    return ctx


class Judge(unittest.TestCase):
    def oks(self, ctx):
        return [c["ok"] for c in ctx.checks]

    def test_kept_and_dropped_steps_pass(self):
        # a retune that keeps the samples, one that drops 100 (1 packet), one that drops 300 (2 packets)
        ctx = run(stream({10: (1, 100), 20: (2, 300), 30: (0, 0)}))
        self.assertTrue(all(self.oks(ctx)), ctx.checks)
        self.assertIn("2 skips", ctx.checks[-1]["detail"])

    def test_a_skip_that_does_not_match_the_lost_samples_fails(self):
        self.assertFalse(run(stream({10: (2, 100)})).checks[-1]["ok"])

    def test_samples_lost_without_a_skip_fail(self):
        self.assertFalse(run(stream({10: (0, 5)})).checks[-1]["ok"])

    def test_a_packet_with_samples_from_both_sides_fails(self):
        ddc = stream({})
        ddc[40] = pkt(40, 40 * SAMPLES, jump_at=100, jump=7)
        self.assertFalse(run(ddc).checks[-2]["ok"])

    def test_byte_30_set_fails(self):
        ctx = run(stream({}), [status(), status(1)])
        self.assertFalse(next(c for c in ctx.checks if "byte 30" in c["name"])["ok"])

    def test_without_the_signal_the_samples_are_a_part(self):
        ctx = run(stream({10: (1, 100)}), counter=False)
        self.assertTrue(all(self.oks(ctx)))
        self.assertEqual(len(ctx.parts), 1)

    def test_whole_in_the_registry(self):
        from testbench.t_b5_more import t_b11_17
        self.assertTrue(t_b11_17.whole)


class Catalogue(unittest.TestCase):
    def test_the_row(self):
        c = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        r = next(t for t in c["tests"] if t["id"] == "T-B11-17")
        self.assertEqual((r["origin"], r["target"], r["also"], r["pending"]), ("spec", "emulator", ["host"], ["P-RX-2"]))
        self.assertIn("192bc8d", r["notes"][0])


if __name__ == "__main__":
    unittest.main()
