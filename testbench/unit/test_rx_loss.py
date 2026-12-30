"""T-B11-18 (0130): rx_lost and rx_late. The skips in DDC0 sequence numbers, and a forced loss judged against
B11.7's counts from GET_STATS before and after. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, p2, t_rx_loss as R


class Skipped(unittest.TestCase):
    def test_gaps(self):
        self.assertEqual(R.skipped([1, 2, 3]), 0)
        self.assertEqual(R.skipped([1, 2, 5, 6, 9]), 4)
        self.assertEqual(R.skipped([0xFFFFFFFE, 0xFFFFFFFF, 1]), 1)  # the wrap
        self.assertEqual(R.skipped([5, 3, 4]), 0)  # a restart backwards is no skip


class H:
    def __init__(self, seqs, flag_after=0):
        self.seqs, self.flag_after, self.calls = seqs, flag_after, 0

    def recv_alive(self, s, port=None):
        """The forced window: its DDC0 packets; then status packets, byte 30 bit [0] from call flag_after on."""
        self.calls += 1
        status = [(p2.PORT_DDC, bytes(30) + bytes([1 if self.calls > self.flag_after else 0]) + bytes(29), 0.0)]
        if self.calls == 2:  # the window after the fixture
            return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(4), 0.0) for n in self.seqs] + \
                (status if self.flag_after <= 1 else [])
        return status

    def recv(self, s, port=None):
        return []


def ddc0(*seqs):
    return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(4), 0.0) for n in seqs]


def status(flag):
    return [(p2.PORT_DDC, bytes(30) + bytes([flag]) + bytes(29), 0.0)]


class CounterWindow(unittest.TestCase):
    """emu's 4c3d31ea: rx_lost counts every loss between the two GET_STATS, the 0.6 s listen saw only part of it
    (overrun 303 missing on the wire, +308 counted); the skips now over the same window."""

    def test_what_comes_before_the_first_get_stats_is_dropped_and_the_rest_counted(self):
        log = []

        class W:
            def __init__(self):
                self.drains = [ddc0(1, 50), ddc0(100, 101), ddc0(140, 141)]  # before c0; queued during c0; after c1

            def recv(self, s, port=None):
                log.append("recv0")
                return self.drains.pop(0)

        vals = iter([{"rx_lost": 0}, {"rx_lost": 40}])
        with mock.patch.object(R, "counters", lambda ctx: log.append("stats") or next(vals)):
            c0, c1, got = R.counted_window(None, W(), lambda: log.append("body") or ddc0(102, 110, 130))
        self.assertEqual(log, ["recv0", "stats", "recv0", "body", "stats", "recv0"])
        self.assertEqual(R.skipped(R.seqs_of(got)), 7 + 19 + 9)  # 102->110, 110->130, 130->140; not 1->50

    def test_the_whole_window_judged_in_forced(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rx.overrun"]})

        class W(H):
            def recv(self, s, port=None):
                self.drained = getattr(self, "drained", 0) + 1
                return ddc0(9, 20) if self.drained == 3 else []  # after the second GET_STATS: the loss's tail

        vals = iter([{"rx_lost": 0, "rx_late": 0}, {"rx_lost": 16, "rx_late": 0}])
        with mock.patch.object(R, "counters", lambda ctx: next(vals)), mock.patch.object(ctx, "fixture", lambda *a, **k: {}):
            R.forced(ctx, W([1, 2]), "case", "rx.overrun", {"ms": 50}, lambda n: {"rx_lost": n, "rx_late": 0})
        self.assertEqual([c["ok"] for c in ctx.checks], [True], ctx.checks)
        self.assertIn("16 packets skipped", ctx.checks[0]["name"])  # 2->9 (6), 9->20 (10): the tail after the listen


class FlaggedSkips(unittest.TestCase):
    """The retune case: a planned pause skips without byte 30 bit [0] and counts 0; a loss the bit marks counts
    (spec 499cbf99)."""

    def test_planned_pauses_count_0(self):
        self.assertEqual(R.flagged_skips(ddc0(1, 2, 6) + status(0) + ddc0(7, 9) + status(0)), 0)

    def test_a_flagged_loss_counts(self):
        self.assertEqual(R.flagged_skips(ddc0(1, 2, 6) + status(0) + ddc0(7, 12) + status(1) + ddc0(13)), 4)

    def test_a_gap_with_no_status_after_it_counts_0(self):
        self.assertEqual(R.flagged_skips(ddc0(1, 5)), 0)


class Forced(unittest.TestCase):
    def go(self, fixtures, before, after, seqs, want):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
        vals = iter([before, after])
        with mock.patch.object(R, "counters", lambda ctx: next(vals)), mock.patch.object(ctx, "fixture", lambda *a, **k: {}):
            R.forced(ctx, H(seqs), "case", "rx.late", {"count": 3}, want)
        return ctx

    def test_counts_as_b11_7(self):
        ctx = self.go(["rx.late"], {"rx_lost": 2, "rx_late": 0}, {"rx_lost": 6, "rx_late": 3}, [1, 2, 4, 5, 9],
                      lambda n: {"rx_lost": n, "rx_late": 3})
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        self.assertIn("4 packets skipped", ctx.checks[0]["name"])

    def test_a_late_read_not_counted_fails(self):
        ctx = self.go(["rx.late"], {"rx_lost": 0, "rx_late": 0}, {"rx_lost": 1, "rx_late": 0}, [1, 3],
                      lambda n: {"rx_lost": n, "rx_late": 3})
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_without_the_fixture_a_part(self):
        ctx = self.go([], {}, {}, [], lambda n: {})
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))


class LossFlag(unittest.TestCase):
    """fw-m4 F1: after a forced loss the session is kept until the status packet carrying byte 30 bit [0] has come,
    so the flag cannot reach the next test's first status packet."""

    def test_waits_for_the_flagged_status(self):
        h = H([1, 3], flag_after=4)
        more = p2.take_loss_flag(h, [], limit_s=5)
        self.assertTrue(p2.loss_flagged(more))
        self.assertEqual(h.calls, 5)

    def test_no_wait_when_already_in_the_window(self):
        h = H([1, 3])
        got = [(p2.PORT_DDC, bytes(30) + b"\x01" + bytes(29), 0.0)]
        self.assertEqual(p2.take_loss_flag(h, got), [])
        self.assertEqual(h.calls, 0)

    def test_forced_takes_the_flag_before_the_counters(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rx.overrun"]})
        h = H([1, 2, 4], flag_after=3)
        vals = iter([{"rx_lost": 0, "rx_late": 0}, {"rx_lost": 1, "rx_late": 0}])
        with mock.patch.object(R, "counters", lambda ctx: next(vals)), mock.patch.object(ctx, "fixture", lambda *a, **k: {}):
            R.forced(ctx, h, "case", "rx.overrun", {"ms": 50}, lambda n: {"rx_lost": n, "rx_late": 0})
        self.assertGreaterEqual(h.calls, 4)  # the window, then status until the flagged one, then 0.1 s
        self.assertEqual([c["ok"] for c in ctx.checks], [True])


class T_B11_05(unittest.TestCase):
    def test_the_flag_taken_before_the_stop(self):
        from testbench import t_b5_more as B
        order = []

        class Host5:
            def __init__(self, *a):
                self.n = 0

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def start(self):
                order.append("start")

            def recv(self, s, port=None):
                order.append("recv")
                return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(1440), 0.0) for n in (1, 2, 5)] + \
                    [(p2.PORT_DDC, bytes(60), 0.0)]  # the window: the gap, no flag yet

            def recv_alive(self, s, port=None):
                order.append("alive")
                self.n += 1
                return [(p2.PORT_DDC, bytes(30) + bytes([self.n >= 2]) + bytes(29), 0.0)]

            def stop(self):
                order.append("stop")
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rx.overrun"]})
        with mock.patch.object(B, "Host", Host5), mock.patch.object(p2, "ddc0_offered", lambda c, h: True), \
                mock.patch.object(ctx, "fixture", lambda *a, **k: {}):
            B.t_b11_05(ctx)
        self.assertEqual(order[-3:], ["alive", "alive", "stop"])
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True])


