"""The first batch of rows opened to the emulator (openg7250, 27 Dec): B10 arm logic and B11 PTT rules also on the
emulator (emu-keys), the emulator's limits named in each result, the radio side unchanged; T-A3-82 an emulator row.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core, t_b10_more as T

CAT = json.loads((Path(__file__).resolve().parent.parent / "catalogue" / "catalogue.json").read_text())
ROWS = {t["id"]: t for t in CAT["tests"]}
B10 = ("T-B10-02", "T-B10-05", "T-B10-07", "T-B10-12", "T-B10-17", "T-B10-20", "T-B10-25", "T-B10-27")


class Catalogue(unittest.TestCase):
    def test_b10_batch_also_emulator_radio_kept(self):
        for t in B10:
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)

    def test_t_a3_82_an_emulator_row(self):
        r = ROWS["T-A3-82"]
        self.assertEqual((r["target"], r["also"]), ("emulator", []))
        self.assertIn("cpu.stall", r["needs"])
        self.assertGreaterEqual(r.get("timeout_s", 30), 3600)


class Limits(unittest.TestCase):
    def ctx(self, kind):
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": []})

    def test_named_on_the_emulator(self):
        c = self.ctx("emulator")
        T.emu_limit(c, "the unkey's time from rf.log")
        k = c.checks[-1]
        self.assertTrue(k["ok"] and "information (not judged)" in k["name"])
        self.assertIn("emu-keys", k["detail"])
        self.assertIn("no RF measured", k["detail"])
        self.assertIn("the unkey's time from rf.log", k["detail"])

    def test_nothing_on_the_model(self):
        c = self.ctx("model")
        T.emu_limit(c)
        self.assertEqual(c.checks, [])


B11 = ("T-B11-02", "T-B11-10", "T-B11-11", "T-B11-14", "T-B11-15", "T-B11-16")


class B11Inject(unittest.TestCase):
    """B11 PTT rules on the emulator: each phase placed by net.inject (exact offsets on the radio's clock)."""

    def test_catalogue(self):
        for t in B11:
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)

    def owner(self, kind, fixtures):
        from unittest import mock
        calls, sent = [], []
        c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": list(fixtures)})
        c.fixture = lambda name, **kw: (calls.append((name, kw)) or {"t_us": list(kw.get("at_us", []))})
        o = mock.MagicMock()
        o.ctx, o.hp = c, {}
        o.h.port = 50000
        o.h.send = lambda port, data: sent.append((port, data))
        return c, o, calls, sent

    def test_the_emulator_injects_the_plan(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c, o, calls, sent = self.owner("emulator", ["net.inject", "hw.observe"])
        with mock.patch.object(B, "is_model", lambda e: False), mock.patch.object(B, "radio_wait", lambda ctx, s: None):
            B.play(o, [(0, 1, 0), (2, 0, 0), (4, 1, 0)])
        inj = [kw for n, kw in calls if n == "net.inject"]
        self.assertEqual(len(inj), 1)
        self.assertEqual(inj[0]["at_us"], [50_000, 52_000, 54_000])
        self.assertEqual(inj[0]["to_port"], B.PORT_HP)
        self.assertEqual(sent, [], "no host send on the emulator")
        self.assertTrue(o.hp["ptt"])

    def test_the_model_keeps_the_host_wait(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c, o, calls, sent = self.owner("emulator", ["net.inject"])
        with mock.patch.object(B, "is_model", lambda e: True), mock.patch.object(B, "scale", lambda: 1.0):
            B.play(o, [(0, 1, 0), (1, 0, 0)])
        self.assertEqual([n for n, _ in calls], [])
        self.assertEqual(len(sent), 2)

    def test_the_emulator_without_net_inject_skips(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(B, "is_model", lambda e: False):
            with self.assertRaises(core.Skip) as e:
                B.session(c, lambda p: None)
        self.assertIn("net.inject", str(e.exception))


class GroupB1(unittest.TestCase):
    """Group B's first commit (openg7250, 27 Dec): T-A3-31, T-B8-13, T-B8-14, T-A3-19, T-A3-44 also on the emulator;
    the PA temperature filtered by the image there (P-SEN-4), each step held in radio time."""

    def test_catalogue(self):
        for t in ("T-A3-19", "T-A3-31", "T-A3-44", "T-B8-13", "T-B8-14"):
            self.assertIn("emulator", ROWS[t]["also"], t)
            self.assertIn("power.cycle", ROWS[t]["needs"], t)
        self.assertEqual(ROWS["T-A3-31"]["target"], "needs-radio")
        self.assertEqual(ROWS["T-B8-13"]["target"], "host")
        self.assertGreaterEqual(ROWS["T-B8-13"]["timeout_s"], 300)

    def fake(self, kind, model=False):
        from unittest import mock
        from testbench import t_m3_faults as F
        c = core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["sensor.set"]})
        sets, idles = [], []
        c.fixture = lambda fx, **kw: sets.append((fx, kw)) or {}
        o = mock.MagicMock()
        o.idle = lambda s: idles.append(s)
        return F, c, o, sets, idles, mock.patch.object(core, "is_model", lambda e: model)

    def test_the_model_at_once(self):
        F, c, o, sets, idles, p = self.fake("refmodel", model=True)
        with p:
            self.assertIsNone(F.temp_settle(c, o, 70_000, until=lambda: False))
        self.assertEqual(idles, [0.05])

    def test_the_emulator_until_or_five_time_constants(self):
        F, c, o, sets, idles, p = self.fake("emulator")
        hits = iter([False, False, True])
        with p:
            w = F.temp_settle(c, o, 75_000, until=lambda: next(hits))
        self.assertAlmostEqual(w, 0.6)
        F, c, o, sets, idles, p = self.fake("emulator")
        with p:
            w = F.temp_settle(c, o, 75_000, until=lambda: False)
        self.assertGreaterEqual(w, F.SETTLE_TAUS * F.filter_tau_s(c))
        self.assertEqual(F.filter_tau_s(c), 5.0)

    def test_hot_on_the_emulator_below_the_plausible_edge(self):
        from testbench import encodings as E, t_m3_faults as F
        self.assertLess(E.pa_temp_raw(F.HOT_EMU_MC), 4000, "inside P-SEN-2's range")
        self.assertGreater(F.HOT_EMU_MC, 80_000, "above T4")


class LastHpArrival(unittest.TestCase):
    """T-B10-07: the last High Priority packet's arrival from net.log, not the bench's mark after its send."""

    def test_from_net_log(self):
        from unittest import mock
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        h = mock.MagicMock()
        h.port = 50000
        es = [{"dir": "to_radio", "radio_port": 1027, "peer": "10.0.0.1:50000", "t_us": t} for t in (100, 200, 900)]
        es.append({"dir": "to_radio", "radio_port": 1027, "peer": "10.0.0.1:50001", "t_us": 300})
        with mock.patch("testbench.t_a2.netlog_read", lambda ctx: es):
            self.assertEqual(T.last_hp_arrival(c, h, 500), 200)
            self.assertIsNone(T.last_hp_arrival(c, h, None))

    def test_no_net_log(self):
        from unittest import mock
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(T.last_hp_arrival(c, mock.MagicMock(), 500))



def dac(t, w):
    return {"kind": "pa_dac", "channel": 1, "t_us": t, "value": w}


class GroupB2(unittest.TestCase):
    """Group B's second part (emu's q1-q3): injection times from hw.trace adc_raw, caps from the drive words."""

    def test_catalogue(self):
        for t in ("T-A3-02", "T-A3-11", "T-A3-12", "T-A3-22", "T-A3-24"):
            self.assertIn("emulator", ROWS[t]["also"], t)
            self.assertNotIn("pa.detector", ROWS[t]["needs"], t)
        self.assertGreaterEqual(ROWS["T-A3-02"]["timeout_s"], 600)

    def test_adc_at(self):
        from testbench import emu_sensors as S
        ev = [{"kind": "adc_raw", "t_us": 100, "signal": "forward", "value": 7},
              {"kind": "adc_raw", "t_us": 200, "signal": "reverse", "value": 9},
              {"kind": "adc_raw", "t_us": 300, "value": 9}]
        self.assertEqual(S.adc_at(ev, "rev_power_mw", 9, 0), 200)
        self.assertIsNone(S.adc_at(ev, "rev_power_mw", 9, 250), "a signed trace: an entry without the signal not taken")
        self.assertIsNone(S.adc_at(ev, "fwd_power_mw", 9, 0))
        self.assertIsNone(S.adc_at(ev, "fwd_power_mw", None, 0))
        plain = [{"kind": "adc_raw", "t_us": 300, "value": 9}]
        self.assertEqual(S.adc_at(plain, "rev_power_mw", 9, 0), 300, "a trace without signal fields: by value")
        emu = [{"kind": "adc_raw", "t_us": 100, "channel": 2, "value": 9},  # emu's form: channel numbers
               {"kind": "adc_raw", "t_us": 150, "channel": 3, "value": 9}, {"kind": "adc_raw", "t_us": 160, "value": 9}]
        self.assertEqual(S.adc_at(emu, "rev_power_mw", 9, 0), 150)
        self.assertEqual(S.adc_at(emu, "fwd_power_mw", 9, 0), 100)
        self.assertIsNone(S.adc_at(emu, "pa_temp_mc", 9, 0))
        self.assertEqual(S.CHANNEL, {"supply_mv": 1, "fwd_power_mw": 2, "rev_power_mw": 3, "current_ma": 4,
                                     "pa_temp_mc": 5})

    def test_drive_words(self):
        from testbench import emu_sensors as S
        ev = [dac(10, 200), dac(20, 200), dac(30, 120), dac(40, 0), {"kind": "pa_dac", "channel": 2, "t_us": 35,
                                                                     "value": 5}]
        self.assertEqual(S.word_at(ev, 25), 200)
        self.assertEqual(S.lowered_after(ev, 25), (30, 120))
        self.assertEqual(S.keyed_words(ev, 0, None), [200, 200, 120])

    def cap(self, ev):
        from testbench import t_m3_caps as C
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        C.cap_checks(c, "PTT", ev, 0, 1000, 2000, 3000, 4000)
        return [k["ok"] for k in c.checks]

    def test_cap_checks(self):
        good = [dac(10, 200), dac(500, 120), dac(1500, 120), dac(2500, 0), dac(3100, 200), dac(3900, 200)]
        self.assertEqual(self.cap(good), [True, True, True])
        never = [dac(10, 200), dac(1500, 200), dac(3100, 200)]
        self.assertEqual(self.cap(never)[0], False, "no cap")
        raised = [dac(10, 200), dac(500, 120), dac(1500, 180), dac(3100, 200)]
        self.assertEqual(self.cap(raised)[1], False, "raised after the cause went")
        next_capped = [dac(10, 200), dac(500, 120), dac(3100, 120)]
        self.assertEqual(self.cap(next_capped)[2], False, "the next transmission capped")

    def test_decay_planned(self):
        from unittest import mock
        from testbench import t_m3_caps as C
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        ev = [dac(1000, 200), dac(2000, 0), {"kind": "adc_raw", "t_us": 6000, "channel": 2, "value": 0}]
        with mock.patch("testbench.emu_sensors.trace_events", lambda ctx: ev), \
                mock.patch("testbench.emu_sensors.raw_word", lambda ctx, n, v: 0):
            self.assertTrue(C.decay_planned(c, 1500))
            ev[2]["t_us"] = 12_500  # read 10.5 ms after RF's end: past t_blank
            c2 = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
            self.assertFalse(C.decay_planned(c2, 1500))
            self.assertTrue(c2.no_pass)



class GroupC1(unittest.TestCase):
    """Group C's first three (27 Dec): ATU_TUNE refusals also on the emulator, no tune cycle needed."""

    def test_catalogue(self):
        for t in ("T-A3-17", "T-B10-22", "T-B8-16"):
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)
            self.assertNotIn("atu.sim", ROWS[t]["needs"], t)
        self.assertGreaterEqual(ROWS["T-B8-16"]["timeout_s"], 120)


    def go(self, state, answer_reason="NOT_CALIBRATED"):
        from unittest import mock
        from testbench import t_m3_atu as A
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        h = mock.MagicMock()
        h.hp_kw = {}
        with mock.patch.object(A, "atu_state", lambda h: state), \
                mock.patch.object(A, "write_status", lambda ans: [(0x0400, 1, answer_reason)]), \
                mock.patch.object(A, "tx_state", lambda h: 0), \
                mock.patch("testbench.p2.Elapsed") as E:
            E.return_value.more.side_effect = [False]
            done = A.uncalibrated(c, h, "T-A3-17", "KEYED")
        return done, c

    def test_uncalibrated_not_calibrated_first(self):  # spec f16be97d
        done, c = self.go(5)
        self.assertTrue(done)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertTrue(c.no_pass)
        self.assertTrue(any("KEYED" in p and "not shown" in p and "HIS-08" in p for p in c.parts), c.parts)

    def test_uncalibrated_another_answer_fails(self):
        done, c = self.go(5, "KEYED")
        self.assertTrue(done)
        self.assertFalse(c.checks[0]["ok"])

    def test_calibrated_runs_as_before(self):
        done, c = self.go(0)
        self.assertFalse(done)
        self.assertEqual((c.checks, c.parts), ([], []))



