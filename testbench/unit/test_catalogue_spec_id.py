"""The catalogue header names the spec/draft commit its product/spec is, not tb's import commit (gate 295 nit). No
network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import importlib.util
import unittest
from pathlib import Path
from unittest import mock

BUILD = Path(__file__).resolve().parents[1] / "catalogue" / "build.py"


def load():
    spec = importlib.util.spec_from_file_location("catalogue_build", BUILD)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


class SpecCommit(unittest.TestCase):
    def go(self, trees, fallback="tb00imp"):
        m = load()

        def git(*a):
            if a[0] == "write-tree":
                return "T-ours"
            if a[0] == "log" and "-n" in a:
                return "aaa111 bbb222 ccc333" if a[4] == "refs/remotes/origin/spec/draft" else ""
            if a[0] == "log":
                return fallback
            if a[0] == "rev-parse":
                return trees.get(a[1].split(":")[0], "T-other")
            return "unknown"
        with mock.patch.object(m, "git", git):
            return m.spec_commit()

    def test_the_newest_spec_commit_with_our_tree(self):
        self.assertEqual(self.go({"bbb222": "T-ours", "ccc333": "T-ours"}), "bbb222")

    def test_no_match_falls_back_to_the_last_product_spec_commit(self):
        self.assertEqual(self.go({}), "tb00imp")


if __name__ == "__main__":
    unittest.main()
