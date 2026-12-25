"""Timeouts in the catalogue (radio s; the runner's default is 30 s) for tests that need more: T-A1-24 does a full
update since its relabel and gets the update tests' 900 s (emu run of 8301bf17: 'timeout: 30.0 s emulated'); the
Set IP tests wait up to 70 s per deferred store write (0121). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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


class LinkLocalConflicts(unittest.TestCase):
    """openg7250, 24 Dec 2026 (count of dedd9601): T-A1-10 ran past the default 30 s with cdb27b96's 'conflicts too'
    case; its timeout covers the bench's own waits (radio s)."""

    def test_t_a1_10_covers_its_waits(self):
        from testbench.t_linklocal import REACT_S
        r = rows()
        bounds = 40 + 40 + (REACT_S + 40) + 40 + 40 + 60 + 60 + 15
        self.assertGreaterEqual(r["T-A1-10"].get("timeout_s", 30), bounds)
        self.assertLessEqual(r["T-A1-10"]["timeout_s"], r["T-A1-73"]["timeout_s"], "T-A1-73 runs the same case and more")


class B11_18OnTheEmulator(unittest.TestCase):
    """spec 4c42f38d: T-B11-18 at 96 ksps, "a rate without loss" in its text; still an emulator row, not needs-radio."""

    def test_target(self):
        r = rows()["T-B11-18"]
        self.assertEqual((r["target"], r["also"]), ("emulator", []))


class RfLogAlso(unittest.TestCase):
    """openg7250, 6 Dec 2026: the rf.log rows keep their target and list the emulator in also."""

    def test_the_rf_log_rows(self):
        r = rows()
        for tid, target in (("T-A1-29", "needs-radio"), ("T-A3-13", "needs-radio"), ("T-B10-13", "needs-radio"),
                            ("T-B10-39", "needs-radio"), ("T-B10-40", "needs-radio"), ("T-B11-13", "host")):
            self.assertEqual(r[tid]["target"], target, tid)
            self.assertIn("emulator", r[tid]["also"], tid)


class EmuFixtureRetargets(unittest.TestCase):
    """openg7250, 6 Dec 2026: emu built vendor.install and ch394.mac, so these rows run on the emulator."""

    def test_retargeted(self):
        r = rows()
        self.assertEqual((r["T-B3-35"]["target"], r["T-B3-35"]["also"], r["T-B3-35"]["needs"]),
                         ("emulator", ["host"], ["ch394.mac"]))
        self.assertEqual((r["T-A1-99"]["target"], r["T-A1-99"]["also"]), ("emulator", ["host"]))



class MacTestTimeout(unittest.TestCase):
    """Count of fw/v2 02e69e16: T-B3-35 errored twice with 'timeout: 30.0 s emulated' (no entry, as T-A1-24 had)."""

    def test_t_b3_35_covers_its_seven_restarts(self):
        import inspect
        from testbench import t_setip
        src = inspect.getsource(t_setip.t_b3_35)
        self.assertEqual(src.count("restart(f\"") + src.count("restart(\""), 3,
                         "three restart calls: two per bad MAC (three MACs) and the put-back, seven restarts")
        self.assertGreaterEqual(rows()["T-B3-35"].get("timeout_s", 30), 7 * 40 + 60)


class EmulatorTargets(unittest.TestCase):
    """openg7250, 8 Dec 2026: the emulator runner takes only rows whose target is the emulator."""

    def test_t_a3_78_runs_on_the_emulator(self):
        r = rows()["T-A3-78"]
        self.assertEqual((r["target"], r["also"], r["needs"]), ("emulator", ["host"], []))

    def test_t_a3_13_stays_a_radio_row_with_rf_log_for_the_emulator(self):
        r = rows()["T-A3-13"]
        self.assertEqual((r["target"], r["needs"]), ("needs-radio", ["rf.log"]))
        self.assertIn("emulator", r["also"])


class Ek32Timeouts(unittest.TestCase):
    """openg7250, 14 Dec (emu's ek32 on 5a33f2a7-emu-keys): T-A1-29, T-A3-76 and T-A3-79 ended in 'timeout: 30.0 s
    emulated', the runner's default; their bodies need more emulated time."""

    def test_the_bodies_fit(self):
        from testbench.t_emu_a3 import RETUNES
        r = rows()
        self.assertGreaterEqual(r["T-A1-29"].get("timeout_s", 30), 2 * 40 + 17 + 60)
        self.assertGreaterEqual(r["T-A3-76"].get("timeout_s", 30), RETUNES * 0.102 + 120)
        self.assertGreaterEqual(r["T-A3-79"].get("timeout_s", 30), 2 * 40 + 60)


if __name__ == "__main__":
    unittest.main()
