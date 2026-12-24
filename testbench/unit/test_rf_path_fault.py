"""T-A1-109's fault case (6e087db): while SAFETY_STATE is 1, RF_PATH_TEST gets 48 and drives nothing. Judged on a fake
radio in fault after a watchdog reset, on one that accepts the command in fault, and without the fixtures (a part).
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from contextlib import contextmanager
from unittest import mock

from testbench import t_proposed as tp
from testbench.core import Ctx


def run(accepts=False, fixtures=("hw.observe", "reset.wdt", "power.cycle", "sensor.set")):
    state = {"fault": False, "test": False, "calls": []}
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures), "model": {"measurement_build": True}})

    def fixture(op, **a):
        state["calls"].append(op)
        if op == "reset.wdt":
            state["fault"] = True
        if op == "power.cycle":
            state["fault"] = state["test"] = False
        return {}
    ctx.fixture = fixture

    class U:
        def req(self, cmd, payload=b""):
            if state["fault"] and not accepts:
                return {"status": 48}
            state["test"] = True
            return {"status": 0, "payload": bytes(8)}

    @contextmanager
    def updating(ctx_, s, restart_at_end=True):
        yield U()

    class H:
        def __init__(self, *a, **k):
            pass

        def __enter__(self):
            return self

        def __exit__(self, *a):
            return False

        def stop(self, *a, **k):
            pass

    tx = {k: 1 - v for k, v in tp.RX_LEVELS.items()}
    # PA10 as its pin level: 0 (enabled) in the test state, 1 (disabled, high) otherwise
    outputs = lambda c: ((tx, 0, 0x41, 0, False) if state["test"] else (dict(tp.RX_LEVELS), 1, 0, 0, False))
    with mock.patch.object(tp, "Host", H), mock.patch.object(tp, "session", lambda h: []), \
            mock.patch.object(tp, "read", lambda h, a: 1 if state["fault"] else 0), \
            mock.patch.object(tp, "rf_outputs", outputs), \
            mock.patch("testbench.p2.wait_reachable", lambda *a, **k: 0.0), \
            mock.patch("testbench.t_m3_faults.wait_reachable", lambda *a, **k: 0.0), \
            mock.patch("testbench.t_m3_faults.sensors", lambda c, **kv: None), \
            mock.patch("testbench.t_update.updating", updating):
        tp.in_fault(ctx, b"s" * 32, lambda r: r["status"] if r else None)
    return ctx, state


class Fault(unittest.TestCase):
    def test_48_and_nothing_driven(self):
        ctx, state = run()
        self.assertTrue(ctx.checks and all(c["ok"] for c in ctx.checks), ctx.checks)
        self.assertEqual(state["calls"][-1], "power.cycle", "the fault left with a power cycle")

    def test_a_radio_that_starts_a_test_state_in_fault_fails(self):
        ctx, _ = run(accepts=True)
        bad = [c["name"] for c in ctx.checks if not c["ok"]]
        self.assertIn("while SAFETY_STATE is 1 (a fault): 48", bad)
        self.assertTrue(any("nothing driven" in n for n in bad), bad)

    def test_without_the_fixtures_a_part(self):
        ctx, state = run(fixtures=("hw.observe",))
        self.assertEqual(ctx.checks, [])
        self.assertTrue(ctx.parts and "reset.wdt" in ctx.parts[0])
        self.assertEqual(state["calls"], [])


if __name__ == "__main__":
    unittest.main()
