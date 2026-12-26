#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Flash and RAM of each image against its budget (build.sh's report).

Flash: the bytes loaded into flash (the PT_LOAD segments' file bytes at a flash address),
against the image's region (boot stage: sector 1, 128 KiB; an application: its slot, 256 KiB;
docs/memory-layout.md). RAM: the static bytes (data, bss, uninit and the NOLOAD sections: every
allocated section at a RAM address) per RAM region, against the region's length read from the
image's own linker script (board/boot/memory.x; board/app/memory-slot-a.x or -b.x by the slot the
ELF is linked for), so a change there needs no edit here. The stack is what the AXI RAM has left
above the statics; board/check-stack.py checks it against the deepest call path.

Each line: used, budget, percent, and the room left. The check fails when an image is over a
budget, and warns (no failure) above WARN_PERCENT, so that growth is seen before it stops a
build.

usage: check-size.py boot <boot.elf> app <app.elf>..."""
import os
import re
import struct
import sys

BOARD = os.path.dirname(os.path.abspath(__file__))
SCRIPTS = {"boot": "boot/memory.x", "app-a": "app/memory-slot-a.x", "app-b": "app/memory-slot-b.x"}
REGION = re.compile(r"^\s*([A-Z0-9_]+)\s*:\s*ORIGIN\s*=\s*(0x[0-9A-Fa-f]+)\s*,\s*LENGTH\s*=\s*([0-9KM +*-]+?)\s*$", re.M)

KIB = 1024
FLASH = {"boot": (0x0802_0000, 128 * KIB), "app-a": (0x0804_0000, 256 * KIB), "app-b": (0x0808_0000, 256 * KIB)}
# The stack the AXI statics must leave (check-stack.py asks for the deepest path plus an 8 KiB
# reserve, which the application needs about 19 KiB of).
STACK_KEPT = {"boot": 16 * KIB, "app": 40 * KIB}
# Linker names to report names: RAM is the AXI RAM below the kept top (LOGRING, PERSIST).
NAMES = {"RAM": "axi", "LOGRING": "logring", "PERSIST": "persist", "DTCM": "dtcm", "SRAM4": "sram4"}


def length(expr):
    """A linker LENGTH: decimal numbers with K or M, joined by + - * (as in 128K - 6400)."""
    toks = re.findall(r"\d+[KM]?|[+*-]", expr.replace(" ", ""))
    if "".join(toks) != expr.replace(" ", ""):
        raise SystemExit(f"LENGTH {expr!r}: not understood")
    py = "".join(str(int(t[:-1]) * (KIB if t[-1] == "K" else KIB * KIB)) if t[-1] in "KM" else t for t in toks)
    return eval(py, {"__builtins__": {}})  # digits and + - * only, checked above


def ram_regions(region):
    """(name, start, length) of every RAM region in the image's linker script, FLASH aside."""
    path = os.path.join(BOARD, SCRIPTS[region])
    out = [(NAMES.get(n, n.lower()), int(o, 16), length(l)) for n, o, l in REGION.findall(open(path).read()) if n != "FLASH"]
    if not any(n == "axi" for n, _, _ in out):
        raise SystemExit(f"{path}: no RAM region found")
    return out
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
        for name, rstart, rlen in ram_regions(region):
            used = sum(s[5] for s in secs if s[2] & 2 and rstart <= s[3] < rstart + rlen)
            if used == 0 and name in ("dtcm", "sram4"):
                continue
            budget = rlen - STACK_KEPT[kind] if name == "axi" else rlen
            # The log ring and the persist block are laid out to their regions on purpose.
            bad |= line(path, name, used, budget, fixed=name in ("logring", "persist"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
