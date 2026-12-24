"""T-A1-36, -41, -49, -51 (A1.9 commanded resets with RF still present): the bench's pieces without a radio: the wait
for a reply that comes at t_reset_wait, the threshold mode set and put back, and the unkey, disarm and fault reads.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_reset_rf as R


class Clock:
    def __init__(self):
        self.t = 0.0

    def now(self):
        return self.t


class M:
    """listen answers after `after` s of the clock; each listen call is 0.1 s."""

    def __init__(self, clock, after, status=59):
        self.clock, self.after, self.status = clock, after, status

    def listen(self, data, timeout):
        self.clock.t += timeout
        return [{"status": self.status}] if self.clock.t >= self.after else []


class Awaited(unittest.TestCase):
    def test_the_reply_at_t_reset_wait(self):
        c = Clock()
        r, dt = R.awaited(M(c, 2.0), b"x", None, clock=c)
        self.assertEqual(R.status_of(r), 59)
        self.assertAlmostEqual(dt, 2.0, places=5)

    def test_none_by_the_limit(self):
        c = Clock()
        r, dt = R.awaited(M(c, 9.0), b"x", None, limit_s=1.0, clock=c)
        self.assertIsNone(r)
        self.assertGreaterEqual(dt, 1.0)

    def test_the_owner_kept_alive_meanwhile(self):
        c = Clock()
        h = mock.Mock(hp_kw={"ptt": True})
        R.awaited(M(c, 0.35), b"x", h, clock=c)
        self.assertEqual(h.keepalive.call_count, 3)


class Threshold(unittest.TestCase):
    def test_set_and_put_back(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["build.prf3"],
                        "model": {"build_prf3": "mode1"}})
        calls = []
        with mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a.get("value"))) or {}), \
                mock.patch("testbench.t_m3_faults.leave", lambda c: calls.append(("leave", None))):
            prev = R.threshold_mode(ctx)
            R.put_back(ctx, prev)
        self.assertEqual(calls, [("build.prf3", "mode0:1000"), ("build.prf3", "mode1"), ("leave", None)])

    def test_without_build_prf3_noted(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(R.threshold_mode(ctx))
        self.assertTrue(any("threshold mode" in n for n in ctx.notes))


class Reads(unittest.TestCase):
    def test_unkeyed_disarmed_fault(self):
        vals = {0x0203: 0x0000, 0x0202: MAINT << 16 if (MAINT := R.MAINTENANCE) else 0, R.FAULT_CODE: 10}
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}})
        with mock.patch.object(R, "read", lambda h, a: vals.get(a)):
            R.unkeyed_disarmed_fault(ctx, None, "RESTART")
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True])

    def test_registered_whole(self):
        import testbench.__main__  # noqa: F401
        for tid in ("T-A1-36", "T-A1-37", "T-A1-41", "T-A1-49", "T-A1-51"):
            self.assertTrue(core.REGISTRY[tid].whole, tid)


class ArmDuringWait(unittest.TestCase):
    """spec 976e69e1: T-A1-49's owner arm during the wait for RF gone gets MAINTENANCE (reject reason 8)."""
    def test_arm_reject(self):
        self.assertEqual(R.arm_reject(8 << 8), (0, R.ARM_MAINTENANCE))
        self.assertEqual(R.arm_reject(1), (1, 0))
        self.assertIsNone(R.arm_reject(None))

    def test_arm_wanted_follows_the_fault(self):
        self.assertEqual(R.arm_wanted(R.RF_NOT_KEYED), R.ARM_IN_FAULT)
        self.assertEqual((R.arm_wanted(0), R.arm_wanted(None)), (R.ARM_MAINTENANCE, R.ARM_MAINTENANCE))

    def test_t_a1_49_arms_during_the_wait(self):
        import inspect
        src = inspect.getsource(R.t_a1_49)
        self.assertIn("arm_wanted(fc)", src)
        self.assertLess(src.index("arm_wanted(fc)"), src.index('"all three inside t_reset_wait"'))


