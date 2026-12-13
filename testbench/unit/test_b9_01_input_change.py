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


class SendsBetween(unittest.TestCase):
    """T-B9-01's keyed gaps from every status packet net.log shows sent to the host's port (emu's 736638d5 run: a
    3.264 ms gap between received packets can be packets the host's socket dropped)."""

    def entries(self, us, port=50_001, radio_port=t_b9.PORT_STATUS, d="from_radio"):
        return [{"t_us": u, "dir": d, "radio_port": radio_port, "peer": f"10.0.0.2:{port}"} for u in us]

    def test_packets_the_host_lost_close_the_gap(self):
        sent = list(range(1_000_000, 1_010_001, 1_000))  # every 1 ms
        got = [1.0, 1.001, 1.004, 1.005, 1.010]  # three lost on the host side: a 3 ms gap between received ones
        all_ = t_b9.sends_between(self.entries(sent), 50_001, got[0], got[-1])
        self.assertEqual(len(all_), 11)
        self.assertLessEqual(max(b - a for a, b in zip(all_, all_[1:])), 0.0011)

    def test_a_gap_the_radio_had_stays(self):
        sent = [1_000_000, 1_001_000, 1_004_264, 1_005_264]
        all_ = t_b9.sends_between(self.entries(sent), 50_001, 1.0, 1.005264)
        self.assertAlmostEqual(max(b - a for a, b in zip(all_, all_[1:])), 0.003264, places=6)

    def test_other_ports_directions_and_times_left_out(self):
        e = self.entries([1_000_500]) + self.entries([1_000_600], port=50_002) + \
            self.entries([1_000_700], radio_port=1027) + self.entries([1_000_800], d="to_radio") + self.entries([2_000_000])
        self.assertEqual(t_b9.sends_between(e, 50_001, 1.0, 1.5), [1.0005])

    def test_the_row_uses_it(self):
        self.assertIn("sends_between(netlog_read(ctx), h.port, ts[0], ts[-1])", inspect.getsource(t_b9.t_b9_01))


if __name__ == "__main__":
    unittest.main()
