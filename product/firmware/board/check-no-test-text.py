#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
"""No test text in a product image: the bytes an ELF loads (PT_LOAD segments, file part)
hold no "TEST " string. Test builds mark their output with "TEST " (test-compact-at-start,
prx2-candidate); a product image must hold none of it.

usage: check-no-test-text.py <product.elf>... [--expect <test.elf>...]
The --expect images must hold the marker, which shows that this check finds it."""
import struct
import sys

MARK = b"TEST "


def loaded(path):
    d = open(path, "rb").read()
    if d[:4] != b"\x7fELF" or d[4] != 1 or d[5] != 1:
        raise SystemExit(f"{path}: not a 32-bit little-endian ELF")
    phoff, = struct.unpack_from("<I", d, 28)
    phentsize, phnum = struct.unpack_from("<HH", d, 42)
    out = []
    for i in range(phnum):
        p_type, p_offset, _vaddr, p_paddr, p_filesz = struct.unpack_from("<IIIII", d, phoff + i * phentsize)
        if p_type == 1 and p_filesz:
            out.append((p_paddr, d[p_offset:p_offset + p_filesz]))
    return out


def hits(path):
    found = []
    for addr, seg in loaded(path):
        at = seg.find(MARK)
        while at >= 0:
            end = seg.find(b"\0", at)
            text = seg[at:at + 60 if end < 0 else min(end, at + 60)]
            found.append((addr + at, text.decode("ascii", "replace")))
            at = seg.find(MARK, at + 1)
    return found


def main(argv):
    if "--expect" in argv:
        k = argv.index("--expect")
        product, expect = argv[:k], argv[k + 1:]
    else:
        product, expect = argv, []
    if not product:
        raise SystemExit(__doc__)
    bad = False
    for p in product:
        h = hits(p)
        for addr, text in h:
            print(f"{p}: FAIL test text at 0x{addr:08x}: {text!r}")
        if h:
            bad = True
        else:
            print(f"{p}: no test text in the loaded bytes")
    for p in expect:
        h = hits(p)
        if h:
            print(f"{p}: test build, {len(h)} marker(s) found as expected")
        else:
            print(f"{p}: FAIL test build without the marker: the check would not see it")
            bad = True
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
