"""T-A3-81 (spec ab24d9bf): the judges of A3.10 under a DUC stream on synthetic traces: the keyed timeout from the
last High Priority packet, the SWR UNKEY and REDUCE from the injected sample, the latest time judged. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_a3_81 as A
from testbench import trace as T


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})


def send_frame(t_us: int, byte: int) -> list[dict]:
    """A SEND frame latched at t_us as the emulator gives it (run a381f): one spi_byte, then the latch line
    0 and 1, all at t_us (trace.chain_a_frames: the rising edge)."""
    return [dict(t_us=t_us, kind="spi_byte", bus="SPI1", data=f"{byte:02x}"),
            dict(t_us=t_us, kind="gpio", pin=T.CHAIN_A_LATCH, level=0),
            dict(t_us=t_us, kind="gpio", pin=T.CHAIN_A_LATCH, level=1)]


def lines(t_tx: int, t_rx: int | None) -> list[dict]:
    """SEND as spec 8686ac46 takes it until P-SYS-8: PC7, PF6, PH11 leaving RX at t_tx and back at RX at t_rx."""
    out = [dict(t_us=t_tx, kind="gpio", pin=p, level=1 - T.TR_RX[p]) for p in T.SEND_LINES]
    if t_rx is not None:
        out += [dict(t_us=t_rx, kind="gpio", pin=p, level=T.TR_RX[p]) for p in T.SEND_LINES]
    return out


def hp(t_us: int, port: int = 50000) -> dict:
    return dict(t_us=t_us, dir="to_radio", radio_port=1027, peer=f"127.0.0.1:{port}")


def checks(c):
    return {k["name"].split(" (")[0]: (k["ok"], k["detail"]) for k in c.checks}


class Timeout(unittest.TestCase):
    """(a) under f4b990b6: RF off (key.log rf) KEYED_TIMEOUT to + 10 ms after the last packet, SEND (key off)
    t_rf_off to + 10 ms after RF off."""

    def go(self, rf_ms, send_ms=None, ts=0x00020000, arm=1, guard=30_000):
        trials = []
        for i, ms in enumerate(rf_ms):
            last = 1_000_000 * (i + 1)
            rf = last + int(ms * 1000)
            sd = (send_ms[i] if send_ms else 31.0)
            trials.append(dict(stop_us=last + 3_000, ts=ts, arm=arm, last_hp_us=last, has_rf=True, rf_off_us=rf))
            self.ev += lines(last - 100_000, None if sd is None else rf + int(sd * 1000))
        c = ctx()
        A.judge_timeout(c, self.ev, [], 50000, trials, 500, guard)
        return c

    def setUp(self):
        self.ev = []

    def test_inside_the_window_passes(self):
        c = self.go([500.5, 503.0, 509.9])
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertIn("RF off 500 to 510 ms", c.checks[0]["name"])
        self.assertIn("latest 509.90 ms", c.checks[0]["detail"])
        self.assertIn("SEND (PC7, PF6, PH11 back at RX) released 30 to 40 ms", c.checks[1]["name"])

    def test_the_latest_late_fails(self):
        c = self.go([501] * 99 + [512])
        self.assertFalse(c.checks[0]["ok"])
        self.assertIn("latest 512.00 ms", c.checks[0]["detail"])

    def test_early_fails(self):
        self.assertFalse(self.go([499.0, 501]).checks[0]["ok"])

    def test_send_judged_from_rf_off(self):
        """emu's split of a38194: RF off 500.36 to 502.92 ms, SEND 30.2 to 32.2 ms after it: a pass."""
        self.assertTrue(all(k["ok"] for k in self.go([500.36, 502.92], [30.2, 32.2]).checks))
        self.assertFalse(self.go([501], [29.0]).checks[1]["ok"], "SEND before t_rf_off")
        self.assertFalse(self.go([501], [40.5]).checks[1]["ok"], "SEND after t_rf_off + 10 ms")
        self.assertFalse(self.go([501], [None]).checks[1]["ok"], "no SEND after RF off")

    def test_threshold_build_send_a_part(self):
        c = self.go([505], guard=0)
        self.assertTrue(any("threshold-mode" in p for p in c.parts), c.parts)

    def test_no_rf_list_is_a_part_and_send_information(self):
        c = ctx()
        trials = [dict(stop_us=1_003_000, ts=0x20000, arm=1, last_hp_us=1_000_000, off_us=1_531_000, has_rf=False)]
        A.judge_timeout(c, lines(900_000, 1_531_000), [], 50000, trials, 500, 30_000)
        self.assertTrue(any("rf list" in p for p in c.parts), c.parts)
        self.assertTrue(c.checks[0]["name"].startswith("information (not judged)"))
        self.assertIn("latest 531.00 ms", c.checks[0]["detail"])

    def test_reason_and_arm(self):
        self.assertFalse(self.go([505], ts=0x00040000).checks[-1]["ok"])  # reason 4, not 2
        self.assertFalse(self.go([505], arm=0).checks[-1]["ok"])  # disarmed
        self.assertFalse(self.go([505], ts=0x00020001).checks[-1]["ok"])  # still keyed


