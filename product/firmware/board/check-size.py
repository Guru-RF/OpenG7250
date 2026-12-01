#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 ON8ST
"""Flash and RAM of each image against its budget (build.sh's report).

Flash: the bytes loaded into flash (the PT_LOAD segments' file bytes at a flash address),
against the image's region (boot stage: sector 1, 128 KiB; an application: its slot, 256 KiB;
docs/memory-layout.md). RAM: the static bytes (data, bss, uninit and the NOLOAD sections: every
allocated section at a RAM address) per RAM region, against the region's length from the linker
scripts (board/boot/memory.x, board/app/memory-slot-*.x). The stack is what the AXI RAM has left
above the statics; board/check-stack.py checks it against the deepest call path.

Each line: used, budget, percent, and the room left. The check fails when an image is over a
budget, and warns (no failure) above WARN_PERCENT, so that growth is seen before it stops a
build.

usage: check-size.py boot <boot.elf> app <app.elf>..."""
import struct
import sys

KIB = 1024
FLASH = {"boot": (0x0802_0000, 128 * KIB), "app-a": (0x0804_0000, 256 * KIB), "app-b": (0x0808_0000, 256 * KIB)}
# (name, start, length): as the linker scripts give them. AXI RAM below the kept top (LOGRING and
# PERSIST, 6400 bytes); those two, DTCM and SRAM4 are reported as regions of their own.
RAM = [
    ("axi", 0x2400_0000, 128 * KIB - 6400),
    ("logring", 0x2401_E700, 6272),
    ("persist", 0x2401_FF80, 128),
    ("dtcm", 0x2000_0000, 128 * KIB),
    ("sram4", 0x3800_0000, 16 * KIB),
]
# The share of the AXI RAM the statics may take: the rest is the stack (check-stack.py asks for
# the deepest path plus an 8 KiB reserve, which the application needs about 19 KiB of).
AXI_STATIC_BUDGET = {"boot": 128 * KIB - 6400 - 16 * KIB, "app": 128 * KIB - 6400 - 40 * KIB}
WARN_PERCENT = 90


def elf(path):
    d = open(path, "rb").read()
    if d[:4] != b"\x7fELF" or d[4] != 1 or d[5] != 1:
        raise SystemExit(f"{path}: not a 32-bit little-endian ELF")
    phoff, shoff = struct.unpack_from("<II", d, 28)
    phentsize, phnum, shentsize, shnum = struct.unpack_from("<HHHH", d, 42)
    segs = [struct.unpack_from("<IIIIIIII", d, phoff + i * phentsize) for i in range(phnum)]
    secs = [struct.unpack_from("<IIIIIIIIII", d, shoff + i * shentsize) for i in range(shnum)]
    return segs, secs


def line(path, what, used, budget, fixed=False):
    pct = 100.0 * used / budget if budget else 0.0
    flag = "FAIL over budget" if used > budget else ("ok (fixed size)" if fixed else ("WARN" if pct > WARN_PERCENT else "ok"))
    print(f"{path}: {what:<8} {used:>7} of {budget:>7} bytes ({pct:5.1f} %), {budget - used:>7} left: {flag}")
    return used > budget


def main(argv):
    if len(argv) < 2 or len(argv) % 2:
        raise SystemExit(__doc__)
    bad = False
    for kind, path in zip(argv[0::2], argv[1::2]):
        if kind not in ("boot", "app"):
            raise SystemExit(__doc__)
        segs, secs = elf(path)
        # Flash: PT_LOAD (1) segments whose load address is in the 1 MiB flash.
        loads = [(p[3], p[4]) for p in segs if p[0] == 1 and 0x0800_0000 <= p[3] < 0x0810_0000 and p[4]]
        if not loads:
            raise SystemExit(f"{path}: no segment loaded into flash")
        lo = min(a for a, _ in loads)
        region = "boot" if kind == "boot" else ("app-a" if lo < 0x0808_0000 else "app-b")
        start, length = FLASH[region]
        outside = [(a, n) for a, n in loads if a < start or a + n > start + length]
        if outside:
            print(f"{path}: FAIL bytes loaded outside {region}: {[(hex(a), n) for a, n in outside]}")
            bad = True
        bad |= line(path, "flash", sum(n for _, n in loads), length)
        # RAM: allocated sections (SHF_ALLOC = 2) per region, by address.
        for name, rstart, rlen in RAM:
            used = sum(s[5] for s in secs if s[2] & 2 and rstart <= s[3] < rstart + rlen)
            if used == 0 and name in ("dtcm", "sram4"):
                continue
            budget = AXI_STATIC_BUDGET[kind] if name == "axi" else rlen
            # The log ring and the persist block are laid out to their regions on purpose.
            bad |= line(path, name, used, budget, fixed=name in ("logring", "persist"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
