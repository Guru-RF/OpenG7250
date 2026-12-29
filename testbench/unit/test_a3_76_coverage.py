"""T-A3-76's coverage by the run's own low-pass words (openg7250's go, 27 Dec; emu cd323efe-ek: 894 over 1000): a
retune needs a relay move only where its two bands' words differ; shared-word bands and needed-but-missing moves
named. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_emu_a3 as E

WORD = {14.2e6: 4, 18.1e6: 5, 21.2e6: 5, 24.94e6: 6, 28.5e6: 6, 7.1e6: 2}  # 17/15 m and 12/10 m share a word


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})


def run(bands, drop_move=None, missing=()):
    """Keys 90 ms apart; at each key's start the relay word of its band (none at drop_move: the move lost)."""
    ev, starts = [], []
    for i, b in enumerate(bands):
        t0 = 90_000 * i
        starts.append(t0)
        if i != drop_move:
            ev.append(dict(kind="relay_word", t_us=t0 + 10_000, value=WORD[b]))
    c = ctx()
    E.coverage_by_words(c, len(bands) - 1, ev, starts, list(missing), bands, 70_000, 0)
    return c.checks[-1]


class Coverage(unittest.TestCase):
    BANDS = [14.2e6, 18.1e6, 21.2e6, 24.94e6, 28.5e6, 7.1e6, 14.2e6, 21.2e6, 18.1e6, 28.5e6, 24.94e6]

    def test_shared_words_ask_no_move(self):
        k = run(self.BANDS)
        self.assertTrue(k["ok"], k)
        self.assertIn("6 of 6 retunes that need a move", k["detail"])  # 4 of the 10 between shared-word bands
        self.assertIn("18.1/21.2", k["detail"])
        self.assertIn("24.94/28.5", k["detail"])

    def test_a_missing_move_named(self):
        k = run(self.BANDS, drop_move=6)  # 7.1 to 14.2: the word stays 2
        self.assertFalse(k["ok"])
        self.assertIn("5 of 6", k["detail"])
        self.assertIn("retune 6 at 540000 us, 7.1 to 14.2 MHz", k["detail"])

    def test_missed_keys_left_to_the_keys_check(self):
        k = run(self.BANDS, missing=[(3, 270_000, "never", None)])
        self.assertTrue(k["ok"], k)
        self.assertIn("1 keys missed", k["detail"])

    def test_keys_not_one_to_one_fall_back(self):
        c = ctx()
        E.coverage_by_words(c, 3, [], [0, 90_000], [], [14.2e6, 18.1e6, 21.2e6], 70_000, 2)
        self.assertIn("over 1 keyed retunes", c.checks[-1]["detail"])


class NotOneToOne(unittest.TestCase):
    """openg7250 (29 Dec, e7793681: 897 of 999): the fallback counts only the retunes that need a move, from the bands'
    words learned before the run."""

    BANDS = [14.2e6, 18.1e6, 21.2e6, 24.94e6, 28.5e6, 7.1e6, 14.2e6]  # 2 of 6 retunes between shared words

    def test_only_needed_retunes(self):
        c = ctx()
        E.coverage_by_words(c, 6, [], [0, 90_000], [], self.BANDS, 70_000, 4, dict(WORD))
        k = c.checks[-1]
        self.assertTrue(k["ok"], k)
        self.assertIn("4 band changes in rf.log over 4 keyed retunes that need a move", k["detail"])
        self.assertIn("18.1/21.2", k["detail"])
        c = ctx()
        E.coverage_by_words(c, 6, [], [0, 90_000], [], self.BANDS, 70_000, 3, dict(WORD))
        self.assertFalse(c.checks[-1]["ok"], "3 of 4")

    def test_missed_key_left_out(self):
        c = ctx()
        E.coverage_check(c, 6, 3, [0], [(1, 90_000, "never", None)], self.BANDS, dict(WORD))
        self.assertIn("over 3 keyed retunes that need a move", c.checks[-1]["detail"])

    def test_unknown_word_counts(self):
        self.assertTrue(E.needs_move({14.2e6: 4}, 14.2e6, 18.1e6))
        self.assertFalse(E.needs_move(WORD, 18.1e6, 21.2e6))

    def test_table_fills_the_run(self):
        """In the one-to-one form a band the run's keys gave no word takes the learned one."""
        bands = [18.1e6, 21.2e6]
        ev = [dict(kind="relay_word", t_us=10_000, value=5)]
        c = ctx()
        E.coverage_by_words(c, 1, ev, [0, 90_000], [(1, 90_000, "never", None)], bands, 70_000, 0, dict(WORD))
        self.assertIn("0 of 0", c.checks[-1]["detail"])

    def test_moves_before(self):
        ev = [dict(kind="relay_word", t_us=t, value=v) for t, v in ((1, 4), (2, 4), (3, 5), (9, 6))]
        self.assertEqual(E.moves_before(ev, 5), 1)


if __name__ == "__main__":
    unittest.main()
