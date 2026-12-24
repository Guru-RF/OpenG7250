"""T-A3-61's DAC part holds its forced value (openg7250, 6 Dec 2026: "a value the image could overwrite tests
nothing"; dac.force hold, emu/bench 4a5336e) and releases it with null after each channel. Fake fixtures; no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import t_a3
from testbench.core import Ctx


def run(fixtures, dac_case=1):
    calls, cleaned = [], []
    ctx = Ctx({"radio": {"ip": "127.0.0.1"}, "fixtures": list(fixtures)})
    ctx.params = dict(getattr(ctx, "params", {}) or {}, dac_case=dac_case)
    ctx.fixture = lambda op, **a: calls.append((op, a)) or {}
    with mock.patch.object(t_a3, "wait_radio", lambda c, ms: None), \
            mock.patch.object(t_a3, "faults", lambda c: (16, 0)), \
            mock.patch.object(t_a3, "fault16", lambda code, flags: code == 16):
        t_a3.dac_case(ctx, cleaned.append)
    return ctx, calls, cleaned


class DacCaseHold(unittest.TestCase):
    def test_each_channel_held_then_released(self):
        ctx, calls, cleaned = run(["dac.force"])
        self.assertEqual(calls, [c for ch in (2, 7, 8) for c in
                                 (("dac.force", {"channel": ch, "value": 1, "hold": True}),
                                  ("dac.force", {"channel": ch, "value": None}))])
        self.assertEqual(cleaned, ["DAC channel 2", "DAC channel 7", "DAC channel 8"])
        self.assertTrue(all(c["ok"] for c in ctx.checks))

    def test_without_the_fixture_a_note(self):
        ctx, calls, _ = run([])
        self.assertEqual(calls, [])
        self.assertTrue(any(n.startswith("DAC part") for n in ctx.notes))


if __name__ == "__main__":
    unittest.main()
