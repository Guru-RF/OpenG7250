"""T-A3-65 under 0137 (spec 7182a8db): a sensor missing at start is SENSOR_IMPLAUSIBLE once no word was read for longer
than its P-SEN-2 detection time; the bench advances the radio's clock past the PA temperature's 600 s (time.advance), or
names a part. The full model suite on 8a8f1cb1 failed it (got (0, 0) at once). No network. MIT, Copyright (c) 2026
Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_proposed as P


class Detect(unittest.TestCase):
    def test_the_pa_temperature_600_s(self):
        self.assertEqual(P.sen2_detect_s(2, 0), 600.0)

    def test_a_sensor_it_does_not_name(self):
        with self.assertRaises(core.Skip):
            P.sen2_detect_s(3, 0)


class Run(unittest.TestCase):
    def go(self, fixtures):
        ctx = core.Ctx({"kind": "refmodel", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
        calls = []
        h = mock.MagicMock()
        h.__enter__.return_value = h
        h.recv_alive.return_value = [(1035, b"x", 0.0)]
        with mock.patch.object(P, "Host", lambda net: h), mock.patch("testbench.t_mgmt.tx_bit4", lambda h: 1), \
                mock.patch.object(P, "fresh", lambda c: None), mock.patch.object(P, "leave", lambda c: None), \
                mock.patch.object(P, "sensors", lambda c, **kv: calls.append(("sensors", kv))), \
                mock.patch("testbench.p2.wait_reachable", lambda *a, **k: None), \
                mock.patch.object(ctx, "fixture", lambda op, **a: calls.append((op, a)) or {}), \
                mock.patch.object(P, "read", lambda h, r: {0x0211: 9, 0x0213: 2}.get(r)):
            P.t_a3_65(ctx)
        return ctx, calls

    def test_the_clock_advanced_past_the_detection_time_before_the_reads(self):
        ctx, calls = self.go(["power.cycle", "time.advance"])
        self.assertEqual([c[0] for c in calls], ["sensors", "power.cycle", "time.advance"])
        self.assertEqual(calls[2][1], {"s": 601.0})
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True])

    def test_without_time_advance_a_part(self):
        ctx, calls = self.go(["power.cycle"])
        self.assertTrue(ctx.no_pass)
        self.assertIn("needs time.advance", ctx.parts[0])
        self.assertEqual(ctx.checks, [])


if __name__ == "__main__":
    unittest.main()
