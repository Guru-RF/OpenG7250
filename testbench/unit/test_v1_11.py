"""Format v1.11 (emu/bench 60a7aa3): the clears of power.cut, flash.fault and cpu.fault, used only where the
endpoint's fixture_options lists them, at a test's end and before its put-back; an error answer without
carried_out where fixture_error_fields names it is an error, not retried. Fake fixtures and a fake control socket.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core
from testbench.core import Ctx, RunnerFault, Skip
from unit.test_fixture_visible import NOT_READY, Control

OPTS = {"power.cut": ["clear"], "flash.fault": ["clear"], "cpu.fault": ["clear"]}
FX = ["power.cut", "flash.fault", "cpu.fault", "power.cycle"]


class Runner:
    """Fixtures whose arms stay armed until fired or cleared; the clear answers as emu's do."""

    def __init__(self):
        self.calls, self.armed = [], {}

    def fixture(self, op, /, **a):
        self.calls.append((op, a))
        if a.get("clear"):
            was = self.armed.pop(op, None)
            if op == "power.cut":
                return dict(cleared=[was] if was else [])
            if op == "cpu.fault":
                return dict(cleared=was is not None, state_before="armed" if was else "none")
            return dict(cleared=was is not None)
        if op in self.armed and a.get("fire"):
            self.armed.pop(op)
        elif op in FX[:3] and not a.get("read"):
            self.armed[op] = a
        return {}


def ctx_for(runner, opts=OPTS):
    """A Ctx whose fixture calls go through Ctx.fixture (its arm tracking) to a fake control socket answered by
    `runner`."""
    ctx = Ctx(dict(radio=dict(ip="169.254.1.2"), control=dict(address="127.0.0.1:20999"), fixtures=list(FX),
                   **({"fixture_options": opts} if opts else {})))
    real = Ctx.fixture.__get__(ctx)

    def fixture(op, /, **a):
        def connect(addr, timeout=None):
            return Control([dict(ok=True, value=runner.fixture(op, **a))]).connect(addr)
        with mock.patch.object(core.socket, "create_connection", connect):
            return real(op, **a)
    ctx.fixture = fixture
    return ctx


def run(fn, opts=OPTS):
    r = Runner()
    ctx = ctx_for(r, opts)
    with mock.patch.dict(core.REGISTRY, {"T-X": fn}):
        res = core.run_one("T-X", ctx)
    return res, ctx, r


def clears(r):
    return [op for op, a in r.calls if a.get("clear")]


