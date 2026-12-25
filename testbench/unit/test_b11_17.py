"""T-B11-17 (spec 4211d99, B11.7 at a host's command): with the counter signal (I = n mod 2^24, Q = 2^24 - 1 - I)
a stream is contiguous with consecutive numbers, or loses samples and skips by at least one (the count is not
required at a host's command); no packet mixes samples across a gap;
byte 30 bit [0] stays clear. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core
from testbench.t_b5_more import COUNTER_MOD, SAMPLES, judge_b11_17


def pkt(seq, first, jump_at=None, jump=0, form="as sent", qbad=None, step=1, step2_at=None, step2=None):
    head = seq.to_bytes(4, "big") + b"\0" * 8 + (24).to_bytes(2, "big") + (238).to_bytes(2, "big")
    body = b""
    n = first
    for k in range(SAMPLES):
        if k:
            n += step2 if step2_at is not None and k >= step2_at else step
        i = (n + (jump if jump_at is not None and k >= jump_at else 0)) % COUNTER_MOD
        q = COUNTER_MOD - 1 - i
        if form in ("Q inverted", "I and Q swapped, inverted"):
            q = (-q) % COUNTER_MOD
        if qbad is not None and k == qbad:
            q = (q + 5) % COUNTER_MOD
        a, b = (q, i) if form.startswith("I and Q swapped") else (i, q)
        body += a.to_bytes(3, "big") + b.to_bytes(3, "big")
    return head + body


def status(b30=0):
    return b"\0" * 30 + bytes([b30]) + b"\0" * 29


def stream(steps, form="as sent", rates=None, start=0):
    """steps: (seq skip, base-rate ticks lost) between packets; rates: {packet index: step from there on}; 150 packets."""
    out, seq, n, step = [], 0, start, 1
    for i in range(150):
        step = (rates or {}).get(i, step)
        out.append(pkt(seq, n, form=form, step=step))
        skip, lost = steps.get(i, (0, 0))
        seq += 1 + skip
        n += SAMPLES * step + lost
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

    def test_any_skip_of_at_least_one_with_samples_lost_passes(self):
        # 77683fe: the count is not required at a host's command (2 skipped for 100 samples, 1 for 900)
        self.assertTrue(run(stream({10: (2, 100), 20: (1, 900)})).checks[-1]["ok"])

    def test_a_skip_without_samples_lost_fails(self):
        self.assertFalse(run(stream({10: (1, 0)})).checks[-1]["ok"])

    def test_samples_lost_without_a_skip_fail(self):
        self.assertFalse(run(stream({10: (0, 5)})).checks[-1]["ok"])

    def test_a_packet_with_samples_from_both_sides_fails(self):
        ddc = stream({})
        ddc[40] = pkt(40, 40 * SAMPLES, jump_at=100, jump=7)
        self.assertFalse(run(ddc).checks[-2]["ok"])

    def test_byte_30_set_fails(self):
        ctx = run(stream({}), [status(), status(1)])
        self.assertFalse(next(c for c in ctx.checks if "byte 30" in c["name"])["ok"])

    def test_every_i_q_form_of_a_correct_radio_passes(self):
        # fw-m2 F1: P-RX-2's I/Q swap or spectrum inversion must not fail a correct radio
        for form in ("as sent", "I and Q swapped", "Q inverted", "I and Q swapped, inverted"):
            ctx = run(stream({10: (1, 100)}, form))
            self.assertTrue(all(self.oks(ctx)), (form, ctx.checks))
            self.assertTrue(any(form in n for n in ctx.notes), (form, ctx.notes))

    def test_a_q_mismatch_alone_fails(self):
        # fw-m2 N4: one Q word wrong, the I counter intact
        ddc = stream({})
        ddc[60] = pkt(60, 60 * SAMPLES, qbad=17)
        ctx = run(ddc)
        self.assertFalse(next(c for c in ctx.checks if "both sides of a gap" in c["name"])["ok"])

    def test_no_counter_in_the_stream_fails(self):
        ctx = run([b"\0" * 1444] * 120)
        self.assertFalse(next(c for c in ctx.checks if "counter signal found" in c["name"])["ok"])

    def test_a_rate_change_on_a_packet_boundary_passes(self):
        # 4211d99: kept across a rate change only on a boundary (step 1 -> 2 at packet 50, 2 -> 8 at 90)
        ctx = run(stream({}, rates={50: 2, 90: 8}))
        self.assertTrue(all(self.oks(ctx)), ctx.checks)
        self.assertIn("2 rate changes on a boundary", ctx.checks[-1]["detail"])

    def test_a_packet_with_two_rates_fails(self):
        ddc = stream({}, rates={60: 2})
        ddc[59] = pkt(59, 59 * SAMPLES, step=1, step2_at=120, step2=2)  # a counter-contiguous packet of two rates
        self.assertFalse(next(c for c in run(ddc).checks if "two rates" in c["name"])["ok"])

    def test_a_rate_change_with_samples_lost_and_a_skip_passes(self):
        self.assertTrue(all(self.oks(run(stream({40: (1, 300)}, rates={41: 4})))))

    def test_the_2_24_wrap_in_steps_and_gaps(self):
        # about 43.7 s at 384 ksps: start 1000 below the wrap, steps 2, a dropped packet across the wrap
        ctx = run(stream({3: (1, 501)}, rates={0: 2}, start=COUNTER_MOD - 1000))
        self.assertTrue(all(self.oks(ctx)), ctx.checks)

    def test_without_the_signal_the_samples_are_a_part(self):
        ctx = run(stream({10: (1, 100)}), counter=False)
        self.assertTrue(all(self.oks(ctx)))
        self.assertEqual(len(ctx.parts), 1)

    def test_no_part_left_with_the_signal(self):
        self.assertEqual(run(stream({})).parts, [])

    def test_whole_in_the_registry(self):
        from testbench.t_b5_more import t_b11_17
        self.assertTrue(t_b11_17.whole)


class Catalogue(unittest.TestCase):
    def test_the_row(self):
        c = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        r = next(t for t in c["tests"] if t["id"] == "T-B11-17")
        self.assertEqual((r["origin"], r["target"], r["also"], r["pending"]), ("spec", "emulator", ["host"], ["P-RX-2"]))
        self.assertTrue(any("P-RX-2" in n for n in r["notes"]))  # the spec's own text since a40d53c
        self.assertIn("two rates", r["title"])
        self.assertIn("by at least one", r["title"])


class Rates4c42(unittest.TestCase):
    """spec 4c42f38d (0149 (a1)): the retunes at 96 ksps and the rate changes between 48 and 96, not at 192 (count of
    dedd9601: a lawful marked loss at 192 set byte 30 bit 0 in 1 of 85 status packets)."""

    def test_the_rates_used(self):
        import struct
        from unittest import mock
        from testbench import core, p2, t_b5_more
        log = []

        class FakeHost:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def start(self, rate=192, **k):
                log.append(("start", rate))

            def send(self, port, data):
                if port == p2.PORT_DDC:
                    log.append(("rate", struct.unpack_from(">H", data, 18)[0]))

            def recv(self, *a, **k):
                return []
            recv_alive = recv

            def keepalive(self, **k):
                pass

            def stop(self):
                pass

        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(t_b5_more, "Host", FakeHost), mock.patch.object(p2, "need_ddc0", lambda *a, **k: None), \
                mock.patch.object(p2, "need_record", lambda *a, **k: {0x10: 0b111}), \
                mock.patch.object(t_b5_more, "judge_b11_17", lambda *a, **k: None):
            t_b5_more.t_b11_17(ctx)
        self.assertEqual(log[0], ("start", 96))
        self.assertEqual([r for k, r in log if k == "rate"], [48, 96] * 5)


if __name__ == "__main__":
    unittest.main()
