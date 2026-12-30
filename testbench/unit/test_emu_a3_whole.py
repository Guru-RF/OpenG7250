"""T-A3-69 to -77 on the emulator (coordinator, 8 Dec): T-A3-74 and T-A3-77 pass with their keyed halves as parts;
T-A3-69 (no SEND only, lock evidence) and T-A3-71 (A3.6's safe state, not its A3.4 claim) stay whole and skip with a
part. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_emu_a3  # noqa: F401  (registers the tests)


def run_like(tid):
    """A stand-in with the registered test's `whole`: one passing check and one named part, as on a TX-locked image."""
    def stub(ctx):
        ctx.check("an unkeyed check", True, "")
        ctx.part("the keyed half: " + t_emu_a3.M4)
    stub.whole = getattr(core.REGISTRY[tid], "whole", False)
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
    with mock.patch.dict(core.REGISTRY, {"T-X": stub}):
        return core.run_one("T-X", ctx)


class Whole(unittest.TestCase):
    def test_register_halves_pass_with_parts(self):
        for tid in ("T-A3-74", "T-A3-77"):
            r = run_like(tid)
            self.assertEqual(r["status"], "pass", (tid, r))
            self.assertTrue(r.get("parts"), (tid, r))

    def test_no_send_only_and_the_safe_state_stay_whole(self):
        for tid in ("T-A3-69", "T-A3-71"):
            self.assertEqual(run_like(tid)["status"], "skip", tid)


class NoSendBias(unittest.TestCase):
    """no_send reads bias channels 2, 7, 8 at hw.observe pa_dac.ch index channel - 1 (format v1.3)."""

    def bias_check(self, ch):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe"]})
        obs = {"pins": {}, "tr_lines": dict(t_emu_a3.RX_TR), "pa_dac": {"ch": ch}}
        with mock.patch.object(ctx, "fixture", lambda op, **a: obs), mock.patch.object(t_emu_a3, "read", lambda h, r: 0), \
                mock.patch.object(t_emu_a3, "tx_path", lambda c, h: True):
            t_emu_a3.no_send(ctx, None, "x", False)
        return next(c for c in ctx.checks if "bias" in c["name"])["ok"]

    def test_channel_3_is_not_a_bias_channel(self):
        self.assertTrue(self.bias_check([0, 0, 500, 0, 0, 0, 0, 0]))

    def test_channels_2_7_8(self):
        for idx in (1, 6, 7):
            ch = [0] * 8
            ch[idx] = 9
            self.assertFalse(self.bias_check(ch), idx)


class T_A3_71_Keyed(unittest.TestCase):
    """openg7250, 12 Dec: T-A3-71 through the emu-keys path: drive 255 at L 100 W SSB gives DAC channel 1 code 682
    (drive 170, tb's 150 W P-PWR-1), a lower LIMIT_FWD_POWER a lower code."""

    def test_the_map(self):
        self.assertEqual([(t_emu_a3.capped_drive(l), t_emu_a3.drive_code(t_emu_a3.capped_drive(l)))
                          for l in (100_000, 50_000, 200_000)], [(170, 682), (85, 341), (255, 1023)])

    def test_drive_codes_from_the_trace(self):
        ev = [dict(t_us=5, kind="pa_dac", channel=1, value=600), dict(t_us=20, kind="pa_dac", channel=1, value=682),
              dict(t_us=21, kind="pa_dac", channel=2, value=3), dict(t_us=30, kind="pa_dac", channel=1, value=0)]
        self.assertEqual(t_emu_a3.drive_codes(ev, 10), [682])

    def go(self, keys=True, got=None, trace="t.jsonl"):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "hw.trace"]})
        ctx.trace_file = trace
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(t_emu_a3, "Host", lambda net: h), mock.patch.object(t_emu_a3, "up", lambda *a, **k: []), \
                mock.patch.object(t_emu_a3, "no_send", lambda *a: ctx.check("no send", True, "")), \
                mock.patch.object(t_emu_a3, "tx_path", lambda c, h: keys), \
                mock.patch.object(t_emu_a3, "keyed_codes", lambda c, h: got):
            t_emu_a3.t_a3_e03(ctx)
        return ctx

    def test_codes_at_the_cap_and_lower_pass(self):
        ctx = self.go(got={100_000: (1, [682]), 50_000: (1, [341])})
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 6)
        self.assertEqual(ctx.parts, [])

    def test_a_code_above_the_cap_fails(self):
        ctx = self.go(got={100_000: (1, [700]), 50_000: (1, [341])})
        self.assertFalse(next(c for c in ctx.checks if "L 100 W" in c["name"] and "code" in c["name"])["ok"])

    def test_the_same_code_after_a_lower_limit_fails(self):
        ctx = self.go(got={100_000: (1, [341]), 50_000: (1, [341])})
        self.assertFalse(next(c for c in ctx.checks if "lower code" in c["name"])["ok"])

    def test_not_keyed_fails_and_judges_no_code(self):
        ctx = self.go(got={100_000: (0, []), 50_000: (0, [])})
        self.assertEqual([c["ok"] for c in ctx.checks if "keyed" in c["name"]], [False, False])
        self.assertFalse(any("lower code" in c["name"] for c in ctx.checks))

    def test_tx_locked_keeps_the_parts(self):
        ctx = self.go(keys=False)
        self.assertEqual(len(ctx.parts), 2)

    def test_no_trace_a_skip(self):
        with self.assertRaises(core.Skip):
            self.go(got={}, trace=None)


