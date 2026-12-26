#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""The DDC0 ring and the DUC FIFO are in DTCM: in each application ELF the symbols of rx::RING
and p2::DUC lie inside DTCM (0x20000000, 128 KiB; memory-slot-*.x), each holds at least its
bytes (the ring: the size given; the FIFO: 20 packets of 1440 I&Q bytes, B10.7's unkeyed depth),
and nothing of them is in the AXI RAM that holds the stack (openg7250 on the AXI RAM, 1594966a).
The ring is kept in every build (#[used], KEEP), so this holds also before a bus permit exists.

usage: check-dtcm.py <min ring bytes> <app.elf>..."""
import struct
import sys

DTCM = (0x2000_0000, 0x2002_0000)
# The DUC FIFO's data: 20 packets of 1440 I&Q bytes (g7250_radio::duc_fifo, B10.7).
DUC_MIN = 20 * 1440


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
    checks = [("rx::RING", ("2rx4RING", "g7250_app::rx::RING"), need), ("p2::DUC", ("2p23DUC", "g7250_app::p2::DUC"), DUC_MIN)]
    for p in argv[1:]:
        syms = list(symbols(p))
        for label, names, least in checks:
            found = [(n, v, s) for n, v, s in syms if n.endswith(names[0]) or n == names[1]]
            if len(found) != 1:
                print(f"{p}: FAIL {label} found {len(found)} times")
                bad = True
                continue
            _, v, s = found[0]
            if not (DTCM[0] <= v and v + s <= DTCM[1]):
                print(f"{p}: FAIL {label} at 0x{v:08x}+{s} is not in DTCM")
                bad = True
            elif s < least:
                print(f"{p}: FAIL {label} is {s} bytes, less than {least}")
                bad = True
            else:
                print(f"{p}: {label} in DTCM at 0x{v:08x}, {s} bytes")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
