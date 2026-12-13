"""T-B9-01's input-change case (spec 41144da8): byte 4 [4] and byte 5 [0] where record status_fill bits 2 and 3 say
they are filled; with neither, it does not apply (a note, judged on the rates alone). No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import inspect
import unittest

from testbench import core, t_b9


def run(fill):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
    t_b9.input_change_case(ctx, fill)
    return ctx


class InputChange(unittest.TestCase):
    def test_neither_filled_a_note_not_a_part(self):
        ctx = run(0)
        self.assertEqual(ctx.parts, [])
        self.assertTrue(any("does not apply" in n for n in ctx.notes))

    def test_other_status_fill_bits_do_not_count(self):
        self.assertEqual(run(0b110011).parts, [])

    def test_pll_filled_a_part_naming_it(self):
        ctx = run(1 << 2)
        self.assertEqual(len(ctx.parts), 1)
        self.assertIn("byte 4 [4]", ctx.parts[0])
        self.assertNotIn("byte 5", ctx.parts[0])

    def test_both_filled(self):
        p = run(0b1100).parts[0]
        self.assertIn("byte 4 [4]", p)
        self.assertIn("byte 5 [0]", p)

    def test_the_row_reads_status_fill(self):
        self.assertIn("input_change_case(ctx, rec.get(STATUS_FILL, 0))", inspect.getsource(t_b9.t_b9_01))


if __name__ == "__main__":
    unittest.main()