class Abandon(unittest.TestCase):
    """T-A1-37: the abandonment logged without its restart."""
    def test_logged_not_made(self):
        self.assertTrue(R.abandon_judgement(["x", "update abandoned: restart not made, RF present (A1.9)"])[0])

    def test_a_restart_fails(self):
        self.assertFalse(R.abandon_judgement(["update abandoned: restart not made, RF present (A1.9)",
                                              "restart: update-abandoned", "start after software: log kept"])[0])

    def test_nothing_logged_fails(self):
        self.assertFalse(R.abandon_judgement(["other"])[0])

    def test_needs_the_clock(self):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["sensor.set", "power.cycle"]})
        with self.assertRaises(core.Skip) as e:
            R.t_a1_37(ctx)
        self.assertIn("time.advance", str(e.exception))


class A1_37WritesTheSet(unittest.TestCase):
    """T-A1-37: RF not keyed is judged only with TX unlocked, so the set is written first (tx_path) on the emulator,
    before the update's write session."""

    def test_tx_path_before_the_update(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["sensor.set", "power.cycle"]})
        calls = []

        class Stop(Exception):
            pass

        def thr(c):
            calls.append("threshold")
            raise Stop
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(R, "Host", lambda net: h), mock.patch.object(R, "threshold_mode", thr), \
                mock.patch.object(R, "put_back", lambda c, p: None), \
                mock.patch("testbench.t_update.need_clock", lambda c: None), \
                mock.patch("testbench.t_update.secret", lambda c: b"s"), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c, hh: calls.append("tx_path") or True):
            with self.assertRaises(Stop):
                R.t_a1_37(ctx)
        self.assertEqual(calls, ["tx_path", "threshold"])


class KeyHeldToTheSend(unittest.TestCase):
    """keyed_with_rf holds the key (High Priority with PTT 1 every 100 ms) until post_keyed sends the commanded reset:
    KEYED_TIMEOUT (500 ms) cannot unkey the radio in the gap of sensor.set, the socket and the challenge."""

    def test_keepalives_with_ptt_until_the_send_then_none(self):
        import time
        from testbench import p2

        class H:
            def __init__(self):
                self.sent, self.hp_kw = [], {}

            def send(self, port, data):
                self.sent.append(dict(self.hp_kw))

            def mute(self):
                self.muted = True
        h = H()
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["sensor.set"]})

        def keyed_owner(c, hh):
            hh.hp_kw = {"duc0_hz": 14_050_000, "ptt": True}
            return "o"
        posted = []

        class C:
            def post(self, data):
                posted.append(len(h.sent))
        with mock.patch("testbench.t_radio_bodies.keyed_owner", keyed_owner), \
                mock.patch("testbench.t_m3_faults.sensors", lambda c, **k: time.sleep(0.25)), \
                mock.patch.object(p2, "high_priority", lambda **kw: b"x"):
            self.assertEqual(R.keyed_with_rf(ctx, h), "o")
            time.sleep(0.15)
            R.post_keyed(C(), b"D", h)
            n = len(h.sent)
            time.sleep(0.25)
        self.assertGreaterEqual(posted[0], 3)  # kept alive across the gap
        self.assertTrue(all(k.get("ptt") for k in h.sent))
        self.assertEqual(len(h.sent), n)  # none after the send
        self.assertNotIn("_kept", h.__dict__)
        self.assertTrue(getattr(h, "muted", False))  # the 1029 feed ended at the send, no PTT 0 sent

    def test_mute_ends_the_feed_for_good(self):
        from testbench import p2
        h = p2.Host.__new__(p2.Host)
        h.__dict__.update(_feeder=None, _own_iq=False)
        stopped = []
        h._stop_feed = lambda: stopped.append(1)
        h.mute()
        self.assertEqual((h.feed_iq, h.ask_iq, stopped), (False, False, [1]))
        self.assertTrue(p2.Host.feed_iq)  # the class-wide switch untouched

    def test_awaited_stops_it_too(self):
        h = mock.MagicMock()
        k = mock.MagicMock()
        h.__dict__["_kept"] = k

        class C:
            def listen(self, d, t):
                return [{"status": 0}]
        R.awaited(C(), b"D", h)
        k.__exit__.assert_called_once()