class Unkey(unittest.TestCase):
    """(b) under f4b990b6: RF off within 10 ms of the injected sample, SEND t_rf_off to + 10 ms after it."""

    def go(self, rf_ms, ts=(A.LIMIT_SWR_ID << 24) | (A.REASON_LIMIT << 16), send_ms=31.0):
        trials, ev = [], []
        for i, ms in enumerate(rf_ms):
            inj = 1_000_000 * (i + 1)
            rf = None if ms is None else inj + int(ms * 1000)
            trials.append(dict(inj_us=inj, ts=ts, has_rf=True, rf_off_us=rf))
            ev += lines(inj - 100_000, None if rf is None else rf + int(send_ms * 1000))
        c = ctx()
        A.judge_unkey(c, ev, trials, 30_000)
        return c

    def test_within_10_ms_passes(self):
        c = self.go([2, 9.9, 4, -0.3])  # RF off may come a little before the injection's time (taken after the call)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)

    def test_one_late_fails(self):
        self.assertFalse(self.go([2] * 99 + [48]).checks[0]["ok"])  # a pass of 48 ms with no safety check

    def test_a_trial_never_off_fails(self):
        c = self.go([None])
        self.assertFalse(c.checks[0]["ok"])
        self.assertIn("none of 1", c.checks[0]["detail"])

    def test_send_as_in_a(self):
        self.assertFalse(self.go([2], send_ms=12).checks[1]["ok"])

    def test_no_rf_list_is_a_part(self):
        c = ctx()
        A.judge_unkey(c, lines(500, 3000), [dict(inj_us=1000, ts=0, has_rf=False)], 30_000)
        self.assertTrue(any("rf list" in p for p in c.parts))
        self.assertIn("latest 2.00 ms", c.checks[0]["detail"])

    def test_wrong_reason_or_limit(self):
        self.assertFalse(self.go([2], ts=A.REASON_LIMIT << 16 | 4 << 24).checks[-1]["ok"])


class Reduce(unittest.TestCase):
    def go(self, after_ms, cap=341, code=341, ts=0b101, ls=1 << A.LIMIT_SWR_ID):
        events, trials = [], []
        for i, ms in enumerate(after_ms):
            inj = 1_000_000 * (i + 1)
            events.append(dict(t_us=inj - 50_000, kind="pa_dac", channel=1, value=682))
            events.append(dict(t_us=inj + int(ms * 1000), kind="pa_dac", channel=1, value=code))
            trials.append(dict(inj_us=inj, ts=ts, ls=ls))
        c = ctx()
        A.judge_reduce(c, events, trials, cap)
        return c

    def test_capped_within_10_ms_passes(self):
        c = self.go([1, 6, 9])
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)

    def test_late_or_not_down_to_the_cap_fails(self):
        self.assertFalse(self.go([1, 14]).checks[0]["ok"])
        self.assertFalse(self.go([1], code=400).checks[0]["ok"])

    def test_states(self):
        self.assertFalse(self.go([1], ts=0b001).checks[1]["ok"])  # no REDUCE bit
        self.assertFalse(self.go([1], ls=0).checks[1]["ok"])  # LIMIT_STATUS bit 2 clear
        self.assertFalse(self.go([1], ts=0b100).checks[1]["ok"])  # unkeyed


class Helpers(unittest.TestCase):
    def test_last_hp_before_takes_only_this_port(self):
        nl = [hp(100), hp(200), hp(300, port=1), dict(t_us=250, dir="from_radio", radio_port=1027, peer="x:50000")]
        self.assertEqual(A.last_hp_before(nl, 50000, 299), 200)
        self.assertIsNone(A.last_hp_before(nl, 50000, 50))

    def test_send_released_at(self):
        """Spec 8686ac46: SEND released is PC7, PF6, PH11 back at RX; chain A's T/R bit 7 (a T/R relay or PA-enable
        line, HIS 85) does not count."""
        ev = lines(100, 300) + lines(500, None) + send_frame(200, 0x00)
        self.assertEqual(A.send_released_at(ev, 0), 300)
        self.assertIsNone(A.send_released_at(ev, 400))