class T_A3_73_Coupler(unittest.TestCase):
    """openg7250, 12 Dec: the coupler reads while keyed: inside L no REDUCE; above L REDUCE, then UNKEY 200 to 210 ms
    after it while still over (spec 6c5f83f1)."""

    @staticmethod
    def trace(reduce_at=1_100_000, unkey_at=1_305_000):
        ev = [dict(t_us=1_000_000 + 10 * c, kind="pa_dac", channel=c, value=500) for c in (2, 7, 8)]
        ev.append(dict(t_us=1_000_100, kind="pa_dac", channel=1, value=682))
        if reduce_at:
            ev.append(dict(t_us=reduce_at, kind="pa_dac", channel=1, value=341))
        if unkey_at:
            ev += [dict(t_us=unkey_at, kind="pa_dac", channel=c, value=0) for c in (2, 7, 8)]
            ev.append(dict(t_us=unkey_at, kind="pa_dac", channel=1, value=0))
        return ev

    def test_reduce_and_unkey_times(self):
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(self.trace(), 1_000_000), (1_100_000, 1_305_000))
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(self.trace(reduce_at=None), 1_000_000), (None, None))
        self.assertEqual(t_emu_a3.reduce_and_unkey_us([], 0), (None, None))

    def go(self, keys=True, states=((1, 0), (0, 1)), trace=None, options=("clear", "raw", "follow_drive"), keylog=None):
        """keylog: key.log's read answer (the endpoint then offers key.log)."""
        self.diags = []
        fx = ["hw.observe", "sensor.set", "hw.trace"] + (["key.log"] if keylog is not None else [])
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fx,
                        "fixture_options": {"sensor.set": list(options)}})
        ctx.trace_file = "t.jsonl"
        h = mock.MagicMock()
        h.__enter__.return_value = h
        calls, it = [], iter(states)

        def fix(op, **a):
            calls.append((op, a))
            return keylog if op == "key.log" and a.get("action") == "read" else {}

        def keyed(ctx, h, fwd, secs, diag=False, hold=False):
            self.diags.append((fwd, diag, hold))
            k, r = next(it)
            return 1_000_000, k | r << 2
        with mock.patch.object(t_emu_a3, "Host", lambda net: h), mock.patch.object(t_emu_a3, "tx_path", lambda c, h: keys), \
                mock.patch.object(t_emu_a3, "keyed_with_fwd", keyed), mock.patch.object(ctx, "fixture", fix), \
                mock.patch("testbench.trace.load", lambda f: self.trace() if trace is None else trace):
            t_emu_a3.t_a3_e05(ctx)
        return ctx, calls

    def test_inside_then_above_l_passes(self):
        ctx, calls = self.go()
        own = [c for c in ctx.checks if "between RF off and RF gone" not in c["name"]]  # gate (h5)'s check apart
        self.assertEqual([c["ok"] for c in own], [True] * 4, ctx.checks)
        self.assertEqual(calls[-1], ("sensor.set", {"name": "fwd_power_mw", "value": 0}))  # put back

    def test_the_hold_above_l_records_its_evidence(self):
        self.go()
        self.assertEqual(self.diags, [(t_emu_a3.FWD_INSIDE_MW, False, False), (t_emu_a3.FWD_OVER_MW, True, True)])

    def test_without_follow_drive_the_150_w_half_is_a_part(self):
        # openg7250, 15 Dec: a reading that follows the drive falls inside L after the REDUCE; no option, no 150 W case
        ctx, _ = self.go(states=((1, 0),), options=("clear", "raw"))
        self.assertEqual(self.diags, [(t_emu_a3.FWD_INSIDE_MW, False, False)])
        self.assertEqual([c["ok"] for c in ctx.checks if "between RF off and RF gone" not in c["name"]], [True])
        own = [x for x in ctx.parts if "between RF off and RF gone" not in x]  # gate (h5)'s PA10 part apart
        self.assertEqual(len(own), 1)
        self.assertIn("follow_drive false", own[0])

    def test_hold_sends_follow_drive_false_with_while_keyed(self):
        # emu/bench eaf2e287: {name, raw, while_keyed: true, follow_drive: false}; the 50 W case keeps the old rule
        calls = []
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
        o = mock.MagicMock()
        with mock.patch("testbench.t_m3_atu.Owner", lambda c, h: o), \
                mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a)) or {}), \
                mock.patch.object(t_emu_a3, "read", lambda h, r: 1):
            t_emu_a3.keyed_with_fwd(ctx, None, t_emu_a3.FWD_OVER_MW, 0.1, hold=True)
            t_emu_a3.keyed_with_fwd(ctx, None, t_emu_a3.FWD_INSIDE_MW, 0.1)
        sets = [a for op, a in calls if op == "sensor.set" and a.get("while_keyed")]
        self.assertEqual(sets, [dict(name="fwd_power_mw", value=t_emu_a3.FWD_OVER_MW, while_keyed=True, follow_drive=False),
                                dict(name="fwd_power_mw", value=t_emu_a3.FWD_INSIDE_MW, while_keyed=True)])

    def test_holds_while_keyed(self):
        def c(kind, opts):
            return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixture_options": {"sensor.set": opts}})
        self.assertTrue(t_emu_a3.holds_while_keyed(c("emulator", ["clear", "raw", "follow_drive"])))
        self.assertFalse(t_emu_a3.holds_while_keyed(c("emulator", ["clear", "raw"])))
        self.assertTrue(t_emu_a3.holds_while_keyed(c("model", [])))

    def test_guard_time_build_takes_t_rf_off_off_the_bias(self):
        # fw-m3 (13 Dec, ek23): the UNKEY 200 ms after the REDUCE, the bias at 0 at 232.1 ms (t_rf_off 30 ms later)
        ev = self.trace(unkey_at=1_100_000 + 232_100)
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(ev, 1_000_000, 30_000), (1_100_000, 1_302_100))
        self.assertEqual(t_emu_a3.reduce_and_unkey_us(ev, 1_000_000), (1_100_000, 1_332_100))

    @staticmethod
    def log(rf_after_ms=202.0, send_after_rf_ms=30.1):
        rf = 1_100_000 + int(rf_after_ms * 1000)
        return dict(key=[dict(t_us=1_000_200, on=1), dict(t_us=rf + int(send_after_rf_ms * 1000), on=0)], hp=[],
                    rf=[dict(t_us=1_000_150, on=1), dict(t_us=rf, on=0)], count_key=2, count_hp=0, count_rf=2,
                    dropped=0)

    def guard(self, send_at=None, **kw):
        """send_at: SEND's release (spec 8686ac46: PC7, PF6, PH11 back at RX in hw.trace); default key.log's key off."""
        from testbench import trace as T
        lg = kw.get("keylog")
        if send_at is None and lg and lg.get("key"):
            send_at = lg["key"][-1]["t_us"]
        ev = self.trace(unkey_at=1_100_000 + 232_100)
        ev += [dict(t_us=1_000_180, kind="gpio", pin=p, level=1 - T.TR_RX[p]) for p in T.SEND_LINES]
        if send_at is not None:
            ev += [dict(t_us=send_at, kind="gpio", pin=p, level=T.TR_RX[p]) for p in T.SEND_LINES]
        with mock.patch("testbench.t_reset_rf.guard_time_build", lambda c: True), \
                mock.patch("testbench.t_m3_rfpath.t_rf_off_us", lambda c: 30_000):
            return self.go(trace=ev, **kw)

    def test_rf_off_and_send_split_pass(self):
        """f4b990b6: UNKEY is RF off (key.log rf) 200 to 210 ms after the REDUCE; SEND t_rf_off to + 10 ms after it."""
        ctx, calls = self.guard(keylog=self.log())
        u = next(c for c in ctx.checks if "UNKEY" in c["name"])
        sd = next(c for c in ctx.checks if "SEND" in c["name"])
        self.assertTrue(u["ok"] and sd["ok"], ctx.checks)
        self.assertIn("RF off 200 to 210 ms", u["name"])
        self.assertEqual(sd["detail"], "30.1 ms")
        self.assertIn("key.log", ctx.data)
        self.assertEqual([a.get("action") for op, a in calls if op == "key.log"], ["start", "read", "stop"])

    def test_an_rf_off_too_late_fails(self):
        ctx, _ = self.guard(keylog=self.log(rf_after_ms=215))
        self.assertFalse(next(c for c in ctx.checks if "UNKEY" in c["name"])["ok"])

    def test_send_too_early_after_rf_off_fails(self):
        ctx, _ = self.guard(keylog=self.log(send_after_rf_ms=5))
        self.assertFalse(next(c for c in ctx.checks if "SEND" in c["name"])["ok"])

    def test_send_is_the_three_lines_not_the_key_off(self):
        """Spec 8686ac46: key.log's key off (chain A's T/R bit 7, a T/R relay or PA-enable line, HIS 85) at 30.1 ms is
        not SEND; SEND is the lines' return."""
        rf = 1_100_000 + 202_000
        ctx, _ = self.guard(keylog=self.log(), send_at=rf + 45_000)
        sd = next(c for c in ctx.checks if "SEND" in c["name"])
        self.assertFalse(sd["ok"])
        self.assertEqual(sd["detail"], "45.0 ms")
        self.assertIn("PC7, PF6, PH11 back at RX", sd["name"])

    def test_rf_off_by_the_reduce_drive_0_is_a_part(self):
        """emu 97d83f09: rf off is also the drive back to 0; one 40 ms after the REDUCE with the key still on is the
        REDUCE's, not the UNKEY's."""
        ctx, _ = self.guard(keylog=self.log(rf_after_ms=40, send_after_rf_ms=190))
        self.assertFalse([c for c in ctx.checks if "UNKEY" in c["name"]], ctx.checks)
        self.assertTrue(any("REDUCE's drive 0" in p for p in ctx.parts), ctx.parts)
        n = next(n for n in ctx.notes if "before the UNKEY" in n)
        self.assertIn("rf off at 1140000 us, 40.0 ms after the REDUCE started (1100000 us)", n)
        self.assertIn("key off at 1330000 us", n)
        self.assertIn("the drive went to 0 at 1332100 us", n)

    def test_without_the_rf_list_a_part_and_the_bias_information(self):
        lg = self.log()
        del lg["rf"], lg["count_rf"]
        ctx, _ = self.guard(keylog=lg)
        self.assertTrue(any("rf list" in p for p in ctx.parts), ctx.parts)
        info = next(c for c in ctx.checks if "bias" in c["name"])
        self.assertTrue(info["name"].startswith("information (not judged)"))
        self.assertEqual(info["detail"], "202.1 ms")

    def test_a_reduce_inside_l_fails(self):
        ctx, _ = self.go(states=((1, 1), (0, 1)))
        self.assertFalse(ctx.checks[0]["ok"])

    def test_tx_locked_a_skip(self):
        with self.assertRaises(core.Skip) as e:
            self.go(keys=False)
        self.assertIn("emu-keys", str(e.exception))


