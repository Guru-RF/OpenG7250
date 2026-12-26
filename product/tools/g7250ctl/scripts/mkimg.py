#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Make a SYNTHETIC application image for the update and trial-boot path, as two package files.

Synthetic only: never a real firmware image. The image holds a vector table, the image header
and one Thumb instruction, "b .", so it passes the image check (A1.8, 0067) but never confirms
itself. After UPDATE_ACTIVATE the trial hangs, the watchdog resets it and the boot stage returns
to the previous slot (T-A1-68); a ROLLBACK to it does the same (T-A1-84, T-A1-89).

Layout source: product/firmware/docs/memory-layout.md, "Images", and the documented header in
product/firmware/crates/layout/src/header.rs (g7250-layout), both at b1b1abe. The package
wrapper is Table M-4 (Annex M "Package file").

Usage: mkimg.py [--out DIR] [--version MAJOR.MINOR.BUILD]
Writes DIR/syn-img-a.g7pk (linked for slot A) and DIR/syn-img-b.g7pk (slot B); give both to
`g7250ctl install`, which sends the one for the slot that is not running.
"""
import argparse
import hashlib
import os
import struct
import zlib

SLOT = {1: 0x0804_0000, 2: 0x0808_0000}  # slot A, slot B (memory-layout.md, "Main flash")
SP = 0x2401_FF00                          # initial stack pointer, inside AXI SRAM 0x24000000-0x24020000
HDR_OFF, CODE_OFF, LENGTH = 0x400, 0x440, 0x460


def image(load, version):
    major, minor, build = version
    img = bytearray(b"\xff" * LENGTH)
    img[0:8] = struct.pack("<II", SP, (load + CODE_OFF) | 1)  # initial SP, reset vector (Thumb)
    fw = (major << 24) | (minor << 16) | build
    rev = b"synthetic".ljust(16, b"\0")
    # magic, header version, header length, image length, crc (0 for now), fw_version, hw_id,
    # load address, kind 2 (application), beta, 2 reserved, revision, 16 pad; little-endian
    hdr = struct.pack("<4sHHIIIIIBBxx16s16x", b"G7FW", 1, 64, LENGTH, 0, fw,
                      struct.unpack("<I", b"G725")[0], load, 2, 1, rev)
    assert len(hdr) == 64
    img[HDR_OFF:HDR_OFF + 64] = hdr
    img[CODE_OFF:CODE_OFF + 2] = b"\xfe\xe7"  # b .
    crc = zlib.crc32(bytes(img)) & 0xFFFF_FFFF  # CRC-32 IEEE with the crc field as zero
    img[HDR_OFF + 12:HDR_OFF + 16] = struct.pack("<I", crc)
    return bytes(img)


def package(slot, img, version):
    major, minor, build = version
    f = b"G7PK" + bytes([1, 1, 0x00, 0xC8, 0, 0]) + bytes([major, minor]) + build.to_bytes(2, "big")
    f += len(img).to_bytes(4, "big") + hashlib.sha256(img).digest() + bytes([0, 0, slot])
    assert len(f) == 53
    return f + img


def main():
    p = argparse.ArgumentParser(description="Make synthetic .g7pk packages (never a real image).")
    p.add_argument("--out", default=".", help="output folder (default: the current one)")
    p.add_argument("--version", default="0.1.512", help="MAJOR.MINOR.BUILD (default 0.1.512)")
    a = p.parse_args()
    major, minor, build = (int(x) for x in a.version.split("."))
    if not (0 <= major < 256 and 0 <= minor < 256 and 0 <= build < 65536):
        p.error("version out of range: MAJOR and MINOR 0-255, BUILD 0-65535")
    version = (major, minor, build)
    for slot, name in ((1, "syn-img-a.g7pk"), (2, "syn-img-b.g7pk")):
        path = os.path.join(a.out, name)
        with open(path, "wb") as f:
            f.write(package(slot, image(SLOT[slot], version), version))
        print(path)


if __name__ == "__main__":
    main()
