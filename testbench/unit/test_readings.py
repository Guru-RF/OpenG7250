"""readings.py (PLAN 35 item 1): operator inputs on the radio target, from a readings file or the terminal, typed and
range-checked, recorded in the result; none given is a named part. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import io
import unittest

from testbench import core, readings
from testbench.core import Ctx


def ctx_for(tid="T-X"):
    c = Ctx({"radio": {"ip": "192.0.2.1"}})
    c.__dict__["_test_id"] = tid
    return c


class T(unittest.TestCase):
    def tearDown(self):
        readings.SOURCES = None

    def test_no_sources_no_operator(self):
        c = ctx_for()
        self.assertFalse(c.operator)
        self.assertIsNone(c.reading("p", "wattmeter: forward average", "W", 0, 120))
        self.assertEqual(c.parts, ["wattmeter: forward average: no operator reading (W)"])

    def test_file_own_entry_before_default_and_recorded(self):
        readings.SOURCES = readings.Sources(file={"T-X": {"p": 2.5}, "*": {"p": 9.0, "q": 1}}, file_name="r.json")
        c = ctx_for()
        self.assertTrue(c.operator)
        self.assertEqual(c.reading("p", "power", "W", 0, 120), 2.5)
        self.assertEqual(c.reading("q", "other", "W"), 1.0)
        self.assertEqual([r["value"] for r in c.__dict__["_readings"]], [2.5, 1.0])
        self.assertEqual(c.__dict__["_readings"][0]["source"], "file:r.json")
        self.assertEqual(c.parts, [])

    def test_file_value_out_of_range_not_used(self):
        readings.SOURCES = readings.Sources(file={"*": {"p": 500}})
        c = ctx_for()
        self.assertIsNone(c.reading("p", "power", "W", 0, 120))
        self.assertTrue(any("not a number in W" in n for n in c.notes))
        self.assertTrue(c.parts)

    def test_terminal_asks_again_on_a_bad_value(self):
        out = io.StringIO()
        readings.SOURCES = readings.Sources(tty=True, stdin=io.StringIO("abc\n500\n4,5\n"), stderr=out)
        c = ctx_for()
        self.assertEqual(c.reading("p", "power", "W", 0, 120), 4.5)
        self.assertEqual(c.__dict__["_readings"][0]["source"], "operator")
        self.assertIn("[T-X] power (W [0..120]", out.getvalue())

    def test_terminal_empty_is_no_reading(self):
        readings.SOURCES = readings.Sources(tty=True, stdin=io.StringIO("\n"), stderr=io.StringIO())
        c = ctx_for()
        self.assertIsNone(c.reading("p", "power", "W"))
        self.assertTrue(c.parts)

    def test_confirm(self):
        readings.SOURCES = readings.Sources(file={"*": {"load": True, "no": False}})
        c = ctx_for()
        self.assertTrue(c.confirm("load", "dummy load connected"))
        self.assertFalse(c.confirm("no", "something"))
        self.assertFalse(c.confirm("missing", "else"))
        self.assertEqual(len(c.parts), 2)
        readings.SOURCES = readings.Sources(tty=True, stdin=io.StringIO("y\nn\n"), stderr=io.StringIO())
        c = ctx_for()
        self.assertTrue(c.confirm("a", "x"))
        self.assertFalse(c.confirm("b", "y"))

    def test_result_carries_the_readings(self):
        readings.SOURCES = readings.Sources(file={"T-R": {"p": 3.0}})

        @core.test("T-R")
        def body(ctx):
            ctx.check("reading in", ctx.reading("p", "power", "W") == 3.0, "")
        try:
            r = core.run_one("T-R", Ctx({"radio": {"ip": "192.0.2.1"}}))
        finally:
            core.REGISTRY.pop("T-R", None)
        self.assertEqual(r["status"], "pass")
        self.assertEqual(r["readings"][0]["value"], 3.0)


    def test_capture_from_file_terminal_and_invalid(self):
        kinds = {"relay": "PA11", "send": "chain A bit 7"}
        readings.SOURCES = readings.Sources(file={"T-X": {"c": [{"kind": "relay", "value": 5, "t_ms": 1.5}],
                                                         "bad": [{"kind": "nope", "value": 1, "t_ms": 1}]}},
                                            file_name="r.json")
        c = ctx_for()
        self.assertEqual(c.capture("c", "scope", kinds), [{"kind": "relay", "value": 5, "t_ms": 1.5}])
        self.assertIsNone(c.capture("bad", "scope", kinds))
        self.assertTrue(any("not a list of" in n for n in c.notes))
        readings.SOURCES = readings.Sources(tty=True, stdin=io.StringIO("relay 5 1,5\nxx 1 2\nsend 1 21\n\n"),
                                            stderr=io.StringIO())
        c = ctx_for()
        self.assertEqual(c.capture("c", "scope", kinds), [{"kind": "relay", "value": 5.0, "t_ms": 1.5},
                                                          {"kind": "send", "value": 1.0, "t_ms": 21.0}])
        readings.SOURCES = readings.Sources(tty=True, stdin=io.StringIO("none\n"), stderr=io.StringIO())
        self.assertEqual(ctx_for().capture("c", "scope", kinds), [])

    def test_caps_on_the_radio_read_the_wattmeter_and_note_the_cap(self):
        from testbench import t_m3_caps
        readings.SOURCES = readings.Sources(file={"T-X": {"case: forward average W": 4.0, "case: forward PEP W": 5.0}})
        c = ctx_for()
        got = t_m3_caps.cap_is(c, "case", 5_000.0)
        self.assertEqual(got, {"mean_mw": 4000.0, "pep_mw": 5000.0})
        self.assertEqual(c.checks, [])  # no check on the cap itself: it is the firmware's own value
        self.assertTrue(any("cap in force itself" in n for n in c.notes))
        self.assertEqual(c.parts, [])

    def test_power_test_all_parts_on_the_radio_is_a_skip(self):
        from testbench import t_m3_power
        readings.SOURCES = readings.Sources(file={})  # the radio target, nothing confirmed

        @core.test("T-P")
        @t_m3_power.radio_cases
        def body(ctx):
            ctx.part("a case not confirmed")
        try:
            r = core.run_one("T-P", Ctx({"radio": {"ip": "192.0.2.1"}}))
        finally:
            core.REGISTRY.pop("T-P", None)
        self.assertEqual(r["status"], "skip")
        self.assertIn("every case of this test is a part", r["reason"])


if __name__ == "__main__":
    unittest.main()