def emu_ctx(fixtures):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    ctx.trace_file = "t.jsonl"
    return ctx


def host_mock():
    h = mock.MagicMock()
    h.__enter__.return_value = h
    h.hp_kw = {}
    return h


class AreaTwoHelpers(unittest.TestCase):
    """The A3 re-audit's area 2 (12 Dec): the keyed halves of T-A3-69, -72, -74, -75, -77 on an image that keys."""

    def test_code_at(self):
        ev = [dict(t_us=10, kind="pa_dac", channel=1, value=682), dict(t_us=50, kind="pa_dac", channel=1, value=341),
              dict(t_us=60, kind="pa_dac", channel=2, value=9)]
        self.assertEqual([t_emu_a3.code_at(ev, t) for t in (5, 10, 49, 55, 99)], [None, 682, 682, 341, 341])

    def test_first_index_keeps_rf_log_order_at_one_t_us(self):
        ev = [dict(t_us=100, kind="rf", value=0), dict(t_us=100, kind="relay_word", value=3),
              dict(t_us=100, kind="key", value=0)]
        self.assertEqual((t_emu_a3.first_index(ev, "key", 0, 50), t_emu_a3.first_index(ev, "relay_word", None, 50)), (2, 1))

    def test_sends(self):
        ctx = emu_ctx(["hw.observe"])
        obs = {"pins": {p: {"level": v} for p, v in t_emu_a3.TX_TR.items()}, "pa_dac": {"ch": [0, 0, 0, 0, 0, 0, 5, 0]}}
        with mock.patch.object(ctx, "fixture", lambda op, **a: obs), mock.patch.object(t_emu_a3, "read", lambda h, r: 1):
            self.assertTrue(t_emu_a3.sends(ctx, None, "x"))
        obs["pa_dac"]["ch"] = [0] * 8
        with mock.patch.object(ctx, "fixture", lambda op, **a: obs), mock.patch.object(t_emu_a3, "read", lambda h, r: 1):
            self.assertFalse(t_emu_a3.sends(ctx, None, "x"))


