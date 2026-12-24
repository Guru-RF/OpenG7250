#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""No test text in a product image: the bytes an ELF loads (PT_LOAD segments, file part)
hold no "TEST " string and none of FORBID. Test builds mark their output with "TEST "
(test-compact-at-start, test-fill-store, prx2-candidate, emu-keys, emu-ddc0); a product image must hold none of it.
FORBID holds text that only a test or measurement path may log, even where the code that holds
it is shared (0104: a release build never logs a forced compaction).

usage: check-no-test-text.py <product.elf|product.bin>... [--expect <test.elf>...] [--sources <dir>...]
A .bin argument that is no ELF is a flat image, checked whole (addresses are then offsets).
The two options come in any order; each takes the arguments up to the next option. A product or
--expect argument must be a file and a --sources argument a directory. The --expect images must hold the marker, which shows that this check finds it. --sources: in
every .rs file under the dirs (test files aside), each item behind a test feature that prints or
logs text marks it with "TEST ", so that the image check above can see it; an unmarked line there
fails. Behind a test feature: an item after a #[cfg(...)] attribute, or the block of an
`if cfg!(...)`, whose condition names one of TEST_FEATURES (also inside any(...) or all(...))
and holds no not(...)."""
import os
import re
import struct
import sys

MARK = b"TEST "
FORBID = [b"compaction (forced)", b"measurement flag", b"RF path test", b"rf-path test", b"ATU latches written", b"measurement build:", b"emu-keys build:", b"emu-ddc0 build:"]  # 0125, 0127: RF_PATH_TEST; a measurement build's start lines (provisional_rf::start_lines)
TEST_FEATURES = ("test-compact-at-start", "test-fill-store", "prx2-candidate", "emu-keys", "emu-ddc0", "emulator-fpga-bus", "emu-keys-ddc0", "emu-keys-prf3-mode0", "prf3-mode0")
CFG = re.compile(r'#\[cfg\(|\bcfg!\(')
FEATURE = re.compile(r'feature\s*=\s*"([a-z0-9-]+)"')
STR = r'"((?:[^"\\]|\\.)*)"'
TEXT = re.compile(r'(?:println|print|format_args|panic)!\(\s*' + STR + r'|(?:write|writeln)!\([^,;]*,\s*' + STR)


def paren_end(src, i):
    """The index after the `)` that closes the `(` at src[i - 1]."""
    depth = 1
    while i < len(src) and depth:
        depth += {"(": 1, ")": -1}.get(src[i], 0)
        i += 1
    return i


def test_gated(cond):
    """The condition is true only with a test feature on: it names one, and no not(...)."""
    return any(f in TEST_FEATURES for f in FEATURE.findall(cond)) and "not(" not in cond


def loaded(path):
    d = open(path, "rb").read()
    if path.endswith(".bin") and d[:4] != b"\x7fELF":
        # A flat image (g7250-first-install.bin, the sealed .bin files): all of it, at its offsets.
        return [(0, d)]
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
            if depth < 0:
                return src[at:i]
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
                    end = paren_end(src, m.end())
                    if not test_gated(src[m.end():end - 1]):
                        continue
                    if m.group(0).startswith("#"):
                        scope = item_after(src, end + 1)  # after the attribute's "]"
                    elif src[max(0, m.start() - 4):m.start()].strip().endswith("if"):
                        b = src.find("{", end)
                        scope = item_after(src, b) if b >= 0 else ""
                    else:
                        continue  # cfg!(...) as a value: no text of its own
                    for t in TEXT.finditer(scope):
                        text = t.group(1) if t.group(1) is not None else t.group(2)
                        if "TEST " not in text:
                            out.append((path, src.count("\n", 0, m.start()) + 1, text))
    return out


def main(argv):
    lists = {"": [], "--expect": [], "--sources": []}
    mode = ""
    for a in argv:
        if a in lists:
            mode = a
        elif a.startswith("--"):
            raise SystemExit(f"unknown option {a}\n{__doc__}")
        else:
            lists[mode].append(a)
    product, expect, sources = lists[""], lists["--expect"], lists["--sources"]
    if not product:
        raise SystemExit(__doc__)
    for a in product + expect:
        if not os.path.isfile(a):
            raise SystemExit(f"{a}: not a file (an ELF is expected here)\n{__doc__}")
    for a in sources:
        if not os.path.isdir(a):
            raise SystemExit(f"{a}: not a directory (--sources takes source directories)\n{__doc__}")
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
