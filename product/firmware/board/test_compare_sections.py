#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Host tests of compare-sections.py on small ELFs built here: equal builds pass; a commit id in
the header and in .rodata, the header CRC and a panic location's line pass with their classes;
a byte of .text or .vector_table, any other .rodata byte, another header byte and a resized
section fail. The "commit-id reorder" class (gate 610 N2, gate's (1) to (5)): a real reorder
passes with its pieces and each MOVW listed; a different Rd, a changed MOVT, a target not
map(old) though its bytes are equal, a non-MOVW .text byte, a literal word into the span, a data
word into the span, a stale MOVW/MOVT reference, a span byte the map does not explain, another
.rodata byte beside the span and a moved piece whose content differs each fail. Run: python3 board/test_compare_sections.py (its summary line on stdout)."""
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


def movw(rd, imm, top=False):
    """The T3 MOVW (or MOVT) of rd, imm16, as 4 bytes."""
    h1 = (0xF2C0 if top else 0xF240) | (((imm >> 11) & 1) << 10) | (imm >> 12)
    h2 = (((imm >> 8) & 7) << 12) | (rd << 8) | (imm & 0xFF)
    return struct.pack("<HH", h1, h2)


OBJ_A = b"\x14calibration: stored fails\0"
NOP = b"\x00\xbf"


def obj_b(rev):
    return b"\x18OpenG7250 main rev " + rev + b" slot\0"


def reorder_image(rev=b"08fa23028b", moved=False, a_obj=OBJ_A, pad=b"\0", suffix=b"\x10net: trial boot\0\0\0",
                  refs=None, literal=None, data_word=None, text_patch=None):
    """An image whose .rodata holds a copy of A (outside the span), then the span (A, pad, B, the
    start line with rev; B, pad, A when moved), then a suffix; .text references ("A", "A+5", "B")
    by MOVW/MOVT pairs (r0, r1, r2), then an optional literal word, then NOPs."""
    prefix = b"src/p2.rs\0\0\0" + b"COPY" + OBJ_A + b"\0" * ((-len(OBJ_A)) % 4)
    b_ = obj_b(rev)
    span = (b_ + pad + a_obj) if moved else (a_obj + pad + b_)
    rodata = prefix + span + suffix
    s = RODATA + len(prefix)
    at = {"A": s + (len(b_) + len(pad) if moved else 0), "B": s + (0 if moved else len(a_obj) + len(pad)),
          "COPY": RODATA + 16}
    at["A+5"] = at["A"] + 5
    at["OLD A"] = s
    text = b""
    for rd, name in enumerate(refs or ("A", "A+5", "B")):
        if isinstance(name, tuple):
            rd, name = name
        addr = at[name]
        text += movw(rd, addr & 0xFFFF) + movw(rd, addr >> 16, top=True)
    if literal is not None:
        text += struct.pack("<I", at.get(literal, literal))
    text += NOP * 8
    if text_patch:
        text = text_patch(text)
    header = bytearray(64)
    header[0:4] = b"G7FW"
    header[12:16] = struct.pack("<I", 0x55667788 if moved else 0x11223344)
    header[32:32 + len(rev)] = rev
    data = struct.pack("<I", at.get(data_word, data_word)) if data_word is not None else b"\0" * 4
    return elf([
        (".vector_table", 1, 2, 0x08000000, b"\x01\x02\x03\x04"),
        (".image_header", 1, 2, 0x08000400, bytes(header)),
        (".text", 1, 6, 0x08000440, text),
        (".rodata", 1, 2, RODATA, rodata),
        (".data", 1, 3, 0x24000000, data),
        (".bss", 8, 3, 0x24000100, b"\0" * 16),
    ])


OLD = dict(rev=b"08fa23028b")
NEW = dict(rev=b"615225069c", moved=True)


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

    # "commit-id reorder" (gate 610 N2).
    def reorder_fails(self, old, new, why):
        out, ok = self.run_pair(old, new)
        self.assertFalse(ok, out)
        self.assertIn("no commit-id reorder: ", out)
        self.assertIn(why, out)
        return out

    def test_a_real_reorder_passes_with_its_pieces_and_each_movw(self):
        out, ok = self.run_pair(reorder_image(**OLD), reorder_image(**NEW))
        self.assertTrue(ok, out)
        self.assertIn(".rodata: commit-id reorder: span", out)
        self.assertIn("piece 0:", out)
        self.assertIn(".text: commit-id reorder: 3 MOVW(s), each with map(old); no stale reference", out)
        self.assertEqual(out.count(".text:   movw 0x"), 3)
        self.assertIn("image CRC 1", out)
        self.assertNotIn("other", out)

    def test_reorder_a_different_rd_fails(self):
        # New's MOVW of the A reference writes r3 (its MOVT still writes r0).
        a_new = reorder_image(**NEW)
        addr = self.secs(a_new)[".rodata"][1] + 12 + 4 + 28 + len(obj_b(NEW["rev"])) + 1
        patch = lambda t: movw(3, addr & 0xFFFF) + t[4:]
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, text_patch=patch), "Rd changed")

    def test_reorder_a_changed_movt_fails(self):
        patch = lambda t: t[:4] + movw(0, 0x0801, top=True) + t[8:]
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, text_patch=patch), "no byte-equal MOVT")

    def test_reorder_a_target_not_map_old_though_its_bytes_are_equal_fails(self):
        # New's A reference names the copy of A before the span: the same bytes, not map(old).
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, refs=("COPY", "A+5", "B")), "is not map(")

    def test_reorder_a_non_movw_text_byte_fails(self):
        patch = lambda t: t[:-2] + b"\x01\xbf"
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, text_patch=patch), "not in a MOVW")

    def test_reorder_a_literal_word_into_the_span_fails(self):
        # A literal word naming A, left as it was in new: stale.
        self.reorder_fails(reorder_image(**OLD, literal="A"), reorder_image(**NEW, literal="OLD A"), "stale word")

    def test_reorder_an_updated_literal_word_fails(self):
        # Updated to map(old) it fails too: only MOVW words may differ.
        self.reorder_fails(reorder_image(**OLD, literal="A"), reorder_image(**NEW, literal="A"), "not in a MOVW")

    def test_reorder_a_data_word_into_the_span_fails(self):
        # A pointer in .data naming A, the same word in both builds: stale.
        self.reorder_fails(reorder_image(**OLD, data_word="A"), reorder_image(**NEW, data_word="OLD A"), "stale word")

    def test_reorder_a_stale_movw_movt_reference_fails(self):
        # A fourth pair (r4) names A in old and is left as it was in new.
        self.reorder_fails(reorder_image(**OLD, refs=("A", "A+5", "B", (4, "A"))),
                           reorder_image(**NEW, refs=("A", "A+5", "B", (4, "OLD A"))), "stale MOVW/MOVT pair")

    def test_reorder_a_span_byte_the_map_does_not_explain_fails(self):
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, pad=b"\x7f"), "the map does not explain")

    def test_reorder_another_rodata_byte_beside_the_span_fails(self):
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, suffix=b"\x10net: trial boot\0\0\x01"), "the map does not explain")

    def test_reorder_a_moved_piece_whose_content_differs_fails(self):
        self.reorder_fails(reorder_image(**OLD), reorder_image(**NEW, a_obj=OBJ_A.replace(b"stored", b"storeD")), "no commit-id reorder")

    def secs(self, data):
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, "x.elf")
            write(f, data)
            return cs.sections(f)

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
