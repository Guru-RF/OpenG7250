"""t_m3_rfpath helpers: the rf.log reading (Path.at, Path.state), t_settle from params, and the skip without rf.log.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_rfpath as R

EVENTS = [{"t_us": 100, "kind": "relay", "value": 3}, {"t_us": 200, "kind": "relay", "value": 5},
          {"t_us": 220, "kind": "tr", "value": 1}, {"t_us": 240, "kind": "send", "value": 1},
          {"t_us": 245, "kind": "rf", "value": 1}]


class Helpers(unittest.TestCase):
    def path(self):
        p = R.Path.__new__(R.Path)
        p.ctx = mock.Mock()
        p.ctx.fixture = lambda op, **a: {"events": EVENTS}
        return p

    def test_at_and_state(self):
        p = self.path()
        self.assertEqual(p.at("relay", 5), 200)
        self.assertEqual(p.at("relay", 3, after=150), None)
        self.assertEqual(p.at("rf", 1, after=245), 245)
        self.assertEqual(p.state(), 5)

    def test_t_settle_default_and_param(self):
        self.assertEqual(R.t_settle_us(core.Ctx({"radio": {"ip": "x"}})), 20_000)
        self.assertEqual(R.t_settle_us(core.Ctx({"radio": {"ip": "x"}}, {"t_settle_ms": 35})), 35_000)

    def test_without_rf_log_a_skip(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
        with mock.patch.dict(core.REGISTRY, {"T-X": R.t_a3_27}), mock.patch.object(R, "Host", mock.MagicMock()):
            r = core.run_one("T-X", ctx)
        self.assertEqual((r["status"], r["reason"][:15]), ("skip", "fixture:rf.log"))



class FakePath:
    """A Path over a fixed rf.log, with an owner whose calls are ignored."""

    def __init__(self, events):
        self.ev, self.o = events, mock.Mock()

    def events(self):
        return self.ev

    at = R.Path.at
    no_band = lambda self: None

    def stop(self):
        pass


class T_A3_35_Edge(unittest.TestCase):
    """The full suite passed T-A3-35, a run an hour later failed it: 'key 12.782 ms after the edge' timed from the
    host's mark. Now from the radio's edge (rf.log ptt_edge) where offered."""

    def go(self, events, mark_us=1000):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(R, "Host", lambda net: h), mock.patch.object(R, "Path", lambda *a, **k: FakePath(events)), \
                mock.patch.object(R, "mark", lambda c: mark_us):
            R.t_a3_35(ctx)
        return next(c for c in ctx.checks if "at once" in c["name"])

    def test_host_latency_is_not_counted(self):
        ev = [dict(t_us=13_000, kind="ptt_edge", value=1), dict(t_us=13_500, kind="tr", value=1),
              dict(t_us=13_782, kind="key", value=1), dict(t_us=34_000, kind="send", value=1)]
        c = self.go(ev)
        self.assertTrue(c["ok"], c)
        self.assertIn("rf.log ptt_edge", c["detail"])

    def test_a_key_held_for_a_settle_still_fails(self):
        ev = [dict(t_us=1_500, kind="ptt_edge", value=1), dict(t_us=1_600, kind="tr", value=1),
              dict(t_us=21_600, kind="key", value=1), dict(t_us=41_600, kind="send", value=1)]
        self.assertFalse(self.go(ev)["ok"])


class T_A3_56_Bound(unittest.TestCase):
    def test_a_part_unless_a_settle_model_with_a_short_t_rf_off(self):
        for model in ({}, {"relays": "settle", "t_rf_off_ms": 30}):
            ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "model": model})
            R.bound_refused_cwx_held(ctx)
            self.assertIn("--relays settle", ctx.parts[0], model)


class RadioCaptures(unittest.TestCase):
    """On the radio target scope captures per trigger stand in for rf.log (the coordinator, 1 Dec): each mark()
    starts a trigger with a time base of its own; a missing capture stops the test as a part, with no pass."""

    def setUp(self):
        from testbench import readings
        self.readings = readings

    def tearDown(self):
        self.readings.SOURCES = None

    def radio_path(self, captures):
        self.readings.SOURCES = self.readings.Sources(file={"T-R": captures})
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}})
        ctx.__dict__["_test_id"] = "T-R"
        p = R.Path.__new__(R.Path)
        p.ctx, p.radio, p.captured = ctx, True, {}
        ctx.__dict__["_scope_n"] = 0
        return ctx, p

    def test_triggers_on_their_own_time_bases(self):
        ctx, p = self.radio_path({"scope T0": [{"kind": "relay", "value": 3, "t_ms": 0.5}],
                                  "scope T1": [{"kind": "relay", "value": 5, "t_ms": 1.0},
                                               {"kind": "key", "value": 1, "t_ms": 21.5}]})
        self.assertEqual(p.state(), 3)
        t0 = R.mark(ctx)
        self.assertEqual(t0, R.TRIGGER_US)
        self.assertEqual(p.at("relay", 5, t0) - t0, 1_000)
        self.assertEqual(p.at("key", 1, t0) - p.at("relay", 5, t0), 20_500)
        self.assertIsNone(p.at("relay", 3, t0))  # trigger 0's events lie before trigger 1
        self.assertEqual([r["key"] for r in ctx.__dict__["_readings"]], ["scope T0", "scope T1"])  # each asked once

    def test_missing_capture_is_a_part_and_no_pass(self):
        ctx, p = self.radio_path({})
        with self.assertRaises(core.PartSkip):
            p.events()
        self.assertTrue(ctx.no_pass)

    def test_probe_points_named_for_every_kind(self):
        self.assertEqual(set(R.PROBES), {"relay", "tr", "send", "rf", "key", "atu_recall"})
        self.assertIn("PA11", R.PROBES["relay"])
        self.assertIn("PF4", R.PROBES["tr"])



class ScopeRfLog(unittest.TestCase):
    """rf.log on the radio target from scope captures (core.Ctx.fixture -> scope_rflog), for the RF tests outside
    t_m3_rfpath: start opens a window at the next trigger; read and stop give that window's events."""

    def setUp(self):
        from testbench import readings
        self.readings = readings

    def tearDown(self):
        self.readings.SOURCES = None

    def ctx(self, captures):
        self.readings.SOURCES = self.readings.Sources(file={"T-S": captures})
        c = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": ["rf.log"]})
        c.__dict__["_test_id"] = "T-S"
        return c

    def test_windows_and_marks(self):
        c = self.ctx({"scope T1": [{"kind": "reduce", "value": 1, "t_ms": 3}],
                      "scope T2": [{"kind": "send", "value": 1, "t_ms": 1}],
                      "scope T3": [{"kind": "atu_relay", "value": 2, "t_ms": 4}]})
        self.assertEqual(c.fixture("rf.log", action="start"), {"t_us": R.TRIGGER_US})
        t0 = R.mark(c)
        ev = c.fixture("rf.log", action="read")["events"]
        self.assertEqual([(e["kind"], e["t_us"]) for e in ev], [("reduce", R.TRIGGER_US + 3000), ("send", t0 + 1000)])
        c.fixture("rf.log", action="stop")
        c.fixture("rf.log", action="start")  # a new window: only its own trigger
        self.assertEqual([e["kind"] for e in c.fixture("rf.log", action="stop")["events"]], ["atu_relay"])

    def test_missing_capture(self):
        c = self.ctx({})
        c.fixture("rf.log", action="start")
        with self.assertRaises(core.PartSkip):
            c.fixture("rf.log", action="read")
        self.assertTrue(c.no_pass)

    def test_kinds_named_from_his_85(self):
        self.assertIn("PB12", R.RFLOG_KINDS["reduce"])
        self.assertIn("PD13", R.RFLOG_KINDS["atu_relay"])
        self.assertNotIn("keyed_timeout", R.RFLOG_KINDS)
        self.assertNotIn("standby", R.RFLOG_KINDS)

    def test_model_runs_untouched(self):
        c = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})  # no operator inputs: the real fixture path
        with self.assertRaises(core.Skip):
            c.fixture("rf.log", action="start")


if __name__ == "__main__":
    unittest.main()