class T_A3_69_ValidArm(unittest.TestCase):
    def test_two_no_send_halves_then_the_positive_control(self):
        ctx = emu_ctx(["hw.observe"])
        seen = []
        with mock.patch.object(t_emu_a3, "Host", lambda net: host_mock()), \
                mock.patch.object(t_emu_a3, "up", lambda *a, **k: []), \
                mock.patch.object(t_emu_a3, "need_token", lambda *a: 5), \
                mock.patch.object(t_emu_a3, "radio_wait", lambda *a, **k: None), \
                mock.patch.object(t_emu_a3, "key_log_on", lambda c: False), \
                mock.patch.object(t_emu_a3, "read", lambda h, r: 1), \
                mock.patch.object(t_emu_a3, "no_send", lambda c, h, label, log: seen.append(("no", label))), \
                mock.patch.object(t_emu_a3, "sends", lambda c, h, label: seen.append(("yes", label)) or True):
            t_emu_a3.valid_arm_halves(ctx)
        self.assertEqual([k for k, _ in seen], ["no", "no", "yes"])
        self.assertIn("before its confirmation", seen[0][1])
        self.assertIn("outside the ranges", seen[1][1])


class T_A3_72_Caps(unittest.TestCase):
    def go(self, codes):
        """codes: the drive code in force at each of the seven steps, in order."""
        ctx = emu_ctx(["hw.observe", "sensor.set", "hw.trace"])
        clock = iter(range(1000, 100000, 1000))
        trace = [dict(t_us=1000 * (i + 1), kind="pa_dac", channel=1, value=c) for i, c in enumerate(codes)]

        def fix(op, **a):
            return {"t_us": next(clock)} if op == "hw.observe" else {}
        with mock.patch.object(t_emu_a3, "Host", lambda net: host_mock()), mock.patch.object(t_emu_a3, "tx_path", lambda c, h: True), \
                mock.patch("testbench.t_m3_atu.Owner", lambda c, h: mock.MagicMock()), mock.patch.object(ctx, "fixture", fix), \
                mock.patch("testbench.trace.load", lambda f: trace), \
                mock.patch("testbench.t_m3_faults.wait_radio", lambda o, s: self.waits.append(round(s, 2))), \
                mock.patch.object(t_emu_a3, "read", lambda h, a: self.keyed), \
                mock.patch("testbench.t_m3_caps.swr_s2_in_force", lambda h: 3000), \
                mock.patch("testbench.t_m3_caps.swr_precondition", lambda *a, **k: self.swr):
            t_emu_a3.t_a3_e04(ctx)
        return ctx

    def setUp(self):
        self.waits, self.keyed = [], 1
        self.swr = ("active", "LIMIT_SWR 3000, SENSOR_VALID 0x3, TLM_SWR 1000", 0, 1)

    def test_swr_row_not_active_is_a_part(self):
        """fw-m4, 30 Dec; gate 574 F1: the SWR row not active for the bench's reason (here no S2 in force): the two
        SWR steps not judged, a part named 'precondition: SWR row not active', never a missed cap; the temperature steps
        still judged."""
        self.swr = ("part", "(1) no P-PWR-2 SWR row in force (LIMIT_SWR 0)", 0, 1)
        ctx = self.go([682, 682, 682, 682, 341, 341, 682])
        names = [c["name"] for c in ctx.checks]
        self.assertFalse(any(n.startswith("SWR 2.5 while keyed") or n.startswith("SWR back to 1") for n in names), names)
        self.assertTrue(any("precondition: SWR row not active" in p for p in ctx.parts), ctx.parts)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(all(c["ok"] for c in ctx.checks), [c for c in ctx.checks if not c["ok"]])

    def test_i_and_q_fed_for_the_keyed_spell(self):
        """fw-m3, 15 Dec (ek35): with no DUC samples commanding RF, the SWR injection's forward reading was 'RF while
        not keyed' (fault 10); the row now feeds non-zero I&Q from before the first key to after the last release."""
        events = []

        class L:
            def __init__(self, h, amp):
                events.append(("load", amp))

            def __enter__(self):
                events.append("feed on")
                return self

            def __exit__(self, *a):
                events.append("feed off")
        with mock.patch("testbench.t_m3_caps.iq_feed", lambda c, h, amp: L(h, amp)):
            self.go([682, 341, 341, 682, 341, 341, 682])
        self.assertEqual(events, [("load", t_emu_a3.FEED_AMP), "feed on", "feed off"])
        self.assertGreater(t_emu_a3.FEED_AMP, 0)

    def test_not_keyed_is_named(self):
        """fw-m3, 15 Dec (ek35): drive 0 at all steps; the keyed checks tell 'not keyed' from 'keyed at drive 0'."""
        self.keyed = 0
        ctx = self.go([0] * 7)
        bad = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertTrue(any("keyed at the first key" in b for b in bad), bad)

    def test_radio_time_waits(self):
        """fw-m3, 14 Dec (ek32): the re-key after the unkey's sequence, and each temperature step after its crossing of
        the filtered value (P-SEN-4, 5 s on the emulator), in radio time."""
        self.go([682, 341, 341, 682, 341, 341, 682])
        self.assertEqual(self.waits[0], t_emu_a3.REKEY_AFTER_S)
        self.assertEqual(len(self.waits), 4)
        self.assertTrue(9 < self.waits[1] < 14, self.waits)  # 25 -> 65 degC crosses 60 after about 10.4 s, + 1 s
        self.assertTrue(all(w > 3 for w in self.waits[2:]), self.waits)

    def test_swr_failing_open_fails(self):
        """Gate 574 F1: a failed power reading keyed with tb's set in force and no SENSOR_IMPLAUSIBLE: a failed check,
        not a part; the SWR steps not judged."""
        self.swr = ("fail", "(2) SENSOR_VALID 0x1", 0, 1)
        ctx = self.go([682, 682, 682, 682, 341, 341, 682])
        bad = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertEqual(len(bad), 1, bad)
        self.assertIn("the image fails open", bad[0])
        self.assertFalse(any("precondition" in p for p in ctx.parts), ctx.parts)

    def test_capped_held_uncapped_and_the_hysteresis(self):
        ctx = self.go([682, 341, 341, 682, 341, 341, 682])
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 10, ctx.checks)  # 9 and the SWR row's information
        self.assertEqual(sum(c["name"].startswith("information (not judged): the SWR row's preconditions")
                             for c in ctx.checks), 1)

    def test_a_cap_lifted_when_the_swr_falls_back_fails(self):
        ctx = self.go([682, 341, 682, 682, 341, 341, 682])
        self.assertEqual([c["ok"] for c in ctx.checks].count(False), 1)
        self.assertFalse(next(c for c in ctx.checks if "the cap held" in c["name"])["ok"])

    def test_no_cap_inside_the_hysteresis_fails(self):
        ctx = self.go([682, 341, 341, 682, 341, 682, 682])
        self.assertFalse(next(c for c in ctx.checks if "57 degC" in c["name"])["ok"])