GROUP_A = ("T-A1-02", "T-A1-05", "T-A1-27", "T-A1-33", "T-A1-38", "T-A1-52", "T-A1-110", "T-A2-14", "T-B3-27", "T-B3-28",
           "T-B5-04", "T-B7-05")


class GroupA(unittest.TestCase):
    """Group A (27 Dec): rows while armed or keyed also on the emulator (emu-keys), each entry's own fields kept."""

    def test_catalogue(self):
        for t in GROUP_A:
            self.assertEqual(sorted(ROWS[t]["also"]), ["emulator", "host"], t)
            self.assertEqual(ROWS[t]["target"], "needs-radio", t)
        self.assertIn("C-7", (ROWS["T-A1-110"].get("notes") or [""])[0], "T-A1-110's own note kept")
        self.assertIn("net.hosts", ROWS["T-A2-14"]["needs"])

    def test_emu_kept_only_on_the_emulator(self):
        from unittest import mock
        started = []

        class K:
            def __init__(self, h):
                pass

            def __enter__(self):
                started.append("on")

            def __exit__(self, *a):
                started.append("off")
        with mock.patch("testbench.t_a2.KeptAlive", K):
            k = T.EmuKept(core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []}), object()).start()
            k.stop()
            m = T.EmuKept(core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []}), object()).start()
            m.stop()
        self.assertEqual(started, ["on", "off"])



