"""T-A3-83 (A3.10 time base stops, spec 9686ae02): the row's points and its block until emu's fixture. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core, t_a3_83 as S

CAT = json.loads((Path(__file__).resolve().parent.parent / "catalogue" / "catalogue.json").read_text())
ROWS = {t["id"]: t for t in CAT["tests"]}

S0 = {"fault_19": 0, "rx_lost": 10, "reset_watchdog": 1, "reset_software": 4}


class Row(unittest.TestCase):
    def test_an_emulator_row(self):
        r = ROWS["T-A3-83"]
        self.assertEqual((r["target"], r["also"]), ("emulator", []))

    def test_blocked_until_the_fixture(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["console.log", "hw.trace"]})
        with self.assertRaises(core.Blocked) as e:
            S.t_a3_83(c)
        self.assertIn("stops the time base", str(e.exception))


class Points(unittest.TestCase):
    def test_fault(self):
        regs = {"safety": 1, "code": 19, "class": 2}
        log = ["start", "dl1-cycle-counter"]
        con = ["dl1: cycle counter stopped"]
        s1 = dict(S0, fault_19=1)
        self.assertTrue(all(ok for _, ok, _ in S.fault_point(regs, log, con, S0, s1)))
        bad = S.fault_point(dict(regs, code=10), [], con * 2, S0, dict(S0, fault_19=2))
        self.assertEqual([ok for _, ok, _ in bad], [False, False, False, False])

    def test_shed(self):
        s1 = dict(S0, rx_lost=900)
        self.assertTrue(all(ok for _, ok, _ in S.shed_point(0, 200, S0, s1, True)))
        r = S.shed_point(3, 0, S0, S0, False)
        self.assertEqual([ok for _, ok, _ in r], [False, False])

    def test_no_reset(self):
        self.assertTrue(S.no_reset_point(S0, S0, b"\x02", b"\x02", ["fine"])[0])
        self.assertFalse(S.no_reset_point(S0, dict(S0, reset_watchdog=2), b"\x02", b"\x02", [])[0])
        self.assertFalse(S.no_reset_point(S0, S0, b"\x02", b"\x03", [])[0])
        self.assertFalse(S.no_reset_point(S0, S0, b"\x02", b"\x02", ["FAULT code 17 WDT_RESET_AT_START"])[0])

    def test_restart(self):
        self.assertTrue(S.restart_point(S0, dict(S0, reset_software=5), b"\x02")[0])
        self.assertFalse(S.restart_point(S0, dict(S0, reset_software=6), b"\x02")[0], "two resets")
        self.assertFalse(S.restart_point(S0, dict(S0, reset_software=5, reset_watchdog=2), b"\x02")[0])
        self.assertFalse(S.restart_point(S0, dict(S0, reset_software=5), b"\x03")[0])

    def test_unkey(self):
        self.assertTrue(S.unkey_point(5 << 16, 6 << 16 | 2)[0])
        self.assertFalse(S.unkey_point(5 << 16 | 1, 6 << 16)[0], "still keyed")
        self.assertFalse(S.unkey_point(2 << 16, 6 << 16)[0], "reason 2")
        self.assertFalse(S.unkey_point(5 << 16, 4 << 16)[0], "drop 4")
        self.assertFalse(S.unkey_point(None, None)[0])


if __name__ == "__main__":
    unittest.main()
