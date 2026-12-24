"""T-B10-33 (spec, 20 Dec; emu's rerun on 943d0290-emu-keys, 21 Dec): an element ends at its key-off, cw.log's end
mark (stored at the RF off), else key.log's key 0 less the guard (key 0 is RF gone on a guard-time build); iambic
clear runs inside a transmission (primed); the CW rows send a drive above 0 (fw-m4, 21 Dec). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, p2, t_cw as C

PRESS = 5_000_000


def hp(*edges):
    """hp entries: (t_us, b5) at each paddle change, as key.log gives them."""
    return [{"t_us": t, "b5": b} for t, b in edges]


def case5(cw_log=True, guard=30_000):
    """emu's case 5: press at 0, mark 1 at +22.97, mark 0 at +1001.46, key off at +1032.19, release at +1300."""
    rep = {"key": [{"t_us": PRESS + 400, "on": 1}, {"t_us": PRESS + 1_032_190, "on": 0}],
           "hp": hp((PRESS, C.CWX | C.DOT), (PRESS + 1_300_000, 0)),
           "cw": [{"t_us": PRESS + 22_970, "mark": 1, "n": 1}, {"t_us": PRESS + 1_001_460, "mark": 0, "n": 1}]
           if cw_log else None}
    return C.Log(rep, guard)


class Ends(unittest.TestCase):
    def test_cw_log_end_is_judged_and_key_log_noted(self):
        log = case5()
        self.assertEqual(log.marks[0][1] - log.edge(0), 1_001_460)
        n = log.end_note(log.edge(0))
        self.assertIn("cw.log end mark 1001.46 ms", n)
        self.assertIn("key.log key off 1032.19 ms (less t_rf_off 30 ms: 1002.19 ms)", n)

    def test_key_log_fallback_takes_the_guard_off(self):
        log = case5(cw_log=False)
        self.assertFalse(log.from_cw)
        self.assertEqual(log.marks, [(PRESS + 400, PRESS + 1_002_190)])

    def test_no_guard_keeps_key_0(self):
        self.assertEqual(case5(cw_log=False, guard=0).marks[0][1], PRESS + 1_032_190)

    def test_guard_not_taken_off_cw_log(self):
        self.assertEqual(case5(guard=30_000).marks[0][1], PRESS + 1_001_460)


class FakeCw:
    """Cw for t_b10_33: play returns the queued logs and records the prime and speed at each call."""

    def __init__(self, logs):
        self.logs, self.calls, self.prime, self.speed, self.weight = list(logs), [], False, 20, 50
        self.h = mock.Mock()
        self.h.write.return_value = [(p2.TX_STATE, 9 << 16)]

    def setup(self, opts, speed, weight=50):
        self.speed = speed

    def duc(self, opts, speed, weight=50):
        self.speed = speed

    def idle(self, s):
        pass

    def play(self, sched, end_ms):
        self.calls.append((sched, self.prime))
        return self.logs.pop(0)


def element_log(marks, edges, key=()):
    log = C.Log({"key": list(key), "hp": hp(*edges), "cw": None})
    log.marks, log.from_cw = list(marks), True
    return log


def run_33(logs):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
    fake = FakeCw(logs)

    @contextlib.contextmanager
    def own(c):
        yield fake
    with mock.patch.object(C, "owner", own):
        C.t_b10_33.__wrapped__(ctx)
    return ctx, fake


def logs_33(clear_end_us=300_160, cap=None):
    """The seven plays of T-B10-33: iambic both held, mode B, reverse, iambic clear, the cap, speed 0 twice."""
    d, D = 60_000, 180_000
    t = 0
    alt = []
    for k in ".-.-.":
        m = d if k == "." else D
        alt.append((t, t + m))
        t += m + 60_000
    held = hp((0, C.CWX | C.DOT), (30_000, C.CWX | C.DOT | C.DASH), (800_000, 0))
    return [element_log(alt, [(e["t_us"], e["b5"]) for e in held]),
            element_log([(0, D), (D + 60_000, D + 120_000)], [(0, C.CWX | C.DASH)]),
            element_log([(0, d), (120_000, 180_000)], [(0, C.CWX | C.DOT), (290_000, 0)]),
            element_log([(200, clear_end_us)], [(0, C.CWX | C.DOT), (300_000, 0)]),
            cap or case5(),
            element_log([], [(0, C.CWX | C.DOT), (300_000, 0)]),
            element_log([], [(0, C.CWX | C.DOT), (300_000, 0)])]


