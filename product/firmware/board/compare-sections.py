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
- "commit-id reorder" (gate 610 N2, gate's conditions (1) to (7)): a new commit id can move the
  string that holds it in the pool, and the strings beside it and the code's references to them
  move with it. Tried only when the classes above leave an "other"; classed so only when
  (1) .rodata differs in one span (its first to its last differing byte) that holds, whole (a
      full hex run), each ELF's own header revision; every other byte of every section is equal,
      but for the header's commit id and CRC and the .text words of (3);
  (2) a relocation map explains the span: with the old revision swapped for the new, the old
      span (the span alone: matched into the equal bytes beyond its edges, a piece can take a
      neighbour's terminator and map a string onto another of equal bytes) splits into pieces
      of 8 bytes or more (the longest common run first), each found once in the new span,
      byte-equal, at an offset no other piece takes; then a run left over in old is a piece only
      if it equals exactly one run left over in new and no other leftover run on either side
      (a string's terminator cut by the span's edge); the bytes still left are 0x00 padding, as
      many on each side; a reference to a span byte no piece holds is "other";
  (3) in .text only 4-byte T3 MOVW words differ: a MOVW on both sides, the same Rd, each paired
      with the next MOVT of that Rd (within 16 halfwords), byte-equal on both sides; the old
      32-bit address lies in the span and the new one is exactly map(old);
  (4) completeness: no MOVW/MOVT pair in old whose address lies in a moved piece (or on a
      span byte no piece holds) is left without map(old) in new, and no aligned 32-bit word of
      any section (a literal-pool word, a pointer in data) in old points there (such words
      cannot change, so any is stale).
  Each changed MOVW is listed with its old and new address and its piece (610 N1's evidence).
  (7) Use: the class backs carrying a test group over only when the source diff between the two
  commits is comment-only or non-code; gate checks that diff at the set review.
Exit non-zero on any "other", on a section that differs where it must not, or on a layout
difference. Usage: compare-sections.py <old.elf> <new.elf> [<old.elf> <new.elf>...]
"""
import difflib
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


MIN_PIECE = 8


def hw(data, o):
    return struct.unpack_from("<H", data, o)[0] if 0 <= o and o + 2 <= len(data) else None


def mov_at(data, o, top):
    """(Rd, imm16) of the T3 MOVW (top False) or MOVT (top True) at offset o, or None."""
    h1, h2 = hw(data, o), hw(data, o + 2)
    if h1 is None or h2 is None or h1 & 0xFBF0 != (0xF2C0 if top else 0xF240) or h2 & 0x8000:
        return None
    imm = ((h1 & 0xF) << 12) | (((h1 >> 10) & 1) << 11) | (((h2 >> 12) & 7) << 8) | (h2 & 0xFF)
    return (h2 >> 8) & 0xF, imm


def movt_after(data, o, rd):
    """(offset, imm16) of the next MOVT writing rd within 16 halfwords after the MOVW at o."""
    for q in range(o + 4, o + 4 + 32, 2):
        m = mov_at(data, q, True)
        if m and m[0] == rd:
            return q, m[1]
    return None


def whole_runs(data, rev):
    """The offsets where rev stands in data as a whole run of hex digits."""
    out, i = [], data.find(rev)
    while i >= 0:
        j = i + len(rev)
        if (i == 0 or data[i - 1] not in HEX) and (j >= len(data) or data[j] not in HEX):
            out.append(i)
        i = data.find(rev, i + 1)
    return out


def piece_map(old, new):
    """Pieces [(old offset, new offset, length)]: the longest run common to the old and new bytes
    no piece holds yet, taken while it is MIN_PIECE bytes or more and found in new only once;
    and the offsets no piece holds, in old and in new."""
    free_a, free_b = [(0, len(old))], [(0, len(new))]
    pieces = []
    while True:
        best = None
        for fa in free_a:
            for fb in free_b:
                m = difflib.SequenceMatcher(None, old, new, autojunk=False).find_longest_match(fa[0], fa[1], fb[0], fb[1])
                if m.size >= MIN_PIECE and (best is None or m.size > best.size):
                    best = m
        if best is None:
            break
        i, j, n = best.a, best.b, best.size
        p = old[i:i + n]
        if new.find(p) != j or new.find(p, j + 1) >= 0:
            # Found more than once in new: not a piece; its old bytes are left out of the search.
            free_a = [x for f in free_a for x in ((f[0], i), (i + n, f[1])) if f[0] <= i < f[1] and x[0] < x[1]] + [f for f in free_a if not f[0] <= i < f[1]]
            continue
        pieces.append((i, j, n))
        free_a = [x for f in free_a for x in (((f[0], i), (i + n, f[1])) if f[0] <= i < f[1] else (f,)) if x[0] < x[1]]
        free_b = [x for f in free_b for x in (((f[0], j), (j + n, f[1])) if f[0] <= j < f[1] else (f,)) if x[0] < x[1]]
    def runs(free):
        return [f for f in free if f[0] < f[1]]
    ra_, rb_ = runs(free_a), runs(free_b)
    for fa in ra_:
        x = old[fa[0]:fa[1]]
        if x.strip(b"\0"):
            same_b = [fb for fb in rb_ if new[fb[0]:fb[1]] == x]
            same_a = [y for y in ra_ if old[y[0]:y[1]] == x]
            if len(same_b) == 1 and len(same_a) == 1:
                pieces.append((fa[0], same_b[0][0], fa[1] - fa[0]))
    pieces.sort()
    held_a, held_b = bytearray(len(old)), bytearray(len(new))
    for i, j, n in pieces:
        held_a[i:i + n] = held_b[j:j + n] = b"\1" * n
    return pieces, [i for i in range(len(old)) if not held_a[i]], [j for j in range(len(new)) if not held_b[j]]


def reorder(a, b, ra, rb):
    """Gate's (1) to (4) for "commit-id reorder": (lines, None) when they hold, else (None, the
    reason). The sections' layout is equal (checked before)."""
    if not ra or not rb or len(ra) != len(rb) or ".rodata" not in a:
        return None, "no revision pair of one length"
    _, base, _, xa = a[".rodata"]
    xb = b[".rodata"][3]
    d = [i for i in range(len(xa)) if xa[i] != xb[i]]
    if not d:
        return None, ".rodata is equal"
    s, e = d[0], d[-1] + 1
    oa, ob = xa[s:e], xb[s:e]
    ka, kb = whole_runs(oa, ra), whole_runs(ob, rb)
    if not ka or not kb:
        return None, "the span does not hold each ELF's own revision whole"
    # (1) every other section equal, but the header's commit id and CRC and .text (checked in (3)).
    for n in a:
        if n in (".rodata", ".text") or a[n][0] == SHT_NOBITS:
            continue
        da, db = a[n][3], b[n][3]
        for i in range(len(da)):
            if da[i] != db[i] and not (n == HEADER and (i in REV_FIELD or i in CRC_FIELD)):
                return None, f"{n} differs at {a[n][1] + i:#x}, outside the span"
    # (2) the relocation map, over the span alone (matched with bytes beyond its edges, a
    # piece can take a neighbour's terminator and map a string onto another of equal bytes).
    c0 = s
    sw = bytearray(oa)
    for k in ka:
        sw[k:k + len(ra)] = rb
    pieces, fa, fb = piece_map(bytes(sw), ob)
    if len(fa) != len(fb) or any(xa[c0 + i] for i in fa) or any(xb[c0 + j] for j in fb):
        bad = next((c0 + i for i in fa if xa[c0 + i]), None) or next((c0 + j for j in fb if xb[c0 + j]), s)
        return None, f"a span byte the map does not explain, at {base + bad:#x}"
    def mp(addr):
        """map(addr) and its piece's index, or (None, None) if no piece holds it."""
        o = addr - base - c0
        for k, (po, pn, pl) in enumerate(pieces):
            if po <= o < po + pl:
                return base + c0 + pn + (o - po), k
        return None, None
    def in_moved(addr):
        """Whether addr is in the span on a byte that moved or that no piece holds."""
        o = addr - base - c0
        if not 0 <= o < e - s:
            return False
        return not any(po <= o < po + pl and po == pn for po, pn, pl in pieces)
    # (3) .text: only MOVW words differ, each with map(old).
    _, ta, _, da = a[".text"]
    db = b[".text"][3]
    changed = sorted({i & ~1 for i in range(len(da)) if da[i] != db[i]})
    movs, done = [], set()
    for h in changed:
        if h in done:
            continue
        for o in (h, h - 2):
            ma, mb = mov_at(da, o, False), mov_at(db, o, False)
            if ma and mb:
                break
        else:
            return None, f".text {ta + h:#x}: a change that is not in a MOVW"
        if ma[0] != mb[0]:
            return None, f".text {ta + o:#x}: the MOVW's Rd changed (r{ma[0]} -> r{mb[0]})"
        pa, pb = movt_after(da, o, ma[0]), movt_after(db, o, mb[0])
        if not pa or not pb or pa[0] != pb[0] or da[pa[0]:pa[0] + 4] != db[pa[0]:pa[0] + 4]:
            return None, f".text {ta + o:#x}: the MOVW has no byte-equal MOVT of r{ma[0]} beside it"
        old, new = (pa[1] << 16) | ma[1], (pb[1] << 16) | mb[1]
        m, k = mp(old)
        if not base + s <= old < base + e or m is None:
            return None, f".text {ta + o:#x}: the MOVW's old address {old:#x} is not in a piece of the span"
        if new != m:
            return None, f".text {ta + o:#x}: the MOVW's new address {new:#x} is not map({old:#x}) = {m:#x}"
        movs.append((ta + o, ma[0], old, new, k))
        done.update((o, o + 2))
    # (4) completeness: no reference left stale.
    for o in range(0, len(da) - 3, 2):
        m = mov_at(da, o, False)
        if not m or o in done:
            continue
        pa = movt_after(da, o, m[0])
        if pa and in_moved((pa[1] << 16) | m[1]):
            return None, f".text {ta + o:#x}: a stale MOVW/MOVT pair to {(pa[1] << 16) | m[1]:#x}, in a moved piece"
    for n, (typ, addr, _, data) in a.items():
        if typ == SHT_NOBITS:
            continue
        for o in range((-addr) % 4, len(data) - 3, 4):
            w, = struct.unpack_from("<I", data, o)
            if in_moved(w):
                return None, f"{n} {addr + o:#x}: a stale word {w:#x}, in a moved piece"
    lines = [f"  .rodata: commit-id reorder: span {base + s:#x}+{e - s}, {len(pieces)} piece(s), padding {len(fa)} byte(s)"]
    for k, (po, pn, pl) in enumerate(pieces):
        lines.append(f"  .rodata:   piece {k}: {base + c0 + po:#x}+{pl} -> {base + c0 + pn:#x} ({pn - po:+d})")
    lines.append(f"  .text: commit-id reorder: {len(movs)} MOVW(s), each with map(old); no stale reference")
    for addr, rd, old, new, k in movs:
        lines.append(f"  .text:   movw {addr:#x} r{rd}: {old:#x} -> {new:#x} (piece {k})")
    return lines, None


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
    if not ok and all(a[n][:3] == b[n][:3] for n in a):
        rl, why = reorder(a, b, ra, rb)
        if rl is None:
            lines.append(f"  no commit-id reorder: {why}")
        else:
            lines = [lines[0]] + [l for l in lines[1:] if l.startswith("  " + HEADER) or ": equal (" in l] + rl
            hdr = [l for l in lines if l.startswith("  " + HEADER)]
            ok = all("other" not in l for l in hdr)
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
