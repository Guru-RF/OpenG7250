#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Host tests of compare-sections.py on small ELFs built here: equal builds pass; a commit id in
the header and in .rodata, the header CRC and a panic location's line pass with their classes;
a byte of .text or .vector_table, any other .rodata byte, another header byte and a resized
section fail. Run: python3 board/test_compare_sections.py (its summary line on stdout)."""
import contextlib
import importlib.util
import io
import os
import struct
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("compare_sections", os.path.join(HERE, "compare-sections.py"))
cs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cs)

RODATA = 0x08001000


def write(path, data):
    with open(path, "wb") as f:
        f.write(data)


def elf(secs):
    """An ELF32 with the sections (name, type, flags, addr, data), after a null and before .shstrtab."""
    names = b"\0"
    entries = [(0, 0, 0, 0, b"")]
    for n, t, f, a, d in secs:
        entries.append((len(names), t, f, a, d))
        names += n.encode() + b"\0"
    entries.append((len(names), 3, 0, 0, None))
    names += b".shstrtab\0"
    body = bytearray(b"\0" * 52)
    offs = []
    for e in entries:
        d = names if e[4] is None else e[4]
        offs.append(len(body))
        if e[1] != 8:
            body += d
    while len(body) % 4:
        body += b"\0"
    shoff = len(body)
    for i, (no, t, f, a, d) in enumerate(entries):
        d = names if d is None else d
        body += struct.pack("<IIIIIIIIII", no, t, f, a, offs[i], len(d), 0, 0, 4, 0)
    hdr = b"\x7fELF\x01\x01\x01" + b"\0" * 9 + struct.pack("<HHIIIIIHHHHHH", 2, 40, 1, 0, 0, shoff, 0, 52, 0, 0, 40, len(entries), len(entries) - 1)
    body[:52] = hdr
    return bytes(body)


def image(rev=b"7cb933ef78", crc=0x11223344, text=b"\x00\xbf" * 8, vec=b"\x01\x02\x03\x04", line=120, other=b"abcd", text_size=None):
    header = bytearray(64)
    header[0:4] = b"G7FW"
    header[12:16] = struct.pack("<I", crc)
    header[32:32 + len(rev)] = rev
    s = b"src/p2.rs"
    rodata = bytearray()
    rodata += s + b"\0" * 3                                 # 0: the file name, 12 bytes
    rodata += struct.pack("<IIII", RODATA, len(s), line, 9)  # 12: a Location (file, line, col)
    rodata += b" rev " + rev + b" slot \0"                   # 28: the start line
    rodata += other
    t = text if text_size is None else text[:text_size]
    return elf([
        (".vector_table", 1, 2, 0x08000000, vec),
        (".image_header", 1, 2, 0x08000400, bytes(header)),
        (".text", 1, 6, 0x08000440, t),
        (".rodata", 1, 2, RODATA, bytes(rodata)),
        (".bss", 8, 3, 0x24000000, b"\0" * 16),
    ])


class Compare(unittest.TestCase):
    def run_pair(self, old, new):
        with tempfile.TemporaryDirectory() as d:
            a, b = os.path.join(d, "old.elf"), os.path.join(d, "new.elf")
            write(a, old)
            write(b, new)
            lines, ok = cs.compare(a, b)
            return "\n".join(lines), ok

    def test_equal_builds_pass(self):
        out, ok = self.run_pair(image(), image())
        self.assertTrue(ok, out)
        self.assertIn(".text: equal", out)
        self.assertIn(".vector_table: equal", out)

    def test_commit_id_crc_and_panic_line_pass_with_their_classes(self):
        out, ok = self.run_pair(image(), image(rev=b"08fa230286", crc=0x55667788, line=126))
        self.assertTrue(ok, out)
        self.assertIn(".image_header: 2 difference(s): commit id 1", out)
        self.assertIn("image CRC 1", out)
        self.assertIn("commit id 1", out.split(".rodata:")[1])
        self.assertIn("panic-location line 1", out)
        self.assertNotIn("other", out)

    def test_a_text_byte_fails(self):
        out, ok = self.run_pair(image(), image(text=b"\x00\xbf" * 7 + b"\x01\xbf"))
        self.assertFalse(ok)
        self.assertIn("other: .text differs", out)

    def test_a_vector_table_byte_fails(self):
        _, ok = self.run_pair(image(), image(vec=b"\x01\x02\x03\x05"))
        self.assertFalse(ok)

    def test_another_rodata_byte_fails(self):
        out, ok = self.run_pair(image(), image(other=b"abce"))
        self.assertFalse(ok)
        self.assertIn("other 1", out)

    def test_hex_text_that_is_not_the_revision_fails(self):
        # Hex digits changed, but not the header's revision: not the commit id.
        out, ok = self.run_pair(image(other=b"0a0b"), image(other=b"0a0c"))
        self.assertFalse(ok, out)

    def test_a_line_word_without_a_location_beside_it_fails(self):
        a = bytearray(image())
        b = bytearray(image())
        # The Location's file length cut to 0 in both: the word is no longer a Location's line.
        i = a.index(b"src/p2.rs") + 12 + 4
        a[i:i + 4] = b[i:i + 4] = b"\0\0\0\0"
        j = i + 4
        b[j:j + 4] = struct.pack("<I", 126)
        _, ok = self.run_pair(bytes(a), bytes(b))
        self.assertFalse(ok)

    def test_another_header_byte_fails(self):
        a = bytearray(image())
        b = bytearray(image())
        i = a.index(b"G7FW") + 20
        b[i] ^= 1
        out, ok = self.run_pair(bytes(a), bytes(b))
        self.assertFalse(ok, out)

    def test_a_resized_section_fails(self):
        out, ok = self.run_pair(image(), image(text_size=14))
        self.assertFalse(ok)
        self.assertIn("moved or resized", out)

    def test_main_exits_non_zero_on_other(self):
        with tempfile.TemporaryDirectory() as d:
            a, b = os.path.join(d, "a.elf"), os.path.join(d, "b.elf")
            write(a, image())
            write(b, image(other=b"zzzz"))
            with contextlib.redirect_stdout(io.StringIO()) as o:
                self.assertEqual(cs.main([a, b]), 1)
                self.assertEqual(cs.main([a, a]), 0)
            self.assertIn("compare-sections:   result: FAIL (other differences)", o.getvalue())
            self.assertIn("compare-sections:   result: pass (no other difference)", o.getvalue())


if __name__ == "__main__":
    # One summary line on stdout for the build log (gate 610 N1); the runner's own report on stderr.
    r = unittest.main(exit=False, verbosity=1).result
    bad = len(r.failures) + len(r.errors)
    print(f"test_compare_sections: {r.testsRun} tests, {bad} failed: {'ok' if r.wasSuccessful() else 'FAILED'}")
    sys.exit(0 if r.wasSuccessful() else 1)