class T_A3_75_Retune(unittest.TestCase):
    def go(self, retune_events, alex_events=(), rel=250):
        from testbench import t_m3_rfpath as R
        ctx = emu_ctx(["rf.log"])
        marks = iter([100, 1000])
        reads = iter([1, 6 << 16, 1])

        class P:
            o = mock.MagicMock()
            h = None

            def events(self):
                return list(retune_events) + list(alex_events)

            def stop(self):
                pass
        with mock.patch.object(t_emu_a3, "Host", lambda net: host_mock()), mock.patch.object(t_emu_a3, "tx_path", lambda c, h: True), \
                mock.patch.object(R, "Path", lambda *a, **k: P()), mock.patch.object(R, "mark", lambda c: next(marks)), \
                mock.patch.object(R, "alex", lambda p: None), mock.patch.object(t_emu_a3, "read", lambda h, r: next(reads)), \
                mock.patch.object(t_emu_a3, "send_release", lambda c, t: rel):
            t_emu_a3.t_a3_e07(ctx)
        return ctx

    NAME = "before any relay moves"

    def test_send_released_then_the_relays(self):
        """Spec 77b16ffd: SEND (PC7, PF6, PH11 back at RX, hw.trace) released at 250, then the key bit and the word."""
        ctx = self.go([dict(t_us=200, kind="rf", value=0), dict(t_us=260, kind="key", value=0),
                       dict(t_us=260, kind="relay_word", value=5)])
        self.assertEqual([c["ok"] for c in ctx.checks], [True] * 5, ctx.checks)

    def test_dedd9601_shape_fails(self):
        """The latch clears the key bit and writes the word at 200; the three lines back at 250."""
        ctx = self.go([dict(t_us=200, kind="rf", value=0), dict(t_us=200, kind="relay_word", value=5),
                       dict(t_us=200, kind="key", value=0)])
        self.assertFalse(next(c for c in ctx.checks if self.NAME in c["name"])["ok"])

    def test_the_same_write_fails_and_no_trace_is_a_part(self):
        ctx = self.go([dict(t_us=250, kind="key", value=0), dict(t_us=250, kind="relay_word", value=5)])
        self.assertFalse(next(c for c in ctx.checks if self.NAME in c["name"])["ok"])
        ctx = self.go([dict(t_us=260, kind="relay_word", value=5)], rel=False)
        self.assertFalse([c for c in ctx.checks if self.NAME in c["name"]])
        self.assertTrue(any("PC7, PF6, PH11" in p for p in ctx.parts), ctx.parts)

    def test_a_relay_word_from_the_alex_change_fails(self):
        ctx = self.go([dict(t_us=260, kind="key", value=0), dict(t_us=270, kind="relay_word", value=5)],
                      [dict(t_us=1200, kind="relay_word", value=9)])
        self.assertFalse(next(c for c in ctx.checks if "Alex" in c["name"])["ok"])


