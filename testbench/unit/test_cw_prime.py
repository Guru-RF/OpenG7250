"""The priming dot and the schedule in one injected train (openg7250, 21 Dec, emu-keys: a 10 ms prime sent apart from
the schedule held no transmission, so T-B10-33's iambic clear, -44, -45 and -46 met the key sequence again): the
prime held one unit, the logs judged from the schedule's first placed packet on, a prime with no mark a runner
fault. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_cw as C

BASE = 1_000_000  # the fake's placing: BASE + at_us
LEAD = C.INJECT_LEAD_US
T_SCHED = BASE + LEAD + 360_000  # 20 wpm: hold 60 + 4 units + 60 = 360 ms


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


def prime_entries(mark=True):
    """key, hp, cw entries of the prime (press at LEAD) and of the schedule (press at T_SCHED, released 300 ms on)."""
    key = ([{"t_us": BASE + LEAD + 23_000, "on": 1}, {"t_us": BASE + LEAD + 83_000, "on": 0}] if mark else []) + [
        {"t_us": T_SCHED + 1_000, "on": 1}, {"t_us": T_SCHED + 301_000, "on": 0}]
    hp = [{"t_us": BASE + LEAD, "b5": C.CWX | C.DOT}, {"t_us": BASE + LEAD + 60_000, "b5": 0},
          {"t_us": T_SCHED, "b5": C.CWX | C.DOT}, {"t_us": T_SCHED + 300_000, "b5": 0}]
    cw = ([{"t_us": BASE + LEAD + 23_000, "mark": 1, "n": 1}, {"t_us": BASE + LEAD + 83_000, "mark": 0, "n": 1}]
          if mark else []) + [{"t_us": T_SCHED + 500, "mark": 1, "n": 2}, {"t_us": T_SCHED + 300_400, "mark": 0, "n": 2}]
    return key, hp, cw


def play(fixtures, prime=True, mark=True, speed=20):
    calls = []
    key, hp, cw = prime_entries(mark)

    def fix(op, **a):
        calls.append((op, a))
        if op == "net.inject":
            return {"t_us": [BASE + x for x in a["at_us"]]}
        if op == "key.log":
            if a.get("action") == "read":
                return {"key": key, "hp": hp, "count_key": len(key), "count_hp": len(hp)}
            return {"t_us": 5, "dropped": 0} if a.get("action") == "stop" else {"t_us": 5}
        if op == "cw.log" and a.get("action") == "read":
            return {"entries": cw, "count": len(cw), "next": None}
        return {}
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fixtures})
    ctx.fixture = fix
    cw_ = C.Cw(ctx, FakeH())
    cw_.speed, cw_.weight, cw_.prime = speed, 50, prime
    return calls, cw_.play([(0, C.DOT), (300, 0)], 600)


FIX = ["key.log", "cw.log", "net.inject", "time.wait"]


class PrimeSched(unittest.TestCase):
    def test_held_one_unit(self):
        cw = C.Cw(None, None)
        cw.speed = 20
        self.assertEqual(cw.prime_sched(), ([(0, C.DOT), (60, 0)], 360))
        cw.speed = 60
        self.assertEqual(cw.prime_sched(), ([(0, C.DOT), (20, 0)], 160))


class OneTrain(unittest.TestCase):
    def test_one_inject_call_prime_then_schedule(self):
        calls, _ = play(FIX)
        ops = [op for op, _ in calls]
        self.assertEqual(ops.count("net.inject"), 1)
        self.assertLess(ops.index("key.log"), ops.index("net.inject"), "key.log started before the train")
        self.assertLess(ops.index("cw.log"), ops.index("net.inject"), "cw.log started before the train")
        a = next(a for op, a in calls if op == "net.inject")
        at = a["at_us"]
        self.assertEqual(at, sorted(set(at)), "no two packets at one offset")
        bits = dict(zip(at, (bytes.fromhex(p)[5] for p in a["payloads"])))
        self.assertEqual(bits[LEAD], C.CWX | C.DOT)
        self.assertEqual(bits[LEAD + 40_000], C.CWX | C.DOT)
        self.assertEqual(bits[LEAD + 60_000], 0, "the prime released after one unit")
        self.assertEqual(bits[LEAD + 340_000], 0)
        self.assertEqual(bits[LEAD + 360_000], C.CWX | C.DOT, "the schedule's press right after the prime")
        self.assertEqual(bits[LEAD + 660_000], 0)

    def test_logs_judged_from_the_schedule(self):
        _, log = play(FIX)
        self.assertEqual(log.edge(0), T_SCHED)
        self.assertEqual(log.marks, [(T_SCHED + 500, T_SCHED + 300_400)])
        self.assertEqual(log.press_note(), "")

    def test_key_log_alone(self):
        _, log = play(["key.log", "net.inject", "time.wait"])
        self.assertFalse(log.from_cw)
        self.assertEqual(log.marks, [(T_SCHED + 1_000, T_SCHED + 301_000)])

    def test_a_prime_with_no_mark_is_a_runner_fault(self):
        with self.assertRaises(core.RunnerFault) as e:
            play(FIX, mark=False)
        self.assertIn("the priming dot formed no mark", str(e.exception))

    def test_unprimed_keeps_every_entry(self):
        _, log = play(FIX, prime=False)
        self.assertEqual(log.edge(0), BASE + LEAD)
        self.assertEqual(len(log.marks), 2)


class AfterPrime(unittest.TestCase):
    def test_split(self):
        key, hp, cw = prime_entries()
        rep, formed = C.after_prime({"key": key, "hp": hp, "cw": cw, "rf": None}, T_SCHED)
        self.assertTrue(formed)
        self.assertEqual([e["t_us"] for e in rep["hp"]], [T_SCHED, T_SCHED + 300_000])
        self.assertIsNone(rep["rf"])

    def test_formed_from_key_log_without_cw_log(self):
        key, hp, _ = prime_entries()
        self.assertTrue(C.after_prime({"key": key, "hp": hp, "cw": None}, T_SCHED)[1])
        key, hp, _ = prime_entries(mark=False)
        self.assertFalse(C.after_prime({"key": key, "hp": hp, "cw": None}, T_SCHED)[1])


class HpKw(unittest.TestCase):
    """Host.write's keepalive repeats hp_kw: the CW host's must be the session's state (DUC0, DDC0, drive), not a
    default packet (DUC0 14.2 MHz, drive 0), which in T-B10-51 (2) moved DUC0 while keyed (unkey reason 6; the
    model's run of 22 Dec)."""

    def test_packets_and_hp_kw(self):
        cw = C.Cw(None, FakeH())
        p = cw.hp(C.CWX | C.DOT)
        self.assertEqual(p, C.high_priority(run=True, ddc0_hz=7.1e6, duc0_hz=C.F_TX, drive=C.CW_DRIVE, cwx=C.CWX | C.DOT))
        self.assertEqual(cw.h.hp_kw, {"ddc0_hz": 7.1e6, "duc0_hz": C.F_TX, "drive": C.CW_DRIVE})
        cw.ddc0_hz = C.F_TX
        cw.hp(duc0_hz=7.1e6)
        self.assertEqual(cw.h.hp_kw, {"ddc0_hz": C.F_TX, "duc0_hz": 7.1e6, "drive": C.CW_DRIVE})

    def test_after_an_injected_train_hp_kw_is_its_last_state(self):
        calls = []

        def fix(op, **a):
            calls.append(op)
            if op == "net.inject":
                return {"t_us": [BASE + x for x in a["at_us"]]}
            if op == "key.log":
                return {"key": [], "hp": [], "count_key": 0, "count_hp": 0, "t_us": 5, "dropped": 0}
            return {}
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["key.log", "net.inject", "time.wait"]})
        ctx.fixture = fix
        cw = C.Cw(ctx, FakeH())
        cw.speed, cw.weight, cw.ddc0_hz = 20, 50, C.F_TX
        seen = []
        cw.play([(0, C.DOT), (5, 0)], 300, after_train=lambda: seen.append(dict(cw.h.hp_kw)), duc0_hz=7.1e6)
        self.assertEqual(seen, [{"ddc0_hz": C.F_TX, "duc0_hz": 7.1e6, "drive": C.CW_DRIVE}])

    def test_idle_sends_the_session_state(self):
        cw = C.Cw(None, FakeH())
        cw.ddc0_hz = C.F_TX
        from unittest import mock
        with mock.patch.object(C.time, "sleep", lambda s: None), mock.patch.object(C, "Elapsed") as E:
            E.return_value.more.side_effect = [True, False]
            E.return_value.left.return_value = 0.0
            cw.idle(0.02)
        self.assertEqual(cw.h.sent[-1][1], C.high_priority(run=True, ddc0_hz=C.F_TX, duc0_hz=C.F_TX, drive=C.CW_DRIVE))


if __name__ == "__main__":
    unittest.main()
