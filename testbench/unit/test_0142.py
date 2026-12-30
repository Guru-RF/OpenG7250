"""The 0142 rows (T-B5-25, T-B10-55, -56, -57): the skip finder, the counter deltas, the path report and the skips
for images that cannot run them, against fakes. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_0142 as Z


def ctx(fixtures=(), kind="emulator"):
    return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})


class Helpers(unittest.TestCase):
    def test_skips(self):
        self.assertEqual(Z.skips([1, 2, 3, 4]), [])
        self.assertEqual(Z.skips([1, 2, 1709, 1710]), [(2, 1707)])
        self.assertEqual(Z.skips([0xFFFFFFFF, 0, 1]), [], "across the wrap")

    def test_period(self):
        self.assertAlmostEqual(Z.period_s(192) * 1e3, 1.2396, places=3)
        self.assertAlmostEqual(Z.period_s(48) * 1e3, 4.9583, places=3)

    def test_delta_and_flat(self):
        self.assertEqual(Z.delta({"a": 1}, {"a": 4}, "a"), 3)
        self.assertIsNone(Z.delta(None, {"a": 4}, "a"))
        self.assertIsNone(Z.delta({}, {"a": 4}, "a"))
        c = ctx()
        Z.flat(c, "x", {"rx_lost": 2, "rx_late": 0}, {"rx_lost": 2, "rx_late": 0}, "rx_lost", "rx_late")
        Z.flat(c, "y", {"gap_1029": 2}, {"gap_1029": 3}, "gap_1029")
        Z.flat(c, "z", None, {"gap_1029": 3}, "gap_1029")
        self.assertEqual([k["ok"] for k in c.checks], [True, False, False])
        self.assertIn("not read", c.checks[2]["detail"])

    def test_the_path_of_item_3(self):
        c = ctx()
        Z.unkeyed_info(c, {"duc_not_tx": 0}, {"duc_not_tx": 7990}, 8000, "[t]")
        Z.unkeyed_info(c, {"duc_not_tx": 0}, {"duc_not_tx": 120}, 8000, "[t]")
        paths = [k["detail"] for k in c.checks if "path" in k["name"]]
        self.assertIn("read and discarded", paths[0])
        self.assertIn("left unread", paths[1])


class Waiting(unittest.TestCase):
    """The keyed DDC0 rows wait for the combined emulator build: skipped, not failed."""

    def test_t_b10_55_skips_without_ddc0(self):
        with mock.patch.object(Z, "keyed_record", lambda c: (0, 0)):
            with self.assertRaises(core.Skip) as e:
                Z.t_b10_55(ctx())
        self.assertIn("emulator keying and DDC0 build", str(e.exception))

    def test_t_b10_55_needs_the_rate_above_the_field(self):
        with mock.patch.object(Z, "keyed_record", lambda c: (1, 192)):
            with self.assertRaises(core.Skip):
                Z.t_b10_55(ctx())

    def test_t_b10_55_the_48_case_only_where_the_field_is_48(self):
        cases = []
        c = ctx()
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 0)), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused: cases.append((r, paused))):
            Z.t_b10_55(c)
        self.assertEqual(cases, [(192, True)])
        self.assertTrue(any("48 ksps" in p for p in c.parts))
        cases.clear()
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 48)), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused: cases.append((r, paused))):
            Z.t_b10_55(ctx())
        self.assertEqual(cases, [(192, True), (48, False)])

    def test_an_emulator_that_cannot_key_waits(self):
        c = ctx()
        h = mock.MagicMock()
        with mock.patch("testbench.t_m3_atu.Owner.setup", side_effect=core.Blocked("pending:P-RF-1")):
            with self.assertRaises(core.Skip) as e:
                Z.owner(c, h, 192, arm=True)
        self.assertIn("emulator keying and DDC0 build", str(e.exception))
        self.assertIn("pending:P-RF-1", str(e.exception))


class FakeWatch:
    """DDC0 at `rate` in radio time: numbers advance every period; while keyed and paused none is sent; `lost`
    (start, end) drops the numbers in that time span; `every` sends one packet in `every` (an image that sends too
    few, the numbers still stepping by 1); a status packet every 10 ms."""

    def __init__(self, rate, paused, lost=None, every=1, stop_at=None, depth=4800):
        self.p, self.paused, self.lost, self.every, self.stop_at = Z.period_s(rate), paused, lost, every, stop_at
        self.depth_keyed, self.depth = depth, []  # the status packets' DUC depth while keyed (samples)
        self.t, self.next, self.seq, self.n, self.is_keyed = 0.0, 0.0, 100, 0, False
        self.ddc0, self.status, self.start, self.st_next = [], [], None, 0.0
        self.probes = []

    def run(self, seconds):
        if self.start is None:
            self.start = self.t
        end = self.t + seconds
        while self.next <= end:
            t = self.next
            if not (self.is_keyed and self.paused) and not (self.lost and self.lost[0] <= t < self.lost[1]) \
                    and not (self.stop_at is not None and t >= self.stop_at):
                if self.n % self.every == 0:
                    self.ddc0.append((t, self.seq))
                self.n += 1
            self.seq += 1
            self.next += self.p
        while self.st_next <= end:
            self.status.append((self.st_next, 0))
            if self.is_keyed:
                self.depth.append((self.st_next, self.depth_keyed))
            self.st_next += 0.01
        self.t = end

    def now(self):
        return self.t

    def reason(self):
        return Z.REASON_PAUSE if self.is_keyed and self.paused else 0

    def keyed(self, wait_s=1.0):
        return self.is_keyed


class KeyedCase(unittest.TestCase):
    """openg7250, 15 Dec (emu's proving run of T-B10-55): DDC0 loss judged over the whole session outside the pause,
    and at least rate / 238 packets per second less a tolerance; port 1027's 2 ms keyed."""

    def go(self, rate=192, paused=True, **kw):
        c = ctx()
        w = FakeWatch(rate, paused, **kw)
        n = iter(range(0, 10_000, 3))
        stats = lambda c_: {"rx_lost": 0, "rx_late": 0, "gap_1029": 0, "hp_rx": next(n)}
        ka = mock.MagicMock()
        ka.__enter__.return_value = ka
        feed = mock.MagicMock()
        feed.__enter__.return_value = feed
        h = mock.MagicMock()
        h.__enter__.return_value = h

        def key(o, h_, on):
            w.is_keyed = on
        thirds = []
        with mock.patch.object(Z, "Host", lambda net: h), mock.patch.object(Z, "owner", lambda *a, **k: mock.MagicMock()), \
                mock.patch.object(Z, "Watch", lambda c_, h_, **k: w), mock.patch.object(Z, "RadioKeepalive", lambda c_, h_: ka), \
                mock.patch.object(Z, "key", key), mock.patch.object(Z, "stats_now", stats), \
                mock.patch.object(Z, "third_after_2ms", lambda *a: thirds.append(a[-1])), \
                mock.patch("testbench.t_m3_caps.iq_feed", lambda *a, **k: feed), \
                mock.patch("testbench.t_m3_caps.wait_keyed", lambda *a: True):
            Z.keyed_case(c, rate, paused)
        self.thirds, self.c, self.w = thirds, c, w
        return {k["name"].split(" [")[0]: k["ok"] for k in c.checks if not k["name"].startswith("information")}

    def test_the_pause_passes(self):
        r = self.go()
        self.assertTrue(all(r.values()), r)
        # 0149 (a1; spec 3a50cb83): at 192 judged by the marks, the pause's skip left out
        self.assertIn("before the key and after the resume, DDC0 at 192 ksps judged by the marks of T-B6-09: every sequence skip with byte 30 bit 0 in a status packet near it (B11.7)", r)
        self.assertIn("the pause's skip not counted: rx_lost risen by no more than the marked skips' packets plus one each", r)
        self.assertIn("byte 30 bit 0 clear during the pause", r)
        self.assertNotIn("status byte 30 bit 0 clear throughout", r)
        self.assertEqual(self.thirds, ["[DDC0 192 ksps]"])

    def test_numbers_lost_before_the_key_fail(self):
        r = self.go(lost=(0.2, 0.25))  # a skip with no byte 30 bit 0 (the fake marks none)
        self.assertFalse(r["before the key and after the resume, DDC0 at 192 ksps judged by the marks of T-B6-09: every sequence skip with byte 30 bit 0 in a status packet near it (B11.7)"], r)

    def test_the_share_is_information_beside_the_armed_duc_stream(self):
        # spec 654ad96f: the marks alone; T-B6-09's 18 % share is for DDC0 with no DUC stream, so the share lost
        # (here one packet in three arriving, the numbers stepping by 1) is recorded, not judged
        r = self.go(every=3)
        self.assertFalse([k for k in r if k.startswith("before the key and after the resume, DDC0 at 192 ksps judged by "
                                                       "the marks of T-B6-09: the loss within")], r)
        # the information line itself is not in this result map (go keeps the judged checks)

    def test_no_resume_fails(self):
        r = self.go(stop_at=0.55)
        self.assertFalse(r["DDC0 resumes after the unkey"], r)

    def test_the_first_get_stats_before_the_pre_key_run(self):
        """fw-m4, 25 Dec: the pre-key losses fall inside a window: s0 bracketed before any DDC0 packet of the run,
        s1 after the last; the counters judged over the skips between them."""
        self.go(lost=(0.2, 0.25))
        self.assertEqual(len(self.w.brackets), 2)
        self.assertEqual(self.w.brackets[0], (0, 0))
        self.assertEqual(self.w.brackets[-1][0], len(self.w.ddc0))
        d = next(k["detail"] for k in self.c.checks if "the skips counted" in k["name"])
        self.assertIn("between the two GET_STATS answers", d)
        self.assertRegex(d, r", [1-9][0-9]* packets skipped between", "the pre-key skip is inside")
        self.assertIn("; the brackets 0 and 0 packets wide", d, "gate 295 N1: a fake watch has no drain")

    def test_the_resume_detail_names_what_was_found(self):
        """emu's rerun of dedd9601 (25 Dec): the pass read "no packet after the unkey"; it names the first packet."""
        self.go()
        d = next(k["detail"] for k in self.c.checks if k["name"].startswith("DDC0 resumes after the unkey"))
        self.assertTrue(d.startswith("the first after it at "), d)
        self.go(stop_at=0.55)
        d = next(k["detail"] for k in self.c.checks if k["name"].startswith("DDC0 resumes after the unkey"))
        self.assertEqual(d, "no packet after the unkey")

    def test_48_runs_on_at_the_rate(self):
        r = self.go(rate=48, paused=False)
        self.assertTrue(all(r.values()), r)
        self.assertIn("DDC0 without loss over the session (no skip, at the rate)", r)

    def test_48_the_lead_judged_from_the_status_depth(self):
        key = "the host's I&Q at least 10 ms ahead while keyed: the DUC depth at or above 1920 samples in every status " \
              "packet (bytes 35-36)"
        self.assertTrue(self.go(rate=48, paused=False)[key])
        self.assertFalse(self.go(rate=48, paused=False, depth=1900)[key])

    def test_48_a_single_packet_fails(self):
        # emu's proving run: 'without a skip' passed on a single packet
        r = self.go(rate=48, paused=False, stop_at=0.001)
        self.assertFalse(r["DDC0 without loss over the session (no skip, at the rate)"], r)
        self.assertFalse(r["while keyed, DDC0 runs at the rate (not paused: rate 48 up to ddc0_keyed_max)"], r)

    def test_count_floor(self):
        self.assertEqual(Z.count_floor(0.5, 192), 282)  # 403 expected
        self.assertEqual(Z.count_floor(1.9, 48), 324)  # 383 expected
        self.assertEqual(Z.count_floor(0.01, 192), 1)


class ThirdAfter2ms(unittest.TestCase):
    """Port 1027's 2 ms: a pair back to back and a third 2 ms later, hp_rx +3, placed with net.inject."""

    def go(self, fixtures, hp, kind="emulator"):
        c = ctx(fixtures, kind)
        calls, it = [], iter(hp)
        ka = mock.MagicMock()
        h = mock.MagicMock()
        h.port = 50000
        with mock.patch.object(c, "fixture", lambda op, **a: calls.append((op, a)) or {}), \
                mock.patch.object(Z, "stats_now", lambda c_: {"hp_rx": next(it)}):
            Z.third_after_2ms(c, mock.MagicMock(hp={}), h, ka, "[t]")
        return c, calls, ka

    def test_injected_and_judged(self):
        c, calls, ka = self.go(["net.inject", "time.wait"], [10, 13])
        inj = next(a for op, a in calls if op == "net.inject")
        self.assertEqual(inj["at_us"], [0, Z.WIRE_US, Z.WIRE_US + 2000])
        self.assertEqual(inj["to_port"], 1027)
        self.assertEqual([k["ok"] for k in c.checks], [True])
        ka.quiet.assert_called_once()

    def test_one_lost_fails(self):
        c, _, _ = self.go(["net.inject", "time.wait"], [10, 12])
        self.assertEqual([k["ok"] for k in c.checks], [False])

    def test_an_emulator_without_inject_reports(self):
        c, calls, _ = self.go([], [])
        self.assertTrue(c.checks[0]["name"].startswith("information (not judged)"))
        self.assertEqual(calls, [])


class StreamEnd(unittest.TestCase):
    """T-B5-26 (0143): after the stream's end (25 ms after the last DUC packet) or a disarm, High Priority at 1 ms."""

    def go(self, disarm=False, hp=(10, 12), arm_state=0, next_us=None, offsets=(0, 121), fixtures=("net.inject", "time.wait")):
        c = ctx(fixtures)
        calls, it = [], iter(hp)
        feed = mock.MagicMock()
        feed.__enter__.return_value = feed
        feed.next_us = next_us
        cm = mock.MagicMock()
        cm.__enter__.return_value = cm
        h = mock.MagicMock()
        h.port = 50000
        h.write.return_value = [(0x0202, arm_state)]
        with mock.patch.object(c, "fixture", lambda op, **a: calls.append((op, a)) or {}), \
                mock.patch.object(Z, "stats_now", lambda c_: {"hp_rx": next(it)}), \
                mock.patch.object(Z, "RadioKeepalive", lambda *a, **k: cm), \
                mock.patch.object(Z, "radio_idle", lambda *a: None), \
                mock.patch.object(Z, "radio_us", lambda c_: 5_000_000), \
                mock.patch("testbench.t_m3_caps.iq_feed", lambda *a, **k: feed):
            Z.end_cycle(c, h, mock.MagicMock(hp={}), "burst", list(offsets), disarm, "[t]")
        self.h = h
        return c, [a for op, a in calls if op == "net.inject"]

    def test_stop_then_the_pair_30_ms_after_the_last_packet(self):
        c, inj = self.go()
        self.assertEqual(inj[0]["at_us"], [30_000, 30_121])
        self.assertEqual(inj[0]["to_port"], 1027)
        self.assertEqual([k["ok"] for k in c.checks], [True])

    def test_an_injected_feed_runs_ahead_of_the_clock(self):
        # the last placed DUC packet at 5.1 s (next 5.10125 s): the burst from 30 ms after it
        c, inj = self.go(next_us=5_101_250)
        self.assertEqual(inj[0]["at_us"][0], 100_000 + 30_000)

    def test_one_lost_fails(self):
        c, _ = self.go(hp=(10, 11))
        self.assertEqual([k["ok"] for k in c.checks], [False])
        self.assertIn("+1", c.checks[0]["detail"])

    def test_disarm_then_the_burst_1_ms_after(self):
        c, inj = self.go(disarm=True, hp=(0, 20), offsets=[k * 1000 for k in range(20)])
        self.assertEqual(inj[0]["at_us"][:2], [1_000, 2_000])
        self.assertEqual([k["ok"] for k in c.checks], [True, True])
        self.h.write.assert_called_with([(0x0201, 0)], 0.2)

    def test_hp_rx_is_read_after_the_disarm(self):
        # the model's run: Host.write's own keepalive was counted (hp_rx +3 for the pair) when read before the disarm
        order = []
        c = ctx(("net.inject", "time.wait"))
        feed = mock.MagicMock()
        feed.__enter__.return_value = feed
        feed.next_us = None
        cm = mock.MagicMock()
        cm.__enter__.return_value = cm
        h = mock.MagicMock()
        h.write.side_effect = lambda *a: order.append("write") or [(0x0202, 0)]
        hp = iter((0, 2))
        with mock.patch.object(c, "fixture", lambda op, **a: {}), \
                mock.patch.object(Z, "stats_now", lambda c_: order.append("stats") or {"hp_rx": next(hp)}), \
                mock.patch.object(Z, "RadioKeepalive", lambda *a, **k: cm), mock.patch.object(Z, "radio_idle", lambda *a: None), \
                mock.patch.object(Z, "radio_us", lambda c_: 0), mock.patch("testbench.t_m3_caps.iq_feed", lambda *a, **k: feed):
            Z.end_cycle(c, h, mock.MagicMock(hp={}), "pair", [0, 121], True, "[t]")
        self.assertEqual(order, ["write", "stats", "stats"])
        self.assertEqual([k["ok"] for k in c.checks], [True, True])

    def test_not_disarmed_fails_with_no_burst(self):
        c, inj = self.go(disarm=True, arm_state=1)
        self.assertEqual([k["ok"] for k in c.checks], [False])
        self.assertEqual(inj, [])

    def test_without_inject_on_the_model_host_paced(self):
        c = ctx((), kind="refmodel")
        h = mock.MagicMock()
        with mock.patch.object(Z, "radio_us", lambda c_: 0), mock.patch("time.sleep"), \
                mock.patch.object(core.Ctx, "net", mock.MagicMock()):
            how = Z.placed_burst(c, h, b"x", [0, 121], 0)
        self.assertEqual(how, "host-paced")
        self.assertEqual(h.s.sendto.call_count, 2)

    def test_hp_rx_read_after_the_keepalives_settle(self):
        # the model's baseline run (16 Dec): the last 10 ms keepalive was counted in the pair's hp_rx (+3)
        order = []
        c = ctx(("net.inject", "time.wait"))
        feed = mock.MagicMock()
        feed.__enter__.return_value = feed
        feed.next_us = None
        cm = mock.MagicMock()
        cm.__enter__.side_effect = lambda: order.append("keepalives on")
        cm.__exit__.side_effect = lambda *a: order.append("keepalives off")
        hp = iter((0, 2))
        with mock.patch.object(c, "fixture", lambda op, **a: {}), \
                mock.patch.object(Z, "stats_now", lambda c_: order.append("stats") or {"hp_rx": next(hp)}), \
                mock.patch.object(Z, "RadioKeepalive", lambda *a, **k: cm), \
                mock.patch.object(Z, "radio_idle", lambda c_, h_, s: order.append(("idle", s))), \
                mock.patch.object(Z, "radio_us", lambda c_: 0), mock.patch("testbench.t_m3_caps.iq_feed", lambda *a, **k: feed):
            Z.end_cycle(c, mock.MagicMock(), mock.MagicMock(hp={}), "pair", [0, 121], False, "[t]")
        i = order.index("keepalives off")
        self.assertEqual(order[i + 1:i + 3], [("idle", Z.KEEPALIVE_SETTLE_S), "stats"])

    def test_radio_us_is_hw_observe_time(self):
        # the model's run of 16 Dec: a fresh RadioClock counted from 0, so the burst came a whole uptime late
        c = ctx(("hw.observe",))
        with mock.patch.object(c, "fixture", lambda op, **a: {"t_us": 123_456_789}):
            self.assertEqual(Z.radio_us(c), 123_456_789)
        with mock.patch("time.monotonic", lambda: 5.0):
            self.assertEqual(Z.radio_us(ctx()), 5_000_000)

    def test_an_injected_feed_s_burst_lead_is_short(self):
        c = ctx(("net.inject", "time.wait", "hw.observe"))
        calls = []
        h = mock.MagicMock()
        h.port = 50000
        feed = mock.MagicMock(next_us=600_101_250)  # 100 ms of feed still placed ahead
        now = {"t_us": 600_000_000}
        with mock.patch.object(c, "fixture", lambda op, **a: calls.append((op, a)) or (now if op == "hw.observe" else {})):
            Z.placed_burst(c, h, b"x", [0, 121], Z.last_duc_us(c, feed) + Z.AFTER_END_US)
        inj = next(a for op, a in calls if op == "net.inject")
        self.assertEqual(inj["at_us"], [130_000, 130_121])

    def test_an_image_that_cannot_arm(self):
        c = ctx()
        h = mock.MagicMock()
        h.__enter__.return_value = h
        cycles = []

        def own(c_, h_, rate, arm, wait=""):
            if arm:
                raise core.Skip("waits")
            return mock.MagicMock()
        with mock.patch.object(Z, "Host", lambda net: h), mock.patch.object(Z, "owner", own), \
                mock.patch.object(Z, "end_cycle", lambda c_, h_, o, name, off, disarm, tag: cycles.append((len(off), disarm, tag))):
            Z.t_b5_26(c)
        self.assertEqual(cycles, [(2, False, "[stream stopped] [not armed]"), (20, False, "[stream stopped] [not armed]")])
        self.assertEqual(len(c.parts), 1)
        self.assertIn("the disarm case", c.parts[0])
        self.assertTrue(any("no stream ran" in n for n in c.notes))


class RateBeforeTheArm(unittest.TestCase):
    """0144 (spec 16a19412): T-B10-55 sets each rate while disarmed, before the arm, and changes none while armed."""

    def test_armed_owner_sets_the_rate_in_the_set_up(self):
        h = mock.MagicMock()
        seen = {}
        with mock.patch("testbench.t_m3_atu.Owner.setup", lambda self, *a, **k: seen.update(k)):
            Z.owner(ctx(), h, 48, arm=True)
        self.assertEqual(seen.get("rate"), 48)
        self.assertFalse([c for c in h.send.call_args_list if c.args and c.args[0] == Z.PORT_DDC],
                         "no DDC-specific packet after the arm")

    def test_unarmed_owner_sends_the_rate_once(self):
        h = mock.MagicMock()
        Z.owner(ctx(), h, 48, arm=False)
        ddc = [c.args[1] for c in h.send.call_args_list if c.args[0] == Z.PORT_DDC]
        self.assertEqual(len(ddc), 1)
        self.assertEqual(int.from_bytes(ddc[0][18:20], "big"), 48)

    def test_setup_sends_the_rate_before_the_arm(self):
        from testbench import t_m3_atu
        h = mock.MagicMock()
        h.recv.return_value = []
        order = []
        h.send.side_effect = lambda port, d: order.append(("send", port, int.from_bytes(d[18:20], "big")
                                                           if port == Z.PORT_DDC else None))
        h.write.side_effect = lambda pairs, *a, **k: order.append(("write", pairs[0][0])) or [(0x0202, 1)]
        c = ctx()
        with mock.patch("testbench.t_b10_more.route_or_block", lambda *a: None), \
                mock.patch.object(t_m3_atu, "need_record", lambda *a: {}), \
                mock.patch.object(t_m3_atu, "need_token", lambda *a: 5):
            o = t_m3_atu.Owner(c, h)
            o.idle = lambda s: None
            o.setup(1, arm=True, rate=96)
        ddc = [i for i, x in enumerate(order) if x[:2] == ("send", Z.PORT_DDC)]
        arm = [i for i, x in enumerate(order) if x == ("write", 0x0201)]
        self.assertEqual([order[i][2] for i in ddc], [96])
        self.assertLess(ddc[0], arm[0])


class HeldWatch:
    """DDC0 in radio time: `rate` in force, `held` (no packet sent, the numbers going on); a STREAM_STATUS push with
    reason 16 when the hold starts (push=False: none)."""

    def __init__(self, push=True):
        self.rate, self.held, self.push = 48, False, push
        self.t, self.next, self.seq = 0.0, 0.0, 10
        self.ddc0, self.status, self.pushes, self.data, self.start = [], [], [], [], None

    def hold(self, on):
        if on and not self.held and self.push:
            self.pushes.append((self.t, 16))
        self.held = on

    def run(self, seconds):
        if self.start is None:
            self.start = self.t
        end = self.t + seconds
        while self.next <= end:
            if not self.held:
                self.ddc0.append((self.next, self.seq))
            self.seq += 1
            self.next += Z.period_s(self.rate)
        k = int(self.t / 0.01)
        while k * 0.01 <= end:
            self.status.append((k * 0.01, 0))
            k += 1
        self.t = end

    def now(self):
        return self.t


class T_B6_29(unittest.TestCase):
    """0144: reason 16 while armed after a rate change or retune, no DDC0 packet; after the disarm the newest set-up,
    at least one number skipped, byte 30 bit 0 clear, rx_lost and rx_late flat."""

    def go(self, new_rate=192, apply_rate=None, leak=False, push=True, reasons=None, disarmed=0):
        c = ctx()
        w = HeldWatch(push)
        h = mock.MagicMock()
        h.__enter__.return_value = h
        ka = mock.MagicMock()
        ka.__enter__.return_value = ka
        rs = iter(reasons or [16, 16, 0])

        def write(pairs, *a):
            if pairs == [(0x0201, 0)]:
                w.held = False
                w.rate = apply_rate or new_rate
            return [(0x0202, disarmed)]
        h.write.side_effect = write

        def first(o, h_):
            w.hold(True)
            if leak:
                w.ddc0.append((w.t + 0.2, w.seq))

        with mock.patch.object(Z, "Host", lambda net: h), mock.patch.object(Z, "owner", lambda *a, **k: mock.MagicMock()), \
                mock.patch.object(Z, "Watch", lambda *a, **k: w), mock.patch.object(Z, "RadioKeepalive", lambda *a, **k: ka), \
                mock.patch.object(Z, "stats_now", lambda c_: {"rx_lost": 0, "rx_late": 0}), \
                mock.patch.object(Z, "ddc0_reason", lambda h_: 0):
            w.reason = lambda: next(rs)
            Z.held_case(c, "rate", first, lambda o, h_: None, new_rate, "x")
        return {k["name"].rsplit(" [", 1)[0]: k["ok"] for k in c.checks}

    def test_the_hold_and_the_resume_pass(self):
        r = self.go()
        self.assertTrue(all(r.values()), r)

    def test_resume_at_the_first_change_not_the_newest_fails(self):
        r = self.go(new_rate=192, apply_rate=96)
        self.assertFalse(r["it resumes at 192 ksps (x)"], r)

    def test_a_packet_while_held_fails(self):
        r = self.go(leak=True)
        self.assertFalse(r["no DDC0 packet while the set-up waits"], r)

    def test_no_push_fails(self):
        r = self.go(push=False)
        self.assertFalse(r["and it is pushed on change (B8.2)"], r)

    def test_reason_not_16_fails(self):
        r = self.go(reasons=[0, 16, 0])
        self.assertFalse(r["while armed after the change, STREAM_STATUS DDC0 reads reason 16, not running"], r)

    def test_not_disarmed_fails(self):
        r = self.go(disarmed=1)
        self.assertFalse(r["disarmed (TX_ARM_STATE [3:0] = 0)"], r)

    def test_count_ceiling(self):
        self.assertEqual(Z.count_ceiling(1.0, 96), 485)
        self.assertLess(Z.count_ceiling(0.9, 96), Z.count_floor(0.9, 192))


class T_B10_58(unittest.TestCase):
    """0148 (spec 06f58d88): keyed with the DUC FIFO under 5 ms, no DDC0 slot; after one packet period the reason 17
    pause, a planned pause (reason 17 not 15, byte 30 bit 0 clear, rx_lost and rx_late flat, a skip at its end); the
    resume run: the I&Q moved ahead, reason 17 clears, contiguous after it; above the field reason 15."""

    def watch(self, during=(), status_low=0, resume=200, post=(), depth_up=2400):
        w = mock.MagicMock()
        w.ddc0 = ([(0.1, 10), (0.2, 11)] + [(t, 12 + i) for i, t in enumerate(during)]
                  + [(3.0 + 0.01 * i, resume + i + (5 if i in post else 0)) for i in range(5)])
        w.status = [(0.1, 0)] + [(1.0 + k * 0.05, status_low) for k in range(10)]
        w.depth = [(2.05, depth_up)]
        return w

    def go(self, t_up=None, after=None, **kw):
        c = ctx()
        fills = kw.pop("fills", [576, 614, 557])
        reasons = kw.pop("reasons", [17, 17])
        s1 = kw.pop("s1", {"rx_lost": 0, "rx_late": 0, "gap_1029": 0})
        Z.judge_b10_58(c, self.watch(**kw), 0.5, 2.0, fills, reasons, {"rx_lost": 0, "rx_late": 0, "gap_1029": 0}, s1,
                       "[t]", t_up, after)
        return {k["name"].rsplit(" [", 1)[0]: k["ok"] for k in c.checks}

    PAUSE = "a planned pause: STREAM_STATUS DDC0 reads reason 17 (I&Q not far enough ahead), not 15, while the FIFO is under 5 ms"

    def test_the_reason_17_pause_passes(self):
        r = self.go()
        self.assertTrue(all(r.values()), r)
        self.assertIn("at the unkey the pause ends with a skip of at least one packet", r)

    def test_a_slot_with_the_fifo_low_fails(self):
        r = self.go(during=[1.2])
        self.assertFalse(r["no DDC0 slot ahead of port 1029: no DDC0 packet while the FIFO is under 5 ms"], r)

    def test_reason_15_or_running_fails(self):
        self.assertFalse(self.go(reasons=[17, 15])[self.PAUSE])
        self.assertFalse(self.go(reasons=[0, 0])[self.PAUSE])
        self.assertFalse(self.go(reasons=[None])[self.PAUSE], "none read")

    def test_a_loss_without_intent_fails(self):
        r = self.go(s1={"rx_lost": 40, "rx_late": 0, "gap_1029": 0}, status_low=1)
        self.assertFalse(r["rx_lost and rx_late unchanged (GET_STATS)"], r)
        self.assertFalse(r["status byte 30 bit 0 clear (no loss without intent)"], r)

    def test_no_skip_at_the_end_fails(self):
        r = self.go(resume=12)
        self.assertFalse(r["at the unkey the pause ends with a skip of at least one packet"], r)

    def test_an_underflow_fails(self):
        r = self.go(status_low=4)
        self.assertFalse(r["no DUC0 underflow while keyed (byte 30 bit 2 clear)"], r)

    def test_a_fifo_not_held_is_the_bench_s_precondition(self):
        """openg7250, 22 Dec: not a fail; low_run retries once, then a runner fault."""
        for fills in ([576, 1152], []):
            with self.assertRaises(Z.NotHeld) as e:
                self.go(fills=fills)
            self.assertIn("the DUC FIFO not held under 5 ms while keyed [t]", str(e.exception))

    def test_low_run_retries_once_then_a_runner_fault(self):
        calls = []

        def run(c, tag, **k):
            calls.append((tag, k))
            if len(calls) <= n[0]:
                raise Z.NotHeld(f"the DUC FIFO not held under 5 ms while keyed {tag}: 1 packets, 1152 to 1152 samples")
        for misses, fault in ((0, False), (1, False), (2, True)):
            calls.clear()
            n = [misses]
            c = ctx()
            with mock.patch.object(Z, "low_lead_run", run):
                if fault:
                    with self.assertRaises(core.RunnerFault) as e:
                        Z.low_run(c, "[x]", mode="resume")
                    self.assertIn("pacing: the DUC FIFO not held", str(e.exception))
                    self.assertIn("twice", str(e.exception))
                else:
                    Z.low_run(c, "[x]", mode="resume")
            self.assertEqual(len(calls), min(misses + 1, 2))
            self.assertTrue(all(k == {"mode": "resume"} for _, k in calls))
            if misses:
                self.assertEqual(calls[1][0], "[x] (again)")
                self.assertTrue(any(x.startswith("T-B10-58: run again") for x in c.notes), c.notes)

    def test_the_resume_run_passes(self):
        r = self.go(t_up=2.0, after=[17, 0, 0])
        self.assertTrue(all(r.values()), r)
        self.assertIn("at the move ahead the pause ends with a skip of at least one packet", r)
        self.assertIn("reason 17 clears to running once the DUC FIFO holds 5 ms again", r)

    def test_the_resume_run_fails_without_clearing_or_with_a_skip_after(self):
        r = self.go(t_up=2.0, after=[17, 17])
        self.assertFalse(r["reason 17 clears to running once the DUC FIFO holds 5 ms again"], r)
        r = self.go(t_up=2.0, after=[0], post=(3,))
        self.assertFalse(r["the packets after the resume contiguous (no skip within the resumed run)"], r)

    def test_the_move_short_of_10_ms_is_the_bench_s_precondition(self):
        """openg7250, 25 Dec: the depth checked before the judging; short of 1920 samples a NotHeld (retried, then a
        runner fault), before any check is written."""
        with self.assertRaises(Z.NotHeld) as e:
            self.go(t_up=2.0, after=[0], depth_up=1500)
        self.assertIn("the host's I&Q not moved to 10 ms ahead [t]: 1 packets, up to 1500 samples", str(e.exception))
        r = self.go(t_up=2.0, after=[0])
        self.assertTrue(r["the host's I&Q moved to at least 10 ms ahead: a DUC depth at or above 1920 samples after "
                          "the move (bytes 35-36)"], r)

    def test_above_the_field_reason_15(self):
        for reasons, ok in (([15, 15], True), ([15, 17], False), ([], False)):
            c = ctx()
            Z.judge_above(c, self.watch(), 0.5, 2.0, reasons, "[a]")
            self.assertEqual(c.checks[0]["ok"], ok, reasons)
        c = ctx()
        Z.judge_above(c, self.watch(during=[1.2]), 0.5, 2.0, [15], "[a]")
        self.assertFalse(c.checks[1]["ok"])

    def test_needs_the_field_at_48(self):
        with mock.patch.object(Z, "keyed_record", lambda c: (1, 0)):
            with self.assertRaises(core.Skip) as e:
                Z.t_b10_58(ctx())
        self.assertIn("ddc0_keyed_max 48", str(e.exception))

    def test_without_the_status_depth_the_low_run_is_a_part(self):
        c = ctx(("duc.fifo",))
        cases = []
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 48)), mock.patch.object(Z, "status_depth", lambda c_: 0), \
                mock.patch.object(Z, "low_run", lambda *a, **k: cases.append(k.get("mode", "low"))), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused, tag=None: cases.append((r, paused, tag))):
            Z.t_b10_58(c)
        self.assertEqual(cases, [(48, False, "[I&Q at least 10 ms ahead]")])
        self.assertTrue(any("status_fill bit 8" in p for p in c.parts))
        c = ctx()
        cases.clear()
        with mock.patch.object(Z, "keyed_record", lambda c_: (1, 48)), mock.patch.object(Z, "status_depth", lambda c_: 1), \
                mock.patch.object(Z, "low_run", lambda *a, **k: cases.append(k.get("mode", "low"))), \
                mock.patch.object(Z, "keyed_case", lambda c_, r, paused, tag=None: cases.append((r, paused, tag))):
            Z.t_b10_58(c)
        self.assertEqual(cases[:3], ["low", "resume", "above"])

    def test_fifo_ms(self):
        c = ctx(("duc.fifo",), kind="refmodel")
        with mock.patch.object(c, "fixture", lambda op, **a: {"fill": 960}):
            self.assertEqual(Z.fifo_ms(c), 5.0)
        self.assertIsNone(Z.fifo_ms(ctx()))