class EmuPath(unittest.TestCase):
    """The A3 key sequence and RF path rows on the emulator (27 Dec): Path learns each tx_band entry's low-pass word,
    tells a band's state by it, takes SEND from hw.trace, and makes a kind the emulator's rf.log lacks a part."""

    def path(self, words, events, sends=()):
        from unittest import mock
        from testbench import t_m3_rfpath as R
        p = object.__new__(R.Path)
        p.ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        p.radio, p.base, p.words = False, 0, dict(words)
        p.events = lambda: list(events)
        p.send_events = lambda after=0: [e for e in sends if e["t_us"] >= after]
        return R, p, mock.patch.object(core, "is_model", lambda e: False)

    def ev(self, kind, value, t):
        return {"kind": kind, "value": value, "t_us": t}

    def test_relay_by_learned_word(self):
        R, p, m = self.path({3: 0x04, 5: 0x10, 7: 0x20, 2: 0x02}, [self.ev("relay_word", 0x10, 500),
                                                                   self.ev("relay_word", 0x04, 900)])
        with m:
            self.assertEqual(p.at("relay", R.S14, 0), 500)
            self.assertEqual(p.at("relay", R.S7, 600), 900)
            self.assertIsNone(p.at("relay", R.S21, 0))
            self.assertEqual(p.state(), R.S7)

    def test_a_shared_word_is_a_part(self):
        R, p, m = self.path({3: 0x04, 5: 0x10, 7: 0x10, 2: 0x02}, [self.ev("relay_word", 0x10, 500)])
        with m:
            with self.assertRaises(core.PartSkip):
                p.at("relay", R.S14, 0)
            self.assertTrue(p.ctx.no_pass)

    def test_send_from_the_trace(self):
        R, p, m = self.path({}, [], sends=[self.ev("send", 1, 100), self.ev("send", 0, 400)])
        with m:
            self.assertEqual(p.at("send", 0, 0), 400)
            self.assertIsNone(p.at("send", 1, 200))

    def test_an_unoffered_kind_is_a_part(self):
        R, p, m = self.path({}, [])
        with m:
            with self.assertRaises(core.PartSkip):
                p.at("rx_att", 1, 0)
            p2 = self.path({}, [])[1]
            p2.unoffered("rx_att", "the RX attenuator half")
            self.assertTrue(p2.ctx.no_pass and p2.ctx.parts)

    def test_learn(self):
        from unittest import mock
        R, p, m = self.path({}, [])
        seq = {3.6e6: 0x02, 7.1e6: 0x04, 14.2e6: 0x10, 21.2e6: 0x20}
        cur = {"f": None}
        o = mock.MagicMock()
        o.hp = {"ddc0_hz": 7.1e6, "duc0_hz": 14.05e6}
        keyed = []

        def set_(**kw):  # fw-m4: the relays move only at a key; the word is DUC0's band's
            if "duc0_hz" in kw:
                cur["f"] = kw["duc0_hz"]
            if kw.get("ptt"):
                keyed.append(cur["f"])
        o.set = set_
        p.o = o
        p.raw_events = lambda: [self.ev("relay_word", seq.get(keyed[-1] if keyed else None, 0), 1)]
        self.assertEqual(p.learn(), {2: 0x02, 3: 0x04, 5: 0x10, 7: 0x20})
        self.assertEqual(keyed[-1], 7.1e6, "the last key on DDC0's band")
        self.assertEqual(cur["f"], 14.05e6, "DUC0 back")

    def test_catalogue(self):
        for t in ("T-A3-08", "T-A3-09", "T-A3-10", "T-A3-16", "T-A3-20", "T-A3-27", "T-A3-28", "T-A3-29", "T-A3-30",
                  "T-A3-35", "T-A3-45", "T-A3-46", "T-A3-48", "T-A3-49", "T-A3-52", "T-A3-54"):
            self.assertIn("emulator", ROWS[t]["also"], t)
        self.assertNotIn("emulator", ROWS["T-A3-25"]["also"], "atu.sim: the model's")



