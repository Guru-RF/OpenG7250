#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
"""No test text in a product image: the bytes an ELF loads (PT_LOAD segments, file part)
hold no "TEST " string and none of FORBID. Test builds mark their output with "TEST "
(test-compact-at-start, test-fill-store, prx2-candidate); a product image must hold none of it.
FORBID holds text that only a test or measurement path may log, even where the code that holds
it is shared (0104: a release build never logs a forced compaction).

usage: check-no-test-text.py <product.elf>... [--expect <test.elf>...] [--sources <dir>...]
The --expect images must hold the marker, which shows that this check finds it. --sources: in
every .rs file under the dirs (test files aside), each item behind a test feature
(#[cfg(feature = "<one of TEST_FEATURES>")]) that prints or logs text marks it with "TEST ", so
that the image check above can see it; an unmarked line there fails."""
import os
import re
import struct
import sys

MARK = b"TEST "
FORBID = [b"compaction (forced)"]
TEST_FEATURES = ("test-compact-at-start", "test-fill-store", "prx2-candidate")
CFG = re.compile(r'#\[cfg\(feature\s*=\s*"([a-z0-9-]+)"\)\]')
TEXT = re.compile(r'(?:println|print|format_args|panic)!\(\s*"((?:[^"\\]|\\.)*)"')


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


def hits(path, marks=(MARK,)):
    found = []
    for addr, seg in loaded(path):
        for mark in marks:
            at = seg.find(mark)
            while at >= 0:
                end = seg.find(b"\0", at)
                text = seg[at:at + 60 if end < 0 else min(end, at + 60)]
                found.append((addr + at, text.decode("ascii", "replace")))
                at = seg.find(mark, at + 1)
    return found


def item_after(src, at):
    """The text of the item that starts at `at`: up to its first `;` at depth 0, or its block."""
    depth, i, n = 0, at, len(src)
    while i < n:
        c = src[i]
        if c == '"':
            i += 1
            while i < n and src[i] != '"':
                i += 2 if src[i] == "\\" else 1
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return src[at:i + 1]
        elif c == ";" and depth == 0:
            return src[at:i + 1]
        i += 1
    return src[at:]


def unmarked(dirs):
    """(file, line, text) of each print or log text behind a test feature without the marker."""
    out = []
    for d in dirs:
        for root, _dirs, files in os.walk(d):
            if os.sep + "tests" in root:
                continue
            for f in sorted(files):
                if not f.endswith(".rs") or f == "tests.rs":
                    continue
                path = os.path.join(root, f)
                src = open(path, encoding="utf-8").read()
                for m in CFG.finditer(src):
                    if m.group(1) not in TEST_FEATURES:
                        continue
                    for t in TEXT.finditer(item_after(src, m.end())):
                        if "TEST " not in t.group(1):
                            out.append((path, src.count("\n", 0, m.start()) + 1, t.group(1)))
    return out


def main(argv):
    sources = []
    if "--sources" in argv:
        k = argv.index("--sources")
        argv, sources = argv[:k], argv[k + 1:]
    if "--expect" in argv:
        k = argv.index("--expect")
        product, expect = argv[:k], argv[k + 1:]
    else:
        product, expect = argv, []
    if not product:
        raise SystemExit(__doc__)
    bad = False
    for path, line, text in unmarked(sources):
        print(f"{path}:{line}: FAIL text behind a test feature without the TEST marker: {text!r}")
        bad = True
    if sources and not bad:
        print(f"sources: every text behind a test feature carries the TEST marker ({', '.join(sources)})")
    for p in product:
        h = hits(p, (MARK, *FORBID))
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
