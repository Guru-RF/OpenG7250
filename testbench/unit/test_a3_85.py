"""T-A3-85 (spec c40467b8, 0d64b832; emu c06551d6's adc.stall): its points, its blocking and its wiring. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest

from testbench import core, t_a3_85 as A


def ctx(fixtures=(), **params):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
    c.params = dict(params)
    return c


class Points(unittest.TestCase):
    def test_held(self):
        rec = {"state": "held", "held_signal": "forward", "held_at_us": 5_000_000, "sticky": False, "holds": 1}
        self.assertTrue(A.held_point(rec, False)[0])
        self.assertFalse(A.held_point(rec, True)[0], "sticky not as asked")
        self.assertTrue(A.held_point(dict(rec, state="ended", end_by="clear"), False)[0])
        for kw in (dict(state="armed"), dict(state="none"), dict(held_at_us=None), dict(held_signal="supply")):
            self.assertFalse(A.held_point(dict(rec, **kw), False)[0], kw)

    def test_off_within_10_ms_flat(self):
        """spec 0d64b832 (gate review 582 F1): RF off within 10 ms of the hold, flat."""
        self.assertEqual(A.FAIL_BOUND_MS, 10)
        self.assertTrue(A.off_point(1_000_000, 1_010_000, "x")[0])
        self.assertFalse(A.off_point(1_000_000, 1_010_001, "x")[0])
        self.assertFalse(A.off_point(1_000_000, 999_999, "x")[0], "before the hold")
        self.assertFalse(A.off_point(1_000_000, None, "x")[0])
        self.assertFalse(A.off_point(None, 1_001_000, "x")[0])

    def test_rf_off_the_fpga_write(self):
        """(a)'s RF off is the FPGA write; a trace with no FPGA frame falls back to the first RF-off state, named."""
        from unittest import mock
        ev = [{"kind": "fpga_frame", "t_us": 1}]
        with mock.patch("testbench.trace.fpga_tx_off", lambda e: [500, 2_000]):
            self.assertEqual(A.rf_off_at([], ev, 1_000), (2_000, "the FPGA's RF off (hw.trace 0x01 frame)"))
        t, how = A.rf_off_at([{"kind": "rf", "t_us": 1_500, "value": 0}], [], 1_000)
        self.assertEqual(t, 1_500)
        self.assertIn("no FPGA frame", how)

    def test_unkey_by_limit_sensor_or_fault(self):
        """spec 604f2bc3, 2205d4bd (T-A3-84 (a)'s rule): reason 4 with limit id 9 and LIMIT_STATUS bit 25, or reason
        5; reason 4 with another id or without the bit fails."""
        lim = (A.LIMIT_SENSOR_ID << 24) | (A.UNKEY_LIMIT << 16)
        bit = 1 << A.LIMIT_SENSOR_BIT
        self.assertEqual(A.LIMIT_SENSOR_BIT, 25)
        self.assertTrue(A.unkey_by(lim, bit)[0])
        self.assertTrue(A.unkey_by(A.UNKEY_FAULT << 16, bit)[0], "reason 5 with bit 25")
        ok, d = A.unkey_by(A.UNKEY_FAULT << 16, 0)
        self.assertFalse(ok, "gate review 585 F1: reason 5 without bit 25")
        self.assertIn("the fault without the limit trip", d)
        self.assertFalse(A.unkey_by(A.UNKEY_FAULT << 16, None)[0], "reason 5, LIMIT_STATUS not read")
        self.assertFalse(A.unkey_by((A.LIMIT_SENSOR_ID << 24) | (3 << 16), bit)[0], "reason 3")
        self.assertFalse(A.unkey_by(lim, 0)[0], "the bit not set")
        self.assertFalse(A.unkey_by(lim, None)[0], "LIMIT_STATUS not read")
        self.assertFalse(A.unkey_by((2 << 24) | (A.UNKEY_LIMIT << 16), bit)[0], "the SWR limit, not LIMIT_SENSOR")
        self.assertFalse(A.unkey_by(lim | 1, bit)[0], "still keyed")
        self.assertFalse(A.unkey_by(2 << 16, bit)[0], "the keyed timeout")
        self.assertFalse(A.unkey_by(None, bit)[0])

    def test_bit_time_from_the_push(self):
        """openg7250 (30 Dec): bit 25's time from net.log's first 7250 push of LIMIT_STATUS with it, within 10 ms of
        the hold; no net.log: the register read stands (None), its delay named; net.log and no push: a fail."""
        import struct
        from testbench.p2 import PORT_REG
        push = struct.pack(">I", 7) + struct.pack(">HI", 0x0203, 0x09040000) + struct.pack(">HI", 0x0220, 1 << 25)
        other = struct.pack(">I", 6) + struct.pack(">HI", 0x0220, 1 << 18)
        pk = [(PORT_REG, other, 0.1), (1025, b"x" * 40, 0.2), (PORT_REG, push, 0.3)]
        self.assertEqual(A.first_bit_push(pk), push)
        self.assertIsNone(A.first_bit_push(pk[:2]))
        self.assertTrue(A.bit_time_point(1_000_000, 1_010_000, True)[0])
        self.assertFalse(A.bit_time_point(1_000_000, 1_010_001, True)[0])
        self.assertFalse(A.bit_time_point(1_000_000, 999_000, True)[0])
        ok, d = A.bit_time_point(1_000_000, None, True)
        self.assertFalse(ok)
        self.assertIn("no 7250 push", d)
        ok, d = A.bit_time_point(1_000_000, None, False, read_delay_ms=61.0)
        self.assertIsNone(ok)
        self.assertIn("61.0 ms after the hold", d)
        src = inspect.getsource(A.cycle)
        self.assertLess(src.index('ctx.fixture("net.log", action="start")'), src.index("ctx.fixture(ADC_STALL, signal="))
        self.assertIn("push_us = sends_in_order(netlog_read(ctx), PORT_REG, h.port, [first])[0]", src)
        self.assertIn("ok and tok is not False", src)

    def test_order(self):
        """A3.9a items 1b, 4: SEND after RF gone (t_rf_off after RF off), T/R no earlier than SEND."""
        self.assertTrue(A.order_point(1_000, 31_000, 40_000, 30_000, 2_000)[0])
        self.assertTrue(A.order_point(1_000, 29_500, 29_500, 30_000, 2_000)[0], "within the tick")
        self.assertFalse(A.order_point(1_000, 20_000, 40_000, 30_000, 2_000)[0], "SEND before RF gone")
        self.assertFalse(A.order_point(1_000, 31_000, 30_000, 30_000, 2_000)[0], "T/R before SEND")
        self.assertFalse(A.order_point(1_000, None, 40_000, 30_000, 2_000)[0])

    def test_refused_and_keyed(self):
        self.assertTrue(A.refused_point(0x00050000)[0])
        self.assertFalse(A.refused_point(0x00050001)[0])
        self.assertFalse(A.refused_point(None)[0])
        self.assertTrue(A.keyed_point(1)[0])
        self.assertFalse(A.keyed_point(0)[0])
        self.assertFalse(A.keyed_point(None)[0])

    def test_params(self):
        self.assertEqual((A.runs(ctx()), A.fail_code(ctx())), (100, 9))
        self.assertEqual((A.runs(ctx(a3_85_runs=3)), A.fail_code(ctx(a3_85_fault_code=11))), (3, 11))

    def test_tally(self):
        c, t = ctx(), A.Tally()
        t.add("p", 0, True, "a")
        t.add("p", 1, False, "b")
        t.add("q", 0, True, "c")
        t.emit(c)
        self.assertEqual([(x["name"], x["ok"]) for x in c.checks], [("p", False), ("q", True)])
        self.assertIn("1 of 2 cycles; cycle 1: b", c.checks[0]["detail"])