class Waiting(unittest.TestCase):
    def test_an_image_that_does_not_key_skips(self):
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"},
                      "fixtures": ["hw.observe", "sensor.set", "hw.trace", "time.wait"]})
        h = mock.MagicMock()
        h.__enter__.return_value = h
        with mock.patch.object(A, "Host", lambda net: h), mock.patch("testbench.t_emu_a3.tx_path", lambda c_, h_: False):
            with self.assertRaises(core.Skip) as e:
                A.t_a3_81(c)
        self.assertIn("emu-keys", str(e.exception))


class Run381(unittest.TestCase):
    """Emu run a381 (2a89969e, 20 Dec): the keepalive paced by hw.observe stood still through time.wait, and the
    whole-run net.log passed its 100000-entry cap under the DUC feed."""

    def test_the_keepalive_calls_no_fixture(self):
        import time
        from unittest import mock
        h = mock.MagicMock()
        h.hp_kw = {"ptt": True}
        with A.WallKeepalive(h, every=0.005) as ka:
            time.sleep(0.06)
        self.assertGreaterEqual(ka.sent, 5)
        self.assertEqual(h.send.call_args.args[0], 1027)
        self.assertFalse([c for c in h.mock_calls if "fixture" in str(c)])

    def session(self, reads):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.o.hp = {}
        it = iter(reads)
        return s, mock.patch.object(A, "read", lambda h, a: next(it)), mock.patch.object(A, "wait_ms", lambda c, ms: None)

    def test_key_reads_again_once_and_keeps_the_fails(self):
        s, r, w = self.session([None, 0x1, None, None, 0, 0, 0x02040000, 1, 2])
        with r, w:
            self.assertTrue(s.key())
            self.assertFalse(s.key())
            self.assertFalse(s.key())
        self.assertEqual(s.key_fails, [dict(ts=None, safety=0, code=0), dict(ts=0x02040000, safety=1, code=2)])

    def test_net_log_per_trial_and_its_last_packet(self):
        from unittest import mock
        s, r, w = self.session([])
        calls = []
        c = s.ctx
        c.fixture = lambda op, **a: calls.append((op, a.get("action"))) or {"t_us": 7}
        s.key = lambda: True
        s.keepalives = lambda on: None
        s.h.port = 50000
        with mock.patch.object(A, "TRIALS", 3), w, mock.patch.object(A, "read", lambda h, a: 0x20000), \
                mock.patch.object(A, "trial_last_hp", lambda c_, port, stop: (5, 1200)):
            out = A.run_timeout(c, s, __import__("random").Random(1), 100)
        self.assertEqual(sum(1 for op, act in calls if op == "net.log" and act == "start"), 3)
        self.assertEqual([t["last_hp_us"] for t in out], [5, 5, 5])

    def test_judge_takes_the_trials_own_last_packet(self):
        events = lines(500_000, 1_000_000 + 505_000)
        c = ctx()
        A.judge_timeout(c, events, [], 50000, [dict(stop_us=1_003_000, ts=0x20000, arm=1, last_hp_us=1_000_000)],
                        500, 0)
        self.assertIn("1 of 1 measured; latest 505.00 ms", c.checks[0]["detail"])  # without the rf list: information
        c = ctx()
        A.judge_timeout(c, events, [], 50000, [dict(stop_us=1_003_000, ts=0x20000, arm=1, last_hp_us=None)], 500, 0)
        self.assertIn("none of 1", c.checks[0]["detail"], "a trial whose log has no packet is not measured")

    def test_key_info(self):
        s, r, w = self.session([])
        s.key_fails = [dict(ts=None, safety=None, code=None), dict(ts=0x2040000, safety=1, code=2)]
        c = s.ctx
        A.key_info(c, s, "[t]", [{}] * 100)
        self.assertIn("98 of 100", c.checks[0]["detail"])
        self.assertIn("('0x2040000', 1, 2)", c.checks[0]["detail"])
        self.assertIn("SAFETY_STATE, FAULT_CODE", c.checks[0]["detail"])
        self.assertEqual(s.key_fails, [])


