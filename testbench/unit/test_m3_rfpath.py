"""t_m3_rfpath helpers: the rf.log reading (Path.at, Path.state), t_settle from params, and the skip without rf.log.
No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_m3_rfpath as R

EVENTS = [{"t_us": 100, "kind": "relay", "value": 3}, {"t_us": 200, "kind": "relay", "value": 5},
          {"t_us": 220, "kind": "tr", "value": 1}, {"t_us": 240, "kind": "send", "value": 1},
          {"t_us": 245, "kind": "rf", "value": 1}]


class Helpers(unittest.TestCase):
    def path(self):
        p = R.Path.__new__(R.Path)
        p.ctx = mock.Mock()
        p.ctx.fixture = lambda op, **a: {"events": EVENTS}
        return p

    def test_at_and_state(self):
        p = self.path()
        self.assertEqual(p.at("relay", 5), 200)
        self.assertEqual(p.at("relay", 3, after=150), None)
        self.assertEqual(p.at("rf", 1, after=245), 245)
        self.assertEqual(p.state(), 5)

    def test_t_settle_default_and_param(self):
        self.assertEqual(R.t_settle_us(core.Ctx({"radio": {"ip": "x"}})), 20_000)
        self.assertEqual(R.t_settle_us(core.Ctx({"radio": {"ip": "x"}}, {"t_settle_ms": 35})), 35_000)

    def test_without_rf_log_a_skip(self):
        ctx = core.Ctx({"radio": {"ip": "192.0.2.1"}, "fixtures": []})
        with mock.patch.dict(core.REGISTRY, {"T-X": R.t_a3_27}), mock.patch.object(R, "Host", mock.MagicMock()):
            r = core.run_one("T-X", ctx)
        self.assertEqual((r["status"], r["reason"][:15]), ("skip", "fixture:rf.log"))


if __name__ == "__main__":
    unittest.main()
