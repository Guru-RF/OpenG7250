"""'At most once per 100 ms' judged on the radio's send clock (net.log) on the emulator, not on the host's receive
times (cdded4f count: T-A1-23 failed on host gaps 86 and 89 ms for answers sent 109 and 104 ms apart). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_a2

PORT = 50123


def seq(n):
    return n.to_bytes(4, "big") + b"\x00" * 8


def entry(n, t_us, port=PORT, d="from_radio", radio_port=7250):
    return {"dir": d, "radio_port": radio_port, "peer": f"10.0.0.2:{port}", "t_us": t_us, "head": seq(n).hex()}


def judge(kind, answers, log, logged=True):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}})
    with mock.patch.object(t_a2, "netlog_read", lambda c: log):
        t_a2.judge_spacing(ctx, "at most once per 100 ms", answers, PORT, logged)
    return ctx


# the cdded4f case: host gaps 86, 89, 156, 168 ms; sent 109, 104, 156, 167 ms apart
HOST = [0.0, 0.086, 0.175, 0.331, 0.499]
SENT = [1_000_000, 1_109_000, 1_213_000, 1_369_000, 1_536_000]


class Spacing(unittest.TestCase):
    def answers(self):
        return [(t, seq(i)) for i, t in enumerate(HOST)]

    def test_emulator_judges_the_send_clock(self):
        log = [entry(i, u) for i, u in enumerate(SENT)] + [entry(9, 5, port=1), entry(0, 7, d="to_radio")]
        ctx = judge("emulator", self.answers(), log)
        self.assertEqual([c["ok"] for c in ctx.checks], [True], ctx.checks)
        self.assertIn("net.log", ctx.checks[0]["detail"])

    def test_emulator_fails_a_send_gap_under_100_ms(self):
        log = [entry(i, u) for i, u in enumerate([0, 95_000, 300_000])]
        self.assertEqual([c["ok"] for c in judge("emulator", self.answers()[:3], log).checks], [False])

    def test_an_answer_missing_from_net_log_is_a_part(self):
        ctx = judge("emulator", self.answers(), [entry(0, 0)])
        self.assertEqual((ctx.checks, len(ctx.parts), ctx.no_pass), ([], 1, True))

    def test_without_net_log_the_emulator_judges_nothing(self):
        ctx = judge("emulator", self.answers(), [], logged=False)
        self.assertEqual((ctx.checks, ctx.no_pass), ([], True))

    def test_the_model_keeps_host_times(self):
        ctx = core.Ctx({"kind": "refmodel", "model": {}, "radio": {"ip": "x"}})
        t_a2.judge_spacing(ctx, "x", [(0.0, seq(0)), (0.095, seq(1))], PORT, False)
        self.assertEqual([c["ok"] for c in ctx.checks], [True])


class B5_12(unittest.TestCase):
    """T-B5-12's LINK_STATUS answers go through the same judge, raw bytes kept for net.log."""

    def test_link_answers_keep_raw_packets_with_link_status(self):
        import struct
        from testbench import t_b5_more as B
        with_ls = seq(1)[:4] + struct.pack(">HI", B.LINK_STATUS, 1)
        without = seq(2)[:4] + struct.pack(">HI", 0x0001, 0)
        got = [(7250, with_ls, 0.5), (7250, without, 0.6), (1025, with_ls, 0.7)]
        self.assertEqual(B.link_answers(got), [(0.5, with_ls)])
        logged = dict(entry(1, 3_000), head=with_ls[:16].hex())  # net.log's head: the packet's first 16 bytes
        ctx = judge("emulator", B.link_answers(got), [logged])
        self.assertEqual([c["ok"] for c in ctx.checks], [True])


class InOrder(unittest.TestCase):
    """A register counter restarts with each session: a sequence number can come back; packets take entries in order."""

    def test_a_repeated_number_takes_the_next_entry(self):
        log = [entry(0, 100), entry(1, 200), entry(0, 1_300_000), entry(0, 2_400_000)]
        got = t_a2.reg_send_us(log, PORT, [seq(0), seq(0), seq(0)])
        self.assertEqual(got, [100, 1_300_000, 2_400_000])

    def test_the_head_tells_two_packets_with_one_number_apart(self):
        # a session's first register packet is number 0 whether it holds the record or a token push
        rec = (0).to_bytes(4, "big") + bytes.fromhex("0000473732350001")
        tok = (0).to_bytes(4, "big") + bytes.fromhex("0200deadbeef0202")
        e = lambda d, t: {"dir": "from_radio", "radio_port": 7250, "peer": f"10.0.0.2:{PORT}", "t_us": t, "head": d.hex()}
        log = [e(rec, 100), e(tok, 500_000), e(rec, 1_200_000)]
        self.assertEqual(t_a2.reg_send_us(log, PORT, [rec + b"x", rec + b"y"]), [100, 1_200_000])

    def test_the_count_9b9011f_shape_identical_records(self):
        # T-B4-15 on c9458df: 'gaps [0.0, 0.0, 0.0, 0.0] s', five unasked records with the same head (each session's
        # first register packet: number 0, the record's first pairs); matched in order since 6ed09f4, each takes its
        # own entry and the gaps are the real ones
        rec = (0).to_bytes(4, "big") + bytes.fromhex("0000473732350001")
        e = lambda t: {"dir": "from_radio", "radio_port": 7250, "peer": f"10.0.0.2:{PORT}", "t_us": t, "head": rec.hex()}
        times = [100_000, 1_300_000, 2_510_000, 3_720_000, 4_930_000]
        got = t_a2.reg_send_us([e(t) for t in times], PORT, [rec + b"r"] * 5)
        self.assertEqual(got, times)
        gaps = [(b - a) / 1e6 for a, b in zip(got, got[1:])]
        self.assertTrue(all(g >= 1.0 for g in gaps), gaps)

    def test_a_packet_not_in_the_log_takes_nothing(self):
        log = [entry(0, 100), entry(2, 300)]
        self.assertEqual(t_a2.reg_send_us(log, PORT, [seq(0), seq(1), seq(2)]), [100, None, 300])

    def test_the_model_basis_is_loose(self):
        self.assertAlmostEqual(t_a2.floor_of("net.log send times, the model's clock", 1.0), 0.9)
        self.assertAlmostEqual(t_a2.floor_of("net.log send times, emulated clock", 1.0), 0.999)


if __name__ == "__main__":
    unittest.main()