class GroupTx(unittest.TestCase):
    """The B8 and B10 TX logic rows and the A3 fault rows also on the emulator (27 Dec)."""

    ROWS_TX = ("T-B8-12", "T-B8-20", "T-B10-09", "T-B10-10", "T-B10-11", "T-B10-21", "T-B10-24", "T-B10-26", "T-B10-29",
               "T-B10-34", "T-B10-35", "T-B10-36", "T-B10-38", "T-A3-04", "T-A3-05", "T-A3-14", "T-A3-23")

    def test_catalogue(self):
        for t in self.ROWS_TX:
            self.assertIn("emulator", ROWS[t]["also"], t)
        self.assertEqual(sorted(ROWS["T-B10-34"]["needs"]), ["hw.observe", "rf.log"], "the rules' need kept")

    def emu(self):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})

    def test_rf_events_send_from_the_trace(self):
        from unittest import mock
        with mock.patch("testbench.emu_sensors.on_emulator", lambda c: True), \
                mock.patch("testbench.emu_sensors.trace_events", lambda c: []), \
                mock.patch("testbench.trace.send_line_changes", lambda ev, after: [(100, 1), (300, 0)]):
            self.assertEqual(T.rf_events(self.emu(), "send", 0), [(100, 1), (300, 0)])

    def test_missing_sensor_a_part_on_the_emulator(self):
        from unittest import mock
        from testbench import t_m3_faults as F
        c = self.emu()
        with mock.patch.object(F, "on_emulator", lambda ctx: True):
            self.assertFalse(F.missing_sensor_fault(c, "the class 2 cause"))
        self.assertTrue(c.no_pass and any("cannot say 'missing'" in p for p in c.parts), c.parts)

    def test_hot_waits_for_the_fault_code(self):  # armed or not (T-A3-23 calls it unarmed)
        from unittest import mock
        from testbench import t_m3_faults as F
        seen = {}
        with mock.patch.object(F, "on_emulator", lambda ctx: True), \
                mock.patch.object(F, "temp_settle", lambda ctx, o, mc, until=None: seen.update(mc=mc, until=until)), \
                mock.patch.object(F, "read", lambda h, a: F.PA_OVERTEMP if a == F.FAULT_CODE else 0):
            F.hot(self.emu(), mock.MagicMock())
            self.assertTrue(seen["until"]())
        self.assertEqual(seen["mc"], F.HOT_EMU_MC)



class LastFour(unittest.TestCase):
    """T-B11-06, T-A1-40, T-A3-34 also on the emulator (27 Dec); T-A3-26 stays the model's (duc.fifo)."""

    def test_catalogue(self):
        for t in ("T-B11-06", "T-A1-40", "T-A3-34"):
            self.assertIn("emulator", ROWS[t]["also"], t)
            self.assertNotIn("time.scale", ROWS[t]["needs"], t)
        self.assertEqual(sorted(ROWS["T-A1-40"]["needs"]), ["hw.observe", "net.inject"])
        self.assertGreaterEqual(ROWS["T-A1-40"]["timeout_s"], 1600)
        self.assertNotIn("emulator", ROWS["T-A3-26"]["also"])

    def test_the_race_window(self):
        from testbench import t_radio_bodies as R
        self.assertEqual(R.RACE_US, 1_000)
        self.assertTrue(all(abs(o) < R.RACE_US for o in R.RACE_OFFSETS_US), "the aim inside the row's 1 ms")
        self.assertEqual(sorted(R.RACE_OFFSETS_US), [-300, 300], "both orders")

    def test_fast_feed(self):
        from testbench import t_m3_caps as C
        self.assertEqual(C.FAST_KSPS, 2 * 192)
        self.assertLess(C.LOST_SHARE_MIN, 0.5)



class ModelFifo(unittest.TestCase):
    """emu 73a8d45a: T-B10-17 skipped on duc.fifo's refusal of action reset; the model's duc.fifo is judged only on the
    model (emu's is another fixture and no evidence, openg7250 20 Dec)."""

    def test_only_on_the_model(self):
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.fifo"]})
        with mock.patch.object(T, "is_model", lambda e: False):
            self.assertFalse(T.model_fifo(c))
        with mock.patch.object(T, "is_model", lambda e: True):
            self.assertTrue(T.model_fifo(c))
        c2 = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(T, "is_model", lambda e: True):
            self.assertFalse(T.model_fifo(c2))


    def test_refused_case_part_sets_no_pass(self):  # gate 498 N1
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.fifo"]})

        class H:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def send(self, *a):
                pass

            def stop(self, *a, **k):
                pass
        o = mock.MagicMock()
        with mock.patch.object(T, "Host", H), mock.patch.object(T, "armed_owner", lambda ctx, h: o), \
                mock.patch.object(T, "duc0_status", lambda h: (0, 12)), mock.patch("testbench.t_atu.tx_state", lambda h: 0), \
                mock.patch.object(T, "is_model", lambda e: False):
            T.refused_case(c, "EER set", b"", 12)
        self.assertTrue(c.no_pass)
        self.assertTrue(any("not accepted" in p for p in c.parts))



