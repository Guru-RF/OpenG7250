"""T-A3-13's standby check (rf.log standby, emu 8 Dec): the age of the owner's last C&C packet at most 1100 ms, plus
1 ms on the emulator for its console stamp; a null age is a part, not a pass; no event fails. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import core
from testbench.t_m3_caps import judge_standby


def run(kind, ages):
    ctx = core.Ctx({"kind": kind, "radio": {"ip": "x"}})
    judge_standby(ctx, ages)
    return ctx


class Standby(unittest.TestCase):
    def test_emulator_allows_its_1_ms_stamp(self):
        ctx = run("emulator", [1_101_000])
        self.assertEqual([k["ok"] for k in ctx.checks], [True])
        self.assertIn("1101 ms", ctx.checks[0]["name"])

    def test_emulator_beyond_the_stamp_fails(self):
        self.assertEqual([k["ok"] for k in run("emulator", [1_101_001]).checks], [False])

    def test_model_keeps_the_spec_limit(self):
        self.assertEqual([k["ok"] for k in run("refmodel", [1_100_000]).checks], [True])
        self.assertEqual([k["ok"] for k in run("refmodel", [1_100_001]).checks], [False])

    def test_null_age_is_a_part_not_a_pass(self):
        ctx = run("emulator", [None])
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))
        self.assertIn("null", ctx.parts[0])

    def test_no_event_fails(self):
        self.assertEqual([k["ok"] for k in run("emulator", []).checks], [False])


class Unarmed(unittest.TestCase):
    """TX locked (record tx bit 4 = 0): only the watchdog standby runs, unarmed; the keyed cases are parts; whole."""

    def run_locked(self, events, tx_bit=0, route=False):
        from unittest import mock
        from testbench import t_m3_caps as C
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log", "sensor.set"]})
        if route:
            ctx.__dict__["_flag_route"] = True
        calls = []

        def fixture(op, **a):
            calls.append((op, a.get("action")))
            if a.get("action") == "start":
                return {"t_us": 7}
            return {"events": events} if a.get("action") == "read" else {}
        rec = bytearray(0x40)
        rec[0x20] = tx_bit << 4
        flood = mock.MagicMock()
        flood.return_value.__enter__.return_value.mbps = 990.0
        flood.return_value.dests = [1] * 8
        keyed = mock.Mock(side_effect=AssertionError("the keyed cases must not run"))
        with mock.patch.object(ctx, "fixture", fixture), mock.patch.object(C, "Host", mock.MagicMock()), \
                mock.patch("testbench.p2.need_record", lambda c, h: rec), mock.patch.object(C, "Flood", flood), \
                mock.patch.object(C, "radio_pause", lambda s: None), mock.patch.object(C, "mark", lambda c: 100), \
                mock.patch.object(C, "Path", keyed):
            C.t_a3_13(ctx)
        return ctx, calls, keyed

    def test_standby_judged_and_keyed_cases_are_parts(self):
        ctx, calls, keyed = self.run_locked([{"t_us": 1_200_000, "kind": "standby", "value": 1_050_000},
                                             {"t_us": 50, "kind": "standby", "value": 9}])
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        self.assertEqual(len(ctx.parts), 2)
        self.assertIn(("rf.log", "stop"), calls)
        keyed.assert_not_called()

    def test_a_late_standby_fails(self):
        ctx, _, _ = self.run_locked([{"t_us": 1_200_000, "kind": "standby", "value": 1_101_001}])
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_the_last_c_and_c_comes_after_the_mark(self):
        # count of 9b9011f: the standby came before the mark; the mark now precedes the session's last C&C packet
        import inspect
        from testbench import t_m3_caps as C
        src = inspect.getsource(C.unarmed_standby)
        self.assertLess(src.index("t = mark(ctx)"), src.index("h.keepalive()"))
        self.assertLess(src.index("h.keepalive()"), src.index("with Flood(ctx)"))

    def test_no_standby_after_the_mark_reads_again_and_notes_the_timing(self):
        # count of 3f4508ed: 'age None' after 469e51c; the timing of every standby event goes into the notes
        ctx, calls, _ = self.run_locked([{"t_us": 60, "kind": "standby", "value": 1_000_000},
                                         {"t_us": 90, "kind": "rf", "value": 0}])
        self.assertEqual(calls.count(("rf.log", "read")), 2)
        self.assertEqual([c["ok"] for c in ctx.checks], [False])
        note = next(n for n in ctx.notes if "standby events" in n)
        self.assertIn("start t_us 7, mark 100", note)
        self.assertIn("(-40, 1000000)", note)
        self.assertIn("the last at -10 us", note)

    def test_found_at_once_reads_once(self):
        _, calls, _ = self.run_locked([{"t_us": 1_200_000, "kind": "standby", "value": 1_050_000}])
        self.assertEqual(calls.count(("rf.log", "read")), 1)

    def test_whole_so_no_pass_on_the_emulator(self):
        from testbench import t_m3_caps as C
        self.assertTrue(C.t_a3_13.whole)

    def test_tx_unlocked_runs_the_keyed_cases(self):
        with self.assertRaises(AssertionError):
            self.run_locked([], tx_bit=1)


if __name__ == "__main__":
    unittest.main()
