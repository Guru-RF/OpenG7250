"""hw.trace's seq (emu f3857a77): the firmware's own order of writes, several in one us. A relay or key-bit write in
the same us as SEND's release but after it by seq is a later write (T-A3-75, T-A3-76). No network. MIT, Copyright (c)
2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import t_emu_a3 as E, trace as T


def gpio(seq, t, pin, level):
    return dict(kind="gpio", seq=seq, t_us=t, pin=pin, level=level)


def release(t=19_910_845, pa10_seq=62, pa10_t=None):
    """The rerun's release: PF6, PC7, PH11 back at RX (seq 58, 59, 61), then PA10 (seq pa10_seq) in the same us."""
    ev = [gpio(1, 100, "PF6", 1), gpio(2, 100, "PC7", 1), gpio(3, 100, "PH11", 1),
          gpio(58, t, "PF6", 0), gpio(59, t, "PC7", 0), gpio(61, t, "PH11", 0),
          gpio(pa10_seq, pa10_t or t, "PA10", 1)]
    return sorted(ev, key=lambda e: e["seq"])


class Seq(unittest.TestCase):
    def test_release_carries_its_write(self):
        self.assertEqual(T.send_line_changes(release(), with_seq=True), [(100, 1, 1), (19_910_845, 0, 61)])
        self.assertEqual(T.send_line_changes(release()), [(100, 1), (19_910_845, 0)], "two-tuples as before")

    def test_later_in_same_us(self):
        self.assertTrue(T.later_in_same_us(release(), 19_910_845, 61))
        self.assertFalse(T.later_in_same_us(release(pa10_seq=60), 19_910_845, 61), "PA10 before PH11's write")
        self.assertFalse(T.later_in_same_us(release(), 19_910_845, None), "no seq: same write as before")
        self.assertFalse(T.later_in_same_us(release(pa10_t=19_910_853), 19_910_845, 61), "no chain A write there")

    def test_order_check_by_seq(self):
        tr = release()
        lines = T.send_line_changes(tr, with_seq=True)
        ev = [dict(kind="key", t_us=90, value=1), dict(kind="rf", t_us=19_880_000, value=0),
              dict(kind="key", t_us=19_910_845, value=0), dict(kind="relay_word", t_us=19_910_845, value=5)]
        bad, _ = E.band_change_order_lines(ev, lines, 30_000, 500, tr)
        self.assertEqual(bad, [], "PA10 after PH11 by seq: a later write")
        bad, _ = E.band_change_order_lines(ev, [ln[:2] for ln in lines], 30_000, 500)
        self.assertEqual(len(bad), 2, "without seq: the same write, as before")
        tr2 = release(pa10_seq=60)
        bad, _ = E.band_change_order_lines(ev, T.send_line_changes(tr2, with_seq=True), 30_000, 500, tr2)
        self.assertEqual(len(bad), 2, "a chain A write before the release's last line: the same write")


    def test_release_seq_reads_the_trace_for_t_a3_75(self):
        import json, os, tempfile
        from testbench import core
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, "t.jsonl")
            with open(f, "w") as fh:
                fh.write("\n".join(json.dumps(e) for e in release()))
            c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
            c.trace_file = f
            seq, tr = E.release_seq(c, 19_910_845)
            self.assertEqual(seq, 61)
            self.assertTrue(T.later_in_same_us(tr, 19_910_845, seq))
            c.trace_file = os.path.join(d, "missing.jsonl")
            self.assertEqual(E.release_seq(c, 19_910_845), (None, []))


    def test_t_a3_76_judging_on_a_seq_trace(self):  # emu 07d02618-ek: 'too many values to unpack (expected 2, got 3)'
        tr = release()
        sl = T.send_line_changes(tr, with_seq=True)
        self.assertEqual(E.send_asserts([], sl), [100], "send_asserts takes (t, v, seq)")
        ev = [dict(kind="key", t_us=90, value=1), dict(kind="rf", t_us=19_880_000, value=0),
              dict(kind="key", t_us=19_910_845, value=0)]
        E.band_change_order_lines(ev, sl, 30_000, 500, tr)
        from testbench import core
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        E.keys_reached(c, ev, E.send_asserts(ev, sl), 0, 0.07, 50_000)
        self.assertTrue(c.checks, "judged, no error")


if __name__ == "__main__":
    unittest.main()
