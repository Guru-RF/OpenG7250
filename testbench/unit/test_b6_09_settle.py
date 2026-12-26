"""T-B6-09's armed sessions by observation (openg7250's go, 25 Dec, after fw-m4 on 0144: a DDC0 frame is written only
in the RF safe state, a rate asked while armed waits with reason 16): DDC0 streaming at the rate before each arm, a
disarm shown (TX_ARM_STATE 0, DDC0 not held with reason 16) before each stop. Fakes; no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_radio_bodies as R
from testbench.p2 import PORT_DDC, PORT_DDC0


class FakeHost:
    def __init__(self, ddc0=True):
        self.ddc0, self.waits = ddc0, 0

    def recv_alive(self, timeout, port=None, every=0.1):
        self.waits += 1
        return [(PORT_DDC0, b"\0" * 8, 0.0)] if self.ddc0 else [(PORT_DDC, b"\0" * 8, 0.0)]


def seq(*xs):
    it = iter(xs)
    last = [None]

    def f(*a):
        last[0] = next(it, last[0])
        return last[0]
    return f


class Streaming(unittest.TestCase):
    def test_packets_and_running_reason_0(self):
        ok, detail = R.ddc0_streaming(FakeHost(), 0.5, status=seq(0x80))
        self.assertTrue(ok, detail)

    def test_waits_through_reason_16(self):
        h = FakeHost()
        ok, detail = R.ddc0_streaming(h, 1.0, status=seq(16, 16, 0x80))
        self.assertTrue(ok, detail)
        self.assertEqual(h.waits, 3)

    def test_not_reached_names_the_reason(self):
        ok, detail = R.ddc0_streaming(FakeHost(), 0.1, status=seq(16))
        self.assertFalse(ok)
        self.assertIn("reason 16", detail)

    def test_running_without_packets_is_not_streaming(self):
        ok, detail = R.ddc0_streaming(FakeHost(ddc0=False), 0.1, status=seq(0x80))
        self.assertFalse(ok)
        self.assertIn("0 DDC0 packets", detail)


class Disarm(unittest.TestCase):
    def run_(self, arms, statuses, limit=0.5):
        writes = []
        with mock.patch("testbench.t_b10_more.arm", lambda h, v: writes.append(v)):
            ok, detail = R.disarm_settled(FakeHost(), limit, status=seq(*statuses), arm_state=seq(*arms))
        return ok, detail, writes

    def test_disarm_write_then_settled(self):
        ok, detail, writes = self.run_([1, 0], [16, 0])
        self.assertTrue(ok, detail)
        self.assertEqual(writes, [0])

    def test_held_reason_16_is_not_settled(self):
        ok, detail, _ = self.run_([0], [16], limit=0.1)
        self.assertFalse(ok)
        self.assertIn("0x10", detail)

    def test_still_armed_is_not_settled(self):
        ok, detail, _ = self.run_([1], [0x80], limit=0.1)
        self.assertFalse(ok)
        self.assertIn("TX_ARM_STATE [3:0] 1", detail)


class ArmedAt(unittest.TestCase):
    def run_(self, ready):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        made = {}

        class Owner:
            def __init__(self, ctx, h):
                made["o"] = self

            def setup(self, mode_class, rate=192, before_arm=None):
                made["rate"], made["armed"] = rate, False
                if before_arm is not None and not before_arm():
                    return False
                made["armed"] = True
                return True
        with mock.patch("testbench.t_m3_atu.Owner", Owner), \
                mock.patch.object(R, "ddc0_streaming", lambda h: (ready, "detail")):
            o = R.armed_at(c, FakeHost(), 96, "96 ksps, armed")
        return c, o, made

    def test_armed_after_ddc0_streams(self):
        c, o, made = self.run_(True)
        self.assertIs(o, made["o"])
        self.assertEqual((made["rate"], made["armed"]), (96, True))
        self.assertTrue(c.checks[0]["ok"] and "before the arm" in c.checks[0]["name"])

    def test_not_streaming_a_fail_and_no_arm(self):
        c, o, made = self.run_(False)
        self.assertIsNone(o)
        self.assertFalse(made["armed"])
        self.assertFalse(c.checks[0]["ok"])


class Budget(unittest.TestCase):
    """openg7250, 25 Dec: T-B6-09 ran out of the default 30 s; the budget counted, a run-out a part, not an error."""

    def test_the_catalogue_holds_the_budget(self):
        import json
        import pathlib
        cat = json.loads((pathlib.Path(R.__file__).resolve().parent.parent / "catalogue" / "catalogue.json").read_text())
        row = next(t for t in cat["tests"] if t["id"] == "T-B6-09")
        self.assertEqual(row.get("timeout_s"), R.B6_09_BUDGET_S)

    def test_four_rates_fit_with_margin(self):
        need = sum(4 * R.b6_09_cost(m, 2.0) for m in ("none", "beside", "armed", "keyed"))
        self.assertLess(need * 2, R.B6_09_BUDGET_S, need)

    def test_guard(self):
        self.assertTrue(R.budget_left(100.0, 6.0))
        self.assertFalse(R.budget_left(R.B6_09_BUDGET_S - 10.0, 6.0))

    def test_a_run_out_is_a_part_no_pass(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        R.out_of_budget(c, "192 ksps, armed", 175.0, 7.0)
        self.assertTrue(c.no_pass)
        self.assertIn("not run, the row's budget", c.parts[0])


def pkts(*seqs):
    return [n.to_bytes(4, "big") + b"\0" * 4 for n in seqs]


class Span(unittest.TestCase):
    """openg7250's go, 25 Dec: "without loss" on N consecutive sequence numbers from the first judged, a tail of up to
    2 s more radio time for packets still on the way; short with no gap a part (DDC0 delivery lagged), a gap a fail."""

    def test_judge(self):
        self.assertEqual(R.judge_span(pkts(*range(5, 10)), 5)[0], "ok")
        self.assertEqual(R.judge_span(pkts(*range(5, 12)), 5)[0], "ok")  # more than N: the first N judged
        self.assertEqual(R.judge_span(pkts(5, 6, 8, 9, 10), 5)[0], "fail")
        v, detail = R.judge_span(pkts(5, 6, 7), 5, sign=True)
        self.assertEqual(v, "lag")
        self.assertIn("3 of 5", detail)

    def test_short_without_a_sign_of_streaming_is_a_fail(self):  # gate 331 F1: a stall is not a bench lag
        v, detail = R.judge_span(pkts(5, 6, 7), 5)
        self.assertEqual(v, "fail")
        self.assertIn("no sign the radio kept streaming", detail)

    def test_no_packet_is_always_a_fail(self):
        for sign in (False, True):
            v, detail = R.judge_span([], 5, sign=sign)
            self.assertEqual(v, "fail")
            self.assertIn("no DDC0 packet", detail)

    def test_the_sign(self):
        self.assertTrue(R.lag_sign(3, 0x80))
        self.assertFalse(R.lag_sign(0, 0x80))  # nothing in the tail: stopped
        self.assertFalse(R.lag_sign(3, 0x90))  # not running, reason 16
        self.assertFalse(R.lag_sign(3, None))

    def test_span_and_wrap(self):
        self.assertEqual(R.seq_span(pkts(0xFFFFFFFE, 0xFFFFFFFF, 0, 1)), 4)
        self.assertEqual(R.seq_span([]), 0)
        self.assertTrue(R.span_reached(pkts(1, 5), 5, by_span=True))  # 192: the span, skips lawful when marked
        self.assertFalse(R.span_reached(pkts(1, 5), 5, by_span=False))

    def test_tail_collects_until_the_span_is_in(self):
        class H:
            def __init__(self):
                self.next, self.keeps = 3, 0

            def recv(self, t, port=None):
                self.next += 1
                return [(PORT_DDC0, pkts(self.next)[0], 0.0), (PORT_DDC, b"\0" * 40, 0.0)]
        h = H()
        extra = R.tail_until(h, pkts(1, 2, 3), 6, False, lambda: setattr(h, "keeps", h.keeps + 1), limit_s=2.0)
        self.assertEqual([R.seq_of(d) for p_, d, _ in extra if p_ == PORT_DDC0], [4, 5, 6])
        self.assertEqual(h.keeps, 3)
        self.assertEqual(len(extra), 6, "every port kept in order (the status packets for the marks)")

    def test_tail_gives_up_after_its_radio_time(self):
        class H:
            def recv(self, t, port=None):
                return []
        self.assertEqual(R.tail_until(H(), pkts(1), 5, False, lambda: None, limit_s=0.1), [])

    def test_no_tail_when_already_in(self):
        class H:
            def recv(self, t, port=None):
                raise AssertionError("no receive needed")
        self.assertEqual(R.tail_until(H(), pkts(1, 2, 3), 3, False, lambda: None), [])


class Short192(unittest.TestCase):
    """Gate 331 F1 at 192 ksps: a span short of N a part only with the sign the radio kept streaming, else a fail."""

    def run_(self, tail_n, status):
        c = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": []})
        alive = lambda h, secs, port=None, stamps=None: [(PORT_DDC0, n.to_bytes(4, "big") + b"\0" * 4, 0.0) for n in range(1, 900)]
        tail = [(PORT_DDC0, n.to_bytes(4, "big") + b"\0" * 4, 0.0) for n in range(900, 900 + tail_n)]
        H = mock.MagicMock()
        H.return_value.__enter__.return_value.recv_ready.return_value = []
        with mock.patch.object(R, "Host", H), \
                mock.patch.object(R, "offered_rates", lambda c_, h, rec=None: [192]), \
                mock.patch("testbench.p2.need_record", lambda c_, h: {0xCF: 0}), \
                mock.patch.object(R, "ddc_session", lambda c_, h, rate: None), \
                mock.patch.object(R, "armed_at", lambda *a: mock.MagicMock()), \
                mock.patch.object(R, "disarm_before_stop", lambda *a: None), \
                mock.patch("testbench.t_m3_caps.iq_feed", lambda c_, h, amp: R.nullcontext()), \
                mock.patch.object(R, "alive", alive), \
                mock.patch.object(R, "tail_until", lambda *a, **k: list(tail)), \
                mock.patch.object(R, "ddc0_status", lambda h: status), \
                mock.patch.object(R, "stats_of", lambda c_: {"rx_lost": 0, "rx_late": 0}), \
                mock.patch.object(R, "loss_share", lambda c_: None):
            R.t_b6_09(c)
        return c

    def test_short_still_streaming_a_part(self):
        c = self.run_(5, 0x80)
        self.assertTrue(any(R.LAGGED in p for p in c.parts), c.parts)
        self.assertFalse(any(k["name"].endswith("sequence numbers due") and not k["ok"] for k in c.checks))

    def test_short_stalled_a_fail(self):
        for tail_n, status in ((0, 0x80), (5, 0x90)):
            c = self.run_(tail_n, status)
            bad = [k for k in c.checks if k["name"].endswith("sequence numbers due") and not k["ok"]]
            self.assertTrue(bad, (tail_n, status))
            self.assertFalse(any(R.LAGGED in p for p in c.parts))


if __name__ == "__main__":
    unittest.main()
