"""0124's measurement-build route for T-B10-11, -24 and -32: taken only where TX is locked on a measurement build; the
underrun time is then the KEYED_TIMEOUT the route writes; Owner.setup sets the flag instead of blocking; the route
ends with a RESTART. Fakes, no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_b10_more as b10
from testbench.core import Blocked, Ctx


class H:
    def __init__(self, *a, **k):
        pass

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


def ctx_for(measurement):
    ep = {"radio": {"ip": "127.0.0.1"}}
    if measurement:
        ep["model"] = {"measurement_build": True}
    return Ctx(ep)


class Route(unittest.TestCase):
    def route(self, measurement, bit4):
        ctx = ctx_for(measurement)
        with mock.patch.object(b10, "Host", H), mock.patch("testbench.t_mgmt.tx_bit4", lambda h: bit4):
            return b10.flag_route(ctx), ctx

    def test_taken_only_locked_on_a_measurement_build(self):
        self.assertTrue(self.route(True, 0)[0])
        self.assertFalse(self.route(True, 1)[0], "unlocked: the ordinary route")
        self.assertFalse(self.route(False, 0)[0], "a release build: blocked as before")

    def test_the_underrun_time_on_the_route(self):
        _, ctx = self.route(True, 0)
        self.assertEqual(b10.underrun_us(ctx), b10.ROUTE_KT_MS * 1000)
        _, ctx = self.route(False, 0)
        self.assertEqual(b10.underrun_us(ctx), 75_000)

    def test_owner_setup_sets_the_flag_on_the_route_and_blocks_elsewhere(self):
        from testbench import t_m3_atu
        locked = {0x20: 0}
        calls = []
        for route in (False, True):
            ctx = ctx_for(True)
            ctx.__dict__["_flag_route"] = route
            o = t_m3_atu.Owner(ctx, mock.Mock())
            with mock.patch.object(t_m3_atu, "need_record", lambda c, h: locked), \
                    mock.patch("testbench.t_b10_more.set_route_flag", lambda c: calls.append(1) or (_ for _ in ()).throw(StopIteration)):
                if route:
                    with self.assertRaises(StopIteration):  # got past the block, into the flag
                        o.setup(1)
                else:
                    with self.assertRaises(Blocked):
                        o.setup(1)
        self.assertEqual(calls, [1])

    def test_the_route_ends_with_a_restart(self):
        restarts = []

        @contextmanager
        def updating(ctx, s, restart_at_end=True):
            yield None
            restarts.append(restart_at_end)
        with mock.patch.object(b10, "flag_route", lambda c: True), \
                mock.patch("testbench.t_mgmt.secret_of", lambda c: b"s" * 32), \
                mock.patch("testbench.t_update.updating", updating), \
                mock.patch("testbench.p2.wait_reachable", lambda *a, **k: 0.0):
            b10.on_route(lambda ctx: None)(ctx_for(True))
        self.assertEqual(restarts, [True])


class RouteSupport(unittest.TestCase):
    """The route for the keyed T-B10 tests of spec m4-test-needs section 6 (1d19ef5): route_or_block in every owner
    set-up (Owner, Cw, atu_owner), the list, and on_route's mark."""

    def test_route_or_block(self):
        calls = []
        with mock.patch.object(b10, "set_route_flag", lambda c: calls.append("flag")):
            ctx = ctx_for(True)
            b10.route_or_block(ctx, {0x20: 1 << 4})  # unlocked: nothing
            self.assertEqual(calls, [])
            ctx.__dict__["_flag_route"] = True
            b10.route_or_block(ctx, {0x20: 0})
            self.assertEqual(calls, ["flag"])
            ctx.__dict__["_flag_route"] = False
            with self.assertRaises(Blocked):
                b10.route_or_block(ctx, {0x20: 0})

    def test_cw_setup_takes_the_route(self):
        from testbench import t_cw
        ctx = ctx_for(True)
        ctx.__dict__["_flag_route"] = True
        ctx.endpoint["fixtures"] = ["key.log"]
        with mock.patch.object(t_cw, "need_record", lambda c, h: {0x20: 0}), \
                mock.patch.object(b10, "set_route_flag", lambda c: (_ for _ in ()).throw(StopIteration)):
            with self.assertRaises(StopIteration):  # past the block, into the flag
                t_cw.Cw(ctx, mock.Mock()).setup(0, 20)

    def test_the_list_of_section_6(self):
        keyed = ["07", "10", "11", "12", "13", "17", "21", "24", "25", "26", "27", "29", "32", "33", "34", "35", "36",
                 "38", "40", "43", "44", "45", "46", "50", "51", "53"]
        self.assertEqual(b10.ROUTE_TESTS, tuple(f"T-B10-{n}" for n in keyed))
        self.assertEqual(b10.ROUTE_PROVISIONAL, ("T-B10-09", "T-B10-39"))

    def test_on_route_marks_the_test(self):
        self.assertTrue(getattr(b10.on_route(lambda ctx: None), "on_route", False))
        from testbench import core
        for tid in ("T-B10-11", "T-B10-24", "T-B10-32"):  # on the route since 0124
            self.assertTrue(getattr(core.REGISTRY[tid], "on_route", False), tid)


