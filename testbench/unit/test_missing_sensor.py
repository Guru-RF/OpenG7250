"""282ebbfa: only a sensor P-SEN-2 lists is judged, so the bench's class 2 cause and T-A3-02's "sensor missing" row
use the PA temperature missing past its detection time (time.advance). missing_sensor_fault and missing_row. Fakes,
no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_caps as C, t_m3_faults as F

DETECT_US = 600_000_000  # tb's simulated P-SEN-2: the PA temperature's 600 s


def ctx_for(fixtures=("sensor.set", "time.advance")):
    return core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": list(fixtures)})


class MissingSensorFault(unittest.TestCase):
    def test_the_pa_temperature_set_missing_then_the_clock_past_its_detection_time(self):
        ctx, calls = ctx_for(), []
        ctx.fixture = lambda op, /, **a: calls.append((op, a)) or {}
        self.assertTrue(F.missing_sensor_fault(ctx, "x"))
        self.assertEqual(calls, [("sensor.set", dict(name="pa_temp_mc", value=None)), ("time.advance", dict(s=601))])

    def test_without_time_advance_a_part_and_no_pass(self):
        ctx, calls = ctx_for(("sensor.set",)), []
        ctx.fixture = lambda op, /, **a: calls.append(op) or {}
        self.assertFalse(F.missing_sensor_fault(ctx, "the class 2 cause"))
        self.assertEqual(calls, [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("needs time.advance" in p for p in ctx.parts))


class MissingRow(unittest.TestCase):
    def judge(self, fault_after_due_us, advance_end_after_due_us=1_000, fixtures=("sensor.set", "time.advance")):
        ctx, t = ctx_for(fixtures), 5_000_000
        due = t + DETECT_US
        ctx.fixture = lambda op, /, **a: {"t_us": due + advance_end_after_due_us} if op == "time.advance" else {}
        p = mock.MagicMock()
        ev = [] if fault_after_due_us is None else [dict(kind="fault", t_us=due + fault_after_due_us, value=9)]
        p.events.return_value = ev
        C.missing_row(ctx, p, "sensor missing, idle", t, "fault", lambda v: v == 9, 10)
        return ctx

    def ok(self, ctx):
        return [c["ok"] for c in ctx.checks]

    def test_a_fault_just_after_the_detection_time_passes(self):
        self.assertEqual(self.ok(self.judge(2_000)), [True])

    def test_a_jumping_clock_counts_from_the_advance_s_end(self):
        # the model jumps: the first read after the jump, a few ms past the advance's end
        self.assertEqual(self.ok(self.judge(30_000, advance_end_after_due_us=25_000)), [True])

    def test_a_fault_before_the_detection_time_fails(self):
        self.assertEqual(self.ok(self.judge(-1_000)), [False])

    def test_a_late_fault_fails(self):
        self.assertEqual(self.ok(self.judge(12_000)), [False])

    def test_no_fault_fails(self):
        self.assertEqual(self.ok(self.judge(None)), [False])

    def test_without_time_advance_a_part(self):
        ctx = self.judge(2_000, fixtures=("sensor.set",))
        self.assertEqual(ctx.checks, [])
        self.assertTrue(ctx.parts)


if __name__ == "__main__":
    unittest.main()