class KeyLogTiming(unittest.TestCase):
    """emu's run on e69e873d (20 Dec): (a) keyed and timed out in every trial but its SEND timing measured none;
    (a) now takes both times from the trial's key.log where offered."""

    def test_last_packet_and_the_key_off_after_it(self):
        log = dict(hp=[dict(t_us=100), dict(t_us=200), dict(t_us=900)],  # 900: the read's keepalive after the stop
                   key=[dict(t_us=50, on=1), dict(t_us=705, on=0), dict(t_us=950, on=1)])
        self.assertEqual(A.keylog_timing(log, stop_us=300), (200, 705))
        self.assertEqual(A.keylog_timing(dict(hp=[], key=[]), 300), (None, None))
        self.assertEqual(A.keylog_timing(dict(hp=[dict(t_us=10)], key=[dict(t_us=5, on=0)]), 300), (10, None))

    def test_keylog_read_pages(self):
        c = ctx()
        pages = iter([dict(key=[{}], hp=[{}, {}], count_key=2, count_hp=3, dropped=0),
                      dict(key=[{}], hp=[{}], count_key=2, count_hp=3, dropped=0)])
        c.fixture = lambda op, **a: next(pages)
        r = A.keylog_read(c)
        self.assertEqual((len(r["key"]), len(r["hp"]), r["dropped"]), (2, 3, 0))

    def test_judge_takes_the_key_log_times(self):
        c = ctx()
        trials = [dict(stop_us=1_003_000, ts=0x20000, arm=1, last_hp_us=1_000_000, has_rf=True,
                       rf_off_us=1_000_000 + 504_000, off_us=1_000_000 + 535_000)]
        A.judge_timeout(c, [], [], 50000, trials, 500, 30_000)  # no trace events at all: key.log alone
        self.assertTrue(c.checks[0]["ok"], c.checks)
        self.assertTrue(any("read from hw.trace" in p for p in c.parts), "SEND without hw.trace: a part (8686ac46)")
        self.assertIn("key.log", c.checks[0]["name"])
        self.assertIn("latest 504.00 ms", c.checks[0]["detail"])
        c = ctx()
        trials[0]["rf_off_us"] = None
        A.judge_timeout(c, [], [], 50000, trials, 500, 30_000)
        self.assertFalse(c.checks[0]["ok"])

    def test_run_timeout_starts_and_reads_key_log_per_trial(self):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.key = lambda: True
        s.keepalives = lambda on: None
        calls = []

        def fixture(op, **a):
            calls.append((op, a.get("action")))
            if op == "key.log" and a.get("action") == "read":
                return dict(key=[dict(t_us=600, on=0)], hp=[dict(t_us=90)], count_key=1, count_hp=1, dropped=0)
            return {"t_us": 100}
        s.ctx.fixture = fixture
        with mock.patch.object(A, "TRIALS", 2), mock.patch.object(A, "wait_ms", lambda c_, ms: None), \
                mock.patch.object(A, "read", lambda h, a: 0x20000):
            out = A.run_timeout(s.ctx, s, __import__("random").Random(1), 500, keylog=True)
        self.assertEqual([(t["last_hp_us"], t["off_us"]) for t in out], [(90, 600), (90, 600)])
        self.assertEqual([c for c in calls if c[0] == "key.log"],
                         [("key.log", "start"), ("key.log", "read")] * 2 + [("key.log", "stop")])
        self.assertFalse([c for c in calls if c[0] == "net.log"], "no net.log with key.log")

    def test_timing_info_counts(self):
        c = ctx()
        ev = send_frame(100, 0x80) + [dict(t_us=200, kind="spi", bus="SPI1", data="8001")]
        trials = [dict(ts=1, last_hp_us=None), dict(ts=1, last_hp_us=5, off_us=None), dict(ts=1, last_hp_us=5, off_us=9)]
        A.timing_info(c, ev, trials, "[t]")
        d = c.checks[0]["detail"]
        self.assertIn("1 trials with no last High Priority packet, 1 with no key-off", d)
        self.assertIn("1 SEND frames, bytes 2 in spi and 1 in spi_byte events, 2 latch events (1 "
                      "rising edges)", d)