class WatchReason(unittest.TestCase):
    def test_the_read_keeps_the_stream(self):
        # the model's run of 19 Dec: Host.write kept only the register port, the DDC0 packets of its 50 ms were lost
        c = ctx()
        h = mock.MagicMock()
        h.running, h.hp_kw = True, {}
        from testbench.p2 import regs
        h.recv.side_effect = [[(Z.PORT_DDC0, (7).to_bytes(4, "big") + bytes(4), 0.0),
                               (Z.PORT_REG, regs([(Z.STREAM_STATUS, 0x0F)]), 0.0)]] + [[]] * 50
        with mock.patch("testbench.core.RadioClock.now", side_effect=[0.0, 0.0, 0.01, 0.06, 0.06] + [0.07] * 20):
            w = Z.Watch(c, h)
            r = w.reason()
        self.assertEqual(r, 15)
        self.assertEqual([s for _, s in w.ddc0], [7], "the DDC0 packet kept")
        h.keepalive.assert_called_once()


class WatchKeyed(unittest.TestCase):
    def test_reads_tx_state_through_the_watch(self):
        c = ctx()
        w = Z.Watch(c, mock.MagicMock())
        vals = iter([0, 0, 1])
        t = [0.0]
        w.now = lambda: t[0]
        w.read = lambda a: next(vals)
        w.run = lambda s: t.__setitem__(0, t[0] + s)
        self.assertTrue(w.keyed(0.5))

    def test_gives_up_after_the_wait(self):
        c = ctx()
        w = Z.Watch(c, mock.MagicMock())
        t = [0.0]
        w.now = lambda: t[0]
        w.read = lambda a: 0
        w.run = lambda s: t.__setitem__(0, t[0] + s)
        self.assertFalse(w.keyed(0.1))