class T_B11_05_Listen(unittest.TestCase):
    """emu's evidence run: the listen began after the 50 ms overrun had ended in radio time and saw only from 130 on;
    the 41-number gap was on the wire before. The listen now starts before the fixture."""

    def run_with(self, before, after):
        from testbench import t_b5_more as B
        order = []

        class Host5:
            def __init__(self, *a):
                self.calls = 0

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def start(self):
                order.append("start")

            def recv(self, s, port=None):
                self.calls += 1
                order.append(f"recv{self.calls}")
                seqs = before if self.calls == 1 else after
                return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(1440), 0.0) for n in seqs] + \
                    [(p2.PORT_DDC, bytes(30) + b"\x01" + bytes(29), 0.0)]

            def recv_alive(self, s, port=None):
                return []

            def stop(self):
                order.append("stop")
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rx.overrun"]})
        with mock.patch.object(B, "Host", Host5), mock.patch.object(p2, "ddc0_offered", lambda c, h: True), \
                mock.patch.object(ctx, "fixture", lambda *a, **k: order.append("fixture") or {}):
            B.t_b11_05(ctx)
        return ctx, order

    def test_the_gap_before_the_listen_after_the_fixture_counts(self):
        ctx, order = self.run_with([86, 87, 88], list(range(130, 140)))
        self.assertEqual(order[:4], ["start", "recv1", "fixture", "recv2"])
        gap = [c for c in ctx.checks if "sequence numbers" in c["name"]][0]
        self.assertTrue(gap["ok"], gap)
        self.assertIn("41 skipped", gap["detail"])

    def test_no_gap_anywhere_fails(self):
        ctx, _ = self.run_with([1, 2, 3], [4, 5, 6])
        self.assertFalse([c for c in ctx.checks if "sequence numbers" in c["name"]][0]["ok"])


