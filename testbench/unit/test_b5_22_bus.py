"""T-B5-22's bus check across flash work (gate 248, 249; fw 8b798c0d), from flash.log's fpga_bus_during (emu 6f5a2be7:
per erase and program entry; the gpio trace only samples): gate open, STB and CMD low from every erase or program
start to its end and no FPGA bus frame latched across it; gate closed, no drive on PE0-PE10 over each; a part where
the field is missing (an older emulator), never a pass by default. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import unittest

from testbench import core, t_flash as F

HELD = {"low_held_start": True, "low_held_end": True, "low_breaks": 0, "bus_cycles": 0,
        "driven_start": False, "driven_end": False, "drive_starts": 0}


def op(kind="erase", t=1_000, **during):
    return {"op": kind, "t_us": t, "t_end_us": t + 100, "fpga_bus_during": dict(HELD, **during)}


def run(entries, gate_open):
    c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["flash.log"]})
    F.bus_hold_check(c, entries, gate_open)
    return c


class Open(unittest.TestCase):
    def test_held_low_passes(self):
        c = run([op(), op("program", 7_000), {"op": "read", "t_us": 3}], True)
        self.assertEqual([k["ok"] for k in c.checks], [True, True], c.checks)
        self.assertIn("2 operations", c.checks[0]["name"])
        self.assertEqual(c.parts, [])

    def test_not_low_fails_the_first(self):
        for during in ({"low_held_start": False}, {"low_held_end": False}, {"low_breaks": 2}):
            c = run([op(), op("program", 7_000, **during)], True)
            self.assertEqual([k["ok"] for k in c.checks], [False, True], during)
            self.assertIn("program at 7000", c.checks[0]["detail"])

    def test_a_frame_across_fails_the_second(self):
        c = run([op(bus_cycles=3)], True)
        self.assertEqual([k["ok"] for k in c.checks], [True, False])
        self.assertEqual(c.checks[1]["detail"], "erase at 1000: bus_cycles 3")


class Closed(unittest.TestCase):
    def test_no_drive_passes(self):
        self.assertEqual([k["ok"] for k in run([op(), op("program", 2_000)], False).checks], [True])

    def test_drive_fails(self):
        for during in ({"driven_start": True}, {"driven_end": True}, {"drive_starts": 1}):
            c = run([op(**during)], False)
            self.assertFalse(c.checks[0]["ok"], during)

    def test_the_low_fields_are_not_judged_closed(self):
        self.assertTrue(run([op(low_held_start=False)], False).checks[0]["ok"])


class Missing(unittest.TestCase):
    def test_no_field_is_a_part_never_a_pass(self):
        for gate in (True, False):
            c = run([{"op": "erase", "t_us": 1, "t_end_us": 2}], gate)
            self.assertEqual(c.checks, [])
            self.assertIn("carries no fpga_bus_during", c.parts[0])
        c = run([], True)
        self.assertEqual((c.checks, len(c.parts)), ([], 1), "no operation at all: a part")

    def test_some_without_it_judged_on_the_rest_and_named(self):
        c = run([op(), {"op": "program", "t_us": 5}], True)
        self.assertEqual([k["ok"] for k in c.checks], [True, True])
        self.assertIn("1 erase or program entries without fpga_bus_during", c.parts[0])


class Wired(unittest.TestCase):
    def test_flash_work_calls_it_and_keeps_fpga_bus(self):
        import inspect
        src = inspect.getsource(F.flash_work)
        self.assertIn("bus_hold_check(ctx, entries, gate_open)", src)
        self.assertIn('e.get("fpga_bus") != "idle"', src, "flash.log's own fpga_bus check kept beside it")
        self.assertNotIn("judged from fpga_bus only", src)


if __name__ == "__main__":
    unittest.main()