class GuardTimeBuild(unittest.TestCase):
    """fw-m3 (13 Dec): the emu-keys builds' P-RF-3 is the guard time (mode 1): the 59 with RF held cannot arise; where
    the endpoint or params state it (and build.prf3 is not offered), T-A1-36, -41, -49 and -51 make those cases parts."""

    def ctx(self, block=None, params=None, fixtures=("sensor.set", "power.cycle", "net.hosts")):
        ep = {"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)}
        if block:
            ep["emulator"] = block
        c = core.Ctx(ep)
        if params:
            c.params = dict(c.params or {}, **params)
        return c

    def test_stated_mode1(self):
        self.assertTrue(R.guard_time_build(self.ctx({"build_prf3": "mode1"})))
        self.assertTrue(R.guard_time_build(self.ctx(params={"build_prf3": "mode1"})))

    def test_not_stated_or_threshold_or_settable(self):
        self.assertFalse(R.guard_time_build(self.ctx()))
        self.assertFalse(R.guard_time_build(self.ctx({"build_prf3": "mode0:1000"})))
        self.assertFalse(R.guard_time_build(self.ctx({"build_prf3": "mode1"},
                                                     fixtures=("sensor.set", "power.cycle", "build.prf3"))))

    def run_row(self, fn, extra=()):
        c = self.ctx({"build_prf3": "mode1"})
        called = []
        with mock.patch.object(R, "threshold_mode", lambda cc: called.append("threshold")), \
                mock.patch.object(R, "repeat_after_zero", lambda cc, s: called.append("repeat") or True), \
                mock.patch("testbench.t_update.secret", lambda cc: b"s"):
            fn(c)
        return c, called

    def test_the_four_rows_make_the_rf_held_cases_a_part(self):
        for fn in (R.t_a1_36, R.t_a1_41, R.t_a1_49):
            c, called = self.run_row(fn)
            self.assertEqual(len(c.parts), 1, fn.__name__)
            self.assertIn("guard time (mode 1)", c.parts[0])
            self.assertEqual((called, c.checks), ([], []), fn.__name__)
        c, called = self.run_row(R.t_a1_51)
        self.assertEqual(called, ["repeat"])  # the repeat after the 0 still runs: unkeyed, no RF
        self.assertEqual(len(c.parts), 1)

    def test_t_a1_41_keeps_its_note(self):
        c, _ = self.run_row(R.t_a1_41)
        self.assertTrue(any("judged in T-A1-39" in n for n in c.notes))


class NoPrf3Build(GuardTimeBuild):
    """openg7250, 14 Dec (the 5a33f2a7 trial): the plain image has no P-RF-3 mode (emu/bench 99c7e81c:
    emulator.build_prf3 "none"); T-A1-36, -41, -49, -51 and -37 ended at the runner's 30 s of emulated time. Such a
    build ends the rows at once, before any keying, set or wait: a part naming it (T-A1-51 still judges the repeat)."""

    def run_row(self, fn, extra=(), value="none"):
        c = self.ctx({"build_prf3": value}, fixtures=("sensor.set", "power.cycle", "net.hosts", "time.advance",
                                                      "time.scale"))
        called = []
        with mock.patch.object(R, "threshold_mode", lambda cc: called.append("threshold")), \
                mock.patch.object(R, "repeat_after_zero", lambda cc, s: called.append("repeat") or True), \
                mock.patch.object(R, "Host", lambda net: called.append("host") or self.fail_host()), \
                mock.patch("testbench.t_update.need_clock", lambda cc: None), \
                mock.patch("testbench.t_update.secret", lambda cc: called.append("secret") or b"s"):
            fn(c)
        return c, called

    class Ran(Exception):
        pass

    def fail_host(self):
        raise self.Ran

    def test_stated_none(self):
        self.assertTrue(R.no_prf3_build(self.ctx({"build_prf3": "none"})))
        self.assertTrue(R.no_prf3_build(self.ctx(params={"build_prf3": "None"})))
        self.assertFalse(R.guard_time_build(self.ctx({"build_prf3": "none"})))
        self.assertEqual(R.rf_held_part(self.ctx({"build_prf3": "none"})), R.NO_PRF3_PART)
        self.assertEqual(R.rf_held_part(self.ctx({"build_prf3": "mode1"})), R.GUARD_PART)
        self.assertIsNone(R.rf_held_part(self.ctx({"build_prf3": "mode0:1000"})))
        self.assertIsNone(R.rf_held_part(self.ctx()))
        self.assertFalse(R.no_prf3_build(self.ctx({"build_prf3": "none"}, fixtures=("build.prf3",))),
                         "build.prf3 sets a mode")

    def test_the_four_rows_make_the_rf_held_cases_a_part(self):
        for fn in (R.t_a1_36, R.t_a1_41, R.t_a1_49):
            c, called = self.run_row(fn)
            self.assertEqual(len(c.parts), 1, fn.__name__)
            self.assertIn("build_prf3 'none'", c.parts[0])
            self.assertEqual((called, c.checks), ([], []), fn.__name__)
        c, called = self.run_row(R.t_a1_51)
        self.assertEqual(called, ["secret", "repeat"])  # unkeyed, no RF: applies to any build
        self.assertIn("build_prf3 'none'", c.parts[0])

    def test_t_a1_37_ends_before_the_set_and_the_610_s(self):
        c, called = self.run_row(R.t_a1_37)
        self.assertEqual(called, [])
        self.assertEqual(len(c.parts), 1)
        self.assertIn("T-A1-37", c.parts[0])
        with self.assertRaises(self.Ran):
            self.run_row(R.t_a1_37, value="mode0:1000")  # a threshold build runs the row (its first Host)


class TrialTimeouts(unittest.TestCase):
    """The 5a33f2a7 trial: rows without a catalogue timeout ended at the runner's 30 s of emulated time."""

    def test_timeouts_cover_the_bodies(self):
        import json
        from pathlib import Path
        c = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        rows = {t["id"]: t for t in (c["tests"] if isinstance(c, dict) else c) if isinstance(t, dict) and "id" in t}
        for tid, least in (("T-A1-36", 900), ("T-A1-41", 300), ("T-A1-49", 300), ("T-A1-51", 300),
                           ("T-A1-37", 610 + 120), ("T-A3-15", 40 + 10 + 60)):
            self.assertGreaterEqual(rows[tid].get("timeout_s", 30), least, tid)


class Atomicity(unittest.TestCase):
    """T-A1-41's atomicity_case (A1.6a 'Atomicity'): read during the FACTORY_RESET's wait for RF gone, power cut
    before the reset, the old values after the start."""

    def go(self, conf_after=None, ident=None, waited=0.5, reset_after=3, secret_ok=0):
        from testbench import t_reset_rf as R
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["sensor.set", "power.cycle"]})
        conf0 = {1: b"\x01", 11: b"\x0a\x00"}
        reads = iter([conf0, conf_after if conf_after is not None else conf0])
        resets_seen = iter([3, reset_after])
        fixtures = []

        class Clock:
            t = 0.0

            def __init__(self, c):
                pass

            def now(self):
                Clock.t += waited  # each read one step: the request to the cut is `waited`
                return Clock.t
        Clock.t = 0.0

        class M:
            def __init__(self, net, **k):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def post(self, d):
                pass

            def listen(self, d, t):
                return []

            def authed(self, cmd, s):
                return {"status": secret_ok}

        h = mock.MagicMock()
        h.__enter__.return_value = h
        idv = ident or {11: b"\x01", 12: b"\x00"}
        with mock.patch.object(R, "Host", lambda net: h), mock.patch.object(R, "Mgmt", M), \
                mock.patch.object(R, "RadioClock", Clock), mock.patch.object(R, "keyed_with_rf", lambda c, hh: None), \
                mock.patch.object(R, "signed", lambda c, a, s, cmd: b"D"), \
                mock.patch.object(R, "resets", lambda c: next(resets_seen)), \
                mock.patch("testbench.t_store.get_config", lambda c: next(reads)), \
                mock.patch("testbench.t_store.tlv", lambda p: p), \
                mock.patch("testbench.mgmt.req_retransmit", lambda c, cmd: {"payload": idv}), \
                mock.patch("testbench.t_m3_faults.sensors", lambda c, **k: None), \
                mock.patch("testbench.t_m3_faults.leave", lambda c: fixtures.append("leave")), \
                mock.patch("testbench.p2.wait_reachable", lambda c, label, t: None), \
                mock.patch.object(ctx, "fixture", lambda op, **a: fixtures.append(op) or {}):
            R.atomicity_case(ctx, b"s", conf0)
        return ctx, fixtures

    def failed(self, ctx):
        return [c["name"] for c in ctx.checks if not c["ok"]]

    def test_old_values_before_and_after_the_cut_pass(self):
        ctx, fx = self.go()
        self.assertEqual(self.failed(ctx), [])
        self.assertEqual(fx, ["leave", "power.cycle", "leave"])  # a fresh start, the cut, the end
        self.assertGreaterEqual(len(ctx.checks), 7)

    def test_a_changed_configuration_after_the_cut_fails(self):
        ctx, _ = self.go(conf_after={1: b"\x00"})
        self.assertTrue(any("after a power loss" in n and "GET_CONFIG" in n for n in self.failed(ctx)))

    def test_an_open_window_fails(self):
        ctx, _ = self.go(ident={11: b"\x00", 12: b"\x01"})
        self.assertTrue(any("first-secret window" in n for n in self.failed(ctx)))

    def test_a_reset_counted_fails(self):
        ctx, _ = self.go(reset_after=4)
        self.assertTrue(any("no reset was made" in n for n in self.failed(ctx)))

    def test_too_late_for_the_cut_no_power_cycle(self):
        ctx, fx = self.go(waited=3.0)
        self.assertIn("power cut inside t_reset_wait", " ".join(self.failed(ctx)))
        self.assertEqual(fx, ["leave", "leave"])