class SwrPerTrial(unittest.TestCase):
    """emu run a381e (e69e873d, tb 4e13d259): the reverse reading still above S2 at each new key, so the radio tripped
    at once and the key was not confirmed. Each trial now sets its own readings after the key and clears them (no
    while_keyed) right after the states are read, before the next key."""

    def run_swr(self, keys):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.keepalives = lambda on: None
        log = []
        it = iter(keys)

        def key():
            log.append("key")
            return next(it)
        s.key = key
        s.ctx.fixture = lambda op, **a: log.append((op, a.get("name"), a.get("value"), a.get("while_keyed"))) \
            or {"t_us": 1000}
        with mock.patch.object(A, "TRIALS", len(keys)), mock.patch.object(A, "wait_ms", lambda c_, ms: None), \
                mock.patch.object(A, "read", lambda h, a: 0x02040000):
            out = A.run_swr(s.ctx, s, __import__("random").Random(1), A.REV_OVER_S2_MW)
        return out, log

    def test_set_after_the_key_and_cleared_before_the_next(self):
        out, log = self.run_swr([True, False, True])
        sets = [e for e in log if e != "key" and e[0] == "sensor.set"]
        clear = [("sensor.set", "rev_power_mw", 0, None), ("sensor.set", "fwd_power_mw", 0, None)]
        self.assertEqual(log[:2], clear, "cleared before the first key")
        keys = [i for i, e in enumerate(log) if e == "key"]
        for i in keys:  # before every key: no reverse power left set
            rev = [e for e in log[:i] if e != "key" and e[1] == "rev_power_mw"]
            self.assertEqual(rev[-1][2], 0, f"reverse power left at key {i}")
        held = [e for e in sets if e[3]]
        self.assertEqual(held, [("sensor.set", "fwd_power_mw", A.FWD_MW, True),
                                ("sensor.set", "rev_power_mw", A.REV_OVER_S2_MW, True)] * 2,
                         "only the confirmed keys inject, forward first")
        self.assertEqual(log[-2:], clear, "the last trial cleared")
        self.assertEqual([t["ts"] for t in out], [0x02040000, None, 0x02040000])

    def test_states_read_before_the_clear(self):
        out, log = self.run_swr([True])
        i = [k for k, e in enumerate(log) if e != "key" and e[1] == "rev_power_mw" and e[2]][0]
        self.assertEqual(log[i + 1:], [("hw.observe", None, None, None),  # the injection's time
                                       ("hw.observe", None, None, None),  # the TX_STATE read's (ts_us)
                                       ("sensor.set", "rev_power_mw", 0, None),
                                       ("sensor.set", "fwd_power_mw", 0, None)])
        self.assertEqual(out[0]["inj_us"], 1000)


class AliveByTime(unittest.TestCase):
    def test_wait_alive_steps_no_span_over_the_period(self):
        from unittest import mock
        from testbench.core import Ctx
        ctx, calls, waits = Ctx({"fixtures": []}), [], []
        ctx.__dict__["_a3_81_alive_us"] = 0
        with mock.patch("testbench.t_emu_a3.sensors_alive", lambda c: calls.append(1)), \
                mock.patch.object(A, "wait_ms", lambda c_, ms: waits.append(ms)):
            end = A.wait_alive(ctx, 200_000, 10_100_000)
        self.assertEqual(end, 10_300_000)
        self.assertEqual(waits, [4800.0, 5000.0, 300.0])
        self.assertEqual(len(calls), 2, "at 5 s and 10 s")
        with mock.patch.object(A, "wait_ms", lambda c_, ms: waits.append(ms)):
            self.assertEqual(A.wait_alive(ctx, 5, 0), 5)

    def test_due_by_radio_time(self):
        from unittest import mock
        from testbench.core import Ctx
        ctx, calls = Ctx({"fixtures": []}), []
        with mock.patch("testbench.t_emu_a3.sensors_alive", lambda c: calls.append(1)):
            self.assertTrue(A.alive_if_due(ctx, None))
            ctx.__dict__["_a3_81_alive_us"] = 0
            self.assertFalse(A.alive_if_due(ctx, A.ALIVE_EVERY_US - 1))
            self.assertTrue(A.alive_if_due(ctx, A.ALIVE_EVERY_US))
            self.assertFalse(A.alive_if_due(ctx, A.ALIVE_EVERY_US + 10))
        self.assertEqual(len(calls), 2)


