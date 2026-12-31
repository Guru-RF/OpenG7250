#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Compare two builds of one image, section by section, for an install of a commit whose change
is said to leave the code alone (gate 607's condition: a comment-only commit on the radio).

Per pair of ELFs (old, new):
- the allocated sections are the same: names, types, addresses and sizes;
- every allocated section with contents is byte-equal (.vector_table and .text among them,
  both required), except .image_header and .rodata;
- .image_header: a difference is classed as the commit id (the `revision` field, bytes 32 to 47)
  or the image CRC (bytes 12 to 15, the seal over every other byte); any other is "other";
- .rodata: each difference (bytes within 3 of each other taken as one) is classed as
  - "commit id": it lies in a run of hex digits that is, in each ELF, its header's revision
    (the embedded commit id, for example the start line's "rev <id>"), or
  - "panic-location line": it lies in one aligned 32-bit word that is the line of a
    core::panic::Location in both ELFs (a pointer and length beside it naming a ".rs" file, the
    values both under 10^6), or
  - "other".
Exit non-zero on any "other", on a section that differs where it must not, or on a layout
difference. Usage: compare-sections.py <old.elf> <new.elf> [<old.elf> <new.elf>...]
"""
import re
import struct
import sys

SHF_ALLOC = 0x2
SHT_NOBITS = 8
HEADER = ".image_header"
REV_FIELD = range(32, 48)
CRC_FIELD = range(12, 16)
HEX = b"0123456789abcdefABCDEF"


def sections(path):
    """The allocated sections of an ELF32 (little-endian): name -> (type, addr, size, bytes)."""
    with open(path, "rb") as f:
        d = f.read()
    if d[:4] != b"\x7fELF" or d[4] != 1 or d[5] != 1:
        raise SystemExit(f"{path}: not a little-endian ELF32")
    shoff, = struct.unpack_from("<I", d, 0x20)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", d, 0x2E)
    hs = [struct.unpack_from("<IIIIIIIIII", d, shoff + i * shentsize) for i in range(shnum)]
    names = hs[shstrndx][4]
    out = {}
    for name_off, typ, flags, addr, off, size, *_ in hs:
        if flags & SHF_ALLOC:
            name = d[names + name_off:d.index(b"\0", names + name_off)].decode()
            out[name] = (typ, addr, size, b"" if typ == SHT_NOBITS else d[off:off + size])
    return out


def revision(secs):
    h = secs.get(HEADER)
    if not h or len(h[3]) < REV_FIELD.stop:
        return b""
    return h[3][REV_FIELD.start:REV_FIELD.stop].rstrip(b"\0")


def regions(a, b):
    """The differing byte ranges of a and b (same length), as [start, end) with gaps of up to 3 merged."""
    out = []
    for i in range(len(a)):
        if a[i] != b[i]:
            if out and i - out[-1][1] <= 3:
                out[-1][1] = i + 1
            else:
                out.append([i, i + 1])
    return out


def hex_run(data, s, e):
    """The run of hex digits around [s, e), or None if a byte in [s, e) is not one."""
    if any(data[i] not in HEX for i in range(s, e)):
        return None
    while s > 0 and data[s - 1] in HEX:
        s -= 1
    while e < len(data) and data[e] in HEX:
        e += 1
    return data[s:e]


def is_commit(old, new, s, e, rev_old, rev_new):
    ro, rn = hex_run(old, s, e), hex_run(new, s, e)
    return bool(rev_old and rev_new and ro == rev_old and rn == rev_new)


def string_at(secs, addr, length):
    for _, a, size, data in secs.values():
        if data and a <= addr and addr + length <= a + size:
            return data[addr - a:addr - a + length]
    return None


def is_location_line(secs, data, base, w):
    """Whether the aligned word at offset w of the section (at base) is a Location's line."""
    if w % 4 or w + 4 > len(data):
        return False
    line, = struct.unpack_from("<I", data, w)
    if not 0 < line < 1_000_000:
        return False
    for p in (w - 8, w - 12, w + 4, w + 8):
        if 0 <= p and p + 8 <= len(data):
            ptr, n = struct.unpack_from("<II", data, p)
            if 3 < n < 512:
                s = string_at(secs, ptr, n)
                if s is not None and s.rstrip(b"\0").endswith(b".rs"):
                    return True
    return False


def compare(old_path, new_path):
    """Returns (lines, ok)."""
    a, b = sections(old_path), sections(new_path)
    lines, ok = [], True
    ra, rb = revision(a), revision(b)
    lines.append(f"{new_path} against {old_path}: revisions {ra.decode(errors='replace') or '-'} -> {rb.decode(errors='replace') or '-'}")
    if set(a) != set(b):
        return lines + [f"  other: the allocated sections differ: {sorted(set(a) ^ set(b))}"], False
    for n in (".vector_table", ".text"):
        if n not in a:
            return lines + [f"  other: no {n}"], False
    for n in sorted(a, key=lambda k: a[k][1]):
        ta, aa, sa, da = a[n]
        tb, ab, sb, db = b[n]
        if (ta, aa, sa) != (tb, ab, sb):
            lines.append(f"  other: {n} moved or resized ({aa:#x}+{sa} -> {ab:#x}+{sb})")
            ok = False
            continue
        if ta == SHT_NOBITS:
            continue
        diffs = regions(da, db)
        if not diffs:
            lines.append(f"  {n}: equal ({sa} bytes)")
            continue
        if n not in (HEADER, ".rodata"):
            lines.append(f"  other: {n} differs in {len(diffs)} place(s), first at {aa + diffs[0][0]:#x}")
            ok = False
            continue
        classes = {}
        for s, e in diffs:
            if n == HEADER:
                if s >= REV_FIELD.start and e <= REV_FIELD.stop and ra and rb:
                    c = "commit id"
                elif s >= CRC_FIELD.start and e <= CRC_FIELD.stop:
                    c = "image CRC"
                else:
                    c = "other"
            elif is_commit(da, db, s, e, ra, rb):
                c = "commit id"
            elif s // 4 == (e - 1) // 4 and is_location_line(a, da, aa, s // 4 * 4) and is_location_line(b, db, ab, s // 4 * 4):
                c = "panic-location line"
            else:
                c = "other"
            classes.setdefault(c, []).append(f"{aa + s:#x}+{e - s}")
            if c == "other":
                ok = False
        lines.append(f"  {n}: {len(diffs)} difference(s): " + "; ".join(f"{c} {len(v)} ({', '.join(v)})" for c, v in sorted(classes.items())))
    return lines, ok


def main(argv):
    if len(argv) < 2 or len(argv) % 2:
        raise SystemExit("usage: compare-sections.py <old.elf> <new.elf> [<old.elf> <new.elf>...]")
    all_ok = True
    for i in range(0, len(argv), 2):
        lines, ok = compare(argv[i], argv[i + 1])
        lines.append("  result: " + ("pass (no other difference)" if ok else "FAIL (other differences)"))
        # Each line prefixed, so that a build log's filter keeps them (gate 610 N1).
        print("\n".join(f"compare-sections: {l}" for l in lines))
        all_ok &= ok
    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
