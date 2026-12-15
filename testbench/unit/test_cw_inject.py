"""The CW keyer rows' paddle schedules placed in emulated time with net.inject (openg7250, 14 Dec, ek32 on
5a33f2a7-emu-keys: host pacing on an emulator at 0.59-0.69 of wall time turned a 500 ms press into 200-208 ms, and
each packet arrived 13-45 ms late, so two elements became one long mark). No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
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


if __name__ == "__main__":
    unittest.main()
