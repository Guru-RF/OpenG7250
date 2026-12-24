"""T-B3-01, T-B3-03, T-B3-15, T-B3-19 (B3.1, B3.2, B3.4, B3.8) against fake hosts: each passes on a correct
radio and fails on a broken one. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, t_p2
from testbench.core import Ctx, Skip


def reply(b4=2, b21=1):
    d = bytearray(60)
    d[4], d[11], d[12], d[21] = b4, 200, 44, b21
    return bytes(d)


class FakeHost:
    """A host socket whose recv() hands out scripted datagrams (port, data, t)."""
    script = {}

    def __init__(self, net=None, idx=0, port=0):
        self.idx, self.sent = idx, []

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def send(self, port, data, kind="unicast"):
        if kind != "unicast" and kind not in self.script.get("kinds", ()):
            raise Skip(f"fixture:net.broadcast ({kind})")
        self.sent.append((port, data, kind))

    def recv(self, timeout=0.5, from_port=None, until=None):
        got = self.script.get("recv", lambda h, p: [])(self, from_port)
        return [x for x in got if from_port is None or x[0] == from_port]

    def recv_alive(self, timeout, from_port=None, every=0.1):
        return self.recv(timeout, from_port)

    def start(self, *a, **k):
        pass

    def stop(self, *a, **k):
        pass

    def drain(self, *a):
        pass

    def keepalive(self, **k):
        pass

    def discover(self, timeout=0.5, kind="unicast"):
        return [reply(b21=self.script.get("b21", 1))]


def run(fn, script, hosts=2):
    FakeHost.script = script
    ctx = Ctx(dict(radio=dict(ip="192.168.73.50"), hosts=[dict(ip=f"192.168.73.{20 + i}", in_subnet=True)
                                                           for i in range(hosts)]))
    with mock.patch.object(t_p2, "Host", FakeHost), mock.patch.object(t_p2, "host", lambda c: FakeHost()), \
            mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        return core.run_one("T-X", ctx)


def n_replies(n):
    return dict(kinds=("limited", "directed"), recv=lambda h, p: [(1024, reply(), 0.0)] * n)


class Broadcasts(unittest.TestCase):
    def test_one_reply_passes_two_or_none_fail(self):
        for fn in (t_p2.t_b3_01, t_p2.t_b3_03):
            self.assertEqual(run(fn, n_replies(1))["status"], "pass")
            self.assertEqual(run(fn, n_replies(2))["status"], "fail")
            self.assertEqual(run(fn, n_replies(0))["status"], "fail")

    def test_no_broadcast_in_the_endpoint_skips(self):
        self.assertEqual(run(t_p2.t_b3_01, dict(kinds=()))["status"], "skip")


class PhaseWord(unittest.TestCase):
    def go(self, b21, clock, reason=0):
        rec = t_p2.Record({0x12: clock, 0x0C: 1})
        with mock.patch.object(t_p2, "need_record", lambda ctx, h: rec), \
                mock.patch.object(t_p2, "ddc0_offered", lambda ctx, h: True), \
                mock.patch.object(t_p2, "_stream_status", lambda h, *a: reason):
            return run(t_p2.t_b3_15, dict(b21=b21))

    def test_never_a_pass_the_tuning_not_seen(self):
        r = self.go(1, 122_880_000)
        self.assertEqual(r["status"], "skip")
        self.assertTrue(all(c["ok"] for c in r["checks"]), r["checks"])

    def test_wrong_byte_21_clock_or_a_mismatch_fail(self):
        self.assertEqual(self.go(0, 122_880_000)["status"], "fail")
        self.assertEqual(self.go(1, 100_000_000)["status"], "fail")
        self.assertEqual(self.go(1, 122_880_000, reason=13)["status"], "fail")


class NonOwnerWhileStreaming(unittest.TestCase):
    def go(self, b4=3, gap=False, hosts=2):
        seq = iter(range(100_000))

        def recv(h, port):
            if port == t_p2.PORT_DDC0:
                out = []
                for _ in range(5):
                    s = next(seq)
                    if gap and s == 40:
                        s = next(seq)
                    out.append((port, struct.pack(">I", s) + bytes(1440), 0.0))
                return out
            if port == t_p2.PORT_DISC and h.idx == 1 and any(p == 1024 for p, _, _ in h.sent[-1:]):
                h.sent.append((0, b"", "answered"))
                return [(1024, reply(b4=b4), 0.0)]
            return []
        with mock.patch.object(t_p2, "need_ddc0", lambda ctx, h: None):
            return run(t_p2.t_b3_19, dict(recv=recv), hosts)

    def test_passes_on_a_correct_radio(self):
        r = self.go()
        self.assertEqual(r["status"], "pass", r)

    def test_a_gap_or_byte_4_of_2_fails(self):
        self.assertEqual(self.go(gap=True)["status"], "fail")
        self.assertEqual(self.go(b4=2)["status"], "fail")

    def test_one_host_only_skips(self):
        self.assertEqual(self.go(hosts=1)["status"], "skip")


class B6_27_Counted(unittest.TestCase):
    """fw (30 Nov): STREAM_STATUS before any session reads 9 in all four bytes; after a takeover by a High Priority
    packet alone DDC0 has reason 2 before P-RX-2 (both in T-B6-27)."""

    def go(self, before, after_takeover):
        from testbench import mgmt
        statuses = iter([before, 2, after_takeover])
        with mock.patch.object(t_p2, "need_record", lambda ctx, h: {0x0C: 2}), \
                mock.patch.object(t_p2, "running_seen_by", lambda h, t=0.3: 2), \
                mock.patch.object(t_p2, "_stream_status", lambda h, *a: next(statuses)), \
                mock.patch.object(mgmt, "Mgmt", mock.MagicMock()), \
                mock.patch.object(mgmt, "identify", lambda ctx, c: {1: b"G7250"}):
            return run(t_p2.t_b6_27, dict(recv=lambda h, p: []))

    def test_right_values_pass(self):
        self.assertEqual(self.go(0x09090909, 2)["status"], "pass")

    def test_a_not_offered_byte_before_a_session_or_another_reason_after_takeover_fails(self):
        self.assertEqual(self.go(0x02020909, 2)["status"], "fail")
        self.assertEqual(self.go(0x09090909, 1)["status"], "fail")


class FrameWord(unittest.TestCase):
    """PLAN 19: T-B3-15 judges the tuning on an emulator that offers fpga.frame (HIS 80: the receive NCO words at
    offsets 1 and 5 of the 0x01 frame); without it the tuning stays a needs-radio part."""

    def go(self, frames, offered=True, ddc0=True):
        rec = t_p2.Record({0x12: 122_880_000, 0x0C: 1 if ddc0 else 0})
        seq = iter(frames)
        last = [frames[0]]

        def fixture(ctx, op, **a):
            self.assertEqual(op, "fpga.frame")
            last[0] = next(seq, last[0])
            return last[0]

        def need(ctx, op):
            if not offered:
                raise Skip(f"fixture:{op}")
        with mock.patch.object(t_p2, "need_record", lambda ctx, h: rec), \
                mock.patch.object(t_p2, "ddc0_offered", lambda ctx, h: ddc0), \
                mock.patch.object(t_p2, "_stream_status", lambda h, *a: 0), \
                mock.patch.object(core.Ctx, "fixture", fixture), mock.patch.object(core.Ctx, "need", need):
            return run(t_p2.t_b3_15, dict(b21=1))

    @staticmethod
    def frame(w1, w5, writes):
        b = bytes([0x10]) + w1.to_bytes(4, "big") + w5.to_bytes(4, "big") + bytes(15)
        return {"frame": b.hex(), "writes": writes}

    def test_the_word_of_7_1_mhz_in_either_receive_word_passes(self):
        w = t_p2.phase(7.1e6)
        self.assertEqual(w, round(2**32 * 7_100_000 / 122_880_000))
        before = {"frame": None, "writes": 0}
        for f in (self.frame(w, 0x12345678, 1), self.frame(0x12345678, w, 1), self.frame(w + 1, 0, 1)):
            r = self.go([before, f])
            self.assertEqual(r["status"], "pass", r)

    def test_a_wrong_word_or_no_new_frame_fails(self):
        w = t_p2.phase(7.1e6)
        old = self.frame(w, w, 3)
        self.assertEqual(self.go([old, self.frame(w + 2, w - 2, 4)])["status"], "fail")
        self.assertEqual(self.go([old, old])["status"], "fail", "the frame from before the start does not count")
        self.assertEqual(self.go([{"frame": None, "writes": 0}, {"frame": "00ff", "writes": 1}])["status"], "fail")

    def test_without_fpga_frame_or_ddc0_no_pass(self):
        w = t_p2.phase(7.1e6)
        self.assertEqual(self.go([self.frame(w, w, 1)], offered=False)["status"], "skip")
        self.assertEqual(self.go([self.frame(w, w, 1)], ddc0=False)["status"], "skip")


if __name__ == "__main__":
    unittest.main()