class NumberedStop(unittest.TestCase):
    """emu 73a8d45a: T-B11-10 and -16 end in numbered mode, where an unnumbered stop is discarded: the phases' session
    ends with a numbered stop, newer than the last number played."""

    def test_the_stop_is_numbered(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        sent = []

        class H:
            port, running = 50000, True

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def send(self, port, data):
                sent.append((port, data))

            def recv(self, *a, **k):
                return []

            def stop(self, *a, **k):
                sent.append(("stop",))

        class P:
            def __init__(self, ctx, h, c):
                self.last_seq = 0

        def body(p):
            p.last_seq = 9
        c = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(B, "Host", lambda net: H()), mock.patch.object(B, "Mgmt", lambda net: H()), \
                mock.patch.object(B, "Phases", P), mock.patch.object(c.__class__, "net", property(lambda self: None)):
            B.session(c, body)
        hp = [d for x in sent if x[0] == B.PORT_HP for d in [x[1]]]
        self.assertTrue(hp, sent)
        self.assertEqual(int.from_bytes(hp[0][:4], "big"), 10, "numbered, newer than 9")
        self.assertEqual(hp[0][4] & 1, 0, "run cleared")
        self.assertEqual(sent[-1], ("stop",))



class B11Session(unittest.TestCase):
    """emu 73a8d45a / fw-m4: the phases' session died by the watchdog (a 1.6 s gap at the set-up's GET_STATS); kept
    alive on the emulator until a numbered packet is played; the arm's state, refusal and drop reason named."""

    def test_arm_text(self):
        from testbench import t_m3_b11 as B
        t = B.arm_text(3 << 16 | 10 << 8, 0x10)
        self.assertIn("bit 4 1 (PA disabled)", t)
        self.assertIn("state 0", t)
        self.assertIn("last arm refusal 10 BAD_TOKEN", t)
        self.assertIn("last drop reason 3 WATCHDOG", t)
        self.assertIn("no TX_ARM_STATE", B.arm_text(None, None))

    def test_kept_until_numbered(self):
        from unittest import mock
        from testbench import t_m3_b11 as B
        on = []

        class K:
            def __init__(self, ctx, h):
                self.k = None

            def start(self):
                on.append("start")
                return self

            def stop(self):
                on.append("stop")
        p = object.__new__(B.Phases)
        p.ctx, p.h, p.numbered, p.ka_ptt1 = None, None, False, None
        with mock.patch("testbench.t_b10_more.EmuKept", K):
            self.assertEqual(p.kept(lambda: 7), 7)
            p.numbered = True
            self.assertEqual(p.kept(lambda: 8), 8)
        self.assertEqual(on, ["start", "stop"], "kept alive only before a numbered packet")

    def test_a_ptt1_keepalive_named(self):  # gate 500 N1
        from unittest import mock
        from testbench import t_m3_b11 as B

        class KA:
            sent, last = 3, 100.0

        class K:
            def __init__(self, ctx, h):
                self.k = KA()

            def start(self):
                return self

            def stop(self):
                pass
        p = object.__new__(B.Phases)
        p.ctx, p.numbered, p.ka_ptt1 = None, False, None
        p.h = mock.MagicMock()
        p.h.hp_kw = {"ptt": True}
        with mock.patch("testbench.t_b10_more.EmuKept", K):
            p.kept(lambda: None)
        self.assertEqual(p.ka_ptt1, 100.0)
        p.h.hp_kw = {"ptt": False}
        p.ka_ptt1 = None
        with mock.patch("testbench.t_b10_more.EmuKept", K):
            p.kept(lambda: None)
        self.assertIsNone(p.ka_ptt1, "PTT 0 keepalives move no t_ref")



class KeyOfA31a(unittest.TestCase):
    """spec 2ba134a1: T-B10-32 times from the key of A3.1a (the settle's end with an RF-path change, else item 4's
    first step) to RF off."""

    def test_with_and_without_a_relay_move(self):
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch("testbench.t_m3_rfpath.t_settle_us", lambda ctx: 20_000):
            on, how = T.key_of_a3_1a(c, [{"kind": "relay_word", "t_us": 1_400, "value": 3},
                                         {"kind": "key", "t_us": 1_500, "value": 1}], 1_000)
            self.assertEqual(on, 21_400)
            self.assertIn("settle's end from the last relay command", how)
            on, how = T.key_of_a3_1a(c, [{"kind": "relay_word", "t_us": 1_400, "value": 3},
                                         {"kind": "relay_word", "t_us": 1_590, "value": 7},  # inside the settle
                                         {"kind": "relay_word", "t_us": 60_000, "value": 1}], 1_000)  # after it
            self.assertEqual(on, 21_590, "gate 506 N1: from the last relay command inside the settle")
            on, how = T.key_of_a3_1a(c, [{"kind": "key", "t_us": 1_500, "value": 1}], 1_000)
            self.assertEqual(on, 1_500)
            self.assertIn("no RF-path change", how)


    def test_rf_off_never_key_0(self):  # emu: no rf 1 and no rf 0 when the drive word was 0
        from unittest import mock
        from testbench import p2
        h = mock.MagicMock()
        h.port = 50000
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["net.log"]})
        ev = [{"kind": "rf", "t_us": 5_000, "value": 1}, {"kind": "rf", "t_us": 80_000, "value": 0}]
        self.assertEqual(T.rf_off_of(c, ev, 1_000, h), (80_000, "rf.log rf 0"))
        key_only = [{"kind": "key", "t_us": 1_000, "value": 1}, {"kind": "key", "t_us": 125_900, "value": 0}]
        with mock.patch("testbench.emu_sensors.trace_events", lambda ctx: []), \
                mock.patch("testbench.trace.fpga_tx_off", lambda ev: [95_900]):
            t, how = T.rf_off_of(c, key_only, 20_000, h)
            self.assertEqual(t, 95_900)
            self.assertIn("FPGA TX enable", how)
        push = (b"\0\0\0\0" + (p2.TX_STATE).to_bytes(2, "big") + (0x10000).to_bytes(4, "big")).hex()
        nl = [{"dir": "from_radio", "radio_port": p2.PORT_REG, "peer": "10.0.0.1:50000", "t_us": 96_000, "head": push}]
        with mock.patch("testbench.emu_sensors.trace_events", lambda ctx: []), \
                mock.patch("testbench.trace.fpga_tx_off", lambda ev: []), \
                mock.patch("testbench.t_a2.netlog_read", lambda ctx: nl):
            t, how = T.rf_off_of(c, key_only, 20_000, h)
            self.assertEqual(t, 96_000)
            self.assertIn("TX_STATE push", how)
            self.assertIn("reads longer", how, "gate 506 N1: the push fallback named")
        with mock.patch("testbench.emu_sensors.trace_events", lambda ctx: []), \
                mock.patch("testbench.trace.fpga_tx_off", lambda ev: []), \
                mock.patch("testbench.t_a2.netlog_read", lambda ctx: []):
            t, how = T.rf_off_of(c, key_only, 20_000, h)
            self.assertIsNone(t, "never key 0's 125.9")



