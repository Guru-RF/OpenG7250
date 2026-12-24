"""Negative checks held in radio time (core.judge_silent; T-A1-90, T-A1-101): on an emulator at a quarter of host
speed the window lasts four times as long on the host, an answer inside it fails, and a window the wall cap ends
early is a part, never a pass. A fake radio clock; no network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, p2
from testbench import t_stored
from testbench.core import Ctx


class SlowClock:
    """Radio time advancing `rate` radio s per probe step of 1 host s (rate 0.25: the emulator at a quarter)."""

    def __init__(self, rate):
        self.rate, self.host, self.radio = rate, 0.0, 0.0

    def step(self):
        self.host += 1.0
        self.radio += self.rate

    def now(self, *_):
        return self.radio


def run(clock, probe_answers_at=None, cap=False):
    ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
    calls = []

    def probe():
        clock.step()
        calls.append(clock.radio)
        return "a discovery answer" if probe_answers_at is not None and clock.radio >= probe_answers_at else None
    mono = iter(range(0, 10 ** 6, 1000 if cap else 1))
    with mock.patch.object(core.RadioClock, "now", lambda self: clock.now()), \
            mock.patch.object(core.time, "monotonic", lambda: float(next(mono))), \
            mock.patch.object(core.time, "sleep", lambda s: None):
        ok = core.judge_silent(ctx, "silent", 5.0, probe)
    return ctx, ok, calls


class JudgeSilent(unittest.TestCase):
    def test_the_window_is_radio_time(self):
        clock = SlowClock(0.25)
        ctx, ok, calls = run(clock)
        self.assertTrue(ok)
        self.assertEqual(ctx.checks[0]["ok"], True)
        self.assertGreaterEqual(clock.radio, 5.0)
        self.assertGreaterEqual(clock.host, 20.0)  # four times the window on the host
        self.assertIn("s of radio time", ctx.checks[0]["detail"])

    def test_an_answer_late_in_the_scaled_window_fails(self):
        # 4.5 radio s in: a host-clock window of 5 s would have ended long before (at 1.25 radio s)
        ctx, ok, _ = run(SlowClock(0.25), probe_answers_at=4.5)
        self.assertFalse(ok)
        self.assertFalse(ctx.checks[0]["ok"])
        self.assertIn("a discovery answer", ctx.checks[0]["detail"])

    def test_the_wall_cap_is_a_part_not_a_pass(self):
        ctx, ok, _ = run(SlowClock(0.0), cap=True)  # radio time stands still; the wall cap ends it
        self.assertEqual(ctx.checks, [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("not judged" in p for p in ctx.parts))


class FakeHost:
    """recv() steps the slow clock one host second and hands out what `script(radio_t)` gives then."""

    def __init__(self, clock, script):
        self.clock, self.script, self.sent = clock, script, 0

    def recv(self, timeout=0.5, from_port=None):
        self.clock.step()
        return [g for g in self.script(self.clock.radio) if from_port is None or g[0] == from_port]

    def discover(self, timeout=0.5):
        self.sent += 1
        return [x for _, x, _ in self.recv(timeout, 1024)]


def with_clock(clock, fn, cap=False):
    mono = iter(range(0, 10 ** 6, 1000 if cap else 1))
    with mock.patch.object(core.RadioClock, "now", lambda self: clock.now()), \
            mock.patch.object(core.time, "monotonic", lambda: float(next(mono))), \
            mock.patch.object(p2.time, "monotonic", lambda: float(next(mono))), \
            mock.patch.object(core.time, "sleep", lambda s: None):
        return fn()


class HostWindows(unittest.TestCase):
    """p2.none_for, discovery_silent, collect_for (group N: T-B6-10, -13, -18 to -20, T-B7-04, T-B3-20, -26, -33,
    T-B8-07, T-B11-03, T-A2-10, -13, -16, T-A1-60)."""

    def test_none_for_fails_on_a_late_packet_from_the_port_it_watches(self):
        late = lambda t: [(1035, b"x" * 8, 0.0)] if t >= 0.12 else [(1025, b"s", 0.0)]  # status packets pass
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        clock = SlowClock(0.01)  # 0.01 radio s per host s: 0.15 radio s is 15 host s
        ok = with_clock(clock, lambda: p2.none_for(ctx, FakeHost(clock, late), "DDC0 stops", 0.15, 1035))
        self.assertFalse(ok)
        self.assertIn("radio port 1035", ctx.checks[0]["detail"])
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        clock = SlowClock(0.01)
        ok = with_clock(clock, lambda: p2.none_for(ctx, FakeHost(clock, lambda t: [(1025, b"s", 0.0)]), "x", 0.15,
                                                   1035))
        self.assertTrue(ok)
        self.assertGreaterEqual(clock.host, 15)

    def test_discovery_silent_keeps_asking(self):
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        clock = SlowClock(0.1)
        h = FakeHost(clock, lambda t: [(1024, b"r" * 60, 0.0)] if t >= 0.45 else [])
        self.assertFalse(with_clock(clock, lambda: p2.discovery_silent(ctx, h, "silent", 0.5)))
        self.assertGreaterEqual(h.sent, 4)

    def test_collect_for_gathers_the_whole_radio_window(self):
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        clock = SlowClock(0.25)
        got = with_clock(clock, lambda: p2.collect_for(ctx, FakeHost(clock, lambda t: [(7250, b"n", t)]), 1.0, 7250))
        self.assertEqual(len(got), 4)  # one per host s, four host s for one radio s
        self.assertFalse(ctx.no_pass)

    def test_collect_for_capped_is_a_part(self):
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        clock = SlowClock(0.0)
        with_clock(clock, lambda: p2.collect_for(ctx, FakeHost(clock, lambda t: []), 1.0, what="copies"), cap=True)
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any(x.startswith("copies: the bench's wall cap") for x in ctx.parts))


class FormerAddress(unittest.TestCase):
    def test_silent_at_probes_discovery_and_identify_for_the_radio_window(self):
        sent = []

        class H:
            def __init__(self, net):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

            def discover(self, t):
                sent.append("discovery")
                return []

        class M(H):
            def req(self, cmd, timeout=None):
                sent.append(cmd)
                return None
        seen = {}

        def judge(ctx, name, radio_s, probe, every=0.0):
            seen.update(name=name, radio_s=radio_s, got=probe())
            return True
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(t_stored, "Host", H), mock.patch.object(t_stored, "Mgmt", M), \
                mock.patch.object(core, "judge_silent", judge):
            t_stored.silent_at(ctx, object(), "former silent")
        self.assertEqual(seen, dict(name="former silent", radio_s=t_stored.FORMER_S, got=[]))
        self.assertEqual(sent, ["discovery", "IDENTIFY"])


class RecvMulti(unittest.TestCase):
    """t_a2.recv_multi with ctx (T-A2-13): the window is radio time; capped, a part."""

    def hosts(self):
        import socket as so

        class H:
            def __init__(self):
                self.s = so.socket(so.AF_INET, so.SOCK_DGRAM)
                self.s.bind(("127.0.0.1", 0))
                self.net = type("N", (), {"radio_port": staticmethod(lambda src: src[1])})()
        return {"a": H()}

    def test_half_speed_radio_doubles_the_host_window(self):
        import time as t
        from testbench import t_a2
        hs = self.hosts()
        t0 = t.monotonic()
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(core.RadioClock, "now", lambda self: (t.monotonic() - t0) * 0.5):
            t_a2.recv_multi(hs, 0.3, ctx=ctx)
        el = t.monotonic() - t0
        hs["a"].s.close()
        self.assertTrue(0.55 <= el <= 1.2, el)
        self.assertFalse(ctx.no_pass)

    def test_capped_window_is_a_part(self):
        from testbench import t_a2
        hs = self.hosts()
        ctx = Ctx({"radio": {"ip": "192.0.2.1"}})
        with mock.patch.object(core.RadioClock, "now", lambda self: 0.0), mock.patch.object(core, "WALL_CAP", (1, 0.2)):
            t_a2.recv_multi(hs, 0.3, ctx=ctx)
        hs["a"].s.close()
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("wall cap" in p for p in ctx.parts))


if __name__ == "__main__":
    unittest.main()
