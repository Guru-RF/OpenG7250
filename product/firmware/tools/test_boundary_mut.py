#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Host tests of boundary_mut.py's watch of a mutant's process tree: a tree above the memory cap
is killed and the mutant counts as killed ("killed: memory"), a tree past the time limit is
killed as a hang, a normal run is left alone, and the resident size counts every process of the
group, children included. Run: python3 tools/test_boundary_mut.py"""
import importlib.util
import os
import sys
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("boundary_mut", os.path.join(HERE, "boundary_mut.py"))
bm = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bm)

PY = sys.executable
# Grows by 20 MB every 50 ms, without end: a mutated bound in a test loop.
GROW = "import time\nb=[]\nwhile True:\n    b.append(bytearray(20*1024*1024)); time.sleep(0.05)"
# A child process that grows, under a parent that only waits: the group's size counts it.
GROW_IN_CHILD = f"import subprocess,sys\nsubprocess.run([sys.executable,'-c',{GROW!r}])"


SAMPLE = """pub fn f(a: bool, b: bool, x: u8, o: Option<u8>) -> bool {
    let c = a && b || !a; // a && b in a comment stays
    let m = x & 0x0F | 0x80;
    let g = o.or(Some(1)).or(None);
    let h = o.map(|v| v + 1).unwrap_or_else(|| 0);
    assert!(x != 3);
    let k = match x { 0 => true, 1 | 2 => false, _ => c };
    k && !(m > 0)
}

#[cfg(test)]
mod tests {
    fn t() -> bool { true && !false }
}
"""


class LogicSites(unittest.TestCase):
    """The second operator set (--ops logic; coordinator, 10 Dec)."""

    def sites(self):
        import tempfile
        with tempfile.NamedTemporaryFile("w", suffix=".rs", delete=False) as f:
            f.write(SAMPLE)
        try:
            return [(SAMPLE[a:b], new, what) for a, b, new, what, _ln, _t in bm.logic_sites(f.name)], f.name
        finally:
            os.unlink(f.name)

    def test_each_operator_of_the_set_is_found_with_its_replacement(self):
        got, _ = self.sites()
        whats = [w for _o, _n, w in got]
        # && and || swapped: the code's (not the comment's, not the test module's).
        self.assertEqual(whats.count("&& -> ||"), 2)
        self.assertEqual(whats.count("|| -> &&"), 1)
        # A ! dropped: !a and !(m > 0), not != nor assert!.
        self.assertEqual(whats.count("! dropped"), 2)
        # Bitwise | and & swapped, and the pattern's 1 | 2.
        self.assertEqual(whats.count("& -> |"), 1)
        self.assertEqual(whats.count("| -> &"), 2)
        # Match arms' bools flipped.
        self.assertEqual(whats.count("arm true -> false"), 1)
        self.assertEqual(whats.count("arm false -> true"), 1)
        # Each .or(..) dropped whole, nested parentheses included; not .unwrap_or_else.
        ors = [o for o, _n, w in got if w == ".or(..) dropped"]
        self.assertEqual(ors, [".or(Some(1))", ".or(None)"])
        for o, n, w in got:
            if w.endswith("dropped"):
                self.assertEqual(n, "")

    def test_closures_comments_macros_and_the_test_module_are_left_alone(self):
        got, _ = self.sites()
        olds = [o for o, _n, _w in got]
        self.assertEqual(len(got), 12, got)
        # The closure's || and |v| are not operators.
        self.assertNotIn("|v|", olds)
        for o, _n, w in got:
            self.assertNotIn("assert", o)
            self.assertNotIn("!=", o)


TEST_ITEM_FIRST = """pub struct P(u8);

impl P {
    #[cfg(test)]
    pub fn for_test() -> Self {
        P(if 1 < 2 { 0 } else { 1 })
    }
}

#[cfg(test)]
pub static HOOK: u8 = 0;

pub fn after(x: u8) -> bool {
    x < 3 && x > 0
}