class GapFeedShift(unittest.TestCase):
    def test_a_gap_shifts_the_host_paced_schedule(self):
        h = mock.MagicMock()
        f = Z.GapFeed(ctx(), h, 0.05)
        f.gap(38_000)
        f.gap(2_000)
        self.assertAlmostEqual(f.shift_s, 0.040)


class GapFeedPaced(unittest.TestCase):
    """The model's catch-up after ahead(): no two packets closer than TOPUP_SPACING_US (openg7250's go, 25 Dec)."""

    def test_ahead_is_paced_not_at_once(self):
        h = mock.MagicMock()
        clock = [0.0]
        sent = []
        f = Z.GapFeed(ctx(), h, 0.05)
        f.ahead(10_000)  # 8 packets due at once

        def send(port, b):
            sent.append(clock[0])
            if len(sent) >= 10:
                f.stop_ev.set()
        h.send.side_effect = send

        def sleep(s_):
            clock[0] += 0.0001
        with mock.patch.object(Z.time, "perf_counter", lambda: clock[0]), mock.patch.object(Z.time, "sleep", sleep):
            f.run()
        steps = [b - a for a, b in zip(sent, sent[1:])]
        self.assertTrue(all(d >= Z.TOPUP_SPACING_US / 1e6 - 1e-9 for d in steps), steps)

    def test_a_stall_without_a_move_catches_up_as_before(self):
        """Only ahead()'s catch-up is paced; a host stall's packets go as soon as due (the low run unchanged)."""
        h = mock.MagicMock()
        clock = [0.0]
        sent, sleeps = [], []
        f = Z.GapFeed(ctx(), h, 0.05)

        def send(port, b):
            sent.append(clock[0])
            if len(sent) >= 8:
                f.stop_ev.set()
        h.send.side_effect = send
        def sleep(s_):  # the first sleep a 10 ms stall: 8 packets then due at once
            sleeps.append(1)
            clock[0] += 0.010 if len(sleeps) == 1 else 0.0001
        with mock.patch.object(Z.time, "perf_counter", lambda: clock[0]), mock.patch.object(Z.time, "sleep", sleep):
            f.run()
        self.assertEqual(sent[0], 0.0)
        self.assertEqual(set(sent[1:]), {0.010}, "all at once, as before")