class Clears(unittest.TestCase):
    def test_an_unfired_arm_is_cleared_at_the_test_end_and_noted(self):
        def t(ctx):
            ctx.fixture("power.cut", after_flash_words=3)
            ctx.fixture("cpu.fault", in_us=300_000, mode="thread")
            ctx.check("a check", True)
        res, ctx, r = run(t)
        self.assertEqual(sorted(clears(r)), ["cpu.fault", "power.cut"])
        self.assertEqual(r.armed, {})
        self.assertIn("at the test end: power.cut still armed, dropped by its clear", res["reason"])
        self.assertIn("state before armed", res["reason"])
        self.assertEqual(res["status"], "pass")  # a note: the test judged its own claim

    def test_a_fired_arm_is_cleared_quietly(self):
        def t(ctx):
            ctx.fixture("flash.fault", op="erase", flag="PGSERR")
            ctx.fixture("flash.fault", fire=True)  # the fake: the fault taken
            ctx.check("a check", True)
        res, ctx, r = run(t)
        self.assertEqual(clears(r), ["flash.fault"])
        self.assertNotIn("still armed", res.get("reason", ""))

    def test_the_clear_also_after_a_failure_and_a_skip(self):
        for end in (lambda: (_ for _ in ()).throw(Skip("x")), lambda: (_ for _ in ()).throw(core.Missing("y: z"))):
            def t(ctx, end=end):
                ctx.fixture("power.cut", during_erase=0.5)
                next(end())
            res, ctx, r = run(t)
            self.assertEqual(clears(r), ["power.cut"])

    def test_no_arm_no_clear_and_reads_do_not_arm(self):
        def t(ctx):
            ctx.fixture("cpu.fault", read=True)
            ctx.fixture("power.cycle")
            ctx.check("a check", True)
        res, ctx, r = run(t)
        self.assertEqual(clears(r), [])

    def test_only_where_fixture_options_lists_it(self):
        def t(ctx):
            ctx.fixture("power.cut", at_us=5)
            ctx.check("a check", True)
        res, ctx, r = run(t, opts=None)
        self.assertEqual(clears(r), [])
        self.assertIn("fixture_options offers no clear for it", res["reason"])
        res, ctx, r = run(t, opts={"flash.fault": ["clear"]})
        self.assertEqual(clears(r), [])

    def test_before_the_put_back(self):
        from testbench import t_stale
        r = Runner()
        ctx = ctx_for(r)
        ctx.fixture("power.cut", after_flash_words=2)
        t_stale.put_back(ctx, mock.Mock(wiped=False, cur=b"k"), b"k", None)  # nothing to put back but the clear
        self.assertEqual(r.calls, [("power.cut", {"after_flash_words": 2}), ("power.cut", {"clear": True})])

    def test_drop_cut_uses_the_clear(self):
        from testbench import t_flash
        r = Runner()
        ctx = ctx_for(r)
        ctx.fixture("power.cut", after_flash_words=2)
        self.assertTrue(t_flash.drop_cut(ctx, "a case"))
        self.assertEqual([op for op, _ in r.calls], ["power.cut", "power.cut"])  # no power.cycle
        self.assertIn("dropped by power.cut clear", ctx.notes[-1])
        ctx2 = ctx_for(Runner(), opts=None)
        with mock.patch.object(t_flash, "wait_reachable", lambda *a, **k: 0.1):
            self.assertTrue(t_flash.drop_cut(ctx2, "a case"))  # the power cycle, as before


class DeclaredField(unittest.TestCase):
    def call(self, answers, declared):
        ctl = Control(answers)
        ep = dict(radio=dict(ip="169.254.1.2"), control=dict(address="127.0.0.1:20999"), fixtures=["time.advance"])
        if declared:
            ep["fixture_error_fields"] = {"carried_out": {"false": "not carried out", "unknown": "may have been"}}
        ctx = Ctx(ep)
        with mock.patch.object(core.socket, "create_connection", ctl.connect), mock.patch.object(core.time, "sleep", lambda s: None):
            try:
                got = ctx.fixture("time.advance", us=1)
            except (RunnerFault, Skip) as e:
                got = e
        return ctx, ctl, got

    def test_no_field_where_declared_is_an_error_not_retried(self):
        ctx, ctl, got = self.call([NOT_READY, dict(ok=True, value=1)], declared=True)
        self.assertIsInstance(got, RunnerFault)
        self.assertEqual(len(ctl.sent), 1)

    def test_false_where_declared_is_retried(self):
        ctx, ctl, got = self.call([dict(NOT_READY, carried_out=False), dict(ok=True, value=1)], declared=True)
        self.assertEqual(got, 1)
        self.assertEqual(ctx.fixture_retries, 1)

    def test_no_field_and_not_declared_keeps_the_old_retry(self):
        ctx, ctl, got = self.call([NOT_READY, dict(ok=True, value=1)], declared=False)
        self.assertEqual(got, 1)
        self.assertIn("no carried_out field", ctx.notes[0])


class Minor(unittest.TestCase):
    def test_format_minor_matches_the_doc(self):
        # the minor the bench writes is the version in the format doc's title (v1.12 since 2026-11-30)
        import re
        from pathlib import Path
        from testbench import __main__ as m
        title = (Path(m.__file__).resolve().parents[1] / "docs" / "testlist-format.md").read_text().splitlines()[0]
        self.assertEqual(int(re.search(r"\(v1\.(\d+)\)", title).group(1)), m.FORMAT_MINOR)
        self.assertGreaterEqual(m.FORMAT_MINOR, 12)