class Rf2Variant(unittest.TestCase):
    """openg7250 28 Dec (HIS-07): p_rf2_recommand 0 writes P-RF-2's re-command byte 0 in the emulator's set; T-B10-51's
    PTT case then judges T and R back only after t_settle (the set read back); with 1, information."""

    def ctx(self, **params):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []}, params)

    def test_param_and_set(self):
        from unittest import mock
        from testbench import t_mgmt as M
        from testbench.mgmt import parse_calibration
        with mock.patch.dict("os.environ", {}, clear=False):
            import os
            os.environ.pop(M.RF2_ENV, None)
            self.assertEqual(M.rf2_recommand(self.ctx()), 1)
            self.assertEqual(M.rf2_recommand(self.ctx(p_rf2_recommand=0)), 0)
            os.environ[M.RF2_ENV] = "0"
            self.assertEqual(M.rf2_recommand(self.ctx()), 0)
            os.environ.pop(M.RF2_ENV, None)
        sid = bytes(32)  # GET_CALIBRATION's reply leads with the set id; SET_CALIBRATION's payload has none
        v0 = parse_calibration(sid + M.simulated_set(self.ctx(p_rf2_recommand=0)))[3]["P-RF-2"]
        v1 = parse_calibration(sid + M.simulated_set(self.ctx()))[3]["P-RF-2"]
        self.assertEqual((v0[:4], v0[4], v1[4]), (v1[:4], 0, 1), "only byte 4 differs")

    def run_tr(self, ev, param, stored):
        from unittest import mock
        from testbench import t_emu_b10 as E
        c = self.ctx(**({"p_rf2_recommand": param} if param is not None else {}))
        with mock.patch("testbench.t_m3_rfpath.t_settle_us", lambda ctx: 20_000), \
                mock.patch.object(E, "stored_rf2", lambda ctx: stored):
            E.tr_back_check(c, ev, 1_000)
        return c

    def test_judged_with_the_variant(self):
        ev_ok = [{"kind": "tr", "t_us": 1_400, "value": 1}, {"kind": "tr", "t_us": 21_500, "value": 0}]
        c = self.run_tr(ev_ok, 0, 0)
        self.assertTrue(c.checks[-1]["ok"] and "only after t_settle" in c.checks[-1]["name"], c.checks)
        ev_bad = [{"kind": "tr", "t_us": 1_400, "value": 1}, {"kind": "tr", "t_us": 8_000, "value": 0}]
        self.assertFalse(self.run_tr(ev_bad, 0, 0).checks[-1]["ok"])

    def test_the_variant_not_taken_is_a_part(self):
        c = self.run_tr([{"kind": "tr", "t_us": 1_400, "value": 1}], 0, 1)
        self.assertTrue(c.no_pass and any("did not take" in p for p in c.parts), c.parts)

    def test_information_with_re_command_allowed(self):
        c = self.run_tr([{"kind": "key", "t_us": 1_400, "value": 1}, {"kind": "key", "t_us": 6_000, "value": 0}],
                        None, None)
        self.assertTrue(c.checks[-1]["ok"] and "information" in c.checks[-1]["name"])



class GroupBRun1(unittest.TestCase):
    """emu's first group B run (73a8d45a, 8be8083b): drive 0 gave no RF on (no while_keyed reading applied)."""

    def test_fault_owner_drive_on_the_emulator(self):
        from unittest import mock
        from testbench import t_m3_faults as F
        from testbench.t_m3_rfpath import EMU_DRIVE
        seen = {}

        class O:
            def __init__(self, ctx, h):
                self.hp = dict(duc0_hz=14.05e6)

            def setup(self, cls, arm=True):
                seen.update(self.hp)
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        with mock.patch.object(F, "Owner", O), mock.patch.object(F, "on_emulator", lambda ctx: True):
            F.owner(c, None)
        self.assertEqual(seen.get("drive"), EMU_DRIVE)
        seen.clear()
        with mock.patch.object(F, "Owner", O), mock.patch.object(F, "on_emulator", lambda ctx: False):
            F.owner(c, None)
        self.assertNotIn("drive", seen, "the model unchanged")

    def test_element_and_drive_constants(self):
        from testbench import t_m3_caps as C, t_m3_rfpath as R
        self.assertGreater(R.EMU_DRIVE, 0)
        self.assertTrue(0.08 < C.EMU_ELEMENT_S < 1.0, "past the detection chain, under the CWX key-down cap")