class Registered(unittest.TestCase):
    def test_registered_and_whole(self):
        import testbench.__main__  # noqa: F401
        self.assertTrue(core.REGISTRY["T-B11-18"].whole)


class CatalogueRow(unittest.TestCase):
    """Spec's cross-check of the 44d715b import: T-B11-18 needs both forced losses and has a TX half; T-A3-80 needs
    hw.trace and rf_off.fail."""

    def rows(self):
        import json
        from pathlib import Path
        cat = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        return {t["id"]: t for t in cat["tests"]}

    def test_t_b11_18(self):
        r = self.rows()["T-B11-18"]
        self.assertEqual((sorted(r["needs"]), r["tx_part"]), (["rx.late", "rx.overrun"], True))

    def test_t_a3_80(self):
        self.assertTrue({"hw.trace", "rf_off.fail"} <= set(self.rows()["T-A3-80"]["needs"]))


class LossFreeRates(unittest.TestCase):
    """spec 4c42f38d: T-B11-18 (and T-B11-17) at 96 ksps, a rate without loss under 0149 (a1)."""

    def test_rates(self):
        self.assertEqual(R.loss_free_rates([48, 96, 192]), [48, 96])
        self.assertEqual(R.loss_free_rates([192, 96, 48, 384]), [48, 96])
        self.assertEqual(R.loss_free_rates([192]), [192])

    def test_t_b11_18_starts_at_the_top_loss_free_rate(self):
        import inspect
        src = inspect.getsource(R.t_b11_18)
        self.assertIn("rates = loss_free_rates(offered_rates(", src)
        self.assertIn("h.start(rate=rates[-1])", src)


class Rec:
    def __init__(self):
        self.got = []

    def check(self, name, ok, detail=""):
        self.got.append((name, ok, detail))
        return ok


