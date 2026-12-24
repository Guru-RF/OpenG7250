"""The reference model's fixed port base (port split with emu, 20 Dec 2026): run_refmodel.sh starts the
model on ports_free.DEFAULT_BASE 39800 with no fallback list, and every port that base binds lies above
emu's lane ports (the highest 40799), clear of 1024-7251 and 30000-38299, below the ephemeral ports.
No network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import importlib.util
import re
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parents[1] / "tools"
_spec = importlib.util.spec_from_file_location("ports_free", TOOLS / "ports_free.py")
ports_free = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ports_free)


class FixedBase(unittest.TestCase):
    def test_default_base_is_39800(self):
        self.assertEqual(ports_free.DEFAULT_BASE, 39800)

    def test_the_ports_of_the_base(self):
        w = ports_free.wanted(ports_free.DEFAULT_BASE)
        expect = {40824, 40825, 40826, 40827, 40829, 40835, 47050, 47051, 47090} | set(range(48800, 49000))
        self.assertEqual(w, expect)

    def test_clear_of_emu_spec_and_ephemeral_ports(self):
        for p in ports_free.wanted(ports_free.DEFAULT_BASE):
            self.assertGreater(p, 40799, p)            # emu's highest lane port
            self.assertFalse(1024 <= p <= 7251, p)
            self.assertFalse(30000 <= p <= 38299, p)
            self.assertLess(p, 49152, p)               # the ephemeral ports

    def test_run_script_uses_it_with_no_fallback(self):
        sh = (TOOLS / "run_refmodel.sh").read_text(encoding="utf-8")
        code = "\n".join(ln for ln in sh.splitlines() if not ln.lstrip().startswith("#"))
        self.assertEqual(re.findall(r"\bbase=(\d+)", code), [str(ports_free.DEFAULT_BASE)])
        self.assertNotIn("for b in", code)
        self.assertIn('ports_free.py" "$base" ||', code)   # a port in use fails the run


if __name__ == "__main__":
    unittest.main()
