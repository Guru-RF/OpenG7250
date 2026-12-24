"""The CW keyer rows' paddle schedules placed in emulated time with net.inject (openg7250, 14 Dec, ek32 on
5a33f2a7-emu-keys: host pacing on an emulator at 0.59-0.69 of wall time turned a 500 ms press into 200-208 ms, and
each packet arrived 13-45 ms late, so two elements became one long mark). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_cw as C


class Train(unittest.TestCase):
    def test_changes_and_keepalives_at_exact_offsets(self):
        tr = C.hp_train([(0, C.DOT), (30, C.DOT | C.DASH), (45, 0)], 60)
        self.assertEqual([us for us, _ in tr], [0, 20_000, 30_000, 40_000, 45_000, 60_000])
        bits = [p[5] for _, p in tr]
        self.assertEqual(bits, [C.CWX | C.DOT, C.CWX | C.DOT, C.CWX | C.DOT | C.DASH, C.CWX | C.DOT | C.DASH, 0, 0])

    def test_a_press_of_500_ms_is_500_ms(self):
        tr = C.hp_train([(0, C.DOT), (500, 0)], 600)
        on = [us for us, p in tr if p[5]]
        off = [us for us, p in tr if not p[5]]
        self.assertEqual((on[0], off[0]), (0, 500_000))


class FakeH:
    port = 50123

    def __init__(self):
        self.sent = []

    def send(self, port, data, kind="unicast"):
        self.sent.append((port, data))

    def recv(self, *a, **k):
        return []

    def drain(self, *a):
        pass


class Play(unittest.TestCase):
    def go(self, fixtures, placed=None):
        calls = []

        def fix(op, **a):
            calls.append((op, a))
            if op == "net.inject":
                n = len(a["at_us"])
                return {"t_us": [1_000_000 + x for x in a["at_us"]][:n if placed is None else placed]}
            if op == "key.log":
                return {"t_us": 5, "key": [], "hp": [], "count_key": 0, "count_hp": 0, "dropped": 0}
            return {}
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
        ctx.fixture = fix
        h = FakeH()
        cw = C.Cw(ctx, h)
        cw.speed, cw.weight = 20, 50
        log = cw.play([(0, C.DOT), (500, 0)], 600)
        return calls, h, log

    def test_one_inject_call_and_no_host_pacing(self):
        calls, h, _ = self.go(["key.log", "net.inject", "time.wait"])
        inj = [a for op, a in calls if op == "net.inject"]
        self.assertEqual(len(inj), 1)
        a = inj[0]
        self.assertEqual((a["host"], a["from_port"], a["to_port"]), (0, FakeH.port, C.PORT_HP))
        self.assertEqual(a["at_us"][0], C.INJECT_LEAD_US)
        self.assertIn(C.INJECT_LEAD_US + 500_000, a["at_us"])
        waits = [a for op, a in calls if op == "time.wait"]
        self.assertEqual(waits[0]["us"], C.INJECT_LEAD_US + 600_000 + C.INJECT_TAIL_US)
        self.assertEqual(h.sent, [], "no paddle packet sent by host pacing")
        ops = [op for op, _ in calls]
        self.assertLess(ops.index("net.inject"), max(i for i, op in enumerate(ops) if op == "key.log"),
                        "key.log read after the schedule")

    def test_not_every_packet_placed_is_a_runner_fault(self):
        with self.assertRaises(core.RunnerFault):
            self.go(["key.log", "net.inject", "time.wait"], placed=3)

    def test_without_net_inject_the_host_paces(self):
        with mock.patch.object(C.time, "sleep", lambda s: None):
            calls, h, _ = self.go(["key.log"])
        self.assertFalse(any(op == "net.inject" for op, _ in calls))
        self.assertTrue(h.sent)


class B10_43LogFirst(unittest.TestCase):
    def test_the_clamp_line_read_before_the_elements(self):
        """fw-m3, 15 Dec: 8 step lines per unkey in a 64-entry window on emu-keys: read the line before keying."""
        import inspect
        src = inspect.getsource(C.t_b10_43)
        self.assertLess(src.index("texts = [e[2] for e in read_log(c, n0 + 1)]"),
                        src.index('repeated(ctx, cw, "S 70 used as 60'))


class A3_51KeyedLast(unittest.TestCase):
    def test_the_last_packet_keeps_the_key_bits(self):
        """openg7250, 15 Dec (ek35): the released last packet unkeyed the radio 0.43 ms after it; no 500 ms gap
        followed a keyed packet."""
        import inspect
        src = inspect.getsource(C.hang_in_force)
        part = src[src.index("the last packet keeps the key bits"):src.index("h.recv(0.9)")]
        self.assertNotIn("high_priority(run=True, duc0_hz=F_TX).hex()", part)
        self.assertNotIn("high_priority(run=True, duc0_hz=F_TX))", part)
        self.assertIn("range(0, DOT_MS * 1000 + 1, 5_000)", part)  # one dot, DOT_MS (openg7250, 19 Dec)


class A3_51HangEnd(unittest.TestCase):
    def test_only_key_0_ends_the_transmission(self):
        """openg7250, 15 Dec (ek43): a relay_word entry is not an end of transmission."""
        rf = [{"t_us": 21842815, "kind": "relay_word", "value": 16}, {"t_us": 100, "kind": "tr", "value": 0},
              {"t_us": 5, "kind": "key", "value": 1}]
        self.assertEqual(C.tx_ends(rf, 30_000), [])
        self.assertEqual(C.tx_ends(rf + [{"t_us": 2_100_000, "kind": "key", "value": 0}], 30_000), [2_070_000])
        self.assertEqual(C.tx_ends(None), [])

    def test_the_window_covers_an_unclamped_hang(self):
        self.assertGreaterEqual(C.HANG_WINDOW_MS, 5000 + 500)

    def test_the_dot_is_one_element_at_the_speed(self):
        # spec 6775dca2 (B10.5a item 4): an iambic first element is sent whole once key-on has started A3.9a item 4's
        # sequence, so the press need not outlast t_settle; it is held one unit (20 wpm: 60 ms), as the prime's
        self.assertEqual(C.DOT_MS, 1200 // 20)
        import inspect
        src = inspect.getsource(C.hang_in_force)
        self.assertIn("sent whole", src)
        self.assertNotIn("never keyed", src)


class NoElementOutput(unittest.TestCase):
    """fw-m3, 15 Dec (ek35): the emu-keys build's FPGA bus is closed, CW elements a no-op: parts there."""

    def ctx(self, kind):
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": ["key.log"]})

    def test_emulator_with_the_gate_closed(self):
        with mock.patch("testbench.p2.ddc0_offered", lambda c, h: False):
            self.assertTrue(C.no_element_output(self.ctx("emulator"), None))
        with mock.patch("testbench.p2.ddc0_offered", lambda c, h: True):
            self.assertFalse(C.no_element_output(self.ctx("emulator"), None))
        self.assertFalse(C.no_element_output(self.ctx("refmodel"), None))

    def test_setup_skips(self):
        cw = C.Cw(self.ctx("emulator"), FakeH())
        with mock.patch("testbench.t_b10_more.route_or_block", lambda *a: None), \
                mock.patch.object(C, "need_record", lambda c, h: {}), \
                mock.patch.object(C, "no_element_output", lambda c, h: True):
            with self.assertRaises(core.Skip) as e:
                cw.setup(C.IAMBIC, 20)
        self.assertIn("FPGA bus gate is closed", str(e.exception))


