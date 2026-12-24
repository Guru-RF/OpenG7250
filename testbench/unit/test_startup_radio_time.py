"""T-A1-69 (A1.11 "Bound on start-up", 0048, 0057): the start-up wait counted in emulated time, the clock the
verdict uses. The fw-de0c2e0-45d4-full run: the host loaded, the emulator at about 0.4 of real time, the link-local
answer at 13.43 s emulated came after 22 s of host time and the bench had given up. A fake host clock and a fake
emulator whose hw.observe runs at `speed` of it; the radio answers from `answer_s` of emulated time. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import contextlib
import unittest
from unittest import mock

from testbench import core
from testbench import t_mgmt as M
from testbench.core import Ctx

LL = "169.254.33.44"


class Emu:
    def __init__(self, answer_s, speed=0.4, frozen=False):
        self.host, self.speed, self.answer_s, self.frozen = 1000.0, speed, answer_s, frozen
        self.emu0 = self.host  # emulated time 0 at the power cycle

    def monotonic(self):
        return self.host

    def sleep(self, s):
        self.host += s

    def emu_s(self):
        return 0.0 if self.frozen else (self.host - self.emu0) * self.speed

    def answers(self):
        return self.answer_s is not None and self.emu_s() >= self.answer_s

    def fixture(self, name, /, **a):
        if name == "power.cycle":
            self.emu0 = self.host
        elif name == "hw.observe":
            return dict(t_us=int(self.emu_s() * 1e6))
        elif name == "net.endpoint":
            return dict(radio=dict(ip=LL if self.answers() else "192.168.73.10"),
                        fixtures=["hw.observe", "power.cycle", "net.endpoint"])
        return {}


def run(emu):
    ctx = Ctx(dict(radio=dict(ip="192.168.73.10"), fixtures=["hw.observe", "power.cycle", "net.endpoint"]))
    ctx.fixture = emu.fixture

    class Host:
        def __init__(self, net):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def discover(self, t):
            emu.sleep(t)
            return emu.answers()

    class Mgmt(Host):
        def req(self, cmd, timeout=None):
            emu.sleep(timeout or 0)
            return dict(status=0) if emu.answers() else None

    with contextlib.ExitStack() as st:
        for target, value in (("time.monotonic", emu.monotonic), ("time.sleep", emu.sleep),
                              ("testbench.p2.Host", Host), ("testbench.t_mgmt.Mgmt", Mgmt),
                              ("testbench.t_linklocal.dhcp_mode_stored", lambda c, label: True)):
            st.enter_context(mock.patch(target, value))
        M.startup(ctx, "no DHCP server (link-local)", M.START_LINKLOCAL_S)
    return ctx


def fails(ctx):
    return [c["name"] for c in ctx.checks if not c["ok"]]


class SlowHost(unittest.TestCase):
    def test_slow_emulator_answering_in_time_passes(self):
        """13.43 s emulated at 0.4x: 33.6 s of host time, past the old 22 s host give-up."""
        emu = Emu(answer_s=13.43)
        ctx = run(emu)
        self.assertEqual(fails(ctx), [])
        self.assertEqual(len(ctx.checks), 1)
        self.assertFalse(ctx.no_pass)
        self.assertGreater(emu.host - emu.emu0, M.START_LINKLOCAL_S + M.REACH_GRACE_S)  # longer than 22 s of host time

    def test_even_slower_still_passes(self):
        self.assertEqual(fails(run(Emu(answer_s=13.43, speed=0.1))), [])

    def test_late_answer_past_the_limit_in_emulated_time_fails(self):
        f = fails(run(Emu(answer_s=19.0)))  # answered, but after 17 s of emulated time
        self.assertEqual(len(f), 1)
        self.assertIn("answered within 17 s", f[0])

    def test_no_answer_within_limit_plus_grace_fails(self):
        ctx = run(Emu(answer_s=23.0))
        self.assertEqual(fails(ctx), ["no DHCP server (link-local): IDENTIFY and discovery answered"])
        self.assertIn("of radio time", ctx.checks[0]["detail"])

    def test_wall_cap_before_the_emulated_limit_is_a_part_not_a_fail(self):
        ctx = run(Emu(answer_s=13.43, frozen=True))  # the emulator's clock stands: the bench's give-up
        self.assertEqual(fails(ctx), [])
        self.assertTrue(ctx.no_pass)
        self.assertTrue(any("not judged" in p for p in ctx.parts))

    def test_real_time_model_unchanged(self):
        """On the model (no hw.observe) radio time is the wall clock: the wait counts wall seconds, as before."""
        emu = Emu(answer_s=12.0, speed=1.0)
        ctx = Ctx(dict(radio=dict(ip=LL), fixtures=["power.cycle"], kind="refmodel"))
        ctx.fixture = emu.fixture
        with mock.patch("time.monotonic", emu.monotonic), mock.patch("time.sleep", emu.sleep):
            got, waited, capped = core.radio_poll(ctx, 22, emu.answers, every=0.25)
        self.assertTrue(got)
        self.assertFalse(capped)
        self.assertAlmostEqual(waited, 12.0, delta=0.3)


class RadioPoll(unittest.TestCase):
    def test_counts_emulated_time(self):
        emu = Emu(answer_s=None)
        ctx = Ctx(dict(radio=dict(ip=LL), fixtures=["hw.observe"]))
        ctx.fixture = emu.fixture
        with mock.patch("time.monotonic", emu.monotonic), mock.patch("time.sleep", emu.sleep):
            got, waited, capped = core.radio_poll(ctx, 20, lambda: None)
        self.assertIsNone(got)
        self.assertFalse(capped)
        self.assertGreaterEqual(waited, 20)
        self.assertGreaterEqual(emu.host - emu.emu0, 20 / 0.4 - 1)  # 50 s of host time for 20 s emulated


if __name__ == "__main__":
    unittest.main()