class EmuTopUpPaced(unittest.TestCase):
    """emu with net.inject: a top-up's packets placed TOPUP_SPACING_US apart, the feed started after the last."""

    def feed(self, fixtures=("duc.feed", "time.wait", "net.inject")):
        c = ctx(fixtures)
        calls = []

        def fixture(op, **a):
            calls.append((op, a))
            if op == "duc.feed" and a.get("stop"):
                return {"count": 400, "last_seq": 400, "t_us": 1_000_000}
            if op == "duc.feed":
                return {"t_us": 1_040_000, "period_us": 1250}
            if op == "net.inject":
                return {"t_us": [2_000_000 + x for x in a["at_us"]]}
            return {}
        c.fixture = fixture
        h = mock.MagicMock()
        h.port = 48800
        return c, Z.DucGapFeed(c, h, 0.05), calls

    def test_count_for_the_net_gain(self):
        self.assertEqual(Z.topup_count(1), 3, "1.25 ms plus the 1 ms lead at 0.75 ms a packet")
        self.assertEqual(Z.topup_count(8), 15)

    def test_placed_apart_then_waited_then_the_feed(self):
        c, f, calls = self.feed()
        with f:
            f.top_up(8)
        f.h.send.assert_not_called()
        ops = [op for op, a in calls]
        i = ops.index("net.inject")
        self.assertEqual(ops[i + 1], "time.wait")
        inj, wait = calls[i][1], calls[i + 1][1]
        m = Z.topup_count(8)
        self.assertEqual(inj["at_us"], [1000 + 500 * k for k in range(m)])
        from testbench.t_m3_caps import PORT_DUCIQ
        self.assertEqual(inj["to_port"], PORT_DUCIQ)
        seqs = [int(bytes.fromhex(x)[:4].hex(), 16) for x in inj["payloads"]]
        self.assertEqual(seqs, list(range(401, 401 + m)))
        self.assertEqual(wait["us"], inj["at_us"][-1] + 500, "past the last placed packet")
        starts = [a["seq_start"] for op, a in calls if op == "duc.feed" and "seq_start" in a]
        self.assertEqual(starts, [1, 401 + m])
        self.assertEqual((f.top_ups, f.sent), ([8], [m]))

    def test_without_net_inject_the_host_sends_them(self):
        c, f, calls = self.feed(("duc.feed", "time.wait"))
        with f:
            f.top_up(2)
        self.assertEqual(f.h.send.call_count, 2)
        self.assertNotIn("net.inject", [op for op, a in calls])

    def test_a_short_placement_is_an_error(self):
        c, f, calls = self.feed()
        inner = c.fixture
        c.fixture = lambda op, **a: {"t_us": [1]} if op == "net.inject" else inner(op, **a)
        with self.assertRaises(RuntimeError):
            with f:
                f.top_up(2)