class GuardOffRfGone(unittest.TestCase):
    """fw-m3, 15 Dec (ek35): on emu-keys rf.log's key 0 is RF gone, t_rf_off (30 ms) after RF off."""

    def test_the_guard(self):
        from testbench import t_reset_rf as R
        emu = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": [], "emulator": {"build_prf3": "mode1"}})
        self.assertEqual(R.rf_off_guard_us(emu), 30_000)
        plain = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": [], "emulator": {"build_prf3": "none"}})
        self.assertEqual(R.rf_off_guard_us(plain), 0)
        model = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": [], "model": {"build_prf3": "mode1"}})
        self.assertEqual(R.rf_off_guard_us(model), 0)

    def test_rows_use_it(self):
        import inspect
        from testbench import t_b10_more, t_m3_caps
        from testbench import t_emu_b10
        for fn in (t_b10_more.t_b10_16, t_b10_more.t_b10_40, t_m3_caps.t_a3_13, t_emu_b10.t_b10_e02):
            self.assertIn("rf_off_guard_us(ctx)", inspect.getsource(fn), fn.__name__)


class CwLog(unittest.TestCase):
    """emu/bench 0c3fff91: cw.log, the emu-keys build's element stores {t_us, mark, n, fw_us, resets}."""
    E = [{"t_us": 100, "mark": 1, "n": 5}, {"t_us": 160, "mark": 0, "n": 5},
         {"t_us": 220, "mark": 1, "n": 6}, {"t_us": 400, "mark": 0, "n": 6}, {"t_us": 460, "mark": 1, "n": 7}]

    def test_marks(self):
        self.assertEqual(C.cw_marks(self.E), ([(100, 160), (220, 400)], 460))

    def test_read_pages_and_stops(self):
        calls = []
        pages = {0: {"count": 5, "next": 3, "entries": self.E[:3]}, 3: {"count": 5, "next": 5, "entries": self.E[3:]}}
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["cw.log"]})
        ctx.fixture = lambda op, **a: calls.append(a) or (pages[a["from"]] if a.get("action") == "read" else {})
        self.assertEqual(C.cw_read(ctx), self.E)
        self.assertEqual([a.get("action") for a in calls], ["read", "read", "stop"])

    def test_log_from_cw(self):
        log = C.Log({"key": [], "hp": [], "cw": self.E})
        self.assertTrue(log.from_cw)
        self.assertEqual((log.mark_lens(), log.space_lens(), log.open), ([60, 180], [60], 460))

    def test_cw_log_lifts_the_no_element_skip(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["cw.log"]})
        with mock.patch("testbench.p2.ddc0_offered", lambda c, h: False):
            self.assertFalse(C.no_element_output(ctx, None))

    def test_element_events(self):
        from testbench import t_b10_more as B
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["cw.log", "rf.log"]})
        ctx.fixture = lambda op, **a: {"count": 5, "next": 5, "entries": self.E} if a.get("action") == "read" else {}
        self.assertEqual(B.element_events(ctx, 200), [(220, 1), (400, 0), (460, 1)])


if __name__ == "__main__":
    unittest.main()