class RfOffReadings(unittest.TestCase):
    """fw-m4 (28 Dec): an UNKEY is RF off, never rf.log's key 0 (the T and R return t_rf_off later); keyed at a moment
    by RF on (rf) on the emulator."""

    def test_emu_action_unkey_is_rf_off(self):
        from unittest import mock
        from testbench import t_m3_caps as C
        p = mock.MagicMock()
        p.events = lambda: [{"kind": "rf", "t_us": 5_000, "value": 1}, {"kind": "rf", "t_us": 9_000, "value": 0},
                            {"kind": "key", "t_us": 39_000, "value": 0}]
        p.h.port = 50000
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        at, how = C.emu_action(c, p, [], 6_000, "key", None)
        self.assertEqual(at, 9_000)
        self.assertIn("RF off", how)

    def test_keyed_at_by_kind(self):
        from testbench import t_m3_caps as C
        ev = [{"kind": "key", "t_us": 1_000, "value": 1}, {"kind": "rf", "t_us": 30_000, "value": 1}]
        self.assertEqual(C.keyed_at(ev, 20_000), 1, "chain A's T and R bit at 1 ms")
        self.assertIsNone(C.keyed_at(ev, 20_000, "rf"), "no RF on yet")
        self.assertEqual(C.keyed_at(ev, 40_000, "rf"), 1)



class Gate511F1(unittest.TestCase):
    """Gate 511 F1: a time from the word applied judged against the bound plus P-SEN-2's read period: a pass within the
    bound, a part between, a fail beyond (an UNKEY 500 ms late is a fail, never 'not judged')."""

    def go(self, name, d):
        from testbench import t_m3_caps as C
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        C.bounded(c, name, "the action", d, 10_000, "d")
        return c

    def test_read_period(self):
        from testbench import t_m3_caps as C
        self.assertEqual(C.read_period_us("pa_temp_mc"), 1_000, "tb's simulated P-SEN-2")
        self.assertIsNone(C.read_period_us("supply_mv"), "not listed")

    def test_pass_part_fail(self):
        self.assertTrue(self.go("pa_temp_mc", 9_000).checks[-1]["ok"])
        c = self.go("pa_temp_mc", 10_500)
        self.assertTrue(c.no_pass and not c.checks and "read period 1 ms (P-SEN-2)" in c.parts[-1], c.parts)
        self.assertFalse(self.go("pa_temp_mc", 11_500).checks[-1]["ok"])
        self.assertFalse(self.go("rev_power_mw", 500_000).checks[-1]["ok"], "500 ms late: a fail")
        self.assertFalse(self.go("supply_mv", 12_000).checks[-1]["ok"], "no period listed: the bound alone")
        self.assertFalse(self.go("supply_mv", None).checks[-1]["ok"])



class Lead0148(unittest.TestCase):
    """fw-m4 / emu (73a8d45a kd, 28 Dec): T-B10-55 at 48 ksps keyed: the DUC topped up 10 ms at the key (duc.feed
    ahead), and the reason-17 spans named."""

    def test_topup_on_the_emulator_only(self):
        from unittest import mock
        from testbench import t_0142 as Z
        calls = []
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["duc.feed"]})
        c.fixture = lambda fx, **kw: calls.append((fx, kw)) or {"t_us": 1}
        with mock.patch.object(Z, "is_model", lambda e: False), mock.patch("testbench.core.is_model", lambda e: False):
            Z.lead_topup(c, "[DDC0 48 ksps]")
        self.assertEqual(calls, [("duc.feed", {"ahead": Z.LEAD_TOPUP, "spacing_us": Z.TOPUP_SPACING_US})])
        self.assertEqual(Z.LEAD_TOPUP * 1.25, 10.0, "10 ms at 192 ksps")
        calls.clear()
        with mock.patch("testbench.core.is_model", lambda e: True):
            Z.lead_topup(c, "[x]")
        self.assertEqual(calls, [], "the model unchanged")

    def test_reason17_named(self):
        from unittest import mock
        from testbench import t_0142 as Z
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        w = mock.MagicMock()
        w.pushes = [(1.0, 0x80), (1.2, 17), (1.5, 0x80), (2.5, 17)]
        Z.reason17_info(c, w, 1.0, 2.0, "[t]")
        self.assertIn("1 of 3 STREAM_STATUS pushes", c.checks[-1]["detail"])



class LagLowerBound(unittest.TestCase):
    """emu 0b86cc4f / fw-m4 (28 Dec): on the drive DAC's 0 (the image's RF off in the emulator keying build, early by
    microseconds) the lag is judged against t_step plus a stated 50 us: 2.33 ms a fail; key.log's rf list plainly."""

    def go(self, lower, m_us):
        from testbench import t_emu_a3 as A
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        ev = [{"kind": "tr", "t_us": m_us, "value": 0}]
        A.lag_step_check(c, ev, [10_000], 30_000, 0, "the note", judged=True, lower=lower)
        return c

    def test_dac0_over_t_step_and_margin_fails(self):
        c = self.go(True, 10_000 + 30_000 + 2_330)
        self.assertFalse(c.checks[-1]["ok"])
        self.assertIn("+ 50 us for the drive DAC's 0", c.checks[-1]["detail"])
        self.assertIn("1 of 1 paired unkeys over the bound", c.checks[-1]["detail"])

    def test_dac0_inside_the_margin_passes(self):
        self.assertTrue(self.go(True, 10_000 + 30_000 + 1_040).checks[-1]["ok"])
        self.assertFalse(self.go(True, 10_000 + 30_000 + 1_060).checks[-1]["ok"])

    def test_the_image_s_rf_off_judged_plainly(self):
        self.assertFalse(self.go(False, 10_000 + 30_000 + 1_040).checks[-1]["ok"])