class EmuFifo(unittest.TestCase):
    """emu's duc.fifo (emu/bench c950dd1e): start, read, log, stop; the model's duc.fifo {} apart by the kind. Kept
    behind EMU_DUC_FIFO_USED (off: no evidence on the emulator, openg7250 20 Dec)."""

    def setUp(self):
        p = mock.patch.object(Z, "EMU_DUC_FIFO_USED", True)
        p.start()
        self.addCleanup(p.stop)

    def test_off_by_default_no_call_on_the_emulator(self):
        with mock.patch.object(Z, "EMU_DUC_FIFO_USED", False):
            c = ctx(("duc.fifo",))
            calls = self.fake(c, {("duc.fifo", "read"): {"queued_us": 3125}})
            self.assertIsNone(Z.fifo_ms(c))
            Z.fifo_start(c)
            self.assertIsNone(Z.fifo_stop(c))
            self.assertEqual(calls, [])

    def fake(self, c, answers=None, refuse=()):
        calls = []

        def fixture(op, **a):
            calls.append((op, a))
            if (op, a.get("action")) in refuse:
                raise core.Skip("not started")
            return (answers or {}).get((op, a.get("action")), {})
        c.fixture = fixture
        return calls

    def test_read_takes_queued_us(self):
        c = ctx(("duc.fifo",))
        calls = self.fake(c, {("duc.fifo", "read"): {"queued_us": 3125, "queued_samples": 600}})
        self.assertAlmostEqual(Z.fifo_ms(c), 3.125)
        self.assertEqual(calls, [("duc.fifo", {"action": "read"})])

    def test_a_refused_read_is_none(self):
        c = ctx(("duc.fifo",))
        self.fake(c, refuse={("duc.fifo", "read")})
        self.assertIsNone(Z.fifo_ms(c))

    def test_the_model_form_has_no_action(self):
        c = ctx(("duc.fifo",), kind="refmodel")
        calls = self.fake(c, {("duc.fifo", None): {"fill": 576}})
        self.assertAlmostEqual(Z.fifo_ms(c), 3.0)
        self.assertEqual(calls, [("duc.fifo", {})])
        Z.fifo_start(c)
        self.assertIsNone(Z.fifo_stop(c))
        self.assertEqual(len(calls), 1, "no start or stop on the model")

    def test_start_stops_a_running_one_first(self):
        c = ctx(("duc.fifo",))
        calls = self.fake(c, refuse={("duc.fifo", "stop")})
        Z.fifo_start(c)
        self.assertEqual(calls, [("duc.fifo", {"action": "stop"}), ("duc.fifo", {"action": "start", "rate_ksps": 192})])

    def test_log_pages_on_next(self):
        c = ctx(("duc.fifo",))
        pages = {0: {"entries": [{"t_us": 1, "event": "start", "queued": 0}] * 2, "next": 2, "dropped": 0},
                 2: {"entries": [{"t_us": 5, "event": "underflow", "queued": 0}], "next": 3, "dropped": 0},
                 3: {"entries": [], "next": 3, "dropped": 0}}
        c.fixture = lambda op, **a: pages[a["from"]]
        entries, dropped = Z.fifo_log(c)
        self.assertEqual(len(entries), 3)
        self.assertEqual(dropped, 0)

    def test_log_info_counts_the_window(self):
        c = ctx(("duc.fifo",))
        c.fixture = lambda op, **a: {"entries": [{"t_us": 10, "event": "level", "queued": 900},
                                                 {"t_us": 20, "event": "underflow", "queued": 0},
                                                 {"t_us": 99, "event": "level", "queued": 50}], "next": 3} \
            if a["from"] == 0 else {"entries": [], "next": 3}
        Z.fifo_log_info(c, 5, 30, "[t]")
        d = c.checks[0]["detail"]
        self.assertIn("'level': 1", d)
        self.assertIn("'underflow': 1", d)
        self.assertIn("0 to 900 samples", d)


