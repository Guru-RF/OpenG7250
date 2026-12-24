"""T-B9-01, -02, -04, -06: the zero bytes of Table B9-1 against status_fill, net.log send times by sequence number,
registration. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_b9


def status(seq=0, **bytes_):
    b = bytearray(60)
    b[:4] = seq.to_bytes(4, "big")
    for k, v in bytes_.items():
        b[int(k[1:])] = v
    return bytes(b)


class ZeroBytes(unittest.TestCase):
    def test_a_clean_packet(self):
        # filled fields (forward power 14-15, reverse 22-23, supply 49-50, FIFO bits 30 [0], [2], depths 31-36)
        self.assertEqual(t_b9.zero_faults(status(b14=3, b15=4, b22=1, b30=0x05, b31=2, b49=7), 0x7E0), [])

    def test_reserved_and_unfilled_fields(self):
        self.assertTrue(t_b9.zero_faults(status(b9=1), 0))
        self.assertTrue(t_b9.zero_faults(status(b59=1), 0))
        self.assertTrue(t_b9.zero_faults(status(b4=0x08), 0))  # 4 [3]
        self.assertTrue(t_b9.zero_faults(status(b30=0x02), 0))  # 30 [1]: no microphone
        self.assertTrue(t_b9.zero_faults(status(b4=0x01), 0))  # PTT input not filled (status_fill bit 0 = 0)
        self.assertEqual(t_b9.zero_faults(status(b4=0x01), 0x01), [])  # filled
        self.assertTrue(t_b9.zero_faults(status(b6=1), 0))  # exciter power not filled
        self.assertEqual(t_b9.zero_faults(status(b6=1), 0x10), [])

    def test_adc_peak_bound(self):
        self.assertEqual(t_b9.zero_faults(status(b39=0x7F, b40=0xFF), 0), [])
        self.assertTrue(t_b9.zero_faults(status(b39=0x80, b40=0x00), 0))


class Gaps(unittest.TestCase):
    def test_51_ms_exactly_is_within_51(self):
        # count of fw 9b9011f: 'largest gap 51.00 ms' failed at most 51 ms; in whole us it is 51000
        ts = [12.950, 13.001, 13.051]
        self.assertEqual(t_b9.gaps_us(ts), [51_000, 50_000])
        self.assertTrue(max(t_b9.gaps_us(ts)) <= 50_000 + 1_000)


    def test_two_stamp_ticks_within_the_cap(self):
        # count of fw 866f0f1d: 'largest gap 51.002 ms'; 0139's unkeyed cap is 55 ms, the stamps' two ticks besides
        self.assertTrue(t_b9.judge_periodic([51_002] + [50_000] * 19, t_b9.UNKEYED, 2)[0])
        self.assertTrue(t_b9.judge_periodic([55_002], t_b9.UNKEYED, 2)[0])
        self.assertFalse(t_b9.judge_periodic([55_003], t_b9.UNKEYED, 2)[0])


class Tolerance0139(unittest.TestCase):
    """B9.4 with 0139 (spec f510a8d3): keyed any 100 consecutive gaps sum to 100 ms +- 1 %, every gap at most 2 ms;
    unkeyed any 20 sum to 1 s +- 2 %, every gap at most 55 ms; no lower bound."""

    def test_ek23_jitter_passes(self):
        # emu's ek23: a 1 ms schedule, about half the gaps just over 1 ms, the median 1.000 ms
        gaps = [1_013, 987] * 150
        cap_ok, _, mean_ok, d = t_b9.judge_periodic(gaps, t_b9.KEYED, 2)
        self.assertEqual((cap_ok, mean_ok), (True, True), d)

    def test_every_gap_1139_a_drift_fails_the_mean(self):
        # a schedule that drifts slow: every gap 1.139 ms (not emu's CWX window, whose median is jitter)
        cap_ok, _, mean_ok, d = t_b9.judge_periodic([1_139] * 200, t_b9.KEYED, 2)
        self.assertEqual((cap_ok, mean_ok), (True, False))
        self.assertIn("113.900", d)

    def test_ek23_cwx_jitter_mean_1001_passes(self):
        # emu's ek23 CWX window (openg7250, 14 Dec): 512 gaps, mean 1.0010 ms, median 1.139 ms (jitter): a window of
        # 100 gaps sums to t[i+100] - t[i], so send jitter cancels but at the window's two ends
        ts = [k * 1_001 + (138 if k % 2 else 0) for k in range(513)]
        gaps = [b - a for a, b in zip(ts, ts[1:])]
        self.assertEqual((sum(gaps) / len(gaps), sorted(gaps)[256]), (1_001, 1_139))
        cap_ok, _, mean_ok, d = t_b9.judge_periodic(gaps, t_b9.KEYED, 2)
        self.assertEqual((cap_ok, mean_ok), (True, True), d)

    def test_random_jitter_on_a_1001_us_schedule_passes(self):
        import random
        rnd = random.Random(23)
        ts = [k * 1_001 + rnd.randint(0, 280) for k in range(513)]
        cap_ok, _, mean_ok, d = t_b9.judge_periodic([b - a for a, b in zip(ts, ts[1:])], t_b9.KEYED, 2)
        self.assertEqual((cap_ok, mean_ok), (True, True), d)

    def test_a_gap_over_2_ms_fails_the_cap(self):
        self.assertFalse(t_b9.judge_periodic([1_000] * 100 + [2_003], t_b9.KEYED, 2)[0])

    def test_short_gaps_have_no_lower_bound(self):
        self.assertTrue(t_b9.judge_periodic([10] + [1_000] * 99 + [1_990], t_b9.KEYED, 2)[0])

    def test_fewer_gaps_than_a_window_leave_the_mean_unjudged(self):
        self.assertIsNone(t_b9.judge_periodic([50_000] * 19, t_b9.UNKEYED, 2)[2])

    def test_unkeyed_mean_2_percent(self):
        self.assertTrue(t_b9.judge_periodic([51_000] * 20, t_b9.UNKEYED, 2)[2])  # 1.020 s
        self.assertFalse(t_b9.judge_periodic([51_100] * 20, t_b9.UNKEYED, 2)[2])  # 1.022 s

    def test_the_unkeyed_window_holds_a_mean_window(self):
        self.assertGreaterEqual(t_b9.UNKEYED_S / 0.05, t_b9.UNKEYED[1] + 1)


class FirstAfterKey(unittest.TestCase):
    """0139 (3): the first status packet after the key within 2 ms of it; the gaps judged from that packet on."""

    def go(self, sends_us, key_us):
        from unittest import mock
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.log", "rf.log"]})
        entries = [{"t_us": u, "dir": "from_radio", "radio_port": t_b9.PORT_STATUS, "peer": "10.0.0.2:50001"}
                   for u in sends_us]
        mark = mock.MagicMock()
        mark.key_s.return_value = key_us / 1e6
        h = mock.MagicMock()
        h.port = 50_001
        rec = [s / 1e6 for s in sends_us[1:]]
        with mock.patch.object(t_b9, "status_times", lambda *a: rec), \
                mock.patch("testbench.t_a2.netlog_read", lambda c: entries):
            t_b9.keyed_gaps(ctx, "k", h, [], True, mark)
        return ctx

    def test_within_2_ms(self):
        ctx = self.go([999_000] + list(range(1_001_500, 1_102_501, 1_000)), 1_000_000)
        first = next(c for c in ctx.checks if "first status packet" in c["name"])
        self.assertTrue(first["ok"], first)
        self.assertTrue(first["detail"].startswith("1.500 ms"), first)
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)

    def test_late_first_packet_fails(self):
        ctx = self.go(list(range(1_003_000, 1_104_001, 1_000)), 1_000_000)
        self.assertFalse(next(c for c in ctx.checks if "first status packet" in c["name"])["ok"])

    def test_model_gaps_from_the_window_alone(self):
        # the model's run: early packets, then the TX_STATE read took those meanwhile (a 301 ms hole on the host's
        # list); the gaps are the window's, the first packet after the key from early and window together
        from unittest import mock
        from testbench.p2 import Host
        ctx = core.Ctx({"kind": "refmodel", "model": {}, "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        mark = mock.MagicMock()
        mark.key_s.return_value = 1.0
        early = [(t_b9.PORT_STATUS, b"", 1.0 + i / 1000) for i in range(1, 6)]
        got = [(t_b9.PORT_STATUS, b"", 1.3 + i / 1000) for i in range(0, 120)]
        with mock.patch.object(t_b9, "status_times", lambda c, l, hh, g, lg: [t for _, _, t in g]):
            t_b9.keyed_gaps(ctx, "k", mock.MagicMock(), got, False, mark, early)
        self.assertTrue(all(c["ok"] for c in ctx.checks), ctx.checks)
        cap = next(c for c in ctx.checks if "every gap" in c["name"])
        self.assertIn("119 gaps", cap["detail"])

    def test_no_key_time_is_a_part(self):
        from unittest import mock
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        h = mock.MagicMock()
        h.port = 50_001
        with mock.patch.object(t_b9, "status_times", lambda *a: [1.0, 1.001]), \
                mock.patch("testbench.t_a2.netlog_read", lambda c: []):
            t_b9.keyed_gaps(ctx, "k", h, [], True, None)
        self.assertTrue(any("0139 (3)" in p for p in ctx.parts))


class KeyMarkRfLog(unittest.TestCase):
    def test_the_key_event_not_the_rf_enable_after_it(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        ev = [{"t_us": 5, "kind": "rf", "value": 1}, {"t_us": 100, "kind": "key", "value": 1},
              {"t_us": 120, "kind": "tr", "value": 1}, {"t_us": 140, "kind": "rf", "value": 1}]
        ctx.fixture = lambda op, **a: {"events": ev} if a.get("action") == "read" else {}
        m = t_b9.KeyMark(ctx)
        self.assertEqual(m.key_us(), 100)  # 0139 (3) "of the key": the key event, not the RF enable at 140
        self.assertEqual(m.key_s(True), 100e-6)

    def test_model_receive_times_on_the_radio_clock(self):
        # the model's run: status times 4.30 to 4.93 s (Host.radio_clock), rf.log key 4 323 760 us: no host offset
        from unittest import mock
        from testbench.p2 import Host
        ctx = core.Ctx({"kind": "refmodel", "model": {}, "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        ctx.fixture = lambda op, **a: ({"events": [{"t_us": 4_323_760, "kind": "key", "value": 1}]}
                                       if a.get("action") == "read" else {})
        with mock.patch.object(Host, "radio_clock", lambda: 4.4):
            self.assertAlmostEqual(t_b9.KeyMark(ctx).key_s(False), 4.32376)

    def test_no_rf_log(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(t_b9.KeyMark(ctx).key_s(True))


class Tolerance0140(unittest.TestCase):
    """T-B9-05 by B9.4 with 0140 (spec 86825544): fast registers keyed any 100 gaps 1 s +- 2 %, every gap at most
    15 ms, the first within 15 ms of the key; the snapshot any 10 gaps 10 s +- 2 %, every gap at most 1.005 s; event
    and on-change pushes not counted; a gap over a counted loss not judged."""

    def test_rules(self):
        self.assertEqual((t_b9.FAST, t_b9.SNAPSHOT, t_b9.FIRST_FAST_US),
                         ((10_000, 100, 0.02, 15_000), (1_000_000, 10, 0.02, 1_005_000), 15_000))

    def test_fast_jitter_passes_and_a_drift_fails(self):
        ts = [k * 10_000 + (3_000 if k % 3 else 0) for k in range(130)]
        self.assertEqual(t_b9.judge_periodic([b - a for a, b in zip(ts, ts[1:])], t_b9.FAST, 2)[::2], (True, True))
        self.assertEqual(t_b9.judge_periodic([10_250] * 120, t_b9.FAST, 2)[::2], (True, False))  # 1.025 s per 100

    def test_fast_gap_over_15_ms_fails(self):
        self.assertFalse(t_b9.judge_periodic([10_000] * 100 + [15_003], t_b9.FAST, 2)[0])

    def test_snapshot_cap_and_mean(self):
        self.assertEqual(t_b9.judge_periodic([1_005_000, 995_000] * 6, t_b9.SNAPSHOT, 2)[::2], (True, True))
        self.assertFalse(t_b9.judge_periodic([1_000_000] * 10 + [1_005_100], t_b9.SNAPSHOT, 2)[0])
        self.assertIsNone(t_b9.judge_periodic([1_000_000] * 9, t_b9.SNAPSHOT, 2)[2])

    def test_an_excused_gap_is_judged_neither_for_the_cap_nor_in_a_mean_window(self):
        gaps = [10_000] * 50 + [40_000] + [10_000] * 110  # a window holding it: 1.03 s
        self.assertEqual(t_b9.judge_periodic(gaps, t_b9.FAST, 2)[::2], (False, False))
        cap_ok, cap_d, mean_ok, d = t_b9.judge_periodic(gaps, t_b9.FAST, 2, excused={50})
        self.assertEqual((cap_ok, mean_ok), (True, True), d)
        self.assertIn("1 spanning a counted loss", cap_d)
        self.assertIsNone(t_b9.judge_periodic([10_000] * 150, t_b9.FAST, 2, excused={60})[2])  # no clean window

    def test_tlm_sets_follow_the_record(self):
        self.assertEqual(t_b9.tlm_sets(0), ({0x0306}, {0x0306, 0x0307}))
        self.assertEqual(t_b9.tlm_sets(0x34), ({0x0304, 0x0305, 0x0306}, {0x0300, 0x0304, 0x0305, 0x0306, 0x0307}))

    def test_picked_leaves_event_and_on_change_pushes_out(self):
        fast, snap = t_b9.tlm_sets(0x20)
        times = [(0.00, {0x0304, 0x0306}), (0.004, {0x0203}), (0.005, {0x0306}), (0.01, {0x0304, 0x0306}),
                 (0.02, set(snap) | {0x0203}), (0.03, {0x0304, 0x0306})]
        ts, gaps, ex = t_b9.picked(times, fast, [0.025])
        self.assertEqual((ts, gaps, ex), ([0.0, 0.01, 0.02, 0.03], [10_000, 10_000, 10_000], {2}))
        self.assertEqual(t_b9.picked(times, snap, [])[0], [0.02])

    def test_first_fast_after_the_key(self):
        from testbench import core as c
        ctx = c.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        self.assertEqual(t_b9.first_after(ctx, "f", 1.0, [0.99, 1.0151, 1.03], 15_000, 2, "x"), 1.0151)
        self.assertFalse(ctx.checks[-1]["ok"])
        self.assertEqual(t_b9.first_after(ctx, "f", 1.0, [0.99, 1.015, 1.03], 15_000, 2, "x"), 1.015)
        self.assertTrue(ctx.checks[-1]["ok"])
        self.assertIsNone(t_b9.first_after(ctx, "f", None, [1.0], 15_000, 2, "x"))
        self.assertTrue(ctx.no_pass)

    def test_keymark_key_event_itself(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        ev = [{"t_us": 100, "kind": "key", "value": 1}, {"t_us": 20_100, "kind": "rf", "value": 1}]
        ctx.fixture = lambda op, **a: {"events": ev} if a.get("action") == "read" else {}
        m = t_b9.KeyMark(ctx)
        self.assertEqual((m.key_us(), m.key_s(True)), (100, 100e-6))


class SentUs(unittest.TestCase):
    def test_by_sequence_number_port_and_peer(self):
        e = lambda port, peer, seq, t: {"dir": "from_radio", "radio_port": port, "peer": f"10.0.0.2:{peer}",
                                       "t_us": t, "head": seq.to_bytes(4, "big").hex() + "00" * 12}
        ent = [e(1025, 5000, 1, 100), e(1025, 5000, 2, 150), e(7250, 5000, 2, 160), e(1025, 6000, 3, 170)]
        self.assertEqual(t_b9.sent_us(ent, 1025, 5000, [status(1), status(2), status(3)]), [100, 150, None])


class Registered(unittest.TestCase):
    def test_ids(self):
        from testbench.core import REGISTRY
        for tid in ("T-B9-01", "T-B9-02", "T-B9-04", "T-B9-05", "T-B9-06"):
            self.assertIn(tid, REGISTRY)
        self.assertTrue(REGISTRY["T-B9-01"].whole and REGISTRY["T-B9-04"].whole and REGISTRY["T-B9-05"].whole)


if __name__ == "__main__":
    unittest.main()