class Row(unittest.TestCase):
    def test_registered_as_t_a3_85(self):
        from testbench.core import REGISTRY
        self.assertIs(REGISTRY.get("T-A3-85"), A.t_a3_85)

    def test_blocked_without_the_fixture(self):
        with self.assertRaises(core.Blocked) as e:
            A.t_a3_85(ctx(("hw.trace", "rf.log")))
        self.assertIn("needs adc.stall", str(e.exception))

    def test_runs_and_the_detailed_first_cycle(self):
        from unittest import mock
        got = []
        c = ctx(("adc.stall", "hw.trace", "rf.log"), a3_85_runs=3)
        with mock.patch.object(A, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_emu_a3.tx_path", lambda c_, h: True), \
                mock.patch.object(c, "need", lambda *a: None), \
                mock.patch.object(A, "cycle", lambda c_, k, rng, tally, detailed: got.append((k, detailed))), \
                mock.patch.object(A, "hold_at_start", lambda c_: got.append("start")):
            A.t_a3_85(c)
        self.assertEqual(got, [(0, True), (1, False), (2, False), "start"])

    def test_hold_at_start(self):
        """(c), keep_over_reset (emu's next push): armed unkeyed and kept, a RESTART, the fault from the first read;
        cleared and a RESTART after; a refusal a part."""
        from unittest import mock
        calls, regs = [], {"safety": 1, "code": 9, "class": 2}
        c = ctx(("adc.stall",))

        def fix(name, **kw):
            calls.append((name, kw))
            return {"state": "held", "held_at_us": 5} if kw.get("read") else {}
        with mock.patch.object(c, "fixture", fix), mock.patch.object(A, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_a3_82.restart", lambda c_, label: calls.append(("restart", label))), \
                mock.patch("testbench.t_m3_faults.state", lambda h: regs):
            A.hold_at_start(c)
        self.assertEqual(calls[0], ("adc.stall", {"signal": "forward", "keyed": False, "keep_over_reset": True}))
        self.assertEqual([x[0] for x in calls], ["adc.stall", "restart", "adc.stall", "adc.stall", "restart"])
        self.assertEqual(calls[3], ("adc.stall", {"clear": True}))
        self.assertTrue(c.checks[0]["ok"], c.checks)
        regs = {"safety": 0, "code": 0, "class": 0}
        c2 = ctx(("adc.stall",))
        with mock.patch.object(c2, "fixture", lambda name, **kw: {}), \
                mock.patch.object(A, "Host", lambda net: mock.MagicMock()), \
                mock.patch("testbench.t_a3_82.restart", lambda c_, label: None), \
                mock.patch("testbench.t_m3_faults.state", lambda h: regs):
            A.hold_at_start(c2)
        self.assertFalse(c2.checks[0]["ok"])

        def refuse(name, **kw):
            raise core.Skip("unknown argument keep_over_reset")
        c3 = ctx(("adc.stall",))
        with mock.patch.object(c3, "fixture", refuse):
            A.hold_at_start(c3)
        self.assertTrue(c3.no_pass)
        self.assertIn("refused keep_over_reset", c3.parts[0])

    def test_the_arm_in_emus_form(self):
        """emu c06551d6: {signal: forward, keyed: true} (sticky on the detailed cycle), {read: true}, {clear: true}."""
        src = inspect.getsource(A.cycle)
        self.assertIn('ctx.fixture(ADC_STALL, signal="forward", keyed=True, sticky=detailed)', src)
        self.assertIn("ctx.fixture(ADC_STALL, read=True)", src)
        self.assertIn("ctx.fixture(ADC_STALL, clear=True)", src)
        self.assertNotIn("channel=", src)

    def test_cycle_order(self):
        """RF on, the forward word, the random phase, the arm, the reads after the bound, the next key, (b) with the
        hold kept, the clear, (b) with it released, SEND and T/R read live, the RESTART, then the recovery."""
        src = inspect.getsource(A.cycle)
        keys = ("wait_rf_on(ctx, p)", 'injected(ctx, "fwd_power_mw", FWD_MW, True)',
                "rng.uniform(0, PHASE_MAX_MS)", "ctx.fixture(ADC_STALL, signal=", "cap_idle(FAIL_BOUND_MS / 1000 + 0.05)",
                "ts, ls = read(h, TX_STATE), read(h, LIMIT_STATUS)", "refused = edge()", '"the hold kept")',
                "ctx.fixture(ADC_STALL, clear=True)\n", '"the hold released")', 'send, back = p.at("send", 0,',
                "restart(ctx,", "ts2 = read(h, TX_STATE)")
        i = [src.index(k) for k in keys]
        self.assertEqual(i, sorted(i), list(zip(keys, i)))
        self.assertLess(src.index('send, back = p.at("send", 0,'), src.index("p.stop()"), "read before rf.log stops")


if __name__ == "__main__":
    unittest.main()
