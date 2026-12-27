"""The first batch of rows opened to the emulator (openg7250, 27 Dec): B10 arm logic and B11 PTT rules also on the
emulator (emu-keys), the emulator's limits named in each result, the radio side unchanged; T-A3-82 an emulator row.
No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import unittest
from pathlib import Path

from testbench import core, t_b10_more as T

CAT = json.loads((Path(__file__).resolve().parent.parent / "catalogue" / "catalogue.json").read_text())
ROWS = {t["id"]: t for t in CAT["tests"]}
B10 = ("T-B10-02", "T-B10-05", "T-B10-07", "T-B10-12", "T-B10-17", "T-B10-20", "T-B10-25", "T-B10-27")


class Catalogue(unittest.TestCase):
    def test_b10_batch_also_emulator_radio_kept(self):
        for t in B10:
            self.assertEqual((ROWS[t]["target"], sorted(ROWS[t]["also"])), ("needs-radio", ["emulator", "host"]), t)

    def test_t_a3_82_an_emulator_row(self):
        r = ROWS["T-A3-82"]
        self.assertEqual((r["target"], r["also"]), ("emulator", []))
        self.assertIn("cpu.stall", r["needs"])
        self.assertGreaterEqual(r.get("timeout_s", 30), 3600)


class Limits(unittest.TestCase):
    def ctx(self, kind):
        return core.Ctx({"kind": kind, "radio": {"ip": "x"}, "fixtures": []})

    def test_named_on_the_emulator(self):
        c = self.ctx("emulator")
        T.emu_limit(c, "the unkey's time from rf.log")
        k = c.checks[-1]
        self.assertTrue(k["ok"] and "information (not judged)" in k["name"])
        self.assertIn("emu-keys", k["detail"])
        self.assertIn("no RF measured", k["detail"])
        self.assertIn("the unkey's time from rf.log", k["detail"])

    def test_nothing_on_the_model(self):
        c = self.ctx("model")
        T.emu_limit(c)
        self.assertEqual(c.checks, [])


if __name__ == "__main__":
    unittest.main()
