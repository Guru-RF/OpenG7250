"""T-B5-22's bus check across flash work (gate 248, 249; fw 8b798c0d), from flash.log's fpga_bus_during (emu 6f5a2be7:
per erase and program entry; the gpio trace only samples): gate open, STB and CMD low from every erase or program
start to its end and no FPGA bus frame latched across it; gate closed, no drive on PE0-PE10 over each; a part where
the field is missing (an older emulator), never a pass by default. No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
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


class Runs(unittest.TestCase):
    """emu on 8b798c0d (22 Dec): 8 two-word program entries with bus cycles between their words; spec (B2.3) judges
    each word program, not the gap between the words of one write: such an entry is a part until per-word entries."""

    def test_a_run_with_cycles_is_a_part_not_a_fail(self):
        run_ = dict(op("program", 13_635_000, low_breaks=100, bus_cycles=100), len=64)
        c = run([op(), op("program", 7_000), run_], True)
        self.assertEqual([k["ok"] for k in c.checks if not k["name"].startswith("information")], [True, True])
        self.assertIn("2 operations", c.checks[-2]["name"], "the run left out of the judged ones")
        self.assertTrue(any("between the words of one write" in p for p in c.parts), c.parts)
        self.assertIn("low_breaks 100, bus_cycles 100", c.parts[0])

    def test_a_run_held_throughout_is_no_part(self):
        c = run([op(), dict(op("program", 9_000), len=64)], True)
        self.assertEqual(c.parts, [])
        info = [k for k in c.checks if k["name"].startswith("information")]
        self.assertIn("1 program entries cover a run of words; 1 kept the hold", info[0]["name"])

    def test_a_single_word_with_cycles_still_fails(self):
        c = run([dict(op("program", 9_000, bus_cycles=2), len=32)], True)
        self.assertFalse(c.checks[-1]["ok"])

    def test_only_runs_is_a_part(self):
        c = run([dict(op("program", 9_000), len=64)], True)
        self.assertTrue(any("no erase or single word program" in p for p in c.parts))

    def test_closed_judges_runs_too(self):
        c = run([dict(op("program", 9_000, drive_starts=1), len=64)], False)
        self.assertFalse(c.checks[0]["ok"], "gate closed: no drive at all, runs included")


class OldFieldGateOpen(unittest.TestCase):
    def test_the_old_field_is_judged_gate_closed_only(self):
        import inspect
        src = inspect.getsource(F.flash_work)
        k = src.index('e.get("fpga_bus") != "idle"')
        self.assertIn("if not gate_open:", src[k:k + 200])
        self.assertNotIn("no FPGA bus cycle open across an erase or program (STB, CMD low; flash.log", src)


class PerWord(unittest.TestCase):
    """emu ed82657c: per-word entries (kind program_word, len 32) beside the unchanged program run entries; gate open
    judged per erase and per word, the runs not at all; gate closed the runs (words and gaps), not the words."""

    def entries(self, run_cycles=100, word_cycles=0, field="op"):
        run_ = dict(op("program", 13_635_000, low_breaks=run_cycles, bus_cycles=run_cycles), len=64)
        w1 = {field: "program_word", "t_us": 13_635_000, "len": 32, "fpga_bus_during": dict(HELD)}
        w2 = {field: "program_word", "t_us": 13_635_090, "len": 32,
              "fpga_bus_during": dict(HELD, bus_cycles=word_cycles)}
        if field == "kind":
            w1["op"] = w2["op"] = "program"  # a kind beside op: still a word, not a run
            w1["len"] = w2["len"] = 32
        return [op(), run_, w1, w2]

    def test_words_judged_runs_not(self):
        c = run(self.entries(), True)
        judged = [k for k in c.checks if not k["name"].startswith("information")]
        self.assertEqual([k["ok"] for k in judged], [True, True], judged)
        self.assertIn("3 erases and word programs, program_word", judged[0]["name"])
        self.assertEqual(c.parts, [], "the run's cycles between its words judged nowhere")
        self.assertFalse(any(k["name"].startswith("information") for k in c.checks), "no run information either")

    def test_a_word_with_cycles_fails(self):
        c = run(self.entries(word_cycles=3), True)
        self.assertFalse(c.checks[1]["ok"])
        self.assertIn("program_word at 13635090: bus_cycles 3", c.checks[1]["detail"])

    def test_kind_field_too(self):
        c = run(self.entries(field="kind"), True)
        self.assertIn("3 erases and word programs", c.checks[0]["name"])
        self.assertEqual(c.parts, [])

    def test_closed_judges_the_runs_not_the_words(self):
        e = self.entries(run_cycles=0)
        e[1]["fpga_bus_during"]["drive_starts"] = 1
        c = run(e, False)
        self.assertFalse(c.checks[0]["ok"])
        self.assertIn("2 operations", c.checks[0]["name"], "the erase and the run, not the two words")
        e[1]["fpga_bus_during"]["drive_starts"] = 0
        e[3]["fpga_bus_during"]["drive_starts"] = 1
        self.assertTrue(run(e, False).checks[0]["ok"], "a word entry not judged closed (its run covers it)")

    def test_without_words_as_before(self):
        c = run(self.entries()[:2], True)
        self.assertTrue(any("between the words of one write" in p for p in c.parts))


class StartUnseen(unittest.TestCase):
    """gate 281 N1 (emu 65190cd1): a word programmed again at the last ended word's address, flagged start_seen false,
    is a part and left out of the checks."""

    def entries(self, where="entry"):
        e = PerWord.entries(PerWord(), word_cycles=3)
        if where == "entry":
            e[3]["start_seen"] = False
        else:
            e[3]["fpga_bus_during"]["start_seen"] = False
        return e

    def test_a_part_not_judged(self):
        for where in ("entry", "during"):
            c = run(self.entries(where), True)
            self.assertEqual([k["ok"] for k in c.checks], [True, True], c.checks)
            self.assertIn("2 erases and word programs", c.checks[0]["name"], "the flagged word left out")
            self.assertTrue(any("start_seen false" in p and "13635090" in p for p in c.parts), c.parts)

    def test_seen_true_judged(self):
        e = self.entries()
        e[3]["start_seen"] = True
        c = run(e, True)
        self.assertFalse(c.checks[1]["ok"])
        self.assertEqual(c.parts, [])


class RunsHaveWords(unittest.TestCase):
    """gate 273 N2: with per-word entries on, a run without its words (len / 32 program_word entries inside it) is a
    part, not left unjudged."""

    def word(self, t, addr=None):
        w = {"op": "program_word", "t_us": t, "len": 32, "fpga_bus_during": dict(HELD)}
        if addr is not None:
            w["address"] = hex(addr)
        return w

    def run_entry(self, t, length, addr=None):
        e = dict(op("program", t), len=length)
        e["t_end_us"] = t + 200
        if addr is not None:
            e["address"] = hex(addr)
        return e

    def test_every_run_with_its_words_no_part(self):
        c = run([self.run_entry(1_000, 64, 0x080E0000), self.word(1_000, 0x080E0000), self.word(1_100, 0x080E0020)],
                True)
        self.assertEqual(c.parts, [])

    def test_a_run_short_of_its_words_is_a_part(self):
        c = run([self.run_entry(1_000, 64, 0x080E0000), self.word(1_000, 0x080E0000),
                 self.run_entry(5_000, 32, 0x080E1000)], True)
        self.assertEqual(len(c.parts), 1)
        self.assertIn("2 program entries without their program_word entries (first at 1000, len 64)", c.parts[0])
        self.assertTrue(all(k["ok"] for k in c.checks), "the words that are there still judged")

    def test_by_time_where_no_address(self):
        self.assertEqual(run([self.run_entry(1_000, 64), self.word(1_000), self.word(1_150)], True).parts, [])
        c = run([self.run_entry(1_000, 64), self.word(1_000), self.word(1_500)], True)
        self.assertEqual(len(c.parts), 1, "the second word outside the run's time")

    def test_the_same_address_later_does_not_count(self):
        """gate 274 N1: a page programmed again after a compaction (same address, later time) lends no words."""
        c = run([self.run_entry(1_000, 64, 0x080E0000), self.word(1_000, 0x080E0000),
                 self.run_entry(90_000, 64, 0x080E0000), self.word(90_000, 0x080E0000), self.word(90_100, 0x080E0020),
                 self.word(1_100_000, 0x080E0020)], True)
        self.assertEqual(len(c.parts), 1)
        self.assertIn("1 program entries without their program_word entries (first at 1000, len 64)", c.parts[0])

    def test_emu_s_fields_t_last_us_and_words(self):
        """emu ed82657c: a run has t_us (its first word's end of programming), t_last_us (its last word's) and words,
        no t_end_us; the words' t_us in [t_us, t_last_us]."""
        r = {"op": "program", "t_us": 300_259, "t_last_us": 300_420, "address": "0x080E0000", "len": 96, "words": 3,
             "fpga_bus_during": dict(HELD)}
        w = [self.word(t, 0x080E0000 + 32 * k) for k, t in enumerate((300_259, 300_340, 300_420))]
        self.assertEqual(run([r] + w, True).parts, [])
        self.assertEqual(len(run([r] + w[:2], True).parts), 1, "a word missing")
        single = {"t_us": 300_259, "op": "program", "address": "0x080E0000", "len": 32, "words": 1,
                  "t_last_us": 300_259, "fpga_bus_during": dict(HELD)}
        self.assertEqual(run([single, self.word(300_259, 0x080E0000)], True).parts, [], "emu's e9p2 pair")

    def test_no_words_at_all_as_before(self):
        c = run([self.run_entry(1_000, 64)], True)
        self.assertFalse(any("program_word entries" in p for p in c.parts))


if __name__ == "__main__":
    unittest.main()