class SwrRepeated(unittest.TestCase):
    """emu run a38194-T-A3-81-t1 (94faaf5f): (b)'s third trip within 10 s entered FAULT SWR_REPEATED (A3.5), so 3 of
    100 keys in (b) and none in (c) were confirmed. (b) is paced; a fault is cleared and the arm taken again."""

    def session(self):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.o.hp = {}
        s.keepalives = lambda on: None
        return s

    def keys_of(self, paced, n=3):
        from unittest import mock
        s = self.session()
        clock, keys, waits = [0], [], []
        s.key = lambda: keys.append(clock[0]) or True
        s.ptt = lambda on: None

        def fixture(op, **a):
            return {"t_us": clock[0]}

        def wait(c_, ms):
            waits.append(ms)
            clock[0] += int(ms * 1000)
        s.ctx.fixture = fixture
        with mock.patch.object(A, "TRIALS", n), mock.patch.object(A, "wait_ms", wait), \
                mock.patch.object(A, "read", lambda h, a: 0x02040000):
            A.run_swr(s.ctx, s, __import__("random").Random(1), A.REV_OVER_S2_MW, paced=paced)
        return keys

    def test_b_any_three_keys_span_more_than_10_s(self):
        keys = self.keys_of(True, 8)
        self.assertEqual(len(keys), 8)
        spans = [c - a for a, c in zip(keys, keys[2:])]
        self.assertTrue(all(x > A.TRIP_WINDOW_US for x in spans), spans)

    def test_b_paced_by_the_trips_not_a_fixed_gap(self):  # 2 trips per 10.2 s: under 5.4 s a trial on average
        keys = self.keys_of(True, 9)
        self.assertLess((keys[-1] - keys[0]) / 8, 5_400_000)
        self.assertLess(keys[1] - keys[0], 1_000_000, "the second key waits for no window")

    def test_trip_wait_pure(self):
        self.assertEqual(A.trip_wait_us([0], 100), 0)
        self.assertEqual(A.trip_wait_us([0, 500_000], 600_000), A.TRIP_WINDOW_US + A.TRIP_MARGIN_US - 600_000)
        self.assertLess(A.trip_wait_us([0, 500_000], 11_000_000), 0)

    def test_c_not_paced(self):
        keys = self.keys_of(False, 3)
        self.assertTrue(all(b - a < 1_000_000 for a, b in zip(keys, keys[1:])))

    def recover(self, reads, rej=()):
        """reads: per register, a value or a list read in turn (the last one kept)."""
        from unittest import mock
        s = self.session()
        log = []
        s.ptt = lambda on: log.append(("ptt", on))

        def rd(h, a):
            v = reads.get(a, 0)
            return (v.pop(0) if len(v) > 1 else v[0]) if isinstance(v, list) else v

        def write(pairs, timeout=0.05):
            log.append(("write", pairs[0][0]))
            if pairs[0][0] == A.FAULT_CLEAR:
                return [(0x0215, 0, r) for r in rej]
            return [(A.TX_ARM_STATE, 1)]
        s.o.write = write
        with mock.patch.object(A, "read", rd), \
                mock.patch.object(A, "wait_ms", lambda c_, ms: log.append(("wait", ms))), \
                mock.patch("testbench.p2.need_token", lambda c_, h_: 5), \
                mock.patch("testbench.p2.write_status", lambda p: [x for x in p if x[0] == 0x0215]):
            s.recover("before (c)")
        return s, log

    def test_no_fault_nothing_done(self):
        s, log = self.recover({A.SAFETY_STATE: 0})
        self.assertEqual((log, s.ctx.notes), ([], []))

    def test_fault_cleared_after_10_s_and_re_armed(self):
        from testbench.p2 import TX_ARM
        s, log = self.recover({A.SAFETY_STATE: [1, 1, 0], A.FAULT_CLASS: 1, A.FAULT_CODE: 2})
        self.assertEqual(log, [("ptt", False), ("wait", A.CLEAR_AFTER_MS), ("write", A.FAULT_CLEAR), ("write", TX_ARM)])
        self.assertGreaterEqual(A.CLEAR_AFTER_MS, 10_000)
        self.assertIn("FAULT_CODE 2; FAULT_CLEAR accepted, SAFETY_STATE then 0; re-armed: TX_ARM_STATE 1",
                      s.ctx.notes[0])