class B10_33(unittest.TestCase):
    def check(self, ctx, start):
        return next(c for c in ctx.checks if c["name"].startswith(start))

    def test_iambic_clear_is_primed_and_only_it(self):
        _, fake = run_33(logs_33())
        self.assertEqual([p for _, p in fake.calls], [False, False, False, True, False, False, False])

    def test_iambic_clear_pass_inside_a_transmission(self):
        ctx, _ = run_33(logs_33())
        self.assertTrue(self.check(ctx, "iambic clear: key-down as long")["ok"])
        self.assertTrue(any(n.startswith("T-B10-33 iambic clear: from the press") for n in ctx.notes), ctx.notes)

    def test_the_rerun_s_277_ms_still_fails(self):
        ctx, _ = run_33(logs_33(clear_end_us=277_400))
        c = self.check(ctx, "iambic clear: key-down as long")
        self.assertFalse(c["ok"])
        self.assertIn("key-down 277.2 ms, held 300.0 ms", c["detail"])

    def test_cap_judged_on_cw_log_end(self):
        ctx, _ = run_33(logs_33())
        c = self.check(ctx, "cut by the 1 s cap")
        self.assertTrue(c["ok"], c)
        self.assertIn("cw.log end mark", c["name"])
        self.assertEqual(c["detail"], "1001.5 ms after the press")
        n = [n for n in ctx.notes if n.startswith("T-B10-33 1 s cap")]
        self.assertIn("key.log key off 1032.19 ms", n[0])

    def test_cap_on_key_log_less_the_guard(self):
        ctx, _ = run_33(logs_33(cap=case5(cw_log=False)))
        c = self.check(ctx, "cut by the 1 s cap")
        self.assertTrue(c["ok"], c)
        self.assertIn("key.log key off less t_rf_off 30 ms", c["name"])
        self.assertEqual(c["detail"], "1002.2 ms after the press")

    def test_cap_on_raw_key_0_would_fail(self):
        ctx, _ = run_33(logs_33(cap=case5(cw_log=False, guard=0)))
        self.assertFalse(self.check(ctx, "cut by the 1 s cap")["ok"])


class Play(unittest.TestCase):
    def test_play_passes_the_build_s_guard(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": [], "emulator": {"build_prf3": "mode1"}})
        ctx.fixture = lambda op, **a: ({"t_us": 5, "key": [], "hp": [], "count_key": 0, "count_hp": 0, "dropped": 0}
                                       if op == "key.log" else {})
        cw = C.Cw(ctx, mock.Mock())
        cw.speed, cw.weight = 20, 50
        with mock.patch.object(C.time, "monotonic", side_effect=[0.0] + [10.0] * 50), \
                mock.patch.object(C.time, "sleep"):
            self.assertEqual(cw.play([(0, C.DOT), (5, 0)], 5).guard_us, 30_000)


class Drive(unittest.TestCase):
    """fw-m4, 21 Dec: the drive in force is min(byte 345, the caps); 0 keys with no RF and an empty rf list."""

    def test_every_cw_packet_carries_the_drive(self):
        for _, pkt in C.hp_train([(0, C.DOT), (100, 0)], 200):
            self.assertEqual(pkt[345], C.CW_DRIVE)
        self.assertGreater(C.CW_DRIVE, 0)

    def test_no_cw_high_priority_without_the_drive(self):
        import inspect
        from testbench import t_b10_more
        for src in (inspect.getsource(C), inspect.getsource(t_b10_more.hold_b5)):
            for line in src.splitlines():
                if "high_priority(run=True, duc0_hz=F_TX" in line:
                    self.assertIn("drive=CW_DRIVE", line, line)


class StaleKeepalive(unittest.TestCase):
    """emu-keys, 21 Dec: the cap read 1070.5 ms against the image's 1001.9 ms. A keepalive with no paddle bits that
    key.log logged after its start and before the press was taken as edge 0."""

    def log(self, stale=True):
        rep = {"key": [], "cw": [{"t_us": PRESS + 22_970, "mark": 1, "n": 1},
                                 {"t_us": PRESS + 1_001_460, "mark": 0, "n": 1}],
               "hp": ([{"t_us": PRESS - 68_600, "b5": 0}] if stale else [])
               + hp((PRESS, C.CWX | C.DOT), (PRESS + 20_000, C.CWX | C.DOT), (PRESS + 1_300_000, 0))}
        return C.Log(rep, 30_000)

    def test_a_keepalive_before_the_press_is_no_edge(self):
        log = self.log()
        self.assertEqual(log.edge(0), PRESS)
        self.assertEqual(log.marks[0][1] - log.edge(0), 1_001_460)
        self.assertEqual([e[0] for e in log.edges], [PRESS, PRESS + 1_300_000])

    def test_noted(self):
        self.assertEqual(self.log().press_note(),
                         "; key.log hp: 1 entries before the press, the first 68.60 ms before it, not taken as the press")
        self.assertEqual(self.log(stale=False).press_note(), "")

    def test_the_cap_judged_from_the_press(self):
        ctx, _ = run_33(logs_33(cap=self.log()))
        cap = [c for c in ctx.checks if c["name"].startswith("cut by the 1 s cap")]
        self.assertEqual(len(cap), 1)
        self.assertTrue(cap[0]["ok"], cap[0])
        self.assertEqual(cap[0]["detail"], "1001.5 ms after the press")
        n = [n for n in ctx.notes if n.startswith("T-B10-33 1 s cap")]
        self.assertIn("1 entries before the press, the first 68.60 ms before it", n[0])


if __name__ == "__main__":
    unittest.main()
