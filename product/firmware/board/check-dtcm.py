#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
"""The DDC0 ring is in DTCM: in each application ELF the symbol of rx::RING lies inside DTCM
(0x20000000, 128 KiB; memory-slot-*.x), holds at least the ring's bytes, and nothing of it
is in the AXI RAM that holds the stack. The ring is kept in every build (#[used], KEEP), so
this holds also before a bus permit exists.

usage: check-dtcm.py <min ring bytes> <app.elf>..."""
import struct
import sys

DTCM = (0x2000_0000, 0x2002_0000)


def symbols(path):
    d = open(path, "rb").read()
    if d[:4] != b"\x7fELF" or d[4] != 1 or d[5] != 1:
        raise SystemExit(f"{path}: not a 32-bit little-endian ELF")
    shoff, = struct.unpack_from("<I", d, 32)
    shentsize, shnum = struct.unpack_from("<HH", d, 46)
    secs = [struct.unpack_from("<IIIIIIIIII", d, shoff + i * shentsize) for i in range(shnum)]
    for s in secs:
        if s[1] != 2:  # SHT_SYMTAB
            continue
        strtab = secs[s[6]]
        for k in range(s[5] // 16):
            name_off, value, size, _info, _other, _shndx = struct.unpack_from("<IIIBBH", d, s[4] + 16 * k)
            end = d.index(b"\0", strtab[4] + name_off)
            yield d[strtab[4] + name_off:end].decode("ascii", "replace"), value, size


def main(argv):
    if len(argv) < 2:
        raise SystemExit(__doc__)
    need = int(argv[0])
    bad = False
    for p in argv[1:]:
        ring = [(n, v, s) for n, v, s in symbols(p) if n.endswith("2rx4RING") or n == "g7250_app::rx::RING"]
        if len(ring) != 1:
            print(f"{p}: FAIL rx::RING found {len(ring)} times")
            bad = True
            continue
        _, v, s = ring[0]
        if not (DTCM[0] <= v and v + s <= DTCM[1]):
            print(f"{p}: FAIL rx::RING at 0x{v:08x}+{s} is not in DTCM")
            bad = True
        elif s < need:
            print(f"{p}: FAIL rx::RING is {s} bytes, less than {need}")
            bad = True
        else:
            print(f"{p}: rx::RING in DTCM at 0x{v:08x}, {s} bytes")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
