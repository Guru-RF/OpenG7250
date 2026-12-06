"""0124's measurement-build route for T-B10-11, -24 and -32: taken only where TX is locked on a measurement build; the
underrun time is then the KEYED_TIMEOUT the route writes; Owner.setup sets the flag instead of blocking; the route
ends with a RESTART. Fakes, no network. GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