class TrBack(unittest.TestCase):
    """987f7d80 (28 Dec): T and R back timed from its own write by seq, not rf.log's tr (the four lines' last change)."""

    def test_command_and_back(self):
        from testbench import trace as TR
        ev, q = [], 0
        for i, pin in enumerate(("PF4", "PF6", "PC7", "PH11")):  # off RX over 11 us
            q += 1
            ev.append({"seq": q, "t_us": 1_000 + i * 4, "kind": "gpio", "pin": pin, "level": 1 - TR.TR_RX[pin]})
        for i, pin in enumerate(("PF4", "PF6", "PC7", "PH11")):  # back from 21 000 us on
            q += 1
            ev.append({"seq": q, "t_us": 21_000 + i * 4, "kind": "gpio", "pin": pin, "level": TR.TR_RX[pin]})
        cmd, back = TR.tr_command_and_back(ev, 500)
        self.assertEqual((cmd, back), (1_012, 21_000), "gate 527 F1 (a): the last command, then the first back")
        self.assertEqual(TR.tr_command_and_back(ev, 25_000), (None, None))

    def test_chain_a_bit_later(self):
        """Chain A's T/R bit written ~42 us after the lines: the command is the frame; its fall a return."""
        from testbench import trace as TR
        ev = []
        for i, pin in enumerate(("PF4", "PF6", "PC7", "PH11")):
            ev.append({"seq": 1 + i, "t_us": 1_000 + i * 4, "kind": "gpio", "pin": pin, "level": 1 - TR.TR_RX[pin]})
        ev += frame(10, 1_042, 0x81)
        ev += frame(20, 21_030, 0x01)  # the bit's fall first
        for i, pin in enumerate(("PF4", "PF6", "PC7", "PH11")):
            ev.append({"seq": 30 + i, "t_us": 21_040 + i * 4, "kind": "gpio", "pin": pin, "level": TR.TR_RX[pin]})
        self.assertEqual(TR.tr_command_and_back(ev, 500), (1_042, 21_030))



def frame(seq, t, byte):
    return [{"seq": seq, "t_us": t, "kind": "gpio", "pin": "PA11", "level": 0},
            {"seq": seq + 1, "t_us": t, "kind": "spi_byte", "bus": "SPI1", "data": f"{byte:02x}"},
            {"seq": seq + 2, "t_us": t, "kind": "gpio", "pin": "PA11", "level": 1}]


class SettleBeforeRf(unittest.TestCase):
    """Gate (28 Dec, the early end_us): RF on no earlier than t_settle after the last relay command (chain A's
    low-pass bits changed, by seq), no tolerance."""

    def trace(self):
        return frame(1, 1_000, 0x01) + frame(4, 2_000, 0x04) + frame(7, 2_100, 0x84)  # LPF change at 2 000, T/R at 2 100

    def test_last_relay_command(self):
        from testbench import trace as TR
        self.assertEqual(TR.last_relay_command(self.trace(), 30_000), 2_100,
                         "gate 527 F1 (b): the T/R bit set is a relay command (the strict side)")
        self.assertEqual(TR.last_relay_command(self.trace(), 2_050), 2_000, "a band frame")
        self.assertIsNone(TR.last_relay_command(self.trace(), 1_500))
        line = [{"seq": 20, "t_us": 2_300, "kind": "gpio", "pin": "PF6", "level": 1}]
        self.assertEqual(TR.last_relay_command(self.trace() + line, 30_000), 2_300, "a T/R line off RX")

    def run_(self, rf_on):
        from unittest import mock
        from testbench import t_emu_a3 as A
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        c.trace_file = "x"
        with mock.patch("testbench.emu_sensors.on_emulator", lambda ctx: True), \
                mock.patch("testbench.emu_sensors.trace_events", lambda ctx: self.trace()), \
                mock.patch("testbench.t_m3_rfpath.t_settle_us", lambda ctx: 20_000):
            A.settle_before_rf(c, "case", [{"kind": "rf", "t_us": rf_on, "value": 1}])
        return c.checks[-1]

    def test_judged_no_tolerance(self):
        self.assertTrue(self.run_(23_000)["ok"])
        self.assertTrue(self.run_(22_100)["ok"], "exactly t_settle from the T/R bit's frame")
        k = self.run_(22_089)
        self.assertFalse(k["ok"], "11 us early")
        self.assertIn("1 early", k["detail"])



class ElementEnd(unittest.TestCase):
    """e7793681 (29 Dec): forward and reverse cleared at a CW element's end (while_keyed follows the key, not the
    element), forward first."""

    def test_cleared_forward_first(self):
        from unittest import mock
        from testbench import t_m3_caps as C
        got = []
        c = mock.Mock()
        c.fixture = lambda fx, **kw: got.append((fx, kw))
        C.element_end(c)
        self.assertEqual(got, [("sensor.set", dict(name="fwd_power_mw", value=0, while_keyed=True)),
                               ("sensor.set", dict(name="rev_power_mw", value=0, while_keyed=True))])
        self.assertEqual(C.SWR_10, dict(fwd_power_mw=10_000, rev_power_mw=0))



class ElementRf(unittest.TestCase):
    """Gate (1), 29 Dec: a keyer-fed element's RF from cw.log's mark, not the drive word."""

    def test_from_cw_log(self):
        from testbench import t_m3_caps as C
        ent = [{"t_us": 1_000, "mark": 1, "n": 5}, {"t_us": 401_000, "mark": 0, "n": 5},
               {"t_us": 900_000, "mark": 1, "n": 6}]
        on, off, src = C.element_rf(ent, [(2_000, 682), (3_500, 0)], 0, 500_000)
        self.assertEqual((on, off), (1_000, 401_000), "the drive's 0 at 3.5 ms is not RF off")
        self.assertIn("cw.log", src)

    def test_open_and_none(self):
        from testbench import t_m3_caps as C
        self.assertEqual(C.element_rf([{"t_us": 1_000, "mark": 1, "n": 5}], [], 0, 9_000)[:2], (1_000, None))
        self.assertEqual(C.element_rf([], [], 0, 9_000)[:2], (None, None))

    def test_drive_without_cw_log(self):
        from testbench import t_m3_caps as C
        on, off, src = C.element_rf(None, [(2_000, 682), (3_500, 0)], 0, 9_000)
        self.assertEqual((on, off), (2_000, 3_500))
        self.assertIn("drive 0", src)


if __name__ == "__main__":
    unittest.main()