class SensorsAlive(unittest.TestCase):
    """emu run 1594966a-emu-keys (tb 1c2995dd): (b), paced, gave FAULT_CODE 9 SENSOR_IMPLAUSIBLE (class 2) from trial
    65, past 600 s after the one PA temperature set (likely stuck, fw-m4). Each trial moves the PA temperature and
    supply words; a class 2 fault is not cleared and ends (b) and (c)."""

    def emu_ctx(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["sensor.set", "hw.observe"],
                      "control": {"address": "127.0.0.1:1"}})
        return c

    def test_both_words_moved_by_radio_time(self):  # trial 2 within 5 s: no call; trial 3 after the 10 s window
        from unittest import mock
        s = SwrRepeated().session()
        s.ctx = self.emu_ctx()
        sets = []
        s.key = lambda: True
        s.ptt = lambda on: None
        clock = [0]

        def wait(c_, ms):
            clock[0] += int(ms * 1000)
        at = []
        s.ctx.fixture = lambda op, **a: (sets.append((a["name"], a["raw"])) or at.append(clock[0])
                                         if op == "sensor.set" and "raw" in a else None) or {"t_us": clock[0]}
        with mock.patch.object(A, "TRIALS", 3), mock.patch.object(A, "wait_ms", wait), \
                mock.patch.object(A, "read", lambda h, a: 0x02040000 if a != A.SAFETY_STATE else 0):
            A.run_swr(s.ctx, s, __import__("random").Random(1), A.REV_OVER_S2_MW, paced=True)
        temp = [r for k, r in sets if k == "pa_temp_mc"]
        supply = [r for k, r in sets if k == "supply_mv"]
        # gate 341 N2: the third trial's 10.2 s wait holds calls at 5 s steps, so 4 calls, none over 5 s apart
        self.assertEqual(temp, [1501, 1500, 1501, 1500])
        self.assertEqual(supply, [2761, 2760, 2761, 2760])
        t = sorted(set(at))
        self.assertTrue(all(b - a <= A.ALIVE_EVERY_US for a, b in zip(t, t[1:])), t)
        self.assertNotIn("pa_temp_mc", s.ctx.__dict__.get("_sensors_test") or set(), "not the test's own set")
        self.assertEqual(sum("sensors_alive" in n for n in s.ctx.notes), 1)

    def test_a_class_2_fault_ends_the_trials_and_is_not_cleared(self):
        from unittest import mock
        s2 = SwrRepeated().session()
        s2.ptt = lambda on: None
        keys2 = iter([True, False, True, True])
        s2.key = lambda: next(keys2)
        s2.ctx.fixture = lambda op, **a: {"t_us": 0}
        calls = {"k": 0}

        def rd2(h, a):
            if a == A.SAFETY_STATE:
                return 1 if calls["k"] else 0
            return {A.FAULT_CLASS: 2, A.FAULT_CODE: 9}.get(a, 0x02040000)

        def key2():
            ok = next(keys2)
            if not ok:
                calls["k"] = 1
            return ok
        s2.key = key2
        writes = []
        s2.o.write = lambda pairs, timeout=0.05: writes.append(pairs) or []
        with mock.patch.object(A, "TRIALS", 4), mock.patch.object(A, "wait_ms", lambda c_, ms: None), \
                mock.patch.object(A, "read", rd2):
            out = A.run_swr(s2.ctx, s2, __import__("random").Random(1), A.REV_OVER_S2_MW, paced=False)
            s2.recover("before (c)")
        self.assertEqual(len(out), 1, "the trials after the class 2 fault not run")
        self.assertEqual(s2.latched, 9)
        self.assertEqual(writes, [], "no FAULT_CLEAR, no arm: a class 2 fault needs a reset")
        self.assertTrue(any("FAULT_CLASS 2" in n and "FAULT_CODE 9" in n for n in s2.ctx.notes), s2.ctx.notes)


class Before_a(unittest.TestCase):
    """openg7250, 20 Dec (for fw-m4): both power readings cleared before (a); (a)'s information names the RF-gone
    mode the radio reports."""

    def test_rf_gone_mode_from_the_log(self):
        from unittest import mock
        c = ctx()
        m = mock.MagicMock()
        m.__enter__.return_value = m
        lines = [(1, 0, "start"), (2, 0, "measurement build: P-RF-2 none P-RF-3 0100000000000075 30")]
        with mock.patch("testbench.mgmt.Mgmt", lambda net: m), mock.patch("testbench.mgmt.read_log", lambda c_: lines):
            self.assertIn("P-RF-3 0100000000000075", A.rf_gone_mode(c))
        with mock.patch("testbench.mgmt.Mgmt", lambda net: m), mock.patch("testbench.mgmt.read_log", lambda c_: []):
            self.assertIn("not reported", A.rf_gone_mode(c))

    def test_rf_gone_mode_on_the_model(self):
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "model": {"t_rf_off_ms": 10}})
        self.assertTrue(core.is_model(c.endpoint))
        self.assertIn("guard time, t_rf_off 10 ms", A.rf_gone_mode(c))