class A1_41ThirdClaim(unittest.TestCase):
    """Spec 2ea763d3: what the reset restores is T-A1-39's (a note naming it); the atomicity stays T-A1-41's (a part
    here); the citation is T-A1-39, not T-A1-93."""

    def test_note_and_part(self):
        import inspect
        from testbench import t_reset_rf
        fn = next(f for f in vars(t_reset_rf).values() if getattr(f, "__name__", "") == "t_a1_41")
        src = inspect.getsource(fn)
        self.assertNotIn("T-A1-93", src)
        self.assertIn('ctx.notes.append("what FACTORY_RESET restores and keeps (Table A1-4): judged in T-A1-39', src)
        self.assertIn("atomicity_case(ctx, s, conf0)", src)
        self.assertNotIn("ctx.part(", src[src.index("prev = threshold_mode(ctx)"):])  # only the guard-time build's


class Mode0Value0150(unittest.TestCase):
    """0150 (a): tb's second simulated P-RF-3 value, mode 0 (spec a2001de1, Annex P): the bytes, and the same values
    as the model's RF-gone constants and t_reset_rf's threshold mode."""

    def test_the_bytes(self):
        from testbench.encodings import P4, P_RF_3_MODE0
        self.assertEqual(P_RF_3_MODE0, bytes.fromhex("00000003E800007530"))
        self.assertEqual(P4["P-RF-3"], bytes.fromhex("010000000000007530"), "mode 1 unchanged")

    def test_the_model_constants_agree(self):
        import re
        from pathlib import Path
        from testbench import t_reset_rf
        from testbench.encodings import P_RF_3_MODE0
        src = (Path(__file__).resolve().parents[2] / "product" / "refmodel" / "src" / "rfpath.rs").read_text()
        p = int(re.search(r"P_RF_OFF_MW: u32 = ([0-9_]+);", src).group(1).replace("_", ""))
        t = int(re.search(r"T_RF_OFF_US: u64 = ([0-9_]+);", src).group(1).replace("_", ""))
        self.assertEqual((int.from_bytes(P_RF_3_MODE0[1:5], "big"), int.from_bytes(P_RF_3_MODE0[5:9], "big")), (p, t))
        self.assertEqual(t_reset_rf.P_RF_OFF_MW, p)

    def test_threshold_mode_sets_it(self):
        from unittest import mock
        from testbench import core, t_reset_rf
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["build.prf3"]})
        calls = []
        with mock.patch.object(c, "fixture", lambda op, **a: calls.append((op, a))):
            t_reset_rf.threshold_mode(c)
        self.assertEqual(calls, [("build.prf3", {"value": "mode0:1000"})])


if __name__ == "__main__":
    unittest.main()
