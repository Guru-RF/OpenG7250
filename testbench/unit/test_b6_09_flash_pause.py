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
        fg = R.flash_gaps(self.PK, self.SEND, [(500_000, 960_000, "erase sector 7")], unkeyed=True)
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
        self.assertEqual(R.flash_gaps(self.PK, self.SEND, [], True),
                         {"planned": [], "keyed": [], "long": [], "unplaced": []})

    def test_a_long_gap_beside_a_short_program_is_loss(self):
        """Gate 558 F1: a 2 s gap that touches one 1 ms program_word is not excused; both spans named."""
        pk, send = [pkt(1), pkt(2), pkt(1600)], [0, 1_240, 2_001_240]
        work = R.store_work([{"op": "program_word", "sector": 6, "t_us": 1_000_000}])
        fg = R.flash_gaps(pk, send, work, unkeyed=True)
        self.assertEqual(R.excused_pairs(fg), frozenset())
        self.assertEqual([g[0] for g in fg["long"]], [(2, 1600)])
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        R.flash_gap_info(c, "48 ksps, x", fg)
        self.assertIn("counted as loss", c.checks[0]["name"])
        self.assertIn("1240..2001240 us with program_word sector 6 999000..1000000 us", c.checks[0]["detail"])

    def test_the_drain_margin(self):
        """b609q: a 1.5 s stretch against a 1.1 s erase is within the erase plus FLASH_DRAIN_US (0.5 s); 1.7 s not."""
        work = R.store_work([{"op": "erase", "sector": 7, "t_us": 100_000, "t_end_us": 1_200_000}])
        for gap_us, ok in ((1_500_000, True), (1_600_000, True), (1_700_000, False)):
            fg = R.flash_gaps([pkt(1), pkt(500)], [50_000, 50_000 + gap_us], work, unkeyed=True)
            self.assertEqual(bool(R.excused_pairs(fg)), ok, gap_us)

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


class StartedWhileArmed(unittest.TestCase):
    """Gate 558 N1: store work begun inside the armed window a judged fail (B2.3); work begun before it not judged."""

    def run_(self, entries, t_a=1_000_000, t_b=3_000_000, fixtures=("flash.log",)):
        from unittest import mock
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": list(fixtures)})
        with mock.patch("testbench.t_flash.flog", lambda ctx, first=0: list(entries)):
            R.work_started_while_armed(c, "192 ksps, armed", t_a, t_b)
        return c.checks

    def test_started_inside_fails(self):
        ch = self.run_([{"op": "erase", "sector": 6, "t_us": 2_000_000, "t_end_us": 2_900_000}])
        self.assertEqual(len(ch), 1)
        self.assertFalse(ch[0]["ok"])
        self.assertIn("erase sector 6", ch[0]["detail"])

    def test_started_before_not_judged(self):
        ch = self.run_([{"op": "erase", "sector": 6, "t_us": 500_000, "t_end_us": 1_500_000},
                        {"op": "erase", "sector": 3, "t_us": 2_000_000, "t_end_us": 2_100_000}])
        self.assertTrue(ch[0]["ok"], ch)

    def test_nothing_without_the_log_a_part_without_the_window(self):
        """Gate 560 N2: flash.log offered and a window time not read is a part, no pass, never a silent pass."""
        self.assertEqual(self.run_([ERASE6], fixtures=()), [])
        for t_a, t_b in ((None, 3_000_000), (1_000_000, None)):
            from unittest import mock
            c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["flash.log"]})
            with mock.patch("testbench.t_flash.flog", lambda ctx, first=0: [ERASE6]):
                R.work_started_while_armed(c, "192 ksps, armed", t_a, t_b)
            self.assertEqual(c.checks, [])
            self.assertTrue(c.no_pass)
            self.assertIn("breach window not read", c.parts[0])

    def test_the_resolution_named(self):
        """Gate 560 N1: about one management round trip at each edge unjudged, named in the check's text."""
        self.assertIn("one management round trip unjudged at each edge", self.run_([])[0]["name"])

    def test_program_fail_closed(self):
        """Gate 559 F1: a program counts if [t_us - 1 ms, t_us] meets the window; 'possibly' where not wholly in it."""
        prog = lambda t: {"op": "program_word", "sector": 7, "t_us": t}
        self.assertTrue(self.run_([prog(999_999)])[0]["ok"], "ends before the window")
        ch = self.run_([prog(1_000_400)])[0]
        self.assertFalse(ch["ok"])
        self.assertIn("start possibly inside", ch["detail"])
        ch = self.run_([prog(3_000_900)])[0]
        self.assertFalse(ch["ok"], "its earliest start 2 999 900 us is inside")
        self.assertIn("start possibly inside", ch["detail"])
        self.assertTrue(self.run_([prog(3_001_001)])[0]["ok"])
        ch = self.run_([prog(2_000_000)])[0]
        self.assertFalse(ch["ok"])
        self.assertNotIn("possibly", ch["detail"])

    def test_erase_exact(self):
        er = lambda t: {"op": "erase", "sector": 6, "t_us": t, "t_end_us": t + 1_000_000}
        self.assertTrue(self.run_([er(999_999)])[0]["ok"])
        self.assertFalse(self.run_([er(1_000_000)])[0]["ok"])
        self.assertFalse(self.run_([er(3_000_000)])[0]["ok"])
        self.assertTrue(self.run_([er(3_000_001)])[0]["ok"])

    def test_wired_for_armed_and_keyed(self):
        src = inspect.getsource(R.b6_09_body)
        self.assertIn('work_started_while_armed(ctx, f"{rate} ksps, {where}", aa, ab)', src)
        self.assertIn('work_started_while_armed(ctx, f"{rate} ksps with TX IQ (keyed)", aa, ab)', src)

    def test_the_breach_window_encloses_the_loss_window(self):
        """Gate 559 F1: in both sessions aa straight after armed_at, ab straight before disarm_before_stop, and
        ta..tb (flash_work_gaps' loss window) inside them."""
        src = inspect.getsource(R.b6_09_body)
        k = src.index('for rate in [r for r in rates if r <= kmax]:')
        for part in (src[:k], src[k:]):
            i = {n: part.index(f"{n} = emu_t_us(ctx)") for n in ("aa", "ta", "tb", "ab")}
            self.assertLess(part.index("armed_at(ctx, h, rate"), i["aa"])
            self.assertLess(i["aa"], i["ta"])
            self.assertLess(i["ta"], i["tb"])
            self.assertLess(i["tb"], i["ab"])
            self.assertLess(i["ab"], part.index("disarm_before_stop(ctx, h"))
            self.assertEqual(part[:i["aa"]].count("emu_t_us"), 0, "nothing read between armed_at and aa")
            between = part[part.index("armed_at(ctx, h, rate"):i["aa"]]
            self.assertNotIn("alive(", between)
            self.assertNotIn("idle(", between)
            self.assertNotIn("idle(", part[i["ab"]:part.index("disarm_before_stop(ctx, h")])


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