#[cfg(test)]
mod tests {
    fn t(x: u8) -> bool { x < 9 && !false }
}
"""


class TestOnlyItems(unittest.TestCase):
    """fw-m4, 10 Dec: a #[cfg(test)] item before the test module does not end the crate's code."""

    def sites(self, find):
        import tempfile
        with tempfile.NamedTemporaryFile("w", suffix=".rs", delete=False) as f:
            f.write(TEST_ITEM_FIRST)
        try:
            return [(TEST_ITEM_FIRST[a:b], w, ln) for a, b, _n, w, ln, _t in find(f.name)]
        finally:
            os.unlink(f.name)

    def test_the_code_after_a_test_only_item_is_mutated_and_the_item_and_module_are_not(self):
        b = self.sites(bm.sites)
        # after(): x < 3 and x > 0, line 14; not for_test's 1 < 2 (line 6), not the module's x < 9.
        self.assertEqual([(o, ln) for o, _w, ln in b], [("<", 14), (">", 14)])
        l = self.sites(bm.logic_sites)
        self.assertEqual([(o, ln) for o, _w, ln in l], [("&&", 14)])

    def test_the_test_module_is_where_the_crates_code_ends(self):
        self.assertEqual(bm.non_test_end(TEST_ITEM_FIRST), TEST_ITEM_FIRST.index("#[cfg(test)]\nmod tests"))
        self.assertEqual(bm.non_test_end("fn f() {}\n"), len("fn f() {}\n"))
        spans = bm.test_items(TEST_ITEM_FIRST, bm.non_test_end(TEST_ITEM_FIRST))
        self.assertEqual(len(spans), 2, "the constructor and the static")
        self.assertTrue(TEST_ITEM_FIRST[spans[1][0]:spans[1][1]].endswith("= 0;"))


class Watch(unittest.TestCase):
    def test_a_tree_above_the_memory_cap_is_killed_and_the_mutant_counts_as_killed(self):
        t0 = time.monotonic()
        status, _out, peak = bm.run_watched([PY, "-c", GROW], HERE, 60, 200 * 1024)
        self.assertEqual(status, "memory")
        self.assertGreater(peak, 200 * 1024)
        self.assertLess(time.monotonic() - t0, 30, "killed at the cap, not at the time limit")
        r = bm.judge(status, "", 60)
        self.assertTrue(r.startswith("killed: memory"), r)
        self.assertTrue(r.startswith("killed"), "counted with the killed mutants")

    def test_a_child_process_counts_in_the_tree_and_dies_with_it(self):
        status, _out, peak = bm.run_watched([PY, "-c", GROW_IN_CHILD], HERE, 60, 200 * 1024)
        self.assertEqual(status, "memory")
        self.assertGreater(peak, 200 * 1024)

    def test_a_tree_past_the_time_limit_is_killed_as_a_hang(self):
        status, _out, _peak = bm.run_watched([PY, "-c", "import time; time.sleep(60)"], HERE, 1, 4 * 1024 * 1024)
        self.assertEqual(status, "timeout")
        self.assertTrue(bm.judge(status, "", 1).startswith("killed (a test hangs"))

    def test_a_normal_run_is_left_alone_and_its_output_kept(self):
        status, out, peak = bm.run_watched([PY, "-c", "print('ok')"], HERE, 60, 4 * 1024 * 1024)
        self.assertEqual((status, out.strip()), ("exit 0", "ok"))
        self.assertLess(peak, 4 * 1024 * 1024)
        self.assertEqual(bm.judge(status, out, 60), "SURVIVED")

    def test_a_failing_run_is_judged_by_its_output(self):
        status, out, _ = bm.run_watched([PY, "-c", "print('---- a::b::c stdout ----'); raise SystemExit(101)"], HERE, 60, 4 * 1024 * 1024)
        self.assertEqual(status, "exit 101")
        self.assertEqual(bm.judge(status, out, 60), "killed by c")

    def test_the_cap_is_4_gb(self):
        self.assertEqual(bm.MEM_LIMIT_KB, 4 * 1024 * 1024)


if __name__ == "__main__":
    unittest.main()
