"""drill.Drill and drill.main without a network: the first failed check stops the drill, the ends by design, the
key gate (no keyed step without --allow-key and --dummy-load), the clean-up after every outcome, the preflight.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import argparse
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from testbench import core, drill

KEYED = ("limits", "armed", "ptt", "keyed_timeout", "tx_time", "disarm")


class Fake(drill.Drill):
    """Every step records its call; `fail` names a step whose check fails, `boom` one that raises."""

    def __init__(self, tx=0x1F, allow_key=False, fail=None, boom=None):
        super().__init__(core.Ctx({"radio": {"ip": "192.0.2.1"}}), allow_key=allow_key)
        self.called, self.tx, self.fail, self.boom = [], tx, fail, boom
        for name in self.STEPS:
            if name not in ("implemented", "locked", "gate"):  # the steps that judge the record only: real
                setattr(self, name, self._step(name))

    def _step(self, name):
        def f():
            self.called.append(name)
            if name == "capability":
                self.record["tx"] = self.tx
            if name == self.boom:
                raise OSError("network gone")
            self.must(name, name != self.fail, "observed")
        return f

    def arm(self):
        self.called.append("arm")
        return 12 << 8  # refused, NOT_CALIBRATED

    def cleanup(self):
        self.cleaned = True


class Sequence(unittest.TestCase):
    def test_a_failed_check_stops_the_drill_and_cleans_up(self):
        d = Fake(allow_key=True, fail="watchdog")
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "stopped")
        self.assertEqual(d.called[-1], "watchdog")
        self.assertFalse(set(KEYED) & set(d.called))
        self.assertTrue(d.cleaned)
        self.assertEqual(d.steps[-1][1], "STOP")

    def test_tx_locked_ends_at_the_refused_arm(self):
        d = Fake(tx=0x0F, allow_key=True)  # bit 4 = 0: not calibrated
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "ended")
        self.assertEqual(d.called[-1], "arm")
        self.assertFalse(set(KEYED) & set(d.called))
        self.assertTrue(d.cleaned)

    def test_tx_locked_but_the_arm_accepted_is_a_stop(self):
        d = Fake(tx=0x0F)
        d.arm = lambda: 1  # armed although bit 4 = 0
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "stopped")

    def test_no_keyed_step_without_the_flags(self):
        d = Fake(tx=0x1F, allow_key=False)
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "ended")
        self.assertFalse(set(KEYED) & set(d.called))
        self.assertIn("keying not allowed", d.steps[-1][0])

    def test_with_the_flags_every_step_runs(self):
        d = Fake(tx=0x1F, allow_key=True)
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "completed")
        self.assertEqual([c for c in d.called if c in KEYED], list(KEYED))

    def test_tx_not_implemented_ends(self):
        d = Fake(tx=0x0D, allow_key=True)  # bit 1 = 0
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "ended")
        self.assertEqual(d.called[-1], "capability")

    def test_an_unexpected_error_is_a_stop_with_the_clean_up(self):
        d = Fake(allow_key=True, boom="ptt")
        with mock.patch("builtins.print"):
            self.assertEqual(d.run(), "stopped")
        self.assertTrue(d.cleaned)
        self.assertEqual(d.steps[-1][:2], ("unexpected", "STOP"))


class Preflight(unittest.TestCase):
    def args(self, ep, **kw):
        f = Path(tempfile.mkdtemp()) / "ep.json"
        f.write_text(json.dumps(ep))
        return argparse.Namespace(endpoint=str(f), dry_run=kw.get("dry_run", False), allow_key=kw.get("allow_key", False),
                                  dummy_load=kw.get("dummy_load", False), param=[], o=None)

    def test_a_stand_in_needs_dry_run(self):
        with mock.patch("builtins.print"):
            self.assertEqual(drill.main(self.args({"kind": "refmodel", "radio": {"ip": "127.0.0.1"}})), 2)

    def test_allow_key_needs_the_dummy_load(self):
        with mock.patch("builtins.print"):
            self.assertEqual(drill.main(self.args({"kind": "radio", "radio": {"ip": "192.0.2.1"}}, allow_key=True)), 2)

    def test_a_dry_run_never_talks_to_the_radio(self):
        with mock.patch("builtins.print"):
            self.assertEqual(drill.main(self.args({"kind": "radio", "radio": {"ip": "192.0.2.1"}}, dry_run=True)), 2)


if __name__ == "__main__":
    unittest.main()
