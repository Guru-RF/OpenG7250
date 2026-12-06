"""Timeouts in the catalogue (radio s; the runner's default is 30 s) for tests that need more: T-A1-24 does a full
update since its relabel and gets the update tests' 900 s (emu run of 8301bf17: 'timeout: 30.0 s emulated'); the
Set IP tests wait up to 70 s per deferred store write (0121). No network. GPL-3.0-or-later, (c) 2026 ON8ST."""
import json
import unittest
from pathlib import Path

CAT = Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json"


def rows():
    c = json.loads(CAT.read_text())
    tests = c["tests"] if isinstance(c, dict) else c
    return {t["id"]: t for t in tests if isinstance(t, dict) and "id" in t}


class Timeouts(unittest.TestCase):
    def test_t_a1_24_as_the_update_tests(self):
        r = rows()
        self.assertEqual(r["T-A1-24"].get("timeout_s"), 900)
        self.assertEqual(r["T-A1-24"].get("timeout_s"), r["T-A1-68"].get("timeout_s"))

    def test_set_ip_tests_cover_their_store_waits(self):
        from testbench.t_setip import STORE_BY_S
        r = rows()
        for tid, waits in (("T-B3-25", 4), ("T-B3-29", 2), ("T-B3-34", 3)):
            self.assertGreaterEqual(r[tid].get("timeout_s", 30), waits * STORE_BY_S + 120, tid)


if __name__ == "__main__":
    unittest.main()
