"""Gate 605 N1: the note on the rows that judge a span across a WFI (time_base_n1), added by run_one on the emulator
only, a note and never a check."""
import unittest

from testbench import core, time_base_n1 as n1

MARKED = ("T-A3-82", "T-B10-07", "T-B10-16", "T-B10-50", "T-A3-81", "T-A3-51", "T-A3-13", "T-B10-11", "T-B10-32",
          "T-A3-76", "T-A3-52", "T-A3-54", "T-B9-01", "T-B10-51")


class Ctx:
    def __init__(self, kind):
        self.endpoint = {"kind": kind}
        self.kind = kind
        self.notes, self.checks = [], []


class Rows(unittest.TestCase):
    def test_the_fourteen(self):
        self.assertEqual(set(n1.ROWS), set(MARKED))

    def test_each_registered(self):
        from testbench import __main__  # noqa: F401 - registers every row
        for t in MARKED:
            self.assertIn(t, core.REGISTRY, t)

    def test_text_names_the_clock_and_no_widening(self):
        for t in MARKED:
            s = n1.text(t)
            self.assertIn("gate 605 N1", s)
            self.assertIn("virtual time", s)
            self.assertIn("no bound widened", s)
            self.assertIn("none of fw-m4's N1 fields", s)

    def test_a3_82_second_figure(self):
        self.assertIn("step_tick_limits_us", n1.text("T-A3-82"))
        self.assertNotIn("step_tick_limits_us", n1.FW_N1_FIELDS)
        self.assertIn("whole P2::tick_limits call", n1.text("T-A3-82"))
        self.assertNotIn("limits-step call", n1.text("T-A3-82"))

    def test_no_marked_row_reads_an_n1_field(self):
        for t in MARKED:
            spans, image = n1.ROWS[t]
            for f in n1.FW_N1_FIELDS:
                self.assertNotIn(f, spans + (image or ""), (t, f))

    def test_reported_fields(self):
        s = n1.text("T-EMU-BUSLOAD-192")
        self.assertIn("hp_gap_max_us", s)
        self.assertIn("lower bound only", s)
        self.assertIn("not judged", s)
        for fs in n1.REPORTED.values():
            self.assertTrue(set(fs) <= set(n1.FW_N1_FIELDS))

    def test_other_rows_none(self):
        self.assertIsNone(n1.text("T-A1-01"))


class Note(unittest.TestCase):
    def test_emulator_only(self):
        c = Ctx("emulator")
        n1.note(c, "T-B10-07")
        self.assertEqual(len(c.notes), 1)
        self.assertEqual(c.checks, [])
        m = Ctx("refmodel")
        n1.note(m, "T-B10-07")
        self.assertEqual(m.notes, [])

    def test_unnamed_row_nothing(self):
        c = Ctx("emulator")
        n1.note(c, "T-A1-01")
        self.assertEqual(c.notes, [])

    def test_run_one_adds_it_without_a_check(self):
        src = open(core.__file__).read()
        i = src.index("def run_one(")
        j = src.find("\ndef ", i + 10)
        body = src[i:j if j > 0 else len(src)]
        self.assertIn("from .time_base_n1 import note", body)
        self.assertLess(body.index("fn(ctx)"), body.index("from .time_base_n1 import note"))


if __name__ == "__main__":
    unittest.main()
