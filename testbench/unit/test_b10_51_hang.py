"""T-B10-51's break-in half (openg7250, 21 Dec, emu-keys): TX_STATE and the T/R lines read right after the play's
train, before the logs, with the unkey reason in the detail; the first element a full dot from RF enabled (spec,
21 Dec: B10.5a item 4 delays it whole). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core, t_cw as C, t_emu_b10 as E

DOT = 60_000


class FakeCw:
    order: list

    def __init__(self, ctx, h):
        self.ctx, self.h = ctx, h

    def setup(self, opts, speed, weight=50):
        pass

    def idle(self, s):
        FakeCw.order.append("idle")

    def play(self, sched, end_ms, after_train=None):
        FakeCw.order.append("train")
        after = after_train() if after_train else None
        FakeCw.order.append("logs read")
        log = C.Log({"key": [], "hp": [], "cw": FakeCw.cw})
        log.after = after
        return log


def run(ts, mark_us=DOT):
    FakeCw.order = []
    FakeCw.cw = ([{"t_us": 1_000, "mark": 1, "n": 1}, {"t_us": 1_000 + mark_us, "mark": 0, "n": 1}]
                 if mark_us else [])
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["hw.observe", "key.log", "cw.log"]})

    @contextlib.contextmanager
    def host(net):
        yield mock.Mock()

    def read(h, reg):
        FakeCw.order.append("TX_STATE")
        return ts

    def tr(ctx_):
        FakeCw.order.append("T/R")
        return E.TX_TR if FakeCw.order.count("T/R") == 1 else E.RX_TR
    with mock.patch.object(C, "Cw", FakeCw), mock.patch.object(E, "Host", host), \
            mock.patch.object(E, "read", read), mock.patch.object(E, "tr_now", tr), \
            mock.patch.object(E, "keyed", lambda h: 0), \
            mock.patch.object(E, "keyed_owner", lambda *a, **k: mock.Mock()):
        try:
            E.t_b10_e03.__wrapped__(ctx)
        except Exception:
            pass  # the PTT half's checks on mocks are not judged here
    return ctx


def check(ctx, start):
    return next(c for c in ctx.checks if c["name"].startswith(start))


class Hang(unittest.TestCase):
    def test_read_right_after_the_train_before_the_logs(self):
        run(1)
        o = FakeCw.order
        self.assertEqual(o[:4], ["train", "TX_STATE", "T/R", "logs read"])

    def test_keyed_in_the_hang(self):
        ctx = run(0x00000001)
        c = check(ctx, "in the hang delay: still transmitting")
        self.assertTrue(c["ok"], c)
        self.assertTrue(check(ctx, "in the hang delay: the T/R lines held")["ok"])

    def test_unkeyed_shows_the_reason(self):
        c = check(run(0x00010000), "in the hang delay: still transmitting")
        self.assertFalse(c["ok"])
        self.assertEqual(c["detail"], "TX_STATE 0x00010000: bit 0 0, unkey reason 1")

    def test_no_answer(self):
        c = check(run(None), "in the hang delay: still transmitting")
        self.assertFalse(c["ok"])
        self.assertEqual(c["detail"], "no TX_STATE answer")


class FullMark(unittest.TestCase):
    def test_a_full_dot_passes(self):
        self.assertTrue(check(run(1), "break-in: the dot a full mark")["ok"])

    def test_the_emu_10_7_ms_fails(self):
        c = check(run(1, mark_us=10_700), "break-in: the dot a full mark")
        self.assertFalse(c["ok"])
        self.assertEqual(c["detail"], "10.70 ms")
        self.assertIn("60 ms +-1.2 ms", c["name"])

    def test_no_mark(self):
        c = check(run(1, mark_us=0), "break-in: the dot a full mark")
        self.assertFalse(c["ok"])
        self.assertEqual(c["detail"], "no mark (cw.log)")


class QueuedCw:
    """Cw for first_element: play returns the queued logs; duc and idle recorded."""

    ddc0_hz = 7.1e6

    def __init__(self, logs):
        self.logs, self.calls, self.rx = list(logs), [], []

    def duc(self, opts, speed, weight=50):
        self.calls.append(("duc", opts))

    def idle(self, s):
        self.calls.append(("idle", s))

    def play(self, sched, end_ms, after_train=None, duc0_hz=None):
        self.calls.append(("play", tuple(sched), duc0_hz))
        self.rx.append(self.ddc0_hz)
        if tuple(sched) == ((0, C.DOT), (60, 0)) and duc0_hz == E.F_TX:  # cw_relays_at_f_tx's keyed reset
            return C.Log({"key": [], "hp": [], "cw": []})
        log = self.logs.pop(0)
        log.after = after_train() if after_train else None
        return log


def cw_log(press_us=0, release_us=10_000, marks=()):
    """A Log with the press, the release and the cw.log marks (start, end) given."""
    hp = [{"t_us": press_us, "b5": C.CWX | C.DOT}, {"t_us": release_us, "b5": 0}]
    cw = []
    for n, (a, b) in enumerate(marks):
        cw += [{"t_us": a, "mark": 1, "n": n}, {"t_us": b, "mark": 0, "n": n}]
    return C.Log({"key": [], "hp": hp, "cw": cw})


class FirstElement(unittest.TestCase):
    """spec 6775dca2 (B10.5a item 4): (1) an iambic dot released inside the key sequence sent whole; (3) iambic clear,
    a press released before RF enabled, no RF."""

    def go(self, one, three, two=None, ts=0, four=None):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        # (4) spec 9308a1ad: a dot held through the relay move's settle, sent whole
        cw = QueuedCw([one, two or cw_log(release_us=5_000), four or cw_log(release_us=45_000, marks=[(21_000, 81_000)]),
                       three])
        cw.h = mock.Mock()
        with mock.patch.object(E, "read", lambda h, reg: ts):
            E.first_element(ctx, cw)
        return {c["name"].split(":")[0]: c for c in ctx.checks}, cw

    def test_whole_dot_and_no_rf_pass(self):
        r, cw = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log())
        self.assertTrue(all(c["ok"] for c in r.values()), r)
        self.assertEqual([c for c in cw.calls if c[0] == "duc"], [("duc", C.IAMBIC), ("duc", 0), ("duc", C.IAMBIC)])
        RESET = (((0, C.DOT), (60, 0)), E.F_TX)  # fw-m4: the keyed band reset before (2) and (4)
        allp = [c[1:] for c in cw.calls if c[0] == "play"]
        self.assertEqual(allp.count(RESET), 2, "one keyed reset before (2) and one before (4)")
        plays = [x for x in allp if x != RESET]
        self.assertEqual(plays, [(((0, C.DOT), (10, 0)), None), (((0, C.DOT), (5, 0)), 7.1e6),
                                 (((0, C.DOT), (45, 0)), 7.1e6), (((0, C.DOT), (10, 0)), None)])
        self.assertEqual(cw.calls[0], ("idle", 0.1), "the relays settle to DDC0 at F_TX first")
        self.assertEqual(cw.rx, [E.F_TX] * 6, "DDC0 in DUC0's band in every case (the resets included)")
        self.assertEqual(cw.ddc0_hz, 7.1e6, "DDC0 back after")

    def test_a_short_mark_fails(self):
        r, _ = self.go(cw_log(marks=[(21_000, 31_000)]), cw_log())
        bad = [c for c in r.values() if not c["ok"]]
        self.assertEqual(len(bad), 1)
        self.assertIn("sent whole", bad[0]["name"])
        self.assertEqual(bad[0]["detail"], "[10.0] ms")

    def test_no_mark_fails_both_checks_of_1(self):
        r, _ = self.go(cw_log(), cw_log())
        self.assertEqual(sum(not c["ok"] for c in r.values()), 2)

    def test_a_mark_released_after_rf_is_not_as_planned(self):
        r, _ = self.go(cw_log(release_us=30_000, marks=[(21_000, 81_000)]), cw_log())
        k = next(c for n, c in r.items() if "as planned" in c["name"])
        self.assertFalse(k["ok"])

    def test_case_3_plan_check(self):
        # count of dedd9601: (3) needs the plan check (1) has: the press released inside the key sequence (t_settle)
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log())
        k = next(c for c in r.values() if c["name"].startswith("(3) iambic clear, the 10 ms press released inside"))
        self.assertTrue(k["ok"], k)
        self.assertIn("(10.00 ms)", k["detail"])
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log(release_us=25_000))
        k = next(c for c in r.values() if c["name"].startswith("(3) iambic clear, the 10 ms press released inside"))
        self.assertFalse(k["ok"], "released after t_settle (20 ms): a lawful key, not as planned")

    def test_item_3_no_element_and_not_keyed_pass(self):
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log())
        two = [c for n, c in r.items() if n.startswith("(2)")]
        self.assertEqual(len(two), 2)
        self.assertTrue(all(c["ok"] for c in two), two)
        info = next(c for c in r.values() if "(2) the relay switch" in c["name"])
        self.assertIn("released at 5.0 ms", info["detail"])

    def test_item_3_an_element_or_keyed_fails(self):
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log(), two=cw_log(release_us=5_000, marks=[(40_000, 100_000)]))
        self.assertFalse(next(c for n, c in r.items() if n.startswith("(2) iambic"))["ok"])
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log(), ts=0x201)
        k = next(c for n, c in r.items() if n.startswith("(2) not transmitting"))
        self.assertFalse(k["ok"])
        self.assertEqual(k["detail"], "TX_STATE 0x00000201: bit 0 1")
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log(), ts=None)
        self.assertFalse(next(c for n, c in r.items() if n.startswith("(2) not transmitting"))["ok"])

    def test_the_change_rides_the_press_packet(self):
        tr = C.hp_train([(0, C.DOT), (5, 0)], 300, duc0_hz=E.F_OTHER)
        want = C.high_priority(run=True, duc0_hz=7.1e6, drive=C.CW_DRIVE, cwx=C.CWX | C.DOT)
        self.assertEqual(tr[0], (0, want), "the first packet is the press with DUC0 at 7.1 MHz")
        self.assertTrue(all(p == C.high_priority(run=True, duc0_hz=7.1e6, drive=C.CW_DRIVE,
                                                 cwx=p[5] and (C.CWX | C.DOT) or 0) for _, p in tr))
        self.assertEqual(C.hp_train([(0, C.DOT)], 0)[0][1],
                         C.high_priority(run=True, duc0_hz=C.F_TX, drive=C.CW_DRIVE, cwx=C.CWX | C.DOT))

    def test_straight_key_rf_fails(self):
        r, _ = self.go(cw_log(marks=[(21_000, 81_000)]), cw_log(marks=[(21_000, 22_000)]))
        k = next(c for c in r.values() if c["name"].startswith("(3)"))
        self.assertFalse(k["ok"])


class Settle9308(unittest.TestCase):
    """Spec 9308a1ad: the relay move's settle as item 3's wait; the PTT case released inside it."""

    def test_relay_window(self):
        rf = [dict(kind="relay", t_us=1_000, value=5), dict(kind="relay", t_us=2_000, value=6)]
        self.assertEqual(E.relay_window(rf, 500, 20_000), (1_000, 21_000))
        self.assertEqual(E.relay_window([], 500, 20_000), (None, None))

    def run_ptt(self, ev, ts):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        times = iter([10_000, 15_500])
        ctx.fixture = lambda op, **a: {"events": ev} if a.get("action") == "stop" else {}
        o = mock.Mock()
        with mock.patch("testbench.t_emu_a3.now_us", lambda c: next(times)), \
                mock.patch("testbench.core.radio_wait", lambda *a, **k: None), mock.patch.object(E, "read", lambda h, r: ts):
            E.ptt_released_in_settle(ctx, mock.Mock(), o)
        return ctx

    def test_released_in_the_settle_no_rf(self):
        c = self.run_ptt([dict(kind="relay", t_us=10_200, value=5)], 0x10000)
        self.assertTrue(all(k["ok"] for k in c.checks), c.checks)
        self.assertIn("its settle to the key (A3.1a) until 20.20 ms", c.checks[-1]["detail"])

    def test_rf_after_the_release_fails(self):  # spec 2ba134a1: no RF (rf 1), not chain A's T and R bit
        c = self.run_ptt([dict(kind="relay", t_us=10_200, value=5), dict(kind="rf", t_us=30_300, value=1)], 0x10000)
        self.assertFalse(c.checks[-1]["ok"])

    def test_the_t_r_bit_alone_is_not_the_key(self):  # fw-m4 / spec 2ba134a1: rf.log key 1 inside the settle
        c = self.run_ptt([dict(kind="relay", t_us=10_200, value=5), dict(kind="key", t_us=10_300, value=1)], 0x10000)
        self.assertTrue(c.checks[-1]["ok"], c.checks[-1])

    def run_ptt_klog(self, ev, hp):
        """With key.log: the release's arrival (hp, PTT byte 4 bit 1) is the plan's reference (emu 73a8d45a)."""
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log", "key.log"]})
        times = iter([10_000, 15_500])
        ctx.fixture = lambda op, **a: {"events": ev} if op == "rf.log" and a.get("action") == "stop" else {}
        with mock.patch("testbench.t_emu_a3.now_us", lambda c: next(times)), \
                mock.patch("testbench.core.radio_wait", lambda *a, **k: None), \
                mock.patch.object(E, "read", lambda h, r: 0x10000), \
                mock.patch("testbench.t_a3_81.keylog_read", lambda c: {"hp": hp}):
            E.ptt_released_in_settle(ctx, mock.Mock(), mock.Mock())
        return ctx

    def test_the_release_by_its_arrival(self):  # arrived at 15.8 ms, before key-on at 30.2: planned; RF on fails
        hp = [{"t_us": 10_100, "b4": 0b11}, {"t_us": 15_800, "b4": 0b01}]
        c = self.run_ptt_klog([dict(kind="relay", t_us=10_200, value=5), dict(kind="rf", t_us=30_300, value=1)], hp)
        plan = next(k for k in c.checks if "the PTT release before the key" in k["name"])
        self.assertTrue(plan["ok"])
        self.assertIn("the release's arrival at port 1027 5.80 ms (key.log)", plan["detail"])
        self.assertFalse(c.checks[-1]["ok"], "RF after a release that arrived inside the settle: a fault")

    def test_a_late_arrival_is_not_as_planned(self):  # the bench's mark at 5.5 ms but arrived after key-on
        hp = [{"t_us": 10_100, "b4": 0b11}, {"t_us": 31_000, "b4": 0b01}]
        c = self.run_ptt_klog([dict(kind="relay", t_us=10_200, value=5)], hp)
        plan = next(k for k in c.checks if "the PTT release before the key" in k["name"])
        self.assertFalse(plan["ok"])


class Gate459(unittest.TestCase):
    def go(self, four):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        two = cw_log(release_us=5_000)
        two.rf = [dict(kind="relay", t_us=0, value=5)]  # (2)'s premise seen
        cw = QueuedCw([cw_log(marks=[(21_000, 81_000)]), two, four, cw_log()])
        cw.h = mock.Mock()
        with mock.patch.object(E, "read", lambda h, reg: 0):
            E.first_element(ctx, cw)
        return ctx

    def test_case_4_without_a_relay_move_a_part(self):  # cw_log has no rf.log: no relay move seen
        c = self.go(cw_log(release_us=45_000, marks=[(21_000, 81_000)]))
        self.assertTrue(any(p.startswith("(4)") and "premise unverified" in p for p in c.parts), c.parts)
        self.assertFalse([k for k in c.checks if k["name"].startswith("(4)")])
        self.assertTrue(c.no_pass, "gate 460 N1: an unjudged case, no pass")

    def test_case_4_released_before_key_on_a_part(self):
        log = cw_log(release_us=15_000, marks=[(21_000, 81_000)])
        log.rf = [dict(kind="relay", t_us=0, value=5)]
        c = self.go(log)
        self.assertTrue(any(p.startswith("(4)") and "not after key-on" in p for p in c.parts), c.parts)
        self.assertTrue(c.no_pass)

    def test_case_4_judged_when_planned(self):
        log = cw_log(release_us=45_000, marks=[(21_000, 81_000)])
        log.rf = [dict(kind="relay", t_us=0, value=5)]
        c = self.go(log)
        self.assertTrue(next(k for k in c.checks if k["name"].startswith("(4)"))["ok"])
        self.assertFalse(getattr(c, "no_pass", False), "every case judged: no_pass not set by these")

    def test_ptt_without_a_relay_move_a_part(self):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["rf.log"]})
        times = iter([10_000, 15_500])
        ctx.fixture = lambda op, **a: {"events": []} if a.get("action") == "stop" else {}
        with mock.patch("testbench.t_emu_a3.now_us", lambda c: next(times)), \
                mock.patch("testbench.core.radio_wait", lambda *a, **k: None), mock.patch.object(E, "read", lambda h, r: 0):
            E.ptt_released_in_settle(ctx, mock.Mock(), mock.Mock())
        self.assertTrue(ctx.parts and not ctx.checks and ctx.no_pass)


class Repeat463(unittest.TestCase):
    """Gate 463: case (2) repeated N times (t_b10_51_repeat / G7250_T_B10_51_REPEAT), every repeat judged."""

    def logs(self, n, bad=(), late=()):
        out = []
        for i in range(n):
            lg = cw_log(release_us=25_000 if i in late else 5_000, marks=[(21_000, 81_000)] if i in bad or i in late
                        else [])
            lg.rf = [dict(kind="relay", t_us=0, value=5)]
            out.append(lg)
        return out

    def go(self, n, bad=(), params=None, late=()):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        ctx.params = params or {E.REPEAT_PARAM: n}
        four = cw_log(release_us=45_000, marks=[(21_000, 81_000)])
        four.rf = [dict(kind="relay", t_us=0, value=5)]
        cw = QueuedCw([cw_log(marks=[(21_000, 81_000)])] + self.logs(n, bad, late) + [four, cw_log()])
        cw.h = mock.Mock()
        with mock.patch.object(E, "read", lambda h, reg: 0):
            E.first_element(ctx, cw)
        return ctx, cw

    def test_every_repeat_judged_and_named(self):
        c, cw = self.go(100)
        k = next(k for k in c.checks if k["name"].startswith("(2) x 100: in every planned repeat"))
        self.assertTrue(k["ok"] and "100 of 100 planned clean (of 100)" in k["detail"], k)
        self.assertFalse(getattr(c, "no_pass", False))
        resets = sum(1 for x in cw.calls if x[0] == "play" and x[1] == ((0, C.DOT), (60, 0)) and x[2] == E.F_TX)
        self.assertEqual(resets, 101, "a keyed reset before each repeat of (2) and before (4) (fw-m4)")
        self.assertEqual(sum(1 for x in cw.calls if x[0] == "play") - resets, 103, "(1), 100 x (2), (4), (3)")

    def test_a_failing_repeat_named(self):
        c, _ = self.go(100, bad=(37,))
        k = next(k for k in c.checks if k["name"].startswith("(2) x 100: in every planned repeat"))
        self.assertFalse(k["ok"])
        self.assertIn("(37, 1, False, 0)", k["detail"])

    def test_gate_465_late_repeats_a_part_not_a_fail(self):  # a busy run: released after key-on, then an element
        c, _ = self.go(103, late=(4, 50, 99))
        k = next(k for k in c.checks if k["name"].startswith("(2) x 103: in every planned repeat"))
        self.assertTrue(k["ok"] and "100 of 100 planned clean (of 103)" in k["detail"], k)
        self.assertTrue(any("3 released after key-on" in p for p in c.parts), c.parts)
        self.assertFalse(getattr(c, "no_pass", False), "100 planned: the claim stands")
        c, _ = self.go(100, late=(4,))
        self.assertTrue(c.no_pass and any("99 planned repeats of 100" in p for p in c.parts), c.parts)

    def test_below_100_a_part_no_pass(self):
        c, _ = self.go(5)
        self.assertTrue(c.no_pass and any("below the repeat claim's 100" in p for p in c.parts), c.parts)

    def test_default_one_unchanged(self):
        import os
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(E.repeat_of(core.Ctx({"kind": "emulator", "radio": {}, "fixtures": []})), 1)
        with mock.patch.dict(os.environ, {E.REPEAT_ENV: "120"}):
            self.assertEqual(E.repeat_of(core.Ctx({"kind": "emulator", "radio": {}, "fixtures": []})), 120)


class BandReset(unittest.TestCase):
    """fw-m4 (73a8d45a): the image moves no relay unkeyed (until P-RF-1); each case puts the relays in a band it must
    leave by a key on that band, not by a DDC0 change."""

    def test_cw_keys_a_dot_at_f_tx(self):
        calls = []

        class CW:
            def play(self, sched, end_ms, after_train=None, duc0_hz=None):
                calls.append(("play", tuple(sched), duc0_hz))

            def idle(self, s):
                calls.append(("idle", s))
        E.cw_relays_at_f_tx(CW())
        self.assertEqual(calls[0], ("play", ((0, C.DOT), (60, 0)), E.F_TX))
        self.assertEqual(calls[1][0], "idle")

    def test_owner_keys_at_f_other_and_puts_duc0_back(self):
        seen = []

        class O:
            hp = dict(ddc0_hz=7.1e6, duc0_hz=E.F_TX)

            def set(self, **kw):
                self.hp = dict(self.hp, **kw)
                seen.append(dict(kw))

            def idle(self, s):
                pass
        o = O()
        E.owner_relays_at_rx(o)
        self.assertEqual(seen[0], dict(duc0_hz=E.F_OTHER, ptt=True))
        self.assertEqual(seen[1], dict(ptt=False))
        self.assertEqual(o.hp["duc0_hz"], E.F_TX)


class ScaledTimeout(unittest.TestCase):
    """08e38ede: 105 repeats ran out of the row's 30 s; the testlist scales T-B10-51's timeout_s with the repeat."""

    def test_scaled(self):
        from testbench import __main__ as M
        self.assertEqual(M.scaled_timeout("T-B10-51", {"t_b10_51_repeat": "105"}, None), (240, {"t_b10_51_repeat": 105}))
        with mock.patch.dict("os.environ", {}, clear=False):
            import os
            os.environ.pop("G7250_T_B10_51_REPEAT", None)
            self.assertEqual(M.scaled_timeout("T-B10-51", {}, None), (None, {}))
        self.assertEqual(M.scaled_timeout("T-A1-26", {"t_b10_51_repeat": "105"}, 30), (30, {}))


if __name__ == "__main__":
    unittest.main()