class EmuGap(unittest.TestCase):
    """emu: duc.feed has no gap; stopped, waited in radio time, started again on last_seq + 1."""

    def feed(self, clocked=False):
        """clocked: a radio clock that only time.wait moves (stop and start at its time), else fixed times."""
        c = ctx(("duc.fifo", "duc.feed", "time.wait"))
        calls = []
        t = [1_000_000]

        def fixture(op, **a):
            calls.append((op, a))
            if op == "time.wait":
                t[0] += a["us"]
            if op == "duc.feed" and a.get("stop"):
                return {"count": 400, "last_seq": 400, "t_us": t[0] if clocked else 1_000_000}
            if op == "duc.feed":
                return {"t_us": t[0] if clocked else 1_040_000, "period_us": 1250}
            return {}
        c.fixture = fixture
        h = mock.MagicMock()
        h.port = 48800
        return c, Z.DucGapFeed(c, h, 0.05), calls

    def test_pause_and_resume_keep_the_numbers(self):
        c, f, calls = self.feed()
        with f:
            f.pause()
            f.resume()
        starts = [a["seq_start"] for op, a in calls if op == "duc.feed" and "seq_start" in a]
        self.assertEqual(starts, [1, 401])
        self.assertEqual(f.gaps, [40_000])
        self.assertEqual(sum(1 for op, a in calls if a.get("stop")), 2, "stopped at the pause and at the end")

    def test_no_second_stop_while_paused(self):
        c, f, calls = self.feed()
        with f:
            f.pause()
        self.assertEqual(sum(1 for op, a in calls if a.get("stop")), 1)

    def test_drain_long_by_the_watch_then_time_wait(self):
        c, f, calls = self.feed(clocked=True)
        levels = iter([200.0, 63.5, 3.2])
        w = mock.MagicMock()
        with mock.patch.object(Z, "fifo_ms", lambda c_: next(levels)):
            with f:
                got = Z.drain_emu(c, w, f)
        self.assertEqual(got, 3.2)
        self.assertAlmostEqual(w.run.call_args_list[0].args[0], (200 - 3 - 60) / 1000)
        waits = [a["us"] for op, a in calls if op == "time.wait"]
        self.assertEqual(waits, [60_500])

    def test_drain_again_while_high_and_not_at_all_when_low(self):
        c, f, calls = self.feed(clocked=True)
        levels = iter([10.0, 6.0, 3.0])  # no level read inside the pause (gate: the read cost radio time)
        w = mock.MagicMock()
        with mock.patch.object(Z, "fifo_ms", lambda c_: next(levels)):
            with f:
                self.assertEqual(Z.drain_emu(c, w, f), 3.0)
        self.assertEqual([a["us"] for op, a in calls if op == "time.wait"], [7000, 3000])
        self.assertFalse(c.notes, "the FIFO never ran dry")
        for low in (3.5, 4.9):  # under 5 ms (SLOT_DEPTH): already held, no drain
            c, f, calls = self.feed()
            with mock.patch.object(Z, "fifo_ms", lambda c_: low):
                with f:
                    self.assertEqual(Z.drain_emu(c, mock.MagicMock(), f), low)
            self.assertFalse([1 for op, a in calls if op == "time.wait"])
            self.assertEqual(sum(1 for op, a in calls if a.get("stop")), 1, "only the stop at the end")

    def hold(self, windows):
        """hold_low over watched windows of depths (samples); the watch's clock moves 0.05 s a run."""
        c, f, calls = self.feed()
        w = mock.MagicMock()
        w.depth, t, it = [], [0.0], iter(windows)

        def run(s_):
            t[0] += s_
            w.depth += [(t[0] - 0.03 + i * 0.001, d) for i, d in enumerate(next(it))]
        w.run.side_effect = run
        w.now.side_effect = lambda: t[0]
        drains = []
        with mock.patch.object(Z, "drain_emu", lambda *a, **k: drains.append(1)):
            with f:
                steps = Z.hold_low(c, w, f, level=lambda: None)
        return steps, f, calls, drains

    def test_hold_low_tops_up_a_drain_that_overshot(self):
        steps, f, calls, drains = self.hold([[0, 240, 0, 240], [480, 720, 480, 600]])
        self.assertEqual(f.top_ups, [2], "mean 0.625 ms: 2 packets to 3 ms")
        self.assertEqual(f.h.send.call_count, 2)
        sent = [c.args[1][:4] for c in f.h.send.call_args_list]
        self.assertEqual([int.from_bytes(b, "big") for b in sent], [401, 402], "the numbers after last_seq")
        starts = [a["seq_start"] for op, a in calls if op == "duc.feed" and "seq_start" in a]
        self.assertEqual(starts, [1, 403], "the feed goes on after the host's packets")
        self.assertEqual(steps[-1], "held 480 to 720 samples")
        self.assertFalse(drains)

    def test_hold_low_a_single_zero_tops_up_and_high_drains(self):
        steps, f, calls, drains = self.hold([[480, 0, 720], [1000, 900, 900], [600, 600]])
        self.assertEqual(f.top_ups, [1], "a reading at 0 with the mean above 1.5 ms: one packet")
        self.assertEqual(drains, [1], "960 or more: drained again")
        self.assertEqual(steps[-1], "held 600 to 600 samples")

    def test_hold_low_stops_after_its_tries(self):
        steps, f, calls, drains = self.hold([[0]] * 4)
        self.assertEqual(steps[-1], "not settled")
        self.assertEqual(len(f.top_ups), 4)

    def test_emu_without_duc_feed_is_a_part(self):
        c = ctx(("duc.fifo",))
        with mock.patch.object(Z, "Host") as H:
            Z.low_lead_run(c, "[t]")
        H.assert_not_called()
        self.assertTrue(any("duc.feed" in p for p in c.parts))