class LateEraseOf0073(unittest.TestCase):
    """T-A1-16, T-A1-04: the late erase armed for 0073's SET_FIRST_SECRET, not taken (no erase came), is cleared
    before the test's restarts after it, not left for the test end (emu run on 9490a74)."""

    def test_cleared_before_the_return(self):
        from testbench import t_flash, t_store
        r = Runner()
        ctx = ctx_for(r)
        ctx.endpoint["fixtures"] += ["flash.log"]

        class M:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def next_id(self):
                return 1

            def post(self, msg):
                pass

            def listen(self, msg, t):
                return [dict(status=36)]  # answered at once: no erase ran
        with mock.patch.object(t_store, "Mgmt", M), mock.patch.object(t_store, "flog_start", lambda ctx: None), \
                mock.patch.object(t_flash, "flog", lambda ctx, first=0: []):
            going_on = t_store.hung_at_the_end(ctx, mock.Mock(now=lambda: 0.0), lambda: (False, True, 2))
        self.assertTrue(going_on)
        self.assertEqual([op for op, a in r.calls if op == "flash.fault"], ["flash.fault", "flash.fault"])
        self.assertEqual(r.calls[-1], ("flash.fault", {"clear": True}))
        self.assertEqual(r.armed, {})
        self.assertTrue(any("after the late erase of 0073: flash.fault still armed" in n for n in ctx.notes), ctx.notes)

    def run_0073(self, answer, log):
        from testbench import t_flash, t_store
        r = Runner()
        ctx = ctx_for(r)
        ctx.endpoint["fixtures"] += ["flash.log"]

        class M:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def next_id(self):
                return 1

            def post(self, msg):
                pass

            def listen(self, msg, t):
                return [dict(status=answer)]
        with mock.patch.object(t_store, "Mgmt", M), mock.patch.object(t_store, "flog_start", lambda ctx: None), \
                mock.patch.object(t_store, "flog", lambda ctx, first=0: log), \
                mock.patch.object(t_store, "keep_secret", lambda ctx, s: None), \
                mock.patch.object(t_flash, "flog", lambda ctx, first=0: log):
            going_on = t_store.hung_at_the_end(ctx, mock.Mock(now=lambda: 0.0), lambda: (False, True, 2))
        return going_on, ctx

    def test_answered_0_names_whether_an_erase_came(self):
        going_on, ctx = self.run_0073(0, [])
        self.assertFalse(going_on)
        self.assertIn("with no erase in flash.log", ctx.parts[-1])
        going_on, ctx = self.run_0073(0, [dict(op="erase", address=0x080E0000, len=131072, result="ok")])
        self.assertIn("not its own (erases in flash.log: ['ok'])", ctx.parts[-1])


class ClearErrors(unittest.TestCase):
    def test_any_error_of_a_clear_is_noted_not_raised(self):
        r = Runner()
        ctx = ctx_for(r)
        ctx.fixture("cpu.fault", in_us=5, mode="thread")
        real = ctx.fixture

        def broken(op, /, **a):
            if a.get("clear"):
                raise ValueError("bad answer")
            return real(op, **a)
        ctx.fixture = broken
        ctx.clear_armed("at the test end")
        self.assertIn("cpu.fault clear answered ValueError: bad answer", ctx.notes[-1])