class TwoStates(unittest.TestCase):
    """openg7250, 30 Dec: 'stream never delivered' and the console lines in a row's window (T-B6-09, T-B10-56, -57)."""

    def test_never_delivered(self):
        c = Rec()
        self.assertFalse(R.never_delivered(c, "x", 5, None, None))
        self.assertEqual(c.got, [])
        self.assertTrue(R.never_delivered(c, "x", 0, {"rx_lost": 1, "rx_late": 0}, {"rx_lost": 1, "rx_late": 0}))
        name, ok, d = c.got[0]
        self.assertIn("stream never delivered", name)
        self.assertTrue(ok)
        self.assertIn("rx_lost +0, rx_late +0 as read", d)

    def test_window_states(self):
        e = [{"line": "dl1: cycle counter stopped", "t_us": 100, "boot": 1},
             {"line": "dl1: cycle counter stopped", "t_us": 200, "boot": 1},
             {"line": "dl1: cycle counter stopped", "t_us": 900, "boot": 2},
             {"line": "boot: reset cause watchdog", "t_us": 800, "boot": 2},
             {"line": "FAULT code 17 (x)", "t_us": 950, "boot": 2}, {"line": "other", "t_us": 1}]
        stopped, fails = R.console_window_states(e)
        self.assertEqual(stopped, ["boot 1: 'dl1: cycle counter stopped' first at 100 us, 2 time(s)",
                                   "boot 2: 'dl1: cycle counter stopped' first at 900 us, 1 time(s)"])
        self.assertEqual(len(fails), 2)
        self.assertIn("at 800 us", fails[0])
        self.assertEqual(R.console_window_states([{"line": "FAULT code 1", "t_us": 1}]), ([], []))

    def window(self, before, after):
        c = Rec()
        c.endpoint = {"fixtures": ["console.log"]}
        seq = iter([before, after])
        with mock.patch("testbench.t_emu_measure.console_all", lambda ctx: next(seq)):
            with R.ConsoleWindow(c, "T-X"):
                pass
        return c.got

    def test_window_only_lines_after_the_start(self):
        old = [{"line": "boot: reset cause watchdog", "t_us": 5}]
        got = self.window(old, old + [{"line": "fine", "t_us": 9}])
        self.assertTrue(got[1][1], "a watchdog line before the row is not the row's")
        got = self.window(old, old + [{"line": "boot: reset cause watchdog", "t_us": 9, "boot": 2}])
        self.assertFalse(got[1][1])
        self.assertIn("at 9 us", got[1][2])

    def raising(self, exc, checks_before_raise: int):
        c = Rec()
        c.checks, c.notes = [], []
        c.endpoint = {"fixtures": ["console.log"]}
        reads = []
        seq = iter([[], [{"line": "boot: reset cause watchdog", "t_us": 7, "boot": 2}]])
        with mock.patch("testbench.t_emu_measure.console_all", lambda ctx: reads.append(1) or next(seq)):
            with self.assertRaises(type(exc)):
                with R.ConsoleWindow(c, "T-X"):
                    c.checks.extend([{}] * checks_before_raise)
                    raise exc
        return c.got, len(reads)

    def test_window_read_when_the_row_raises(self):
        """Gate 552 N1: a mid-row raise (a watchdog reset the likeliest) still reads and records the window."""
        got, n = self.raising(RuntimeError("radio gone"), 0)
        self.assertEqual(n, 2)
        self.assertFalse(got[1][1])
        self.assertIn("at 7 us", got[1][2])
        got, n = self.raising(core.Blocked("mid-row"), 3)
        self.assertFalse(got[1][1], "a Blocked after checks: recorded")

    def test_window_not_read_on_an_early_skip(self):
        got, n = self.raising(core.Skip("needs x"), 0)
        self.assertEqual((got, n), ([], 1))
        got, n = self.raising(core.Blocked("needs y"), 0)
        self.assertEqual((got, n), ([], 1))

    def test_window_not_offered(self):
        self.assertEqual(self.window(None, None), [])


if __name__ == "__main__":
    unittest.main()