class T_A3_77_Keyed(unittest.TestCase):
    def go(self, key0_at, class_back=2, reason=10):
        from testbench import t_m3_rfpath as R
        ctx = emu_ctx(["rf.log", "hw.observe"])
        clock = iter([500, 900])
        reads = iter([1, reason << 16])

        class P:
            o = mock.MagicMock()

            def events(self):
                return [dict(t_us=key0_at, kind="key", value=0)]

            def stop(self):
                pass
        P.o.write.return_value = [(t_emu_a3.TX_MODE_CLASS, class_back)]
        with mock.patch.object(t_emu_a3, "Host", lambda net: host_mock()), mock.patch.object(R, "Path", lambda *a, **k: P()), \
                mock.patch.object(ctx, "fixture", lambda op, **a: {"t_us": next(clock)}), \
                mock.patch.object(t_emu_a3, "read", lambda h, r: next(reads)), \
                mock.patch.object(t_emu_a3, "value", lambda ans, reg: dict(ans).get(reg)), \
                mock.patch.object(t_emu_a3, "send_release", lambda c, t: key0_at):
            t_emu_a3.class_change_keyed(ctx)
        return ctx

    def test_released_before_the_answer(self):
        """Spec 77b16ffd: SEND's release is PC7, PF6, PH11 back at RX (send_release, hw.trace)."""
        c = self.go(700)
        self.assertEqual([k["ok"] for k in c.checks], [True] * 4)
        self.assertIn("SEND released (PC7, PF6, PH11 back at RX)", c.checks[1]["name"])

    def test_released_after_the_answer_fails(self):
        self.assertFalse(self.go(950).checks[1]["ok"])
        self.assertFalse(self.go(None).checks[1]["ok"], "never released")


class T_A3_76_Order(unittest.TestCase):
    """band_change_order over rf.log (t_rf_off 30 ms, t_settle 20 ms, 2 ms tolerance)."""
    K = lambda t, v: dict(t_us=t, kind="key", value=v)
    R = lambda t: dict(t_us=t, kind="relay_word", value=t % 128)

    def judge(self, ev):
        return t_emu_a3.band_change_order(ev, 30_000, 20_000, 2_000)

    def test_a_clean_change(self):
        K, R = T_A3_76_Order.K, T_A3_76_Order.R
        ev = [K(0, 1), K(100_000, 0), R(131_000), K(152_000, 1), K(300_000, 0), R(330_000), R(331_000), K(352_000, 1)]
        self.assertEqual(self.judge(ev), ([], 2))

    def test_a_relay_move_while_keyed(self):
        K, R = T_A3_76_Order.K, T_A3_76_Order.R
        bad, _ = self.judge([K(0, 1), R(50_000), K(100_000, 0)])
        self.assertTrue(any("while SEND is asserted" in b for b in bad))

    def test_a_key_before_t_settle(self):
        """Spec 617728e1: t_rf_off lies between RF off and the release, so a move 10 ms after the release is in order;
        the SEND 5 ms after it is not."""
        K, R = T_A3_76_Order.K, T_A3_76_Order.R
        bad, _ = self.judge([K(0, 1), K(100_000, 0), R(110_000), K(115_000, 1)])
        self.assertEqual(len(bad), 1, bad)
        self.assertIn("(t_settle)", bad[0])

    F = lambda t, v: dict(t_us=t, kind="rf", value=v)
    S = lambda t, v: dict(t_us=t, kind="send", value=v)

    def test_rf_off_then_t_rf_off_then_the_release(self):
        K, R, F = T_A3_76_Order.K, T_A3_76_Order.R, T_A3_76_Order.F
        ev = [K(0, 1), F(10_000, 1), F(100_000, 0), K(131_000, 0), R(131_500), K(152_000, 1)]
        self.assertEqual(self.judge(ev), ([], 1))
        bad, _ = self.judge([K(0, 1), F(10_000, 1), F(100_000, 0), K(110_000, 0), R(111_000), K(140_000, 1)])
        self.assertEqual(len(bad), 1, bad)
        self.assertIn("SEND released 10.0 ms after RF off (t_rf_off)", bad[0])

    def test_the_same_write_as_the_release_fails(self):
        """Gate 297 N1: a relay at the release's t_us is not after it, whatever its place in rf.log's order."""
        K, F = T_A3_76_Order.K, T_A3_76_Order.F
        before = [K(0, 1), F(100_000, 0), dict(t_us=131_000, kind="relay_word", value=5), K(131_000, 0)]
        after = [K(0, 1), F(100_000, 0), K(131_000, 0), dict(t_us=131_000, kind="relay_word", value=5)]
        self.assertTrue(any("while SEND is asserted" in b for b in self.judge(before)[0]))
        self.assertTrue(any("in the same write as SEND's release" in b for b in self.judge(after)[0]))

    def test_the_send_kind_where_given(self):
        """The model: SEND is rf.log's send; key (the host's) is then not SEND."""
        K, R, S = T_A3_76_Order.K, T_A3_76_Order.R, T_A3_76_Order.S
        ev = [K(0, 1), S(5_000, 1), K(100_000, 0), S(131_000, 0), R(140_000), K(150_000, 1), S(161_000, 1)]
        self.assertEqual(self.judge(ev), ([], 1))
        bad, _ = self.judge([S(0, 1), K(90_000, 0), R(100_000), S(131_000, 0)])
        self.assertTrue(any("while SEND is asserted" in b for b in bad), bad)

    def test_an_unchanged_relay_value_is_no_move(self):
        K = T_A3_76_Order.K
        w = lambda t, v: dict(t_us=t, kind="relay_word", value=v)
        bad, n = self.judge([w(0, 5), K(10_000, 1), w(50_000, 5), K(100_000, 0), w(110_000, 6), K(140_000, 1)])
        self.assertEqual((bad, n), ([], 2), "the move at 0 and the one at 110 ms; 50 ms repeats 5")


