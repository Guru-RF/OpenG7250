"""Every command line in testbench/README.md parses (the coordinator, 2 Dec: as ctl checks its pages): the bench's by
its own parser (__main__.build_parser), the reference model's against the options its main.rs parses, the paths it
names exist. No network.
GPL-3.0-or-later, (c) 2026 ON8ST."""
import re
import shlex
import unittest
from pathlib import Path

from testbench.__main__ import build_parser

HERE = Path(__file__).resolve().parents[1]
README = HERE / "README.md"
MODEL_MAIN = HERE.parent / "product" / "refmodel" / "src" / "main.rs"


def commands() -> list[str]:
    """The README's code lines (indented four spaces)."""
    return [ln[4:].strip() for ln in README.read_text(encoding="utf-8").splitlines() if ln.startswith("    ") and
            ln.strip()]


class Readme(unittest.TestCase):
    def test_there_are_command_lines(self):
        kinds = {c.split()[0] for c in commands()}
        self.assertTrue({"python3", "cargo", "tools/run_refmodel.sh"} <= kinds, kinds)
        self.assertGreaterEqual(sum(c.startswith("python3 -m testbench ") for c in commands()), 15)

    def test_every_bench_command_parses(self):
        p = build_parser()
        for c in commands():
            if not c.startswith("python3 -m testbench "):
                continue
            with self.subTest(c):
                try:
                    p.parse_args(shlex.split(c)[3:])
                except SystemExit:
                    self.fail(f"does not parse: {c}")

    def test_every_subcommand_is_shown(self):
        shown = {shlex.split(c)[3] for c in commands() if c.startswith("python3 -m testbench ")}
        sub = next(a for a in build_parser()._actions if a.dest == "cmd")
        self.assertEqual(shown, set(sub.choices), "a subcommand the README does not show, or one it shows that is gone")

    def test_model_command_lines_use_the_models_options(self):
        src = MODEL_MAIN.read_text(encoding="utf-8")
        opts = set(re.findall(r'"(--[a-z0-9-]+)" =>', src))
        here = set(re.findall(r'"(0\d{3}[a-z]?)" =>', src))  # the --proposed values of this branch's model
        text = README.read_text(encoding="utf-8")
        listed = set(re.findall(r"\b0\d{3}[a-z]?\b", text[text.find("carries the rest"):][:400]))  # tb/proposed's
        for c in commands():
            if "g7250-refmodel" not in c:
                continue
            a = shlex.split(c)
            for i, w in enumerate(a):
                if w.startswith("--"):
                    with self.subTest(c, opt=w):
                        self.assertIn(w, opts, f"{w}: not an option of the model")
                        if w == "--tx":
                            self.assertIn(a[i + 1], ("locked", "unlocked"))
                        if w == "--proposed":
                            self.assertIn(a[i + 1], here | listed, f"--proposed {a[i + 1]}")
        self.assertTrue({"0091a", "0107a"} <= here, "this branch's model switches as the README names them")

    def test_named_paths_exist(self):
        self.assertTrue((HERE / "tools" / "run_refmodel.sh").is_file())
        for c in commands():
            if c.startswith("cargo "):
                m = re.search(r"--manifest-path (\S+)", c)
                self.assertTrue(m and (HERE / m.group(1)).resolve().is_file(), c)
        for p in ("docs/testlist-format.md", "docs/host-clock-audit.md", "docs/model-coverage.md",
                  "unit/testdata/capture-t-a3-27", "catalogue/catalogue.json", "catalogue/build.py"):
            self.assertTrue((HERE / p).exists(), p)


if __name__ == "__main__":
    unittest.main()
