"""T-A3-13's standby check (rf.log standby, emu 8 Dec): the age of the owner's last C&C packet at most 1100 ms, plus
1 ms on the emulator for its console stamp; a null age is a part, not a pass; no event fails. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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

    def test_result_and_age_noted_for_a_skip_reason(self):
        ctx = run("emulator", [1_003_200])
        self.assertIn("the watchdog standby judged: pass, age 1003.2 ms (limit 1101 ms)", ctx.notes)
        ctx = run("refmodel", [1_200_000])
        self.assertIn("the watchdog standby judged: fail, age 1200.0 ms (limit 1100 ms)", ctx.notes)
        ctx = run("refmodel", [])
        self.assertIn("the watchdog standby judged: fail, age None ms (limit 1100 ms)", ctx.notes)

    def test_null_age_is_a_part_not_a_pass(self):
        ctx = run("emulator", [None])
        self.assertEqual((ctx.checks, len(ctx.parts)), ([], 1))
        self.assertIn("null", ctx.parts[0])

    def test_no_event_fails(self):
        self.assertEqual([k["ok"] for k in run("emulator", []).checks], [False])


class Unarmed(unittest.TestCase):
    """TX locked (record tx bit 4 = 0): only the watchdog standby runs, unarmed; the keyed cases are parts; whole."""

    def run_locked(self, events, tx_bit=0, route=False, mark_us=100, clock=None, reads=None):
        """events: what every rf.log read answers; reads: a list of answers, one per read (the last repeats);
        clock: the hw.observe t_us answers in turn (the last repeats; default far past the mark)."""
        from unittest import mock
        from testbench import t_m3_caps as C
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log", "sensor.set"]})
        if route:
            ctx.__dict__["_flag_route"] = True
        calls = []
        clock = list(clock or [mark_us + 10_000_000])
        reads = list(reads or [events])

        def fixture(op, **a):
            calls.append((op, a.get("action")))
            if op == "hw.observe":
                return {"t_us": clock.pop(0) if len(clock) > 1 else clock[0]}
            if a.get("action") == "start":
                return {"t_us": 7}
            if a.get("action") == "read":
                return {"events": reads.pop(0) if len(reads) > 1 else reads[0]}
            return {}
        rec = bytearray(0x40)
        rec[0x20] = tx_bit << 4
        flood = mock.MagicMock()
        flood.return_value.__enter__.return_value.mbps = 990.0
        flood.return_value.dests = [1] * 8
        keyed = mock.Mock(side_effect=AssertionError("the keyed cases must not run"))
        with mock.patch.object(ctx, "fixture", fixture), mock.patch.object(C, "Host", mock.MagicMock()), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c, h: bool(rec[0x20] >> 4 & 1)), mock.patch.object(C, "Flood", flood), \
                mock.patch.object(C, "radio_pause", lambda s: None), mock.patch.object(C, "mark", lambda c: mark_us), \
                mock.patch.object(C, "Path", keyed), mock.patch.object(C.time, "sleep", lambda s: None):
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

    def test_emus_event_of_the_3f4508ed_count(self):
        # emu, lane 2's repeat: mark at 14.289 s, the last C&C at 14.438694 s, the standby at 15.438827 s with
        # its age in us and the peer; the bench's first reads come before it on the radio's clock
        ev = {"t_us": 15_438_827, "kind": "standby", "value": 1_000_133, "peer": "169.254.0.20:25501"}
        ctx, calls, _ = self.run_locked(None, mark_us=14_289_000, reads=[[], [], [ev]],
                                        clock=[14_439_000, 15_000_000, 15_500_000])
        self.assertEqual([c["ok"] for c in ctx.checks], [True])
        self.assertIn("1101 ms", ctx.checks[0]["name"])
        self.assertIn("1000.133", ctx.checks[0]["detail"])
        self.assertEqual(calls.count(("rf.log", "read")), 3)
        self.assertFalse([n for n in ctx.notes if "standby events" in n])

    def test_reads_until_1600_ms_of_radio_time_past_the_mark(self):
        ctx, calls, _ = self.run_locked([], mark_us=1_000_000, clock=[1_500_000, 2_000_000, 2_600_000])
        self.assertEqual(calls.count(("hw.observe", None)), 3)
        self.assertEqual(calls.count(("rf.log", "read")), 4)  # three in the loop, one more at the end
        self.assertEqual([c["ok"] for c in ctx.checks], [False])

    def test_no_standby_after_the_mark_reads_again_and_notes_the_timing(self):
        # count of 3f4508ed: 'age None' after 469e51c; the timing of every standby event goes into the notes
        ctx, calls, _ = self.run_locked([{"t_us": 60, "kind": "standby", "value": 1_000_000},
                                         {"t_us": 90, "kind": "rf", "value": 0}])
        self.assertEqual(calls.count(("rf.log", "read")), 2)  # the clock already past: one read, one more at the end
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


class ForwardAfterKeyed(unittest.TestCase):
    """fw-m3, 15 Dec (ek35): the forward reading set during the key sequence, before keyed, was 'RF while not keyed'
    (fault 10): it is set only once TX_STATE reports keyed."""

    def test_order(self):
        import inspect
        from testbench import t_m3_caps
        src = inspect.getsource(t_m3_caps.t_a3_13)
        self.assertLess(src.index("wait_keyed(ctx, p.o, h)"), src.index("keyed_sensors(ctx, fwd_power_mw=10_000)"))
        self.assertLess(src.index("p.o.set(ptt=True)\n            p.o.idle(0.1)\n            # the forward"),
                        src.index("keyed_sensors(ctx, fwd_power_mw=10_000)"))

    def test_wait_keyed(self):
        from unittest import mock
        from testbench import core, t_m3_caps
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        reads = iter([0, 0, 1])
        o = mock.MagicMock()
        with mock.patch.object(t_m3_caps, "tx_state", lambda h: next(reads)):
            self.assertTrue(t_m3_caps.wait_keyed(ctx, o, None))
        self.assertEqual(o.idle.call_count, 2)


class KeyedAt(unittest.TestCase):
    """fw-m3, 14 Dec (ek32): under the flood a TX_STATE read was lost and read as keyed 0, while the radio was keyed
    and unkeyed by the SWR UNKEY; rf.log's key events decide 'keyed at the injection' instead."""

    def test_by_the_last_key_event_before(self):
        from testbench.t_m3_caps import keyed_at
        ev = [{"kind": "key", "value": 1, "t_us": 100}, {"kind": "rf", "value": 1, "t_us": 120},
              {"kind": "key", "value": 0, "t_us": 23_026_000}]
        self.assertEqual(keyed_at(ev, 23_020_000), 1)
        self.assertEqual(keyed_at(ev, 23_030_000), 0)
        self.assertIsNone(keyed_at(ev, 50))


if __name__ == "__main__":
    unittest.main()