BATCH_1 = ("T-B10-07", "T-B10-10", "T-B10-12", "T-B10-13", "T-B10-17", "T-B10-21", "T-B10-25", "T-B10-26", "T-B10-27",
           "T-B10-29", "T-B10-34", "T-B10-35", "T-B10-36", "T-B10-38", "T-B10-40")


class Batch1(unittest.TestCase):
    """The owner-session tests of section 6 on the route (batch 1), and T-B10-10's unlocked half under the flag."""

    def test_on_the_route(self):
        from testbench import core
        import testbench.t_proposed  # noqa: F401  (T-B10-12 is t_proposed's, registered after t_b10_more's)
        for tid in BATCH_1:
            self.assertTrue(getattr(core.REGISTRY[tid], "on_route", False), tid)

    def run_10(self, route):
        ctx = ctx_for(True)
        ctx.__dict__["_flag_route"] = route
        cases = []

        class HL(H):
            def stop(self, *a, **k):
                pass

            def send(self, *a, **k):
                pass

            def recv(self, *a, **k):
                return []
        fn = b10.t_b10_10.__wrapped__  # without on_route's own flag_route and RESTART
        with mock.patch.object(b10, "Host", HL), mock.patch.object(b10, "record_tx", lambda h: 0x03), \
                mock.patch.object(b10, "session", lambda h, pa=True: None), \
                mock.patch.object(b10, "duc0_status", lambda h: (0, 14)), \
                mock.patch.object(b10, "refused_case", lambda c, label, duc, reason: cases.append(reason)):
            fn(ctx)
        return ctx, cases

    def test_t_b10_10_on_the_route_runs_the_unlocked_half_too(self):
        ctx, cases = self.run_10(True)
        self.assertEqual(cases, [b10.SR_RATE, b10.SR_SIZE, b10.SR_EER])
        self.assertEqual(ctx.parts, [])
        self.assertEqual(sum(1 for c in ctx.checks if "reason 14 before 3 and 4" in c["name"]), 2)

    def test_t_b10_10_locked_off_the_route_as_before(self):
        ctx, cases = self.run_10(False)
        self.assertEqual(cases, [])
        self.assertTrue(ctx.parts and "need TX unlocked" in ctx.parts[0])


BATCH_2 = ("T-B10-33", "T-B10-43", "T-B10-44", "T-B10-45", "T-B10-46")


class Batch2(unittest.TestCase):
    """The CW keyer tests of section 6 (t_cw) on the route, through t_cw's late-bound on_route."""

    def test_on_the_route(self):
        from testbench import core
        for tid in BATCH_2:
            self.assertTrue(getattr(core.REGISTRY[tid], "on_route", False), tid)

    def test_t_cw_on_route_takes_t_b10_mores_route(self):
        from testbench import t_cw
        seen = []
        with mock.patch.object(b10, "on_route", lambda fn: (lambda ctx: seen.append(fn(ctx)))):
            t_cw.on_route(lambda ctx: "ran")(ctx_for(True))
        self.assertEqual(seen, ["ran"])


class Batch3(unittest.TestCase):
    """T-B10-09 and -39 on the route, on the measurement build's provisional values, noted as such there only."""

    def notes(self, tid, route):
        from testbench import core
        ctx = ctx_for(True)
        ctx.__dict__["_flag_route"] = route

        class Stop(Exception):
            pass

        def owner(*a, **k):
            raise Stop
        fn = core.REGISTRY[tid].__wrapped__
        with mock.patch.object(b10, "Host", H), mock.patch.object(b10, "armed_owner", owner), \
                mock.patch.object(b10, "cw_ptt_owner", owner):
            with self.assertRaises(Stop):
                fn(ctx)
        return ctx.notes

    def test_on_the_route(self):
        from testbench import core
        for tid in b10.ROUTE_PROVISIONAL:
            self.assertTrue(getattr(core.REGISTRY[tid], "on_route", False), tid)

    def test_the_provisional_notes(self):
        self.assertTrue(any("provisional maximum TX time (30 s" in n for n in self.notes("T-B10-09", True)))
        self.assertTrue(any("provisional t_settle" in n for n in self.notes("T-B10-39", True)))
        self.assertEqual(self.notes("T-B10-09", False), [])
        self.assertEqual(self.notes("T-B10-39", False), [])


class Batch4(unittest.TestCase):
    """T-B10-50, -51 and -53 (the emulator counterparts) keyed where an arm is possible (the route, or TX unlocked),
    and a skip with the M4 reason where it is not, as before."""

    def test_on_the_route(self):
        from testbench import core
        for tid in ("T-B10-50", "T-B10-51", "T-B10-53"):
            self.assertTrue(getattr(core.REGISTRY[tid], "on_route", False), tid)

    def test_no_arm_is_the_m4_skip_as_before(self):
        from testbench import t_emu_b10 as e
        from testbench.core import Skip
        from testbench import t_m3_atu

        class O:
            def __init__(self, *a):
                self.hp = {}

            def setup(self, *a, **k):
                raise Blocked("pending")
        with mock.patch.object(t_m3_atu, "Owner", O):
            with self.assertRaises(Skip) as cm:
                e.keyed_owner(ctx_for(False), mock.Mock(), e.WHAT_53)
        self.assertIn(e.EMU_KEYS, str(cm.exception))  # spec b4b9290: the row names the emu-keys build
        self.assertTrue(str(cm.exception).startswith(e.WHAT_53))


if __name__ == "__main__":
    unittest.main()
