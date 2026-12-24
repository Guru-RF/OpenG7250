"""T-A1-109's forced half (0125): during the RF_PATH_TEST test state the TX path check still judges PB14 low and the
bias DAC at 0. Judged on a fake emulator with gpio.force and dac.force: one whose check keeps judging them passes;
one that exempts PB14 (or the bias DAC) in the test state, as it exempts the T/R lines and PA10, fails; without the
fixtures each half is a named part. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_proposed as tp
from testbench.core import Ctx


class Emu:
    def __init__(self, exempt=()):
        self.exempt = set(exempt)
        self.test_state, self.fault, self.forced, self.restarts = False, False, set(), 0

    def fixture(self, op, **a):
        if op == "dac.force" and a.get("value") is not None:  # emu/bench 4a5336e: 10 bits, held against the image
            assert 0 <= a["value"] <= 1023 and a.get("hold") is True, a
        what = "PB14" if op == "gpio.force" else f"bias{a.get('channel')}"
        if a.get("level", a.get("value")) is None:
            self.forced.discard(what)
        else:
            self.forced.add(what)
        return {}

    def tick(self):  # the TX path check over the 40 ms of a force
        judged = {w for w in self.forced if not (self.test_state and (w in self.exempt or w[:4] in self.exempt))}
        if judged:
            self.fault = True


def run(emu, fixtures=("hw.observe", "gpio.force", "dac.force")):
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures), "model": {"measurement_build": True}})
    ctx.fixture = emu.fixture

    class U:
        def req(self, cmd, payload=b""):
            emu.test_state = True
            return {"status": 0, "payload": bytes(8)}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()
        if restart_at_end:
            emu.restarts += 1
            emu.fault = emu.test_state = False

    def faults(ctx_):
        emu.test_state = False  # its session start ends the test state
        return (16, 1 << 16) if emu.fault else (0, 0)

    with mock.patch("testbench.t_update.updating", updating), mock.patch("testbench.t_a3.faults", faults), \
            mock.patch("testbench.t_a3.wait_radio", lambda c, ms: emu.tick()):
        tp.forced(ctx, b"s" * 32, lambda r: r["status"] if r else None)
    return ctx


def failed(ctx):
    return [c["name"] for c in ctx.checks if not c["ok"]]


class Forced(unittest.TestCase):
    def test_a_check_that_keeps_judging_pb14_and_the_bias_passes(self):
        emu = Emu()
        ctx = run(emu)
        self.assertEqual(failed(ctx), [])
        self.assertEqual(len(ctx.checks), 3 * 4)  # PB14 and three bias channels: accepted, fault 16, gone
        self.assertEqual(emu.restarts, 4)
        self.assertEqual(emu.forced, set(), "every force released")

    def test_pb14_exempt_in_the_test_state_fails(self):
        bad = failed(run(Emu(exempt={"PB14"})))
        self.assertEqual(bad, ["in the test state, PB14 held high (gpio.force): FAULT_CODE 16 TX_PATH_NOT_BLOCKED"])

    def test_the_bias_exempt_in_the_test_state_fails(self):
        bad = failed(run(Emu(exempt={"bias"})))
        self.assertEqual(len(bad), 3)
        self.assertTrue(all("bias DAC channel" in n for n in bad), bad)

    def test_without_the_fixtures_named_parts(self):
        ctx = run(Emu(), fixtures=("hw.observe",))
        self.assertEqual(ctx.checks, [])
        self.assertEqual(len(ctx.parts), 2)
        self.assertTrue(any("gpio.force" in p for p in ctx.parts) and any("dac.force" in p for p in ctx.parts))


if __name__ == "__main__":
    unittest.main()
