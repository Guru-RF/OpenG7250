"""T-A1-21 and T-A1-50 under a DHCP borrow (A1.11, 0041; fw 9 Dec): every request retransmitted as A1.4's host does,
so a borrow that takes the first datagram costs no check; where the retransmission may have carried a request past
a bound (the repeat past 5 s, B's write at 58 s past 60 s), the answer the bound then allows is a part, not a fail.
A fake radio on a fake clock: stored replies for 5 s, a spent challenge 33, the write session free 60 s after its
last write. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, mgmt, t_mgmt as M


class Radio:
    def __init__(self, borrow_at=(), late=0.0, idle=60.0, cost=0.0):
        self.t, self.n, self.borrow_at, self.late = 0.0, 0, set(borrow_at), late
        self.idle, self.cost = idle, cost  # the radio's idle time; radio s each request takes, answered at once
        self.stored, self.spent, self.owner, self.last_write = {}, set(), None, None

    def exec_(self, who, data):
        if data in self.stored and self.t - self.stored[data][0] <= 5.0:
            return self.stored[data][1]
        ch = data[-40:-32]
        if data in self.stored or ch in self.spent:
            return {"status": 33, "id": 0, "payload": b""}
        self.spent.add(ch)
        st = 0
        if b"SET" in data:
            if self.owner not in (None, who) and self.t - self.last_write < self.idle:
                st = 35
            else:
                self.owner, self.last_write = who, self.t
        elif b"END" in data and self.owner == who:
            self.owner = None
        r = {"status": st, "id": len(self.stored) + 1, "payload": b"p"}
        self.stored[data] = (self.t, r)
        return r

    def send(self, who, data):
        """One request as a host sends it: n counts them; one in borrow_at is answered after a retransmission."""
        self.n += 1
        self.t += self.cost
        if self.n in self.borrow_at:
            self.t += self.late
            return self.exec_(who, data), 0.6 + self.late
        return self.exec_(who, data), 0.01


class Fake:
    def __init__(self, radio, who):
        self.radio, self.who, self.i, self.why = radio, who, 0, ""

    def next_id(self):
        self.i += 1
        return self.i

    def authed(self, cmd, s, payload=b""):
        i = self.next_id()
        data = cmd.encode() + bytes([i]) + self.who.encode() * 7 + bytes([i]) + b"M" * 32  # a fresh challenge each
        r, dt = self.radio.send(self.who, data)
        clock.t += dt
        return r

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


class Clock:
    t = 0.0
    radio = None  # the fake radio whose clock a host sleep also moves

    def monotonic(self):
        return self.t

    def sleep(self, s):
        self.t += s
        if self.radio is not None:
            self.radio.t += s


clock = Clock()


def run(test, radio, observe=False, read_cost=0.0):
    """read_cost: radio s each hw.observe read takes (a loaded emulator)."""
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}})
    clock.radio = radio
    fakes = iter([Fake(radio, "A"), Fake(radio, "B")])
    chs = iter(range(1, 100))

    def challenge(c, cmd):
        return {"status": 0, "payload": bytes([next(chs)]) * 8}

    def signed(c, cmd, s, payload, ch, rid):
        return cmd.encode() + bytes([rid]) + ch + b"M" * 32

    def send(c, data, window=None, what=""):
        r, dt = radio.send(c.who, data)
        clock.t += dt
        return r

    def pause(s):
        radio.t += s
        clock.t += s
    clock.t = 0.0
    def observe_t(ctx):
        radio.t += read_cost
        clock.t += read_cost
        return radio.t
    stack = [mock.patch.object(M, "radio_t", observe_t)] if observe else []
    for p in stack:
        p.start()
    try:
        _run(ctx, test, fakes, challenge, signed, send, pause)
    finally:
        for p in stack:
            p.stop()
    return ctx


def _run(ctx, test, fakes, challenge, signed, send, pause):
    with mock.patch.object(M, "m", lambda ctx: next(fakes)), mock.patch.object(M, "secret_of", lambda ctx: b"s"), \
            mock.patch.object(M, "req_retransmit", challenge), mock.patch.object(M, "signed_once", signed), \
            mock.patch.object(mgmt, "send_retransmit", send), mock.patch.object(M, "radio_pause", pause), \
            mock.patch.object(M, "time", clock):
        test(ctx)


def oks(ctx):
    return [c["ok"] for c in ctx.checks]


class A1_21(unittest.TestCase):
    def test_no_borrow(self):
        ctx = run(M.t_a1_21, Radio())
        self.assertEqual(oks(ctx), [True] * 4)

    def test_a_borrow_on_the_first_request_and_the_repeat(self):
        ctx = run(M.t_a1_21, Radio(borrow_at={1, 2}, late=2.5))
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 4, []))


class A1_50(unittest.TestCase):
    def test_no_borrow_passes(self):
        ctx = run(M.t_a1_50, Radio())
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 5, []))

    def test_the_repeat_carried_past_5_s_once_a_new_t_0_judges_it(self):
        ctx = run(M.t_a1_50, Radio(borrow_at={2}, late=1.5))
        self.assertEqual(ctx.parts, [])
        self.assertTrue(any("a new t = 0, once" in n for n in ctx.notes), ctx.notes)
        self.assertNotIn(False, oks(ctx))
        self.assertIn("the same request at t = 4 s: the stored reply (0, the same id)", [c["name"] for c in ctx.checks])

    def test_the_repeat_carried_past_5_s_twice_is_a_part(self):
        ctx = run(M.t_a1_50, Radio(borrow_at={2, 4}, late=1.5))
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("after t = 5 s", ctx.parts[0])
        self.assertTrue(ctx.no_pass)
        self.assertNotIn(False, oks(ctx))

    def test_repeat_borrowed(self):
        self.assertTrue(M.repeat_borrowed({"status": 33}, True, None))
        self.assertFalse(M.repeat_borrowed({"status": 33}, False, None))
        self.assertTrue(M.repeat_borrowed({"status": 33}, False, 5.2))
        self.assertFalse(M.repeat_borrowed({"status": 0}, True, 6.0))

    def test_a_late_repeat_still_answered_0_is_judged(self):
        ctx = run(M.t_a1_50, Radio(borrow_at={2}, late=0.5))
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 5, []))

    def test_b_at_58_s_carried_past_60_s_is_a_part(self):
        ctx = run(M.t_a1_50, Radio(borrow_at={4}, late=2.4))
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("after t = 60 s", ctx.parts[0])
        self.assertNotIn(False, oks(ctx))

    def test_a_repeat_answered_33_in_time_fails(self):
        r = Radio()
        orig = r.exec_
        r.exec_ = lambda who, data: {"status": 33, "id": 9, "payload": b""} if r.n == 2 else orig(who, data)
        ctx = run(M.t_a1_50, r)
        self.assertIn(False, oks(ctx))


class A1_50OnTheRadioClock(unittest.TestCase):
    """Count of fw 866f0f1d: 'B's write at t = 58 s: got 0, want 35'. With hw.observe B's writes are placed on the
    radio's clock from A's reply: sent before 60 s and answered 0 fails (the firmware's); sent at or after 60 s (the
    bench late) is a part."""

    def test_on_time_passes_and_notes_the_times(self):
        ctx = run(M.t_a1_50, Radio(), observe=True)
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 5, []))
        self.assertTrue(any("B's write at t = 58 s: 35: reached the radio 58.0" in n for n in ctx.notes))

    def test_a_session_ended_before_60_s_fails(self):
        ctx = run(M.t_a1_50, Radio(idle=57.0), observe=True)
        self.assertIn(False, oks(ctx))
        self.assertEqual(ctx.parts, [])

    def test_a_reply_lost_in_a_borrow_is_still_judged(self):
        # fw 9 Dec (count of 866f0f1d): A's first reply lost in a borrow, the bench's t = 0 about 2 s after the
        # radio's; B's write at the bench's 58 s reaches the radio 60 s after its reply to A and is rightly taken
        r = Radio(borrow_at={1}, late=0.0)
        orig = r.send

        def send(who, data):
            rep, dt = orig(who, data)
            if r.n == 1:  # executed at once, the reply lost: the stored reply 2.1 s later
                r.t += 2.1
                dt += 2.1
            return rep, dt
        r.send = send
        ctx = run(M.t_a1_50, r, observe=True)  # timed from A's first send: the repeat and B's writes still in time
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 5, []))

    def test_drift_between_the_pauses_is_taken_out(self):
        # emu 9 Dec: B's '58 s' write reached the radio 62.19 s after A's reply; timed on the radio's clock now
        ctx = run(M.t_a1_50, Radio(cost=1.5), observe=True)  # pauses alone would put B's '58 s' at 62.5 s
        self.assertEqual((oks(ctx), ctx.parts), ([True] * 5, []))
        self.assertTrue(any("58 s: 35: reached the radio 56.500 to 59.500" in n for n in ctx.notes))

    def test_b_carried_past_60_s_by_its_own_borrow_is_a_part(self):
        ctx = run(M.t_a1_50, Radio(borrow_at={4}, late=2.4), observe=True)
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("after t = 60 s of the radio's clock", ctx.parts[0])
        self.assertNotIn(False, oks(ctx))

    def test_the_repeat_sent_at_4_s_and_noted(self):
        ctx = run(M.t_a1_50, Radio(), observe=True)
        note = [n for n in ctx.notes if "the repeat sent at" in n]
        self.assertEqual(len(note), 1, ctx.notes)
        self.assertIn("(target 4 s)", note[0])
        sent = float(note[0].split("the repeat sent at ")[1].split(" s")[0])
        self.assertTrue(4.0 - M.CONVERGE_DONE_S <= sent <= 4.0 + M.CONVERGE_DONE_S, sent)


class Converge(unittest.TestCase):
    """count of f7a89436 (emulator e4c933ee): try 2's repeat, aimed at 4 s, reached the radio 5.0 to 5.22 s after A's
    first send with no borrow near it: the pause stopped on one hw.observe read that cost about 1 s of radio time."""

    def wait(self, read_cost, at=4.0):
        radio = Radio()
        clock.radio, clock.t = radio, 0.0

        def observe_t(ctx):
            radio.t += read_cost
            return radio.t
        with mock.patch.object(M, "radio_t", observe_t), mock.patch.object(M, "time", clock):
            return M.converge_until(core.Ctx({"kind": "emulator", "radio": {"ip": "x"}}), 0.0, at, at)

    def test_converges_on_the_target(self):
        sent = self.wait(0.0)
        self.assertTrue(4.0 - M.CONVERGE_DONE_S <= sent <= 4.0, sent)

    def test_reads_that_cost_radio_time_overshoot_at_most_one_read(self):
        sent = self.wait(0.3)
        self.assertTrue(4.0 <= sent <= 4.0 + 0.3 + M.CONVERGE_DONE_S, sent)

    def test_without_hw_observe_a_pause_and_none(self):
        paused = []
        with mock.patch.object(M, "radio_t", lambda ctx: None), mock.patch.object(M, "radio_pause", paused.append):
            self.assertIsNone(M.converge_until(core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}}), 0.0, 4.0, 4.0))
        self.assertEqual(paused, [4.0])

    def test_a_send_still_past_5_s_twice_is_a_part_naming_the_wait(self):
        r = Radio()
        orig = r.exec_
        # the radio answers 33 to the repeats, sent past 5 s by reads that each cost 2.6 s
        r.exec_ = lambda who, data: {"status": 33, "id": 0, "payload": b""} if r.n in (2, 4) else orig(who, data)
        ctx = run(M.t_a1_50, r, observe=True, read_cost=2.6)
        # (the reads' 2.6 s also spread B's 58 s write past 60 s: a part of its own after this one)
        self.assertIn("the bench's wait did not reach t = 4 s", ctx.parts[0])
        self.assertFalse(any("DHCP borrow" in p for p in ctx.parts if p.startswith("the same request")), ctx.parts)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("past t = 5 s: a new t = 0, once" in n for n in ctx.notes), ctx.notes)


# emu's socket record of T-A1-50 (count of f7a89436, emulator e4c933ee): socket 7 is the management socket
EMU = [(13284279, "OPEN", 7, 7251), (17283240, "CLOSE", 7, 7251), (17283282, "OPEN", 7, 68),
       (19064000, "CLOSE", 7, 68), (19064047, "OPEN", 7, 7251), (27064241, "CLOSE", 7, 7251),
       (27064282, "OPEN", 7, 68), (28845423, "CLOSE", 7, 68), (28845485, "OPEN", 7, 7251),
       (44845247, "CLOSE", 7, 7251), (44845289, "OPEN", 7, 68), (46626221, "CLOSE", 7, 68),
       (46626262, "OPEN", 7, 7251), (78626266, "CLOSE", 7, 7251), (78626310, "OPEN", 7, 68),
       (80407052, "CLOSE", 7, 68), (80407093, "OPEN", 7, 7251)]


def entries(upto_us=None, boot=1):
    return [{"t_us": t, "action": a, "socket": k, "port": p, "mode": 2, "boot": boot}
            for t, a, k, p in EMU if upto_us is None or t <= upto_us]


class BorrowGap(unittest.TestCase):
    def test_emu_record_gives_the_borrow_after_the_16_s_gap(self):
        # sock.log started at 13.5 s: the 8 s gap is too short; the borrow at 44.8 s after a 16 s gap is the one
        end, gap = M.gap_borrow_end(entries(), 13_500_000)
        self.assertEqual(end, 46626262)
        self.assertAlmostEqual(gap, 15.99976, places=3)

    def test_none_until_that_borrow_has_ended(self):
        self.assertIsNone(M.gap_borrow_end(entries(upto_us=46_000_000), 13_500_000))

    def test_a_first_borrow_long_after_the_start_counts_its_gap_from_the_start(self):
        # sock.log started at 29 s, after the 27 s borrow: no OPEN 7251 before 44.8 s is logged, the gap 15.8 s from it
        es = [e for e in entries() if e["t_us"] >= 29_000_000]
        self.assertEqual(M.gap_borrow_end(es, 29_000_000)[0], 46626262)

    def test_a_borrow_ended_before_the_start_is_not_taken(self):
        self.assertEqual(M.gap_borrow_end(entries(), 47_000_000)[0], 80407093)

    def test_only_the_last_boot(self):
        es = entries(boot=1) + [dict(e, boot=2) for e in entries(upto_us=20_000_000)]
        self.assertIsNone(M.gap_borrow_end(es, 13_500_000))


class AfterBorrowGap(unittest.TestCase):
    def ctx(self, fixtures):
        return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})

    def test_no_sock_log_is_noted(self):
        ctx = self.ctx(["hw.observe"])
        M.after_borrow_gap(ctx)
        self.assertTrue(any("offers no sock.log" in n for n in ctx.notes), ctx.notes)

    def test_waits_for_the_borrow_and_stops_the_log(self):
        ctx = self.ctx(["hw.observe", "sock.log"])
        now = [13_500_000]
        calls = []

        def fixture(name, **kw):
            calls.append((name, kw.get("action")))
            if name == "sock.log" and kw.get("action") == "start":
                return {"t_us": now[0]}
            if name == "sock.log" and kw.get("action") == "read":
                es = entries(upto_us=now[0])
                return {"entries": es, "count": len(es)}
            if name == "hw.observe":
                return {"t_us": now[0]}
            return {}

        def pause(s):
            now[0] += int(s * 1e6)
        ctx.fixture = fixture
        with mock.patch.object(M, "radio_pause", pause):
            M.after_borrow_gap(ctx)
        self.assertTrue(any("ended at 46.626 s" in n for n in ctx.notes), ctx.notes)
        self.assertEqual(calls[-1], ("sock.log", "stop"))
        self.assertTrue(46_626_262 <= now[0] < 47_200_000, now[0])

    def test_no_such_borrow_in_the_wait_is_noted(self):
        ctx = self.ctx(["hw.observe", "sock.log"])
        now = [0]

        def fixture(name, **kw):
            if name == "sock.log" and kw.get("action") == "read":
                return {"entries": [], "count": 0}
            return {"t_us": now[0]}

        def pause(s):
            now[0] += int(s * 1e6)
        ctx.fixture = fixture
        with mock.patch.object(M, "radio_pause", pause):
            M.after_borrow_gap(ctx)
        self.assertTrue(any("none with a free gap of 15 s or more" in n for n in ctx.notes), ctx.notes)


if __name__ == "__main__":
    unittest.main()
