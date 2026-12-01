"""radio_day.py (PLAN 35 item 2): the stages in order, the stop rules of measurement-protocols.md 0.2, and the
guard-stopped tests carried into the keyed stage. Drill and runs faked, no network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import argparse
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from testbench import radio_day as D

OK = {"loads both": True, "rx set-up": True, "measurement build": True, "loads keyed": True, "wattmeter": True,
      "operator": True, "supply V": 13.8, "PA temp before": 24.0}
CAT = [dict(id="T-B3-09", target="needs-radio", scope="v1.0", tx_part=False),
       dict(id="T-B11-02", target="needs-radio", scope="v1.0", tx_part=False),
       dict(id="T-B6-28", target="needs-radio", scope="v1.0", tx_part=True),
       dict(id="T-A3-36", target="needs-radio", scope="v1.0", tx_part=True),
       dict(id="T-B5-01", target="emulator", scope="v1.0", tx_part=False)]


class T(unittest.TestCase):
    def day(self, inputs, results=None, drill_rc=0, allow_key=True, stage=None):
        tmp = Path(tempfile.mkdtemp())
        (tmp / "r.json").write_text(json.dumps({"radio-day": inputs}))
        (tmp / "ep.json").write_text(json.dumps({"kind": "refmodel", "radio": {"ip": "192.0.2.1"}}))
        ran = []
        results = results or {}

        def tests(a, ids, key, out):
            ran.append((key, list(ids)))
            return [dict(id=i, status=results.get(i, "pass"),
                         reason="part not run: TX guard refused PTT" if i == "T-B11-02" and not key else "")
                    for i in ids]
        a = argparse.Namespace(endpoint=str(tmp / "ep.json"), stage=stage, dry_run=True, allow_key=allow_key,
                               dummy_load=allow_key, readings=str(tmp / "r.json"), operator=False, param=[], o=str(tmp))
        with mock.patch.object(D, "run_tests", tests), mock.patch.object(D, "run_drill", lambda *x: drill_rc), \
                mock.patch("testbench.__main__.load_catalogue", lambda: {"tests": CAT}):
            rc = D.main(a)
        return rc, ran, json.loads((tmp / "radio-day.json").read_text())

    def test_all_stages_in_order_guard_stopped_carried_to_stage_3(self):
        rc, ran, log = self.day(OK)
        self.assertEqual(rc, 0)
        self.assertEqual([e["outcome"] for e in log], ["done", "done", "done"])
        self.assertEqual(ran[0], (False, ["T-B3-09", "T-B11-02"]))  # no RF
        self.assertEqual(ran[1], (False, ["T-B6-28"]))  # receive, T-B6-28 too
        self.assertEqual(ran[2], (True, ["T-A3-36", "T-B11-02"]))  # keyed, the guard-stopped test again

    def test_unconfirmed_setup_stops(self):
        rc, ran, log = self.day(dict(OK, **{"loads both": False}))
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])
        self.assertEqual(log[-1]["outcome"], "stopped")

    def test_supply_out_of_range_stops_the_keyed_stage(self):
        rc, ran, log = self.day(dict(OK, **{"supply V": 16.2}))
        self.assertEqual(rc, 1)
        self.assertEqual(len(ran), 2)  # stages 1 and 2 ran; 3 stopped before any keying
        self.assertTrue(any("supply" in w for w in log[-1]["why"]), log[-1])

    def test_a_failure_stops_the_day(self):
        rc, ran, log = self.day(OK, results={"T-B3-09": "fail"})
        self.assertEqual(rc, 1)
        self.assertEqual(len(ran), 1)
        self.assertIn("T-B3-09", log[-1]["why"][0])

    def test_a_drill_stop_stops(self):
        rc, ran, log = self.day(OK, drill_rc=1)
        self.assertEqual(rc, 1)
        self.assertEqual(ran, [])

    def test_no_allow_key_ends_before_stage_3(self):
        rc, ran, log = self.day(OK, allow_key=False)
        self.assertEqual(rc, 0)
        self.assertEqual(len(ran), 2)
        self.assertEqual(log[-1]["outcome"], "ended")

    def test_one_stage(self):
        rc, ran, log = self.day(OK, stage=2)
        self.assertEqual([k for k, _ in ran], [False])
        self.assertEqual(ran[0][1], ["T-B6-28"])


if __name__ == "__main__":
    unittest.main()