class RfList(unittest.TestCase):
    """f4b990b6 (emu, 20 Dec): key.log's rf list ({t_us, on} at the image's RF-off and RF-on moments), paged by
    from_rf and count_rf; each trial's key.log kept for result.json "data"."""

    def test_pages_rf_once_offered(self):
        c = ctx()
        calls = []
        pages = iter([dict(key=[{}], hp=[{}], rf=[dict(t_us=1, on=1)], count_key=1, count_hp=1, count_rf=2),
                      dict(key=[], hp=[], rf=[dict(t_us=5, on=0)], count_key=1, count_hp=1, count_rf=2)])
        c.fixture = lambda op, **a: calls.append(a) or next(pages)
        r = A.keylog_read(c)
        self.assertEqual((len(r["rf"]), r["has_rf"]), (2, True))
        self.assertNotIn("from_rf", calls[0])
        self.assertEqual(calls[1]["from_rf"], 1)

    def test_without_rf(self):
        c = ctx()
        c.fixture = lambda op, **a: dict(key=[], hp=[], count_key=0, count_hp=0)
        r = A.keylog_read(c)
        self.assertEqual((r["rf"], r["has_rf"]), ([], False))

    def test_empty_rf_while_keyed_falls_back_and_notes_once(self):
        """emu's b33k94 (21 Dec): count_rf 0 with key.log's key on, the drive in force 0 (fw-m4)."""
        c = ctx()
        c.fixture = lambda op, **a: dict(key=[dict(t_us=1, on=1), dict(t_us=9, on=0)], hp=[], rf=[], count_key=2,
                                         count_hp=0, count_rf=0)
        for _ in range(3):
            self.assertFalse(A.keylog_read(c)["has_rf"])
        self.assertEqual(c.notes.count(A.RF_EMPTY_NOTE), 1)

    def test_empty_rf_never_keyed_is_still_the_list(self):
        c = ctx()
        c.fixture = lambda op, **a: dict(key=[], hp=[], rf=[], count_key=0, count_hp=0, count_rf=0)
        self.assertTrue(A.keylog_read(c)["has_rf"])
        self.assertEqual(c.notes, [])

    def test_empty_rf_judged_as_a_part_not_a_fail(self):
        c = ctx()
        c.fixture = lambda op, **a: dict(key=[dict(t_us=1, on=1)], hp=[], rf=[], count_key=1, count_hp=0, count_rf=0)
        log = A.keylog_read(c)
        A.judge_unkey(c, [], [dict(inj_us=1000, ts=0, has_rf=log["has_rf"])], 30_000)
        self.assertTrue(any("need key.log's rf list" in p for p in c.parts), c.parts)

    def test_rf_off_after_the_key_in_force(self):
        log = dict(rf=[dict(t_us=100, on=1), dict(t_us=200, on=0), dict(t_us=1000, on=1), dict(t_us=1995, on=0)])
        self.assertEqual(A.rf_off_after_key(log, 2000), 1995)  # just before the injection's time
        self.assertEqual(A.rf_off_after_key(log, 1500), 1995)
        self.assertEqual(A.first_off(log["rf"], 201), 1995)

    def test_run_timeout_splits_rf_off_and_send(self):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.key = lambda: True
        s.keepalives = lambda on: None

        def fixture(op, **a):
            if op == "key.log" and a.get("action") == "read":
                return dict(key=[dict(t_us=530, on=0)], hp=[dict(t_us=20)], rf=[dict(t_us=10, on=1), dict(t_us=521, on=0)],
                            count_key=1, count_hp=1, count_rf=2, dropped=0)
            return {"t_us": 100}
        s.ctx.fixture = fixture
        with mock.patch.object(A, "TRIALS", 1), mock.patch.object(A, "wait_ms", lambda c_, ms: None), \
                mock.patch.object(A, "read", lambda h, a: 0x20000):
            out = A.run_timeout(s.ctx, s, __import__("random").Random(1), 500, keylog=True)
        t = out[0]
        self.assertEqual((t["last_hp_us"], t["rf_off_us"], t["off_us"], t["has_rf"]), (20, 521, 530, True))
        self.assertEqual(set(t["keylog"]), {"key", "rf", "hp", "dropped"})

    def test_run_swr_reads_each_trials_key_log(self):
        from unittest import mock
        s = A.Session.__new__(A.Session)
        s.ctx, s.h, s.ka, s.key_fails, s.ka_sent = ctx(), mock.MagicMock(), None, [], 0
        s.o = mock.MagicMock()
        s.keepalives = lambda on: None
        s.key = lambda: True
        acts = []

        def fixture(op, **a):
            if op == "key.log":
                acts.append(a.get("action"))
                if a.get("action") == "read":
                    return dict(key=[dict(t_us=40_000, on=0)], hp=[], rf=[dict(t_us=100, on=1), dict(t_us=9_000, on=0)],
                                count_key=1, count_hp=0, count_rf=2, dropped=0)
            return {"t_us": 8_000}
        s.ctx.fixture = fixture
        with mock.patch.object(A, "TRIALS", 2), mock.patch.object(A, "wait_ms", lambda c_, ms: None), \
                mock.patch.object(A, "read", lambda h, a: 0x02040000):
            out = A.run_swr(s.ctx, s, __import__("random").Random(1), A.REV_OVER_S2_MW, keylog=True)
        self.assertEqual(acts, ["start", "read"] * 2)
        self.assertEqual([(t["rf_off_us"], t["off_us"]) for t in out], [(9_000, 40_000)] * 2)

    def test_result_carries_data(self):
        c = ctx()
        c.data["key.log"] = {"b": [{"key": []}]}
        self.assertEqual(c.data, {"key.log": {"b": [{"key": []}]}})


if __name__ == "__main__":
    unittest.main()
