"""Fixture errors made visible: the "not ready" retry noted and counted (fixture_retries), retried only where the op
was not carried out (carried_out false, or no field before v1.11), carried_out "unknown" an error with no retry;
RadioClock misses noted; a failed hw.trace start or stop or flash.log start a part where the verdict relies on it;
T-A1-68/09 'still a trial' with no stamp after the advance a part; net.endpoint errors noted. Fake control socket
and fake fixtures. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from unittest import mock

from testbench import core
from testbench import p2
from testbench.core import Ctx, RunnerFault, Skip

NOT_READY = dict(ok=False, error="emulator not ready")


class Control:
    """A fake control socket: one queued answer per connection."""

    def __init__(self, answers):
        self.answers, self.sent = list(answers), []

    def connect(self, addr, timeout=None):
        ctl = self

        class S:
            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def sendall(self, b):
                ctl.sent.append(json.loads(b))

            def makefile(self):
                class F:
                    def readline(_):
                        return json.dumps(ctl.answers.pop(0)) + "\n"
                return F()
        return S()


def ctx_with(fixtures=("time.advance",)):
    return Ctx(dict(radio=dict(ip="169.254.1.2"), control=dict(address="127.0.0.1:20999"), fixtures=list(fixtures)))


def call(answers, op="time.advance"):
    ctl = Control(answers)
    ctx = ctx_with()
    with mock.patch.object(core.socket, "create_connection", ctl.connect), mock.patch.object(core.time, "sleep", lambda s: None):
        try:
            got = ctx.fixture(op, us=1000)
        except (RunnerFault, Skip) as e:
            got = e
    return ctx, ctl, got


class Retry(unittest.TestCase):
    def test_no_field_retried_and_noted(self):
        ctx, ctl, got = call([NOT_READY, NOT_READY, dict(ok=True, value=dict(t_us=5))])
        self.assertEqual(got, dict(t_us=5))
        self.assertEqual(len(ctl.sent), 3)
        self.assertEqual(ctx.fixture_retries, 2)
        self.assertEqual(len(ctx.notes), 1)
        self.assertIn("fixture time.advance", ctx.notes[0])
        self.assertIn("retried 2 times", ctx.notes[0])
        self.assertIn("no carried_out field", ctx.notes[0])

    def test_carried_out_false_retried(self):
        ctx, ctl, got = call([dict(NOT_READY, carried_out=False), dict(ok=True, value=1)])
        self.assertEqual(got, 1)
        self.assertEqual(ctx.fixture_retries, 1)
        self.assertIn("retried 1 times", ctx.notes[0])
        self.assertNotIn("no carried_out field", ctx.notes[0])

    def test_carried_out_unknown_is_an_error_never_retried(self):
        err = "emulator not ready: it may have been carried out; do not retry"
        ctx, ctl, got = call([dict(ok=False, error=err, carried_out="unknown"), dict(ok=True, value=1)])
        self.assertIsInstance(got, RunnerFault)
        self.assertIn("do not retry", str(got))
        self.assertEqual(len(ctl.sent), 1)  # sent once only
        self.assertEqual(ctx.fixture_retries, 0)

    def test_other_errors_still_skip_without_retry(self):
        ctx, ctl, got = call([dict(ok=False, error="pin not offered: PX1", carried_out=False)])
        self.assertIsInstance(got, Skip)
        self.assertEqual((len(ctl.sent), ctx.fixture_retries, ctx.notes), (1, 0, []))

    def test_clean_call_leaves_nothing(self):
        ctx, ctl, got = call([dict(ok=True, value=1)])
        self.assertEqual((ctx.fixture_retries, ctx.notes), (0, []))


class RunOne(unittest.TestCase):
    """run_one with a registered fake test and fake fixtures."""

    def run_test(self, fn, fixtures, fail=(), retries=0):
        ctx = ctx_with(fixtures)

        def fixture(op, /, **a):
            if op in fail or (op, a.get("action")) in fail:
                raise Skip(f"{op}: refused")
            if op == "hw.trace":
                return dict(file="trace.jsonl", t_us=0) if a.get("action") == "start" else {}
            return {}
        ctx.fixture = fixture
        ctx.fixture_retries = retries
        with mock.patch.dict(core.REGISTRY, {"T-X": fn}):
            return core.run_one("T-X", ctx), ctx

    @staticmethod
    def passes(ctx):
        ctx.check("a check", True)

    @staticmethod
    def reads_trace(ctx):
        _ = ctx.trace_file
        ctx.check("a check", True)

    def test_fixture_retries_in_the_result(self):
        r, _ = self.run_test(self.passes, [], retries=3)
        self.assertEqual(r["fixture_retries"], 3)
        r, _ = self.run_test(self.passes, [])
        self.assertEqual(r["fixture_retries"], 0)

    def test_trace_start_failed_and_read_is_a_part(self):
        r, ctx = self.run_test(self.reads_trace, ["hw.trace"], fail=[("hw.trace", "start")])
        self.assertEqual(r["status"], "skip")
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("hw.trace start" in p for p in ctx.parts))

    def test_trace_start_failed_not_read_is_a_note(self):
        r, ctx = self.run_test(self.passes, ["hw.trace"], fail=[("hw.trace", "start")])
        self.assertEqual(r["status"], "pass")
        self.assertEqual(ctx.parts, [])
        self.assertIn("hw.trace start", r["reason"])

    def test_trace_stop_failed_and_read_is_a_part(self):
        r, ctx = self.run_test(self.reads_trace, ["hw.trace"], fail=[("hw.trace", "stop")])
        self.assertEqual(r["status"], "skip")
        self.assertTrue(any("no events dropped" in p for p in ctx.parts))
        r, ctx = self.run_test(self.passes, ["hw.trace"], fail=[("hw.trace", "stop")])
        self.assertEqual(r["status"], "pass")
        self.assertIn("hw.trace stop", r["reason"])

    def test_flash_log_start_failed_is_a_part(self):
        r, ctx = self.run_test(self.passes, ["flash.log"], fail=[("flash.log", "start")])
        self.assertEqual(r["status"], "skip")
        self.assertTrue(any("flash rules" in p for p in ctx.parts))

    def test_a_failed_test_stays_failed(self):
        def bad(ctx):
            _ = ctx.trace_file
            ctx.check("a check", False)
        r, _ = self.run_test(bad, ["hw.trace"], fail=[("hw.trace", "start")])
        self.assertEqual(r["status"], "fail")

    def test_radio_clock_misses_noted(self):
        def clocked(ctx):
            clock = core.RadioClock(ctx)
            clock.now()
            calls["fail"] = True
            clock.now()
            calls["fail"] = False
            clock.now()
            clock.now()
            ctx.check("a check", True)
        calls = dict(fail=False, t=0)
        ctx = ctx_with(["hw.observe"])

        def fixture(op, /, **a):
            if op == "hw.observe":
                if calls["fail"]:
                    raise Skip("emulator not ready")
                calls["t"] += 100_000
                return dict(t_us=calls["t"])
            return {}
        ctx.fixture = fixture
        with mock.patch.dict(core.REGISTRY, {"T-X": clocked}):
            r = core.run_one("T-X", ctx)
        self.assertEqual(r["status"], "pass")  # a note, not a verdict
        self.assertIn("radio clock: hw.observe gave no time 1 times (emulator not ready)", r["reason"])
        self.assertIn("2 steps", r["reason"])  # the miss and the step after it

    def test_no_misses_no_note(self):
        ctx = ctx_with(["hw.observe"])
        ctx.fixture = lambda op, /, **a: dict(t_us=1)
        clock = core.RadioClock(ctx)
        clock.now()
        clock.now()
        self.assertNotIn("_clock_misses", ctx.__dict__)


class TrialStamp(unittest.TestCase):
    def test_no_stamp_after_the_advance_is_a_part(self):
        from unit.test_trial_net_up import ACT_S, Emu, run
        emu = Emu(open_s=ACT_S + 3.0)
        plain = emu.fixture

        after = []

        def fixture(name, /, **a):
            if name == "hw.observe" and emu.advanced:
                after.append(1)
                if len(after) in (2, 3):  # advance's own read answers; the next two stamps do not
                    raise Skip("emulator not ready")
            return plain(name, **a)
        emu.fixture = fixture
        ctx = run(emu)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("still a trial" in p and "no time after the advance" in p for p in ctx.parts))
        self.assertEqual([c for c in ctx.checks if "still a trial" in c["name"]], [])


class Endpoint(unittest.TestCase):
    def test_net_endpoint_error_noted_then_skipped(self):
        ctx = ctx_with(["net.endpoint"])

        def fixture(op, /, **a):
            raise Skip("emulator not ready")
        ctx.fixture = fixture
        with self.assertRaises(Skip):
            p2.reread_endpoint(ctx)
        self.assertTrue(any("net.endpoint answered emulator not ready" in n for n in ctx.notes))


if __name__ == "__main__":
    unittest.main()