class StatusDepth(unittest.TestCase):
    """The image's own DUC depth, status bytes 35-36 (B9.2, 0004; fw-m4 20 Dec), judges the leads of 0145."""

    def status(self, depth: int, b30: int = 0) -> bytes:
        d = bytearray(60)
        d[30] = b30
        d[35:37] = depth.to_bytes(2, "big")
        return bytes(d)

    def test_the_watch_keeps_the_depth(self):
        h = mock.MagicMock()
        h.recv.side_effect = [[(Z.PORT_DDC, self.status(1234), 0.0), (Z.PORT_DDC, bytes(31), 0.0)]] + [[]] * 50
        with mock.patch("testbench.core.RadioClock.now", side_effect=[0.0, 0.0, 0.01] + [1.0] * 20):
            w = Z.Watch(ctx(), h)
            w.run(0.5)
        self.assertEqual(w.depth, [(0.01, 1234)], "a 31-byte packet has no depth")
        self.assertEqual(len(w.status), 2)
        self.assertAlmostEqual(Z.last_depth_ms(w), 1234 / 192)

    def watch(self, ds):
        w = mock.MagicMock()
        w.depth = [(0.1 * i, d) for i, d in enumerate(ds)]
        return w

    def test_lead_at_least_10_ms(self):
        c = ctx()
        Z.lead_ok(c, self.watch([3000, 1920, 2500]), 0.0, 1.0, "[t]")
        Z.lead_ok(c, self.watch([3000, 1919, 2500]), 0.0, 1.0, "[t]")
        Z.lead_ok(c, self.watch([100, 3000]), 0.05, 1.0, "[t]")  # before t0: not judged
        self.assertEqual([k["ok"] for k in c.checks], [True, False, True])

    def test_lead_without_depth_is_information(self):
        c = ctx()
        Z.lead_ok(c, self.watch([]), 0.0, 1.0, "[t]")
        self.assertTrue(c.checks[0]["ok"])
        self.assertIn("information", c.checks[0]["name"])

    def test_the_record_bit(self):
        c = ctx()
        H = mock.MagicMock()
        H.return_value.__enter__.return_value = mock.MagicMock()
        for fill, want in ((1 << 8, True), ((1 << 7) | (1 << 9), False)):
            with mock.patch.object(Z, "Host", H), mock.patch.object(Z, "need_record", lambda c_, h: {0xB9: fill}):
                self.assertEqual(Z.status_depth(c), want)

    def test_drain_takes_the_level_given(self):
        c = ctx(("duc.feed", "time.wait"))
        calls = []
        c.fixture = lambda op, **a: calls.append((op, a)) or ({"last_seq": 9, "t_us": 1} if a.get("stop") else {"t_us": 2})
        h = mock.MagicMock()
        h.port = 48800
        f = Z.DucGapFeed(c, h, 0.05)
        levels = iter([25.0, 3.1])
        with f:
            got = Z.drain_emu(c, mock.MagicMock(), f, level=lambda: next(levels))
        self.assertEqual(got, 3.1)
        self.assertEqual([a["us"] for op, a in calls if op == "time.wait"], [22_000])
        self.assertFalse([1 for op, a in calls if op == "duc.fifo"], "no duc.fifo call")


