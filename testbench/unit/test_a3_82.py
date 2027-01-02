"""T-A3-82 (0147, A3.6 "Stall while keyed") on a fake cpu.stall, in the shape agreed with emu on 22 Dec (emu
a2fd7e73): the arguments per case, one cycle's judgement from the record, hw.trace, the log and the registers after
the start, the tally per case and KEYED_TIMEOUT, the missed arms, and the row's flow. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import random
import unittest
from unittest import mock

from testbench import core, t_a3_82 as S

S0 = 10_000_000  # S, the stall's start
PB = S0 + 8_000  # PB14 low 8 ms after S
RESET = PB + 4_000  # the reset 4 ms after PB14 low


def ctx(fixtures=("cpu.stall", "hw.trace"), **params):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    c.params.update(params)
    return c


def rec(**kw):
    r = {"state": "fired", "stall_t_us": S0, "pb14_low_t_us": PB, "reset_t_us": RESET,
         "last_hp_read_t_us": S0 - 3_000, "release_t_us": None, "fpga_cmds_after_pb14": {"0x04": 7},
         "fpga_reads_after_pb14": 7}
    r.update(kw)
    return r


def gpio(t, pin, level):
    return {"kind": "gpio", "t_us": t, "pin": pin, "level": level}


def events(extra=()):
    """Keyed (T/R at TX, chain A 0x90) before S; PB14 low at PB; the reset; the start's order: channels 1, 2, 7, 8
    at 0, PB14 released, the frame."""
    ev = [gpio(S0 - 50_000, p, v) for p, v in (("PF4", 0), ("PF6", 1), ("PC7", 1), ("PH11", 1))]
    ev += [{"kind": "spi_byte", "bus": "SPI1", "t_us": S0 - 49_000, "data": "90"},
           gpio(S0 - 48_999, "PA11", 0), gpio(S0 - 48_998, "PA11", 1),
           gpio(PB, "PB14", 0), {"kind": "boot", "t_us": RESET}]
    ev += [{"kind": "pa_dac", "t_us": RESET + 100 + c, "channel": c, "value": 0} for c in (1, 2, 7, 8)]
    ev += [gpio(RESET + 500, "PB14", 1), {"kind": "fpga_frame", "t_us": RESET + 600}]
    return sorted(ev + list(extra), key=lambda e: e["t_us"])


LOG = ["start after power-on", "x", S.STALL_LINE, "start after reset software", "fault 19 keyed-stall hp"]
REGS = {"fault_code": 19, "drop": 5, "armed": False, "arm_state": 0x0E00}


def judge(case="a", r=None, ev=None, log=LOG, regs=REGS, kt=500):
    return S.judge_cycle(r or rec(), events() if ev is None else ev, kt, case, log, regs)


class Args(unittest.TestCase):
    def test_per_case(self):
        rng = random.Random(1)
        a = S.stall_args("a", rng, 500)
        self.assertEqual(set(a), {"within_us", "on_hp", "delay_us"})
        self.assertTrue(0 <= a["delay_us"] <= 9_999 and a["on_hp"] == 3)
        b = S.stall_args("b", rng, 500)
        self.assertEqual(b["release_on"], "pb14_low")
        self.assertTrue(0 <= b["release_after_us"] <= 9_000)
        e = S.stall_args("e", rng, 500)
        self.assertEqual((e["mode"], e["exception"]), ("handler", 56))
        self.assertEqual(S.stall_args("idle", rng, 100)["for_us"], 200_000)
        h = S.stall_args("hang", rng, 500)
        self.assertNotIn("on_hp", h)
        self.assertTrue(250_000 <= h["in_us"] <= 259_999)

    def test_the_phase_is_random(self):
        rng = random.Random(2)
        self.assertGreater(len({S.stall_args("a", rng, 500)["delay_us"] for _ in range(20)}), 10)


class Cycle(unittest.TestCase):
    def test_a_good_cycle_passes(self):
        r = judge()
        self.assertTrue(all(ok for ok, _ in r.values()), r)
        self.assertEqual(set(r), {"pb14", "outputs", "fpga", "reset", "log", "order", "fault", "drop", "arm"})
        self.assertEqual(r["pb14"][1], "PB14 low 8.000 ms after S, bound 20.000 ms")

    def test_pb14_bound_is_the_earlier_of_the_two(self):
        # the last packet acted on long before S: KEYED_TIMEOUT 100 ms + 20 ms from it falls before S + 20 ms
        r = judge(r=rec(last_hp_read_t_us=S0 - 115_000), kt=100)
        self.assertFalse(r["pb14"][0], r["pb14"])
        self.assertIn("bound 5.000 ms", r["pb14"][1])
        self.assertFalse(judge(r=rec(pb14_low_t_us=S0 + 20_001))["pb14"][0])

    def test_pb14_from_the_trace_when_the_record_has_none(self):
        self.assertTrue(judge(r=rec(pb14_low_t_us=None))["pb14"][0])
        r = judge(r=rec(pb14_low_t_us=None), ev=[e for e in events() if e.get("pin") != "PB14"])
        self.assertFalse(r["pb14"][0])

    def test_outputs_after_pb14_fail(self):
        for extra, word in (([{"kind": "pa_dac", "t_us": PB + 100, "channel": 1, "value": 5}], "PA DAC channel 1"),
                            ([gpio(PB + 200, "PF6", 0)], "T/R PF6"),
                            ([{"kind": "spi_byte", "bus": "SPI1", "t_us": PB + 300, "data": "10"},
                              gpio(PB + 301, "PA11", 0), gpio(PB + 302, "PA11", 1)], "chain A frame 0x10")):
            r = judge(ev=events(extra))
            self.assertFalse(r["outputs"][0], word)
            self.assertIn(word, r["outputs"][1])

    def test_fpga_commands_other_than_reads_fail(self):
        self.assertFalse(judge(r=rec(fpga_cmds_after_pb14={"0x04": 7, "0x01": 1}))["fpga"][0])
        self.assertFalse(judge(r=rec(fpga_cmds_after_pb14=None))["fpga"][0], "no count: not shown")
        self.assertTrue(judge(r=rec(fpga_cmds_after_pb14={}, fpga_reads_after_pb14=0))["fpga"][0])

    def test_b_judges_the_dac_alone(self):
        r = judge("b", ev=events([gpio(PB + 200, "PF6", 0)]))
        self.assertNotIn("outputs", r)
        self.assertNotIn("fpga", r)
        self.assertTrue(r["dac"][0], r)
        r = judge("b", ev=events([{"kind": "pa_dac", "t_us": PB + 100, "channel": 2, "value": 9}]))
        self.assertFalse(r["dac"][0])

    def test_reset_late_or_missing_fails(self):
        self.assertFalse(judge(r=rec(reset_t_us=PB + 10_001))["reset"][0])
        self.assertFalse(judge(r=rec(reset_t_us=None))["reset"][0])

    def test_log_order_fault_drop_arm(self):
        self.assertFalse(judge(log=["start after power-on", "restart: stop other", "start after reset"])["log"][0])
        r = judge(ev=[e for e in events() if not (e.get("kind") == "pa_dac" and e["channel"] == 7)])
        self.assertFalse(r["order"][0])
        self.assertIn("not written 0 before: [7]", r["order"][1])
        late = [dict(e, t_us=RESET + 900) if e.get("kind") == "pa_dac" and e["channel"] == 8 else e for e in events()]
        self.assertFalse(judge(ev=late)["order"][0], "channel 8 after PB14's release")
        self.assertFalse(judge(regs=dict(REGS, fault_code=17))["fault"][0])
        self.assertFalse(judge(log=LOG[:-1])["fault"][0], "no keyed-stall hp or tick entry")
        self.assertTrue(judge(log=LOG[:-1] + ["fault 19 keyed-stall tick"])["fault"][0])
        self.assertFalse(judge(regs=dict(REGS, drop=0))["drop"][0])
        self.assertFalse(judge(regs=dict(REGS, armed=True))["arm"][0])
        self.assertFalse(judge(regs=dict(REGS, armed=None))["arm"][0], "no answer: not shown refused")


class TallyChecks(unittest.TestCase):
    def test_one_check_per_point(self):
        c = ctx()
        t = S.Tally("(a) KT 500")
        t.add(1, judge())
        t.add(2, judge(regs=dict(REGS, drop=0)))
        t.checks(c)
        names = [k["name"] for k in c.checks]
        self.assertEqual(len(names), 9)
        bad = [k for k in c.checks if not k["ok"]]
        self.assertEqual(len(bad), 1)
        self.assertEqual(bad[0]["name"], "(a) KT 500: TX_ARM_STATE drop reason 5 RESET")
        self.assertEqual(bad[0]["detail"], "1 of 2 cycles; cycle 2: TX_ARM_STATE drop reason 0")


class Cycles(unittest.TestCase):
    def run_cycles(self, recs, case="a", n=2):
        c = ctx()
        it = iter(recs)
        calls = []

        def stall(ctx_, case_, kt, rng):
            calls.append(case_)
            r = next(it)
            if isinstance(r, Exception):
                raise r
            return r
        with mock.patch.object(S, "keyed_stall", stall), \
                mock.patch.object(S, "hang_stall", lambda c_, kt, rng: stall(c_, "hang", kt, rng)), \
                mock.patch.object(S, "log_texts", lambda c_: []), mock.patch.object(S, "trace_events", lambda c_: []), \
                mock.patch.object(S, "after_regs", lambda c_: REGS), mock.patch.object(S, "restart", lambda *a: None), \
                mock.patch.object(S, "judge_cycle", lambda *a: {"reset": (True, "ok")}):
            S.stall_cycles(c, case, 500, random.Random(0), n, "(x)")
        return c, calls

    def test_misses_are_run_again(self):
        c, calls = self.run_cycles([rec(state="missed"), rec(), rec()])
        self.assertEqual(len(calls), 3)
        self.assertEqual(c.checks[0]["detail"], "2 of 2 cycles")
        self.assertTrue(any("not fired (missed)" in n for n in c.notes))

    def test_three_misses_in_a_row_are_a_runner_fault(self):
        with self.assertRaises(core.RunnerFault):
            self.run_cycles([rec(state="missed")] * 3)

    def test_handler_mode_refused_is_a_part(self):
        c, _ = self.run_cycles([core.Skip("mode handler not offered")], case="e")
        self.assertTrue(any("handler mode refused" in p for p in c.parts))
        self.assertFalse(c.checks)

    def test_b_cycles_whose_release_came_late_are_named(self):
        c, _ = self.run_cycles([rec(release_t_us=RESET + 1), rec(release_t_us=PB + 3_000)], case="b")
        info = [k for k in c.checks if k["name"].startswith("information")]
        self.assertEqual(info[0]["detail"], "cycles [1] of 2")


class Row(unittest.TestCase):
    def test_skip_without_cpu_stall(self):
        with self.assertRaises(core.Skip) as e:
            S.t_a3_82(ctx(("hw.trace",)))
        self.assertIn("needs cpu.stall", str(e.exception))

    def test_cases_and_timeouts(self):
        c = ctx(a3_82_runs=2)
        got = []
        with mock.patch.object(S, "stall_cycles", lambda c_, case, kt, rng, n, label: got.append((case, kt, n))), \
                mock.patch.object(S, "idle_cases", lambda c_, kt, rng, n, label: got.append(("idle", kt, n))), \
                mock.patch.object(S, "clear_case", lambda c_, kt, label: got.append(("c", kt))), \
                mock.patch.object(S, "duty_case", lambda c_, kt, rng, label: got.append(("f", kt))), \
                mock.patch.object(S, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c_, h: got.append("tx_path") or True):
            S.t_a3_82(c)
        self.assertEqual(got, ["tx_path", ("a", 500, 2), ("b", 500, 2), ("c", 500), ("hang", 500, 2), ("idle", 500, 2),
                               ("e", 500, 2), ("f", 500), ("a", 100, 2), ("b", 100, 2), ("c", 100), ("hang", 100, 2),
                               ("idle", 100, 2), ("e", 100, 2), ("f", 100)])
        got.clear()
        c = ctx(a3_82_cases="f")
        with mock.patch.object(S, "duty_case", lambda c_, kt, rng, label: got.append(("f", kt))), \
                mock.patch.object(S, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c_, h: False):
            S.t_a3_82(c)
        self.assertEqual(got, [], "TX locked and no set taken: (f) not run")
        self.assertTrue(c.no_pass)
        self.assertTrue(all("TX locked" in p for p in c.parts), c.parts)
        got.clear()
        with mock.patch.object(S, "stall_cycles", lambda c_, case, kt, rng, n, label: got.append(case)):
            S.t_a3_82(ctx(a3_82_cases="a"))
        self.assertEqual(got, ["a", "a"])


class IdleAndClear(unittest.TestCase):
    def test_idle_nothing_from_the_backstop(self):
        c = ctx()
        seq = iter([(rec(reset_t_us=None), ["x"]), (rec(reset_t_us=None), [])])
        with mock.patch.object(S, "idle_stall", lambda *a: next(seq)):
            S.idle_cases(c, 500, random.Random(0), 2, "(d)")
        self.assertTrue(c.checks[0]["ok"], c.checks)
        c = ctx()
        seq = iter([(rec(reset_t_us=None), ["fault 19 keyed-stall tick"])])
        with mock.patch.object(S, "idle_stall", lambda *a: next(seq)):
            S.idle_cases(c, 500, random.Random(0), 1, "(d)")
        self.assertFalse(c.checks[0]["ok"])

    def test_clear_case(self):
        from testbench import t_m3_caps
        ev = [gpio(1_000, "PF6", 1), gpio(1_000, "PB14", 1)]
        rates = []
        c = ctx()
        with mock.patch.object(S, "no_stall", lambda c_, kt: (ev, ["start after x"], 2, [990.0])), \
                mock.patch.object(t_m3_caps, "flood_rates", lambda c_, r: rates.append(r)):
            S.clear_case(c, 500, "(c)")
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertEqual(c.parts, [], "the loads are run: (c) whole")
        self.assertEqual(rates, [[990.0]], "the flood's rate judged as T-A3-13's")
        c = ctx()
        with mock.patch.object(S, "no_stall", lambda c_, kt: (ev + [gpio(2_000, "PB14", 0)], ["keyed-stall hp"], 4, [])), \
                mock.patch.object(t_m3_caps, "flood_rates", lambda c_, r: None):
            S.clear_case(c, 500, "(c)")
        self.assertEqual(sum(not k["ok"] for k in c.checks), 3)

    def test_no_stall_runs_the_loads_in_order(self):
        """T-A3-81's load (the DUC feed, ahead before the key) and T-A3-13's flood (from keyed on, through the keyed
        timeout); the HP keepalives stop while both go on; TX_STATE read after the flood."""
        from contextlib import contextmanager
        from testbench import t_0142, t_atu, t_b10_more, t_m3_caps
        order = []

        def cm(name, ret=None):
            @contextmanager
            def f(*a, **k):
                order.append(f"{name} on")
                yield ret
                order.append(f"{name} off")
            return f
        h = mock.MagicMock()
        h.recv.side_effect = lambda s, *a: order.append(f"recv {s:g}")
        h.write.side_effect = lambda pairs, *a: order.append(f"write {pairs}")
        o = mock.MagicMock()
        o.set.side_effect = lambda **k: order.append(f"set {k}")
        fl = mock.MagicMock(mbps=950.0)
        with mock.patch.object(S, "Host", cm("host", h)), mock.patch.object(S, "trace_restart", lambda c_: None), \
                mock.patch.object(S, "trace_events", lambda c_: []), mock.patch.object(S, "log_texts", lambda c_: []), \
                mock.patch.object(t_b10_more, "armed_owner", lambda c_, h_: o), \
                mock.patch.object(t_m3_caps, "iq_feed", cm("feed")), mock.patch.object(t_m3_caps, "Flood", cm("flood", fl)), \
                mock.patch.object(t_0142, "RadioKeepalive", cm("hp")), \
                mock.patch.object(t_m3_caps, "wait_keyed", lambda *a: order.append("keyed") or True), \
                mock.patch.object(t_atu, "read", lambda h_, reg: order.append("TX_STATE") or (2 << 16)):
            ev, log, reason, rates = S.no_stall(ctx(), 100)
        self.assertEqual((reason, rates), (2, [950.0]))
        self.assertEqual(order[:2], ["host on", "write [(517, 100)]"])
        self.assertEqual(order[2:], ["feed on", "hp on", "recv 0.5", "set {'ptt': True}", "keyed", "hp off",
                                     "flood on", "hp on", "recv 2", "hp off", "recv 0.3", "flood off", "feed off",
                                     "TX_STATE", "host off"])


class DrdyRfOff(unittest.TestCase):
    """Gate's item 8 (DRDY storm): in case (e) RF off within 20 ms of the stall's start."""

    REC = {"stall_t_us": 100_000, "pb14_low_t_us": 115_000, "reset_t_us": 120_000, "last_hp_read_t_us": 99_000}

    def res(self, events, rf_offs=None, case="e"):
        return S.judge_cycle(self.REC, events, 500, case, [], {}, rf_offs)

    def test_drive_zero_in_bound(self):
        ev = [{"seq": 1, "t_us": 90_000, "kind": "pa_dac", "channel": 1, "value": 0},  # before S: not counted
              {"seq": 2, "t_us": 104_000, "kind": "pa_dac", "channel": 1, "value": 0}]
        ok, d = self.res(ev)["rf_off"]
        self.assertTrue(ok, d)
        self.assertIn("4.0 ms", d)

    def test_dac_reset_late_fails(self):
        ev = [{"seq": 1, "t_us": 121_000, "kind": "gpio", "pin": "PB14", "level": 0}]
        ok, d = self.res(ev)["rf_off"]
        self.assertFalse(ok, d)
        self.assertIn("PB14", d)

    def test_rf_log_first(self):
        ok, d = self.res([], [110_000])["rf_off"]
        self.assertTrue(ok)
        self.assertIn("rf.log", d)
        self.assertFalse(self.res([])["rf_off"][0], "none found fails")

    def test_only_case_e(self):
        self.assertNotIn("rf_off", self.res([], case="a"))


class DutyPoints(unittest.TestCase):
    """(f), gate's item 8: the points under cpu.stall's duty form."""

    def test_args(self):
        a = S.duty_args(15.0)
        self.assertEqual((a["mode"], a["exception"], a["duty_us"], a["period_us"], a["for_us"]),
                         ("handler", 56, 930, 1111, 15_000_000))
        self.assertEqual(S.duty_args(15.0, 0.168)["duty_us"], 924)
        self.assertEqual(S.duty_of(0.19), 900)

    def test_duty_form_keys_only(self):
        """emu, 30 Dec: the duty form refused within_us; the duty arm holds only the duty form's keys."""
        for a in (S.duty_args(15.0), S.duty_args(10.0, 0.168)):
            self.assertLessEqual(set(a), S.DUTY_KEYS)
            for k in ("within_us", "release_on", "release_after_us", "delay_us"):
                self.assertNotIn(k, a)
            self.assertEqual(sum(k in a for k in ("at_us", "in_us", "on_hp")), 1, "one start")
            self.assertEqual(sum(k in a for k in ("for_us", "release_at_us")), 1, "one end")

    def test_floor_share_param(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        c.params = {}
        self.assertEqual(S.floor_share(c), 0.163)
        c.params = {"a3_82_floor_share": "0.168"}
        self.assertEqual(S.floor_share(c), 0.168)
        c.params = {"a3_82_floor_share": 2}
        self.assertEqual(S.floor_share(c), 1.0)

    def test_duty_s_clamped(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        c.params = {"a3_82_duty_s": 40}
        self.assertEqual(S.duty_s(c), 20.0)
        c.params = {}
        self.assertEqual(S.duty_s(c), 15.0)

    def test_trip(self):
        ev = [{"kind": "rf", "t_us": 100, "value": 0}, {"kind": "rf", "t_us": 9_000, "value": 0}]
        self.assertTrue(S.trip_point(ev, 1_000)[0])
        self.assertFalse(S.trip_point([{"kind": "rf", "t_us": 11_100, "value": 0}], 1_000)[0], "10.1 ms")
        self.assertFalse(S.trip_point(ev, None)[0])

    def test_kt(self):
        self.assertTrue(S.kt_point(510_000, 0, "net.log's arrival", 500)[0])
        self.assertFalse(S.kt_point(510_001, 0, "net.log's arrival", 500)[0])
        self.assertFalse(S.kt_point(499_000, 0, "net.log's arrival", 500)[0], "before KEYED_TIMEOUT")
        self.assertTrue(S.kt_point(499_000, 0, "the bench's mark", 500)[0], "the mark: the upper bound only")
        self.assertTrue(S.kt_point(112_000, 0, "the bench's mark", 100)[0], "a tick more")
        self.assertFalse(S.kt_point(None, 0, "net.log's arrival", 500)[0])

    def test_reset(self):
        self.assertTrue(S.reset_point([{"kind": "boot", "t_us": 10}], 100, b"\x02", [])[0], "a boot before the load")
        self.assertFalse(S.reset_point([{"kind": "reset", "t_us": 200}], 100, b"\x02", None)[0])
        self.assertFalse(S.reset_point([], 100, b"\x03", None)[0], "a watchdog cause")
        self.assertFalse(S.reset_point([], 100, None, [{"line": "IWDG reset"}])[0])
        self.assertTrue(S.reset_point([], 100, b"\x03", [], b"\x03")[0], "3 standing from an earlier case's reset")
        self.assertFalse(S.reset_point([], 100, b"\x03", [], b"\x02")[0], "turned to 3 under the load")
        self.assertFalse(S.reset_point([{"kind": "reset", "t_us": 200}], 100, b"\x03", [], b"\x03")[0],
                         "3 standing, hw.trace judges")

    def test_trip_drive_and_pb14(self):
        """N1: RF off the first of rf.log rf 0, drive 0, PB14 low."""
        dw = [{"kind": "pa_dac", "channel": 1, "value": 0, "t_us": 4_000}]
        ok, d = S.trip_point([{"kind": "rf", "t_us": 20_000, "value": 0}], 1_000, dw)
        self.assertTrue(ok)
        self.assertIn("drive word 0", d)
        pb = [{"kind": "gpio", "pin": "PB14", "level": 0, "t_us": 6_000}]
        ok, d = S.trip_point([], 1_000, pb)
        self.assertTrue(ok)
        self.assertIn("PB14", d)
        self.assertEqual(S.first_rf_off([{"kind": "rf", "t_us": 500, "value": 0}], 1_000, dw), (4_000, "the drive word 0 (hw.trace)"))

    def test_rf_on(self):
        """Gate 547 N1: RF on at the SWR word and an rf 1 between the new edge and t_last."""
        ev = [{"kind": "rf", "t_us": 100, "value": 1}, {"kind": "rf", "t_us": 1_005, "value": 0},
              {"kind": "rf", "t_us": 2_100, "value": 1}]
        self.assertTrue(S.rf_on_point(ev, 1_000, 2_000, 3_000)[0])
        self.assertFalse(S.rf_on_point(ev[1:], 1_000, 2_000, 3_000)[0], "no rf before the word")
        self.assertFalse(S.rf_on_point(ev[:2], 1_000, 2_000, 3_000)[0], "no rf 1 after the new edge")
        self.assertFalse(S.rf_on_point(ev, 1_000, 2_000, 2_050)[0], "rf 1 after t_last")
        self.assertFalse(S.rf_on_point(ev, None, 2_000, 3_000)[0])
        self.assertFalse(S.rf_on_point(ev + [{"kind": "rf", "t_us": 2_500, "value": 0}], 1_000, 2_000, 3_000)[0],
                         "on and off again before t_last (gate 548 N1)")
        off = [{"kind": "rf", "t_us": 100, "value": 0}] + ev[2:]
        self.assertIn("RF not on at the SWR word", S.rf_on_point(off, 1_000, 2_000, 3_000)[1])

    def duty(self, **kw):
        d = {"state": "ended", "holds": 13_500, "periods": 13_501, "held_share": 0.8101, "start_t_us": 1_000,
             "end_t_us": 16_000_000, "end_by": "for"}
        d.update(kw)
        return {"duty": d}

    def test_load(self):
        """Gate 546 F1: the load in force at the judged points, from the duty record."""
        pts = {"the first retune": 2_000, "the SWR word applied": 9_000_000, "the keyed timeout's RF off": 15_400_000}
        self.assertTrue(S.load_point(self.duty(), pts)[0])
        self.assertTrue(S.load_point(self.duty(state="fired", end_t_us=None), pts)[0], "still holding at the read")
        for kw, why in ((dict(state="missed"), "missed"), (dict(state="armed"), "armed"),
                        (dict(holds=100), "holds"), (dict(held_share=0.5), "held_share"),
                        (dict(end_t_us=15_000_000), "window ends before the KT's RF off"),
                        (dict(start_t_us=3_000), "starts after the first retune"), (dict(state="ended", end_t_us=None), "no end")):
            self.assertFalse(S.load_point(self.duty(**kw), pts)[0], why)
        self.assertFalse(S.load_point(self.duty(), dict(pts, **{"the keyed timeout's RF off": None}))[0], "not found")
        self.assertFalse(S.load_point({"duty": None}, pts)[0])
        self.assertIn("no duty field", S.load_point({}, pts)[1])

    def test_swr_level_named(self):
        """Gate on f82g: forward and reverse set, the ratio above S2 computed from them."""
        g = (S.SWR_TRIP[1] / S.SWR_FWD[1]) ** 0.5
        self.assertAlmostEqual((1 + g) / (1 - g), S.SWR_RATIO)
        self.assertGreater(S.SWR_RATIO, S.SWR_S2)
        from testbench.encodings import pwr2
        self.assertEqual(int.from_bytes(pwr2()[4:8], "big"), int(S.SWR_S2 * 1000), "tb's simulated S2")
        self.assertGreater(S.SWR_FWD[1], 1_000, "forward above P_min")

    def test_trip_credited_only_before_the_reset(self):
        """Gate on f82g: an RF off at or after tb's own reset of the words is never credited (the 120 to 136 ms were
        tb's window ending); no RF off before the reset a fail named so; RF not on: no verdict."""
        late = [{"kind": "rf", "t_us": 31_300, "value": 0}]  # 0.3 ms after the reset at 31 000
        ok, d = S.trip_point(late, 1_000, [], t_reset=31_000)
        self.assertFalse(ok)
        self.assertIn("no RF off before tb's reset of the words", d)
        self.assertIn("not credited", d)
        ok, d = S.trip_point([], 1_000, [], t_reset=31_000)
        self.assertFalse(ok)
        self.assertIn("no RF off before", d)
        self.assertTrue(S.trip_point([{"kind": "rf", "t_us": 8_000, "value": 0}], 1_000, [], t_reset=31_000)[0])
        self.assertIsNone(S.trip_point([], None, [], t_reset=31_000, rf_on=False)[0])

    def test_swr_row_active(self):
        """Gate 574 F1 (spec 32b32083): only no S2 in force and a forward word sent at or under P_min are parts; with
        tb's set in force and keyed, forward or reverse invalid, or TLM_SWR 0 with both valid and the forward above
        P_min, are the image failing open."""
        from testbench.t_m3_caps import swr_row_active
        self.assertEqual(swr_row_active(3000, 0b11, 1000, 10_000)[0], "active")
        for args, want, why in (((0, 0b11, 1000, 10_000), "part", "(1)"), ((None, 0b11, 1000, 10_000), "part", "(1)"),
                                ((3000, 0b11, 0, 1_000), "part", "(3) forward sent"),
                                ((3000, 0b01, 1000, 10_000), "fail", "(2)"), ((3000, None, 1000, 10_000), "fail", "(2)"),
                                ((3000, 0b10, 0, 10_000), "fail", "(2)"),
                                ((3000, 0b11, 0, 10_000), "fail", "(3) TLM_SWR")):
            v, d = swr_row_active(*args)
            self.assertEqual(v, want, (args, d))
            self.assertIn(why, d)

    def test_swr_invalid_reading_fails_before_any_part(self):
        """Gate 579 F1 (spec 604f2bc3): a power invalid is 'fail' whatever S2 or the forward word: LIMIT_SWR 0 with
        SENSOR_VALID 0b01, a low forward word with SENSOR_VALID 0b10, both, and SENSOR_VALID not read."""
        from testbench.t_m3_caps import swr_row_active
        for args in ((0, 0b01, 1000, 10_000), (3000, 0b10, 1000, 1_000), (None, 0b00, 0, 500), (0, None, 0, 10_000)):
            v, d = swr_row_active(*args)
            self.assertEqual(v, "fail", (args, d))
            self.assertIn("(2)", d)
        self.assertEqual(swr_row_active(0, 0b11, 0, 10_000)[0], "part", "(3)'s TLM_SWR as before: a part beside (1)")

    def outcome(self, pre, t2=0):
        from testbench.t_m3_caps import swr_outcome
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        calls = []
        r = swr_outcome(c, "x", pre, lambda: calls.append(1) or t2)
        return r, c, calls

    def test_swr_outcome(self):
        """active: on; part: a part, no pass; fail with FAULT_CODE 9 and unkeyed: the reaction judged and the next key
        refused (a key that comes back keyed fails); fail otherwise: the image fails open, a failed check."""
        r, c, calls = self.outcome(("active", "d", 0, 1))
        self.assertTrue(r)
        self.assertEqual((c.checks, c.parts, calls), ([], [], []))
        r, c, calls = self.outcome(("part", "(1) no P-PWR-2 SWR row", 0, 1))
        self.assertFalse(r)
        self.assertTrue(c.no_pass)
        self.assertIn("precondition: SWR row not active", c.parts[0])
        self.assertEqual(c.checks, [])
        lim, bit = 0x09040000, 1 << 25  # reason 4, limit id 9; LIMIT_STATUS bit 16 + 9
        for ts in (lim, 0x00050000):  # by LIMIT_SENSOR, or by the fault, whichever first
            r, c, calls = self.outcome(("fail", "(2) SENSOR_VALID 0x1", 9, ts, bit), t2=ts)
            self.assertFalse(r)
            self.assertEqual(calls, [1])
            self.assertEqual([x["ok"] for x in c.checks], [True, True])
            self.assertIn("SENSOR_IMPLAUSIBLE entered, the LIMIT_SENSOR trip", c.checks[0]["name"])
            self.assertIn("the next key refused", c.checks[1]["name"])
        r, c, calls = self.outcome(("fail", "(2)", 9, 0x00050000, 0))
        self.assertIn("the fault without the limit trip", c.checks[0]["detail"], "gate review 585 F1, named")
        r, c, calls = self.outcome(("fail", "(2)", 9, lim, bit), t2=1)
        self.assertFalse(c.checks[1]["ok"], "the next key came back keyed")
        for fault, ts, ls in ((0, 1, bit), (9, 1, bit), (None, None, None), (19, 0x00050000, bit),
                              (9, 0x00050000, 0), (9, lim, None), (9, 0x02040000, bit), (9, 0x00020000, bit),
                              (9, 0x00050000, None)):
            r, c, calls = self.outcome(("fail", "(3) TLM_SWR 0", fault, ts, ls))
            self.assertFalse(r)
            self.assertEqual(calls, [])
            self.assertEqual(len(c.checks), 1)
            self.assertFalse(c.checks[0]["ok"])
            self.assertIn("the image fails open", c.checks[0]["name"])

    def test_swr_precondition_wiring(self):
        """(f): S2 read before the key; the forward word, then the preconditions, then the reverse word only when
        active; not active, the trip a part named 'precondition: SWR row not active', never a missed trip."""
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertLess(src.index("s2 = swr_s2_in_force(h)"), src.index("p.o.set(ptt=True)"))
        i = [src.index(k) for k in ("injected(ctx, SWR_FWD[0]", "swr_pre = swr_precondition(ctx, h, SWR_FWD[1], s2",
                                    "swr_act = swr_outcome(", "if swr_act:", "injected(ctx, SWR_TRIP[0]")]
        self.assertEqual(i, sorted(i))
        self.assertIn("if swr_rf_on and not swr_act:", src)
        from testbench.t_m3_caps import SWR_INACTIVE
        self.assertEqual(SWR_INACTIVE, "precondition: SWR row not active")
        from testbench import t_a3_81
        src = inspect.getsource(t_a3_81.t_a3_81)
        self.assertLess(src.index("swr_probe(ctx, s)"), src.index("unkeys = run_swr("))
        src = inspect.getsource(t_a3_81.swr_probe)
        self.assertIn('swr_outcome(ctx, "(b) and (c): the SWR row", swr_precondition(ctx, s.h, FWD_MW, s2), rekey)', src)
        self.assertLess(src.index("s2 = swr_s2_in_force(s.h)"), src.index("s.key()"))
        self.assertLess(src.index("sensors(ctx, fwd_power_mw=FWD_MW)"), src.index("swr_precondition("))
        self.assertNotIn("rev_power_mw", src)

    def test_kt_reference_netlog_last_hp_send(self):
        """emu on f82g: the keyed timeout from net.log's last High Priority send acted on (48.040480 s), not the
        bench's mark 22.5 ms later: RF off at 48.139894 s is 99.414 ms after it."""
        from testbench.p2 import PORT_HP
        e = lambda t, port=PORT_HP, peer="10.0.0.2:5000", d="to_radio": {"dir": d, "radio_port": port, "peer": peer,
                                                                          "t_us": t}
        log = [e(48_030_480), e(48_040_480), e(48_050_000, port=1029), e(48_045_000, d="from_radio"),
               e(48_200_000)]
        t, src = S.last_hp_send(log, 5000, 48_139_894)
        self.assertEqual((t, src), (48_040_480, "net.log's arrival"))
        ok, d = S.kt_point(48_139_894, t, src, 100)
        self.assertIn("99.414 ms", d)
        self.assertFalse(ok, "f82g's figures: 0.586 ms before KEYED_TIMEOUT, B10.5's lower bound (unchanged here)")
        self.assertTrue(S.kt_point(48_140_480, t, src, 100)[0])
        self.assertTrue(S.kt_point(48_150_480, t, src, 100)[0])
        t2, src2 = S.last_hp_send([e(48_040_480, peer="10.0.0.2:6000")], 5000, 48_139_894)
        self.assertEqual(t2, 48_040_480)
        self.assertIn("any peer", src2)
        self.assertFalse(S.kt_point(48_139_894 + 15_000, t2, src2, 100)[0], "the lower and upper bound from net.log")
        self.assertEqual(S.last_hp_send([], 5000, 1)[0], None)
        self.assertEqual(S.last_hp_send(log, 5000, None)[0], None)

    def test_kt_reference_wiring(self):
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertLess(src.index('ctx.fixture("net.log", action="start")'), src.index("t_last = mark(ctx)"))
        self.assertIn("t_ref, src = last_hp_send(nl, h.port, off)", src)
        self.assertNotIn("last_hp_arrival", src)

    def test_kt_judged_only_on_reason_2(self):
        """Gate (30 Dec): KT judged only on a reason 2 unkey; another reason a fail of the row's setup; reason 3 (TX IQ
        underrun) its own point by KEYED_TIMEOUT + 10 ms after the first status packet showing the underflow."""
        self.assertEqual(S.kt_reason(0x00020000), 2)
        self.assertEqual(S.kt_reason(0x01030001), 3)
        self.assertIsNone(S.kt_reason(None))
        ok, d = S.underrun_point(1_110_000, 1_000_000, 100)
        self.assertTrue(ok, d)
        self.assertFalse(S.underrun_point(1_110_001, 1_000_000, 100)[0])
        self.assertIsNone(S.underrun_point(1_100_000, None, 100)[0])
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertIn("kt_pk = h.recv(kt_ms / 1000 + 0.2)", src, "the KT stretch reads the socket, sends nothing")
        self.assertNotIn("radio_wait(ctx, kt_ms / 1000", src)
        self.assertLess(src.index("kt_pk = h.recv("), src.index("kt_ts = read_reg(h, TX_STATE)"))
        self.assertLess(src.index("kt_ts = read_reg(h, TX_STATE)"), src.index("ended = end_duty(ctx)  # after"))
        i = src.index("if reason == REASON_KT:")
        self.assertLess(i, src.index("ok, d = kt_point(off, t_ref, src, kt_ms)"))
        self.assertIn("the row's setup: the keyed timeout's stretch unkeyed by reason 2", src)
        self.assertIn("ok, d = underrun_point(off, t_uf, kt_ms)", src)

    def test_tick_call_info_and_gap_part(self):
        """fw-m4 (30 Dec): step_tick_limits_us is the longest single tick_limits call, a running maximum since the net
        task started, not the gap between two ticks: shown as information; gate's 8 ms gap a part until a gap measure
        exists."""
        F = S.TICK_CALL_FIELD
        self.assertEqual(F, "step_tick_limits_us")
        self.assertIn("risen, the run's longest call 9000 us", S.tick_call_info({F: 3_000}, {F: 9_000}))
        self.assertIn("not risen, the run's calls at most 3000 us", S.tick_call_info({F: 3_000}, {F: 3_000}))
        self.assertIn("no step_tick_limits_us", S.tick_call_info({}, {}))
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertIn("tick_call_info(st_pre, st_post)", src)
        self.assertLess(src.index("st_pre, st_post = stats_now(ctx), None"), src.index("p.o.set(ptt=True)"))
        self.assertLess(src.index("ended = end_duty(ctx)  # after"), src.index("st_post = stats_now(ctx)  # unkeyed"))

    def test_tick_gap_by_pcgap(self):
        """Gate and emu (30 Dec): hw.pcgap's longest keyed gap between two limits_step entries at most 8 ms; no gap a
        part; the address from a3_82_tick_limits_addr (Thumb bit cleared); without the fixture or the address a part."""
        rec = {"state": "ended", "count": 7000, "longest_gap_us": 8_000, "longest_from_us": 5, "longest_keyed": True,
               "first_us": 1, "last_us": 9, "gaps_over_us": {"2000": 3, "5000": 1, "19000": 0}}
        self.assertTrue(S.tick_gap_point(rec)[0])
        self.assertFalse(S.tick_gap_point(dict(rec, longest_gap_us=8_001))[0])
        self.assertIsNone(S.tick_gap_point(dict(rec, count=0))[0])
        self.assertIsNone(S.tick_gap_point(None)[0])
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        c.params = {"a3_82_tick_limits_addr": "0x08012345"}
        self.assertEqual(S.tick_limits_addr(c), 0x08012344)
        c.params = {}
        self.assertIsNone(S.tick_limits_addr(c))
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertIn("ctx.fixture(PCGAP, address=addr, in_us=0, for_us=int((secs + 1) * 1e6), keyed=True)", src)
        self.assertLess(src.index("ctx.fixture(PCGAP, address=addr"), src.index("ctx.fixture(STALL, **duty_args"))
        self.assertLess(src.index("ended = end_duty(ctx)  # after"), src.index("pcgap_rec = ctx.fixture(PCGAP, read=True)"))
        self.assertIn('pcgap_why = f"blocked: needs {PCGAP} (emu\'s next push)"', src)

    def test_kt_ref_choice(self):
        """Gate (30 Dec): the reference prepared both ways, net.log's last send (default) or key.log's last taken."""
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        c.params = {}
        self.assertEqual(S.kt_ref_choice(c), "net")
        c.params = {"a3_82_kt_ref": "keylog"}
        self.assertEqual(S.kt_ref_choice(c), "keylog")
        c.params = {"a3_82_kt_ref": "x"}
        self.assertEqual(S.kt_ref_choice(c), "net")

    def test_trip_tied_to_the_swr_unkey(self):
        """Gate 568 N1: the credited RF off must be the trip's: RF held off to tb's reset (no rf 1 between) and
        TX_STATE unkey reason 4 with limit id LIMIT_SWR."""
        off = [{"kind": "rf", "t_us": 8_000, "value": 0}]
        swr = (S.LIMIT_SWR_ID << 24) | (S.REASON_LIMIT << 16)
        ok, d = S.trip_point(off, 1_000, [], 31_000, True, swr)
        self.assertTrue(ok, d)
        self.assertIn("held to tb's reset", d)
        back = off + [{"kind": "rf", "t_us": 9_000, "value": 1}, {"kind": "rf", "t_us": 12_000, "value": 0}]
        ok, d = S.trip_point(back, 1_000, [], 31_000, True, swr)
        self.assertFalse(ok)
        self.assertIn("RF on again", d)
        fault = (0 << 24) | (6 << 16)  # another unkey (a drop or a fault), not the SWR limit
        ok, d = S.trip_point(off, 1_000, [], 31_000, True, fault)
        self.assertFalse(ok)
        self.assertIn("unkey reason 6, limit id 0", d)
        self.assertFalse(S.trip_point(off, 1_000, [], 31_000, True, (3 << 24) | (4 << 16))[0], "another limit")
        ok, d = S.trip_point(off, 1_000, [], 31_000, True, None)
        self.assertFalse(ok)
        self.assertIn("TX_STATE not read", d)
        import inspect
        src = inspect.getsource(S.duty_case)
        self.assertLess(src.index("hold_until_off(ctx, p, since)"), src.index("swr_ts = read(h, TX_STATE)"))
        self.assertLess(src.index("swr_ts = read(h, TX_STATE)"), src.index("t_reset = mark(ctx)"))
        self.assertLess(src.index("h.recv(0.002)  # the host's socket drained"), src.index("swr_ts = read(h, TX_STATE)"))
        from testbench.t_emu_a3 import RELEASE_GAP_S
        self.assertEqual(RELEASE_GAP_S, 0.005, "the band loop's literal wait is RELEASE_GAP_S")
        self.assertIn("radio_wait(ctx, 0.005, every=0.001)  # RELEASE_GAP_S", src)
        self.assertIn("trip_point(rf_ev, applied, events, t_reset, swr_rf_on, swr_ts)", src)

    def test_rf_off_as_a_state(self):
        """RF off read as a state: rf.log rf 0, the drive word 0, PB14 low or the FPGA's RF off, the earliest; a
        non-zero drive write is no RF off."""
        ev = [{"kind": "pa_dac", "channel": 1, "value": 500, "t_us": 2_000, "seq": 1},
              {"kind": "pa_dac", "channel": 1, "value": 0, "t_us": 6_000, "seq": 2}]
        self.assertEqual(S.rf_off_state([], ev, 1_000)[0], 6_000)
        self.assertEqual(S.rf_last([{"kind": "rf", "t_us": 1, "value": 1}, {"kind": "tr", "t_us": 2, "value": 0}]), 1)
        self.assertIsNone(S.rf_last([]))

    def test_swr_wiring(self):
        """In duty_case: RF on waited for before the words, both words set, held until RF off or the bound, t_reset
        marked before tb's reset (sensors NORMAL), and the trip judged against it."""
        import inspect
        src = inspect.getsource(S.duty_case)
        i = {k: src.index(k) for k in ("swr_rf_on = wait_rf_on(ctx, p)", "injected(ctx, SWR_FWD[0]",
                                       "injected(ctx, SWR_TRIP[0]", "hold_until_off(ctx, p, since)",
                                       "t_reset = mark(ctx)", "sensors(ctx, **NORMAL)")}
        order = sorted(i, key=i.get)
        self.assertEqual(order, list(i), order)
        self.assertIn("trip_point(rf_ev, applied, events, t_reset, swr_rf_on, swr_ts)", src)
        self.assertNotIn("p.o.idle(TRIP_MS / 1000 + 0.1)", src)

    def test_hold_until_off(self):
        from unittest import mock
        clock = [0]

        class O:
            def idle(self, s):
                clock[0] += int(s * 1e6)

        class P:
            o = O()

            def __init__(self, off_at):
                self.off_at = off_at

            def raw_events(self):
                return [{"kind": "rf", "t_us": self.off_at, "value": 0}] if clock[0] >= self.off_at else []
        with mock.patch("testbench.t_m3_rfpath.mark", lambda ctx: clock[0]):
            clock[0] = 0
            self.assertEqual(S.hold_until_off(None, P(5_000), 0), (True, 6_000))
            clock[0] = 0
            seen, end = S.hold_until_off(None, P(10 ** 9), 0)
            self.assertFalse(seen)
            self.assertEqual(end, (S.TRIP_MS + S.TRIP_MARGIN_MS) * 1000)

    def test_window_closed_start_inside(self):
        """emu f82g: read while the duty ran, end None, 'the first retune at 19808300 not inside the window 19808300 to
        None'. Read after the end: [start, end], a point at the start (or the end) inside; a running record a fail
        that says to read after the end."""
        d = dict(start_t_us=19_808_300, end_t_us=34_808_300)
        pts = {"the first retune": 19_808_300, "the SWR word applied": 25_000_000,
               "the keyed timeout's RF off": 34_808_300}
        ok, detail = S.load_point(self.duty(**d), pts)
        self.assertTrue(ok, detail)
        ok, detail = S.load_point(self.duty(state="running", end_t_us=None, start_t_us=19_808_300), pts)
        self.assertFalse(ok)
        self.assertIn("read after its end", detail)

    def test_duty_ended_by_release_before_the_read(self):
        """emu FIXTURES.md: {clear: true} does not end a running duty, {release: true} does; the release after the
        judged points (and in the finally on a raise), the read after it, then the clear; T-A3-83 (d) the same."""
        import inspect
        src = inspect.getsource(S.duty_case)
        i_rel = src.index("ended = end_duty(ctx)  # after the judged points")
        self.assertLess(src.index("rf_ev = p.events()"), i_rel)
        self.assertLess(i_rel, src.index("rec = ctx.fixture(STALL, read=True)"))
        self.assertLess(src.index("if ended is None:"), src.index("rec = ctx.fixture(STALL, read=True)"))
        self.assertLess(src.index("rec = ctx.fixture(STALL, read=True)"), src.index("ctx.fixture(STALL, clear=True)"))
        from testbench import t_a3_83
        src = inspect.getsource(t_a3_83.no_fixture_case)
        self.assertLess(src.index("end_duty(ctx)"), src.index("ctx.fixture(STALL, clear=True)"))

    def test_end_duty(self):
        from testbench.core import Skip
        calls = []

        class C:
            def fixture(self, name, **kw):
                calls.append((name, kw))
                if len(calls) > 1:
                    raise Skip("no duty runs")
        self.assertEqual(S.end_duty(C()), "released")
        self.assertEqual(calls[0], (S.STALL, {"release": True}))
        self.assertIn("release refused", S.end_duty(C()))

    def test_share(self):
        d = S.share_detail({"duty": {"held_share": 0.8101, "samples": 1000, "samples_thread": 188, "holds": 13500,
                                     "periods": 13501, "window_us": 15_000_000, "state": "ended"}})
        self.assertIn("held_share 0.8101", d)
        self.assertIn("samples_thread over samples) 0.1880 (188 of 1000)", d)
        self.assertIn("holds 13500", d)
        self.assertIn("duty null", S.share_detail({"duty": None, "state": "fired"}))
        self.assertIn("no duty field", S.share_detail({"state": "fired"}))
        self.assertIn("not given", S.share_detail({"duty": {"held_share": 0.81, "samples": 0}}))


if __name__ == "__main__":
    unittest.main()


class WaitRestarted(unittest.TestCase):
    """Gate (2 Jan): after a reset's cause the new start is waited for: discovery gone, then answering again, before
    the next arm check (T-A3-82's 13th arm check ran before the radio's announce, about 13.5 s after the reset)."""

    def go(self, answers):
        it = iter(answers)
        reached = []
        c = ctx()
        with mock.patch.object(S, "discovery_answers", lambda c_: next(it, True)), \
                mock.patch("testbench.p2.wait_reachable", lambda c_, what, lim: reached.append((what, lim))), \
                mock.patch("time.sleep", lambda s: None):
            gone = S.wait_restarted(c, "T-A3-82 (a): the start after the backstop")
        return gone, reached, c

    def test_gone_then_reached(self):
        gone, reached, c = self.go([True, True, False])
        self.assertTrue(gone)
        self.assertEqual(reached, [("T-A3-82 (a): the start after the backstop", 40)])
        self.assertFalse([n for n in c.notes if "still answered" in n])

    def test_never_gone_is_named_and_still_waits(self):
        from testbench import p2
        with mock.patch.object(p2.Elapsed, "more", side_effect=[True] * 5 + [False]):
            gone, reached, c = self.go([True] * 10)
        self.assertFalse(gone)
        self.assertEqual(len(reached), 1)
        self.assertTrue([n for n in c.notes if "still answered" in n])

    def test_used_after_every_reset(self):
        import inspect
        for fn in (S.restart, S.keyed_stall, S.hang_stall):
            self.assertIn("wait_restarted(ctx,", inspect.getsource(fn), fn.__name__)
            self.assertNotIn("time.sleep(0.3)", inspect.getsource(fn), fn.__name__)
