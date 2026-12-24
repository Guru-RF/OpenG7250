"""T-B9-01's input-change case (spec 41144da8): byte 4 [4] and byte 5 [0] where record status_fill bits 2 and 3 say
they are filled; with neither, it does not apply (a note, judged on the rates alone). No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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
        self.assertIn("sends_between(netlog_read(ctx), h.port, key if key is not None else ts[0], ts[-1])",
                      inspect.getsource(t_b9.keyed_gaps))
        src = inspect.getsource(t_b9.t_b9_01)
        self.assertIn("keyed_gaps(ctx,", src)
        self.assertIn("cwx_window(ctx, logged)", src)


class CwxWindow(unittest.TestCase):
    """T-B9-01's CWX keyed window: class CW keyed by CWX, no DUC I&Q (B10.5's underrun rule is for the PTT source)."""

    def go(self, keyed=(1, 2), armed=True):
        from unittest import mock
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        h = mock.MagicMock()
        h.__enter__.return_value = h
        steps, seen = [], []

        class Owner:
            def __init__(self, c, hh):
                pass

            def setup(self, mc, cw_opts=0):
                if not armed:
                    raise core.Skip("arm not accepted")
                steps.append(("setup", mc, cw_opts))

            def set(self, **k):
                steps.append(("set", k))

            def idle(self, s):
                pass
        with mock.patch.object(t_b9, "Host", lambda net: h), mock.patch("testbench.t_m3_atu.Owner", Owner), \
                mock.patch("testbench.t_atu.tx_state", lambda hh: keyed[0] | keyed[1] << 8), \
                mock.patch.object(t_b9, "keyed_gaps", lambda c, label, hh, got, lg, mark=None, early=(): seen.append(label)):
            t_b9.cwx_window(ctx, True)
        return ctx, steps, seen, h

    def test_keyed_by_cwx_the_gaps_judged_then_released(self):
        from testbench.t_cw import BREAK_IN, CWX, DOT
        ctx, steps, seen, h = self.go()
        self.assertEqual(steps[0], ("setup", 2, BREAK_IN))
        self.assertEqual(steps[1], ("set", {"cwx": CWX | DOT}))
        self.assertEqual(steps[-1], ("set", {"cwx": 0}))
        self.assertEqual(len(seen), 1)
        self.assertIn("no DUC I&Q", seen[0])
        h.recv_alive.assert_called_once_with(t_b9.CWX_HOLD_S, t_b9.PORT_STATUS)
        self.assertLess(t_b9.CWX_HOLD_S, 1.0)  # under the key-down cap (B10.5a)

    def test_not_keyed_by_cwx_fails_and_no_gaps(self):
        ctx, _, seen, _ = self.go(keyed=(1, 1))
        self.assertEqual(seen, [])
        self.assertFalse(ctx.checks[-1]["ok"])

    def test_not_armed_a_part(self):
        ctx, steps, seen, _ = self.go(armed=False)
        self.assertEqual((steps, seen, len(ctx.parts)), ([], [], 1))


if __name__ == "__main__":
    unittest.main()