class Marks0149(unittest.TestCase):
    """spec 3a50cb83 (0149 (a1)): T-B10-56's unkeyed half and T-B10-57 judge DDC0 at 192 by T-B6-09's marks with its
    share; T-B10-55's parts before the key and after the resume too, the pause's skip never matched by a rise."""

    def watch(self, skips=(), marks=(), t_end=3.0, period=238 / 192_000, start=0.0):
        w = mock.MagicMock()
        w.start, w.t_s0, w.end = start, 0.3, t_end
        w.ddc0, seq, t = [], 1, start
        gaps = dict(skips)
        while t < t_end:
            t = round(t + period, 6)
            for a in [a for a in gaps if t >= a]:
                seq += gaps.pop(a)
            w.ddc0.append((t, seq))
            seq += 1
        w.status = [(round(0.05 * k, 3), 0) for k in range(int(t_end / 0.05))] + [(m, 1) for m in marks]
        w.status.sort()
        return w

    def unkeyed(self, w, dl, dt, rate=192):
        c = ctx()
        Z.unkeyed_judged(c, w, {"rx_lost": 0, "rx_late": 0}, {"rx_lost": dl, "rx_late": dt}, "[t]", w.end, rate)
        return {k["name"].split(" [")[0]: k["ok"] for k in c.checks}

    def test_192_unkeyed_by_the_marks(self):
        r = self.unkeyed(self.watch(skips=((1.0, 5),), marks=(1.02,)), 5, 1)
        self.assertTrue(all(r.values()), r)
        self.assertTrue(all("judged by the marks of T-B6-09" in k for k in r), r)
        self.assertTrue(any("the loss within 18%" in k for k in r), "T-B6-09's share")
        r = self.unkeyed(self.watch(skips=((1.0, 5),)), 5, 1)
        self.assertFalse(r[next(k for k in r if "byte 30 bit 0" in k)], "a skip without the bit")
        r = self.unkeyed(self.watch(skips=((1.0, 5),), marks=(1.02,)), 4, 1)
        self.assertFalse(r[next(k for k in r if "skips counted" in k)], "rx_lost short of the skip")

    def test_96_unkeyed_stays_loss_free(self):
        r = self.unkeyed(self.watch(period=238 / 96_000), 0, 0, rate=96)
        self.assertEqual(set(r), {"DDC0 runs without loss (no skip, at the rate)", "rx_lost unchanged (GET_STATS)"})

    def pause(self, dl, dt, bit_in_pause=False, mark=True):
        # pre: 0 to 1.0 s with a 3-packet skip at 0.6 s; pause from the key at 1.0 to the resume at 3.0 (1612 packets);
        # post: 3.0 to 3.5 s; GET_STATS at 0.5 and 3.6 s
        w = self.watch(skips=((0.6, 3),), marks=(0.62,) if mark else (), t_end=1.0)
        last = w.ddc0[-1][1]
        w.ddc0 += [(round(3.0 + k * 238 / 192_000, 6), last + 1613 + k) for k in range(400)]
        w.status += [(round(1.0 + 0.001 * k, 3), 1 if bit_in_pause and k == 900 else 0) for k in range(2000)]
        w.status.sort()
        r = next(i for i, (t, _) in enumerate(w.ddc0) if t >= 3.0)
        c = ctx()
        Z.pause_marks(c, w, r, 0.5, 3.6, 1.0, w.ddc0[r][0], {"rx_lost": 0, "rx_late": 0},
                      {"rx_lost": dl, "rx_late": dt}, "[p]")
        return {k["name"].split(" [")[0]: (k["ok"], k["detail"]) for k in c.checks}

    def test_pause_marks_pass(self):
        r = self.pause(3, 1)
        self.assertTrue(all(ok for ok, _ in r.values()), r)

    def test_the_pause_counted_fails(self):
        r = self.pause(3 + 1612, 1)
        k = "the pause's skip not counted: rx_lost risen by no more than the marked skips' packets plus one each"
        self.assertFalse(r[k][0], r[k])
        self.assertIn("the pause skipped 1612", r[k][1])

    def test_bit_0_in_the_pause_fails(self):
        self.assertFalse(self.pause(3, 1, bit_in_pause=True)["byte 30 bit 0 clear during the pause"][0])

    def test_an_unmarked_skip_before_the_key_fails(self):
        r = self.pause(3, 1, mark=False)
        self.assertFalse(r[next(k for k in r if "byte 30 bit 0 in a status packet near it" in k)][0])


class Dl1Line(unittest.TestCase):
    """The emu-ddc0 diagnostic builds' 'TEST dl1:' line, information beside the loss (openg7250, 30 Dec)."""
    POS = "[42] TEST dl1: 3 2 1 4 0 9000 12 30 700 5 2 80 40 90 by_line_n=10/20/30/40 by_line_us=1/2/3/4"
    KV = ("TEST dl1: shed_budget=3 shed_cap=2 shed_both=1 late=4 ring_dropped=0 entries=9000 entry_us=12 svc_us=30 "
          "busy_peak_us=700 over_cap_ms=5 carry_ms=2 carry_peak_us=80 entry_max_us=40 svc_peak_us=90 "
          "by_line_n=10/20/30/40 by_line_us=1/2/3/4")

    def test_parse_both_forms(self):
        for line in (self.POS, self.KV):
            d = Z.parse_dl1(line)
            self.assertEqual((d["shed_budget"], d["late"], d["svc_peak_us"]), (3, 4, 90))
            self.assertEqual(d["by_line_n"], [10, 20, 30, 40])
        self.assertIsNone(Z.parse_dl1("TEST other: 1 2"))

    def test_sum_against_rx_lost(self):
        d = Z.dl1_detail([], [Z.parse_dl1(self.POS)], {"rx_lost": 0}, {"rx_lost": 12})
        self.assertIn("= 10 against rx_lost 12, difference (rx_lost less the sum) 2", d)
        self.assertIn("line 10 alone 20", d)
        self.assertIn("both 4", d)

    def test_differences_with_a_line_before(self):
        base = Z.parse_dl1("TEST dl1: 1 1 0 1 0 100 1 1 1 1 1 1 1 1 by_line_n=1/1/1/1 by_line_us=1/1/1/1")
        d = Z.dl1_detail([base], [base, Z.parse_dl1(self.POS)], {"rx_lost": 5}, {"rx_lost": 12})
        self.assertIn("= 7 against rx_lost 7, difference (rx_lost less the sum) 0 (over the run", d)

    def test_absent(self):
        self.assertIn("not given (no console.log)", Z.dl1_detail(None, None, {}, {}))
        self.assertIn("not given (no 'TEST dl1:' line", Z.dl1_detail([], [], {}, {}))
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(Z.dl1_lines(c))


class ShedCountedAtTheShed(unittest.TestCase):
    """openg7250, 30 Dec: fw-m4 counts a shed edge's block in rx_lost at the shed (push_lost on the shed path), no
    longer at the next served edge. T-B10-57's rule (unkeyed_judged, marked_loss with the GET_STATS brackets): rx_lost
    by exactly the packets skipped between the two answers, a skip at a bracket's edge on either side. Either count
    falls between the packet before the gap and the one after it, so the rule holds for both; shed-heavy runs, every
    answer moment inside its bracket, the count at the shed (new) and at the next served edge (old)."""

    def run_one(self, rng, count_at: float):
        from testbench import t_radio_bodies as RB
        n_pk = 400
        seq, ddc, t = 0, [], 0
        while len(ddc) < n_pk:
            if rng.random() < 0.35:  # shed-heavy: bursts of skipped packets
                seq += rng.choice((1, 1, 2, 3, 7))
            ddc.append((float(len(ddc)), seq))
            seq += 1
        # each skip's count moment between the packet before the gap (k-1) and the one after (k): count_at of the way
        counts = [(k - 1 + count_at, ((ddc[k][1] - ddc[k - 1][1]) & 0xFFFFFFFF) - 1) for k in range(1, n_pk)]
        counts = [(x, n) for x, n in counts if n]
        w0, w1 = rng.randint(1, 6), rng.randint(1, 6)
        b0, b1 = (0, w0), (n_pk - 20, n_pk - 20 + w1)
        x0 = rng.uniform(b0[0] - 1, b0[1]) if b0[0] else rng.uniform(-0.99, b0[1] - 0.01)  # the answer inside its bracket
        x1 = rng.uniform(b1[0] - 1, b1[1])
        lost = lambda x: sum(n for c, n in counts if c < x)
        s0, s1 = {"rx_lost": lost(x0), "rx_late": 0}, {"rx_lost": lost(x1), "rx_late": 0}
        status = [(t_, 1) for t_, _ in ddc]  # every skip marked: the counter rule alone here
        res = RB.marked_loss(ddc, status, s0, s1, None, None, [b0, b1])
        return next(r for r in res if r[0].startswith("the skips counted"))

    def test_both_forms(self):
        import random
        rng = random.Random(57)
        for form, at in (("at the shed (new)", 0.05), ("at the next served edge (old)", 0.95)):
            for _ in range(300):
                name, ok, d = self.run_one(rng, at)
                self.assertTrue(ok, f"{form}: {d}")

    def test_an_extra_count_still_fails(self):
        from testbench import t_radio_bodies as RB
        ddc = [(0.0, 0), (1.0, 1), (2.0, 5), (3.0, 6), (4.0, 7), (5.0, 8)]
        res = RB.marked_loss(ddc, [(t, 1) for t, _ in ddc], {"rx_lost": 0, "rx_late": 0},
                             {"rx_lost": 4, "rx_late": 0}, None, None, [(0, 1), (4, 5)])
        self.assertFalse(next(r for r in res if r[0].startswith("the skips counted"))[1], "3 skipped, 4 counted")


if __name__ == "__main__":
    unittest.main()
