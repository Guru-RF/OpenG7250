#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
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