class T_A3_76_Lines(unittest.TestCase):
    """Spec 77b16ffd (gate 297): on the emulator SEND is PC7, PF6, PH11 (hw.trace) until P-SYS-8; at the unkey the
    relays, the low-pass word and chain A's T/R bit 7 (a T/R relay or PA-enable line, HIS 85, rf.log key 0) ordered with
    them, in a later write than all three back at
    RX; the order at the key not judged. t_rf_off 30 ms, 2 ms tolerance."""
    K = lambda t, v: dict(t_us=t, kind="key", value=v)
    W = lambda t, v: dict(t_us=t, kind="relay_word", value=v)
    F = lambda t, v: dict(t_us=t, kind="rf", value=v)

    def judge(self, ev, lines):
        return t_emu_a3.band_change_order_lines(ev, lines, 30_000, 2_000)

    def test_dedd9601_shape_fails(self):
        """emu (dedd9601): the latch clears key 0 and writes the relay word; the three lines back 1.06 ms later."""
        K, W, F = T_A3_76_Lines.K, T_A3_76_Lines.W, T_A3_76_Lines.F
        ev = [K(0, 1), F(10_000, 1), F(100_000, 0), W(131_000, 5), K(131_000, 0)]
        bad, _ = self.judge(ev, [(0, 1), (132_060, 0)])
        self.assertTrue(any("relay move while SEND is asserted" in b for b in bad), bad)
        self.assertTrue(any("key 0) before SEND (PC7, PF6, PH11) is back at RX" in b for b in bad), bad)

    def test_the_lines_back_then_the_relays_passes(self):
        K, W, F = T_A3_76_Lines.K, T_A3_76_Lines.W, T_A3_76_Lines.F
        ev = [K(0, 1), W(0, 3), F(10_000, 1), F(100_000, 0), K(132_000, 0), W(132_000, 5), K(200_000, 1), W(200_000, 6)]
        self.assertEqual(self.judge(ev, [(0, 1), (131_000, 0), (199_980, 1)]), ([], 1),
                         "the key's own latch (key 1 with the word) is the order at the key: not judged")

    def test_t_rf_off_to_the_lines_and_the_same_write(self):
        K, W, F = T_A3_76_Lines.K, T_A3_76_Lines.W, T_A3_76_Lines.F
        bad, _ = self.judge([K(0, 1), F(100_000, 0), K(140_000, 0), W(140_000, 5)], [(0, 1), (110_000, 0)])
        self.assertTrue(any("10.0 ms after RF off (t_rf_off)" in b for b in bad), bad)
        bad, _ = self.judge([K(0, 1), F(100_000, 0), K(131_000, 0), W(131_000, 5)], [(0, 1), (131_000, 0)])
        self.assertEqual(len(bad), 2, bad)
        self.assertTrue(all("same write" in b for b in bad), bad)

    def test_send_line_changes_three_lines_not_pf4(self):
        from testbench.trace import send_line_changes
        g = lambda t, pin, lv: dict(t_us=t, kind="gpio", pin=pin, level=lv)
        ev = [g(10, "PF4", 0), g(20, "PF6", 1), g(21, "PC7", 1), g(22, "PH11", 1), g(100, "PF6", 0), g(101, "PC7", 0),
              g(102, "PH11", 0), g(150, "PF4", 1)]
        self.assertEqual(send_line_changes(ev), [(20, 1), (102, 0)], "PF4 is not named as a SEND candidate (spec 8686ac46; HIS 85)")

    def test_a_partial_key_shows_its_release(self):
        """Gate 300 N1: asserted when any of the three leaves RX, released when all three are back."""
        from testbench.trace import send_line_changes
        g = lambda t, pin, lv: dict(t_us=t, kind="gpio", pin=pin, level=lv)
        ev = [g(20, "PC7", 1), g(30, "PF6", 1), g(40, "PC7", 0), g(50, "PF6", 0), g(60, "PH11", 1), g(70, "PH11", 0)]
        self.assertEqual(send_line_changes(ev), [(20, 1), (50, 0), (60, 1), (70, 0)])
        self.assertEqual(send_line_changes(ev, 55), [(60, 1), (70, 0)])


class T_A3_70_Relays(unittest.TestCase):
    def test_relay_moves_both_kinds(self):
        ev = [dict(t_us=5, kind="relay", value=3), dict(t_us=9, kind="relay_word", value=7), dict(t_us=9, kind="key", value=1)]
        self.assertEqual(t_emu_a3.relay_moves(ev, 6), [9])