class LateEraseOnTheRadioClock(unittest.TestCase):
    """PLAN 25: 0073's SET_FIRST_SECRET whose erase ends late is waited for on the radio's clock. An emulator slower
    than the host showed the erase running only after 60 s of host time, and the old host window gave up first."""

    def go(self, host_s_per_step, radio_s_per_step=0.01):
        from testbench import t_flash, t_store
        r = Runner()
        ctx = ctx_for(r)
        ctx.endpoint["fixtures"] += ["flash.log"]
        ctx.endpoint["flash_timing"] = {"t_erase_max_us": 4_000_000}
        radio, host, steps = [0.0], [0.0], [0]

        def tick():
            steps[0] += 1
            radio[0] += radio_s_per_step
            host[0] += host_s_per_step

        class Clock:
            emu = True

            def now(self):
                return radio[0]

        class M:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def next_id(self):
                return 1

            def post(self, msg):
                pass

            def listen(self, msg, t):
                tick()
                # the 55 once the late erase ended: 8.1 s of radio time after the erase began at 0.5 s
                return [dict(status=55)] if radio[0] >= 8.6 else []

        def log(ctx, first=0):
            return [dict(op="erase", address=0x080E0000, len=131072, result="running")] if radio[0] >= 0.5 else []
        with mock.patch.object(t_store, "Mgmt", M), mock.patch.object(t_store, "flog_start", lambda ctx: None), \
                mock.patch.object(t_flash, "flog", log), mock.patch.object(t_store, "flog", log), \
                mock.patch.object(t_store.time, "monotonic", lambda: host[0]), \
                mock.patch("testbench.mgmt.send_retransmit", lambda c, m, t, what: dict(status=36)), \
                mock.patch.object(t_store, "req_retransmit", lambda c, cmd, p: dict(status=36)):
            going_on = t_store.hung_at_the_end(ctx, Clock(), lambda: (False, True, 2))
        return going_on, ctx

    def test_a_slow_radio_is_waited_for_on_its_clock(self):
        going_on, ctx = self.go(0.5)  # the radio at 1/50 of the host: 25 host s before the erase shows, 430 to the 55
        self.assertTrue(going_on)
        self.assertEqual(ctx.parts, [], ctx.parts)
        names = {c["name"]: c["ok"] for c in ctx.checks}
        self.assertTrue(names.get("SET_FIRST_SECRET whose erase ends late over the end of the window: 55"), ctx.checks)

    def test_a_stopped_clock_ends_on_the_wall_guard(self):
        going_on, ctx = self.go(1.0, radio_s_per_step=0.0)  # the erase never shows: ends after 600 host s
        self.assertTrue(going_on)
        self.assertIn("no erase running in flash.log", ctx.parts[-1])


class CpuStall(unittest.TestCase):
    """emu a2fd7e73 (T-A3-82): a cpu.stall armed in a cycle that ends in an error is cleared at the test end, as
    cpu.fault is (core.CLEARABLE)."""

    def test_in_clearable(self):
        self.assertIn("cpu.stall", core.CLEARABLE)

    def test_an_unfired_stall_cleared_after_an_error(self):
        global FX
        saved = FX
        FX = FX + ["cpu.stall"]
        try:
            def t(ctx):
                ctx.fixture("cpu.stall", on_hp=3, delay_us=10, within_us=1_000_000)
                raise RuntimeError("a cycle ends in an error")
            res, ctx, r = run(t, dict(OPTS, **{"cpu.stall": ["clear"]}))
        finally:
            FX = saved
        self.assertEqual(res["status"], "error")
        self.assertIn("cpu.stall", clears(r))
        self.assertEqual([a for op, a in r.calls if op == "cpu.stall" and a.get("clear")], [{"clear": True}])

    def test_a_read_does_not_arm(self):
        global FX
        saved = FX
        FX = FX + ["cpu.stall"]
        try:
            def t(ctx):
                ctx.fixture("cpu.stall", read=True)
                ctx.check("a check", True)
            res, ctx, r = run(t, dict(OPTS, **{"cpu.stall": ["clear"]}))
        finally:
            FX = saved
        self.assertNotIn("cpu.stall", clears(r))


if __name__ == "__main__":
    unittest.main()
