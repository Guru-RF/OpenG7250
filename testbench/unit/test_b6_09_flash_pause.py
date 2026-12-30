"""T-B6-09, gate 3 (openg7250, 30 Dec): a DDC0 gap that coincides with store flash work (an erase or a program of the
store sectors in flash.log) while the radio is unkeyed is a planned pause, labelled with its span and not counted as
loss or late; with flash work while armed or keyed the gap is named, not excused. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import inspect
import unittest

from testbench import core, t_radio_bodies as R


def pkt(seq: int) -> bytes:
    return seq.to_bytes(4, "big") + bytes(12)


ERASE6 = {"op": "erase", "sector": 6, "t_us": 10_000, "t_end_us": 900_000}


class StoreWork(unittest.TestCase):
    def test_store_erases_and_programs_only(self):
        w = R.store_work([ERASE6,
                          {"op": "program", "address": "0x080E0000", "len": 64, "t_us": 2_000_000,
                           "t_last_us": 2_000_300},
                          {"op": "program_word", "address": 0x080C0020, "t_us": 3_000_000},
                          {"op": "erase", "sector": 3, "t_us": 5, "t_end_us": 10},  # not the store
                          {"op": "option_write", "t_us": 7},
                          {"op": "erase", "sector": 7}])  # no time
        self.assertEqual([x[:2] for x in w], [(10_000, 900_000), (1_999_000, 2_000_300), (2_999_000, 3_000_000)])
        self.assertIn("erase sector 6", w[0][2])
        self.assertIn("program sector 7", w[1][2])
        self.assertIn("program_word sector 6", w[2][2])


class FlashGaps(unittest.TestCase):
    PK = [pkt(s) for s in (1, 2, 3, 40, 41, 42, 60)]
    SEND = [0, 1_240, 2_480, 50_000, 51_240, 52_480, 990_000]  # the gap 3->40 within the erase, 42->60 after it

    def test_unkeyed_a_planned_pause_with_its_span(self):
        fg = R.flash_gaps(self.PK, self.SEND, R.store_work([ERASE6]), unkeyed=True)
        self.assertEqual([(g[0], g[1], g[2], g[3]) for g in fg["planned"]],
                         [((3, 40), 36, 2_480, 50_000), ((42, 60), 17, 52_480, 990_000)])
        self.assertEqual(fg["keyed"], [])
        self.assertEqual(R.excused_pairs(fg), {(3, 40), (42, 60)})

    def test_a_gap_beside_no_work_stays_loss(self):
        fg = R.flash_gaps(self.PK, self.SEND, [(950_000, 960_000, "erase sector 7")], unkeyed=True)
        self.assertEqual(R.excused_pairs(fg), {(42, 60)}, "3->40 ends before the erase, so it is loss")

    def test_keyed_named_not_excused(self):
        fg = R.flash_gaps(self.PK, self.SEND, R.store_work([ERASE6]), unkeyed=False)
        self.assertEqual(len(fg["keyed"]), 2)
        self.assertEqual(R.excused_pairs(fg), frozenset())

    def test_unplaced_counted_as_loss(self):
        fg = R.flash_gaps(self.PK, [None] * len(self.PK), R.store_work([ERASE6]), unkeyed=True)
        self.assertEqual([p for p, _ in fg["unplaced"]], [(3, 40), (42, 60)])
        self.assertEqual(R.excused_pairs(fg), frozenset())

    def test_no_work_nothing(self):
        self.assertEqual(R.flash_gaps(self.PK, self.SEND, [], True), {"planned": [], "keyed": [], "unplaced": []})

    def test_info_lines(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        R.flash_gap_info(c, "48 ksps, x", R.flash_gaps(self.PK, self.SEND, R.store_work([ERASE6]), True))
        R.flash_gap_info(c, "48 ksps, k", R.flash_gaps(self.PK, self.SEND, R.store_work([ERASE6]), False))
        self.assertEqual(len(c.checks), 2)
        self.assertTrue(all(x["ok"] and x["name"].startswith("information (not judged)") for x in c.checks))
        self.assertIn("planned pauses", c.checks[0]["name"])
        self.assertIn("2480..50000 us with erase sector 6", c.checks[0]["detail"])
        self.assertIn("not excused", c.checks[1]["name"])

    def test_off_the_emulator_nothing_read(self):
        c = core.Ctx({"kind": "model", "radio": {"ip": "x"}, "fixtures": []})
        self.assertIsNone(R.emu_t_us(c))
        self.assertEqual(R.flash_work_gaps(c, self.PK, 1, None, None, True)["planned"], [])


class Judged(unittest.TestCase):
    def test_judge_span_excused(self):
        pk = [pkt(s) for s in list(range(1, 11)) + list(range(30, 60))]
        self.assertEqual(R.judge_span(pk, 40)[0], "fail")
        v, d = R.judge_span(pk, 40, excused={(10, 30)})
        self.assertEqual(v, "ok", d)
        self.assertIn("1 planned pauses", d)
        pk2 = pk[:20] + pk[21:]  # a second gap, 39->41, not excused
        v, d = R.judge_span(pk2, 39, excused={(10, 30)})
        self.assertEqual(v, "fail")
        self.assertIn("(39, 41)", d)

    def run_marks(self, excused):
        ddc, seq = [], 1
        for k in range(800):
            if k == 400:
                seq += 50  # a gap with no byte 30 bit 0 and no counter rise: a planned pause or a fail
            ddc.append((round(k * 0.00124, 5), seq))
            seq += 1
        status = [(round(0.05 * k, 3), 0) for k in range(20)]
        s = {"rx_lost": 5, "rx_late": 1}
        return {n.split(" (")[0]: ok for n, ok, _ in
                R.marked_loss(ddc, status, s, dict(s), 800, 0.18, [(0, 2), (790, 792)], None, excused)}

    def test_marked_loss_excused(self):
        r = self.run_marks(frozenset())
        self.assertFalse(r["every sequence skip with byte 30 bit 0 in a status packet near it"])
        r = self.run_marks(frozenset({(400, 451)}))
        self.assertTrue(all(r.values()), r)
        self.assertIn("no counter rise without a skip", r)

    def test_body_wiring(self):
        src = inspect.getsource(R.b6_09_body)
        self.assertIn('flash_work_gaps(ctx, got, h.port, ta, tb, unkeyed=mode != "armed")', src)
        self.assertIn("flash_work_gaps(ctx, got, h.port, ta, tb, unkeyed=False)", src)
        self.assertIn("judge_span(got, n_want, sign, exc)", src)
        self.assertIn("session_tail(ctx, h.port, heads), exc)", src)


if __name__ == "__main__":
    unittest.main()
