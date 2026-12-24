"""T-B6-24 (spec 5c48f8e; B2.7, B11.7): on a resume after a refusal, after byte 7 bit 0 cleared (also at another rate)
and on the same host's restart after a watchdog standby, the first DDC0 packet carries the number after the last one
sent: no skip, no restart. No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import struct
import unittest
from pathlib import Path

from testbench import t_p2
from testbench.p2 import PORT_DDC, PORT_DDC0


class Resume(unittest.TestCase):
    def test_the_number_after_the_last(self):
        self.assertTrue(t_p2.resumes_after([7, 8, 9], [10, 11])[0])
        self.assertTrue(t_p2.resumes_after([0xFFFFFFFF], [0])[0])  # the wrap

    def test_a_skip_or_a_restart_fails(self):
        self.assertFalse(t_p2.resumes_after([7, 8, 9], [12])[0])
        self.assertFalse(t_p2.resumes_after([7, 8, 9], [0])[0])
        self.assertFalse(t_p2.resumes_after([], [0])[0])
        self.assertFalse(t_p2.resumes_after([3], [])[0])

    def test_ddc0_seqs_reads_only_ddc0(self):
        pk = lambda n: struct.pack(">I", n) + bytes(1440)
        got = [(PORT_DDC0, pk(4), 0.1), (PORT_DDC, pk(99), 0.2), (PORT_DDC0, pk(5), 0.3)]
        self.assertEqual(t_p2.ddc0_seqs(got), [4, 5])


class Catalogue(unittest.TestCase):
    def test_the_text_of_5c48f8e(self):
        # in the catalogue's spec since spec/draft a40d53c: the parsed row, no 'ahead' note
        c = json.loads((Path(__file__).resolve().parents[1] / "catalogue" / "catalogue.json").read_text())
        r = next(t for t in c["tests"] if t["id"] == "T-B6-24")
        self.assertIn("the first packet carries the number after the last one sent", r["title"])
        self.assertIn("P-RX-2", r["pending"])


if __name__ == "__main__":
    unittest.main()