class FwdDiag(unittest.TestCase):
    """fw-m3 (13 Dec): T-A3-73's 150 W hold records the forward word the image read (status bytes 14-15,
    GET_SENSORS_RAW kind 0), TX_STATE bit 0 early and at the end, and LIMIT_FWD_POWER read back: notes, no checks."""

    def go(self, words=(3546, 3546, 0)):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "sensor.set"]})
        ctx.fixture = lambda op, **a: {"t_us": 1_000_000} if op == "hw.observe" else {}
        h = mock.MagicMock()
        pk = [(1025, bytes(14) + bytes([w >> 8, w & 0xFF]) + bytes(44), 0.0) for w in words]
        h.recv.side_effect = lambda *a, **k: [pk.pop(0)] if pk else []
        regs = {0x0203: 1, 0x0231: 100_000}

        class Owner:
            def __init__(self, c, hh):
                self.hp = {}

            def setup(self, mc):
                pass

            def write(self, pairs):
                return []

            def set(self, **k):
                pass

            def idle(self, s):
                pass

        with mock.patch("testbench.t_m3_atu.Owner", Owner), \
                mock.patch.object(t_emu_a3, "read", lambda hh, r: regs.get(r)), \
                mock.patch.object(t_emu_a3, "fwd_raw_mgmt", lambda c: 3546), \
                mock.patch("testbench.p2.Elapsed", Steps):
            t0, ts = t_emu_a3.keyed_with_fwd(ctx, h, t_emu_a3.FWD_OVER_MW, 0.5, diag=True)
        return ctx, t0, ts

    def test_the_reading_dropped_at_the_images_unkey_push(self):
        # fw-m3 (13 Dec, ek23): above L the image unkeys by itself; the 150 W reading kept after it was RF while not
        # keyed (fault 10): the bench sets 0 as soon as the TX_STATE push shows unkeyed, not at the hold's end
        import struct
        from testbench.p2 import PORT_REG, TX_STATE
        calls = []
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "sensor.set"]})
        ctx.fixture = lambda op, **a: calls.append((op, a.get("value"))) or ({"t_us": 1} if op == "hw.observe" else {})
        push = (PORT_REG, b"\x00\x00\x00\x07" + struct.pack(">HI", TX_STATE, 0x00000004), 0.0)
        seq = [[], [push], []]
        h = mock.MagicMock()

        def recv(*a, **k):
            g = seq.pop(0) if seq else []
            if k.get("until") is not None:
                k["until"](g)
            return g
        h.recv.side_effect = recv

        class Owner:
            def __init__(self, c, hh):
                self.hp = {}

            def setup(self, mc):
                pass

            def write(self, pairs):
                return []

            def set(self, **k):
                calls.append(("ptt", k.get("ptt")))

            def idle(self, s):
                pass

        with mock.patch("testbench.t_m3_atu.Owner", Owner), \
                mock.patch.object(t_emu_a3, "read", lambda hh, r: 0), \
                mock.patch.object(t_emu_a3, "fwd_raw_mgmt", lambda c: None), \
                mock.patch("testbench.p2.Elapsed", Steps):
            t_emu_a3.keyed_with_fwd(ctx, h, t_emu_a3.FWD_OVER_MW, 0.5, diag=True)
        sets = [v for op, v in calls if op == "sensor.set"]
        self.assertEqual(sets[:2], [t_emu_a3.FWD_OVER_MW, 0])  # the 0 at the push, before the hold's end
        self.assertEqual(sets.count(0), 2)  # and the put-back before the bench's own unkey, as before

    def test_the_note_carries_the_words_the_state_and_l(self):
        ctx, t0, ts = self.go()
        self.assertEqual((t0, ts), (1_000_000, 1))
        n = [x for x in ctx.notes if "status bytes 14-15" in x]
        self.assertEqual(len(n), 1, ctx.notes)
        self.assertIn("sensor.set raw 3546", n[0])
        self.assertIn("distinct [0, 3546]", n[0])
        self.assertIn("GET_SENSORS_RAW forward (kind 0) during the hold 3546", n[0])
        self.assertIn("LIMIT_FWD_POWER read back 100000", n[0])
        self.assertEqual(ctx.checks, [])

    def test_the_reading_comes_after_the_key_and_goes_before_the_unkey(self):
        # 1aa884f7-emu-keys: a reading set before the key was read at the key as RF while not keyed (fault 10)
        events = []
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "sensor.set"]})

        def fix(op, **a):
            if op == "sensor.set":
                events.append(("sensor.set", a.get("value")))
            return {"t_us": 5} if op == "hw.observe" else {}
        ctx.fixture = fix

        class Owner:
            def __init__(self, c, hh):
                self.hp = {}

            def setup(self, mc):
                pass

            def write(self, pairs):
                return []

            def set(self, **k):
                events.append(("ptt", k.get("ptt")))

            def idle(self, s):
                pass

        with mock.patch("testbench.t_m3_atu.Owner", Owner), mock.patch.object(t_emu_a3, "read", lambda hh, r: 1):
            t_emu_a3.keyed_with_fwd(ctx, mock.MagicMock(), t_emu_a3.FWD_INSIDE_MW, 0.3)
        self.assertEqual(events, [("ptt", True), ("sensor.set", t_emu_a3.FWD_INSIDE_MW), ("sensor.set", 0),
                                  ("ptt", False)])

    def test_status_fwd_raw_reads_bytes_14_15_of_status_packets_only(self):
        got = [(1025, bytes(14) + b"\x0d\xda" + bytes(4), 0), (1027, bytes(14) + b"\x01\x01", 0), (1025, b"\x00", 0)]
        self.assertEqual(t_emu_a3.status_fwd_raw(got), [3546])


class Steps:
    """Elapsed with three steps."""

    def __init__(self, s):
        self.n = 3

    def more(self):
        self.n -= 1
        return self.n >= 0

    def left(self):
        return 0.02


if __name__ == "__main__":
    unittest.main()
