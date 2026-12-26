#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Turn step 3b's 0.7 data file (g7250ctl `measure rfpath --step record`, verdict pass) into the
fixture the measurement build's constants are checked against, and print those constants.

usage: rf_path_fixture.py <P-RF-path file.json> [--write]

The fixture, crates/radio/tests/rf_path_0_7.txt, holds the file's name and SHA-256 and the three
values the measurement build takes from it unchanged (0123 (a); docs/radio-day-build.md section 2):
`encoded` P-RF-2 and P-RF-3 (hex) and `value.chain_a_bit` (one per tx_band entry, "-" for none).
Without --write the fixture is printed, not written. Either way the Rust constants for
crates/radio/src/provisional_rf.rs are printed, to be put in by hand in the same commit. The test
crates/radio/tests/rf_path_0_7.rs then fails unless they equal the fixture, and build.sh
--measurement-image names the file and its SHA-256 in out-measurement/BUILD.txt.
"""
import hashlib, json, os, sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIXTURE = os.path.join(HERE, "crates", "radio", "tests", "rf_path_0_7.txt")


def main(argv):
    args = [a for a in argv if a != "--write"]
    if len(args) != 1:
        raise SystemExit(__doc__)
    path = args[0]
    raw = open(path, "rb").read()
    d = json.loads(raw)
    if d.get("parameter") != "P-RF-path" or d.get("verdict") != "pass":
        raise SystemExit(f"{path}: not a passing P-RF-path file (parameter {d.get('parameter')!r}, verdict {d.get('verdict')!r})")
    enc = d.get("encoded") or {}
    rf2, rf3 = enc.get("P-RF-2", ""), enc.get("P-RF-3", "")
    if len(rf2) != 10 or len(rf3) != 18:
        raise SystemExit(f"{path}: encoded P-RF-2 must be 5 bytes and P-RF-3 9 bytes (got {rf2!r}, {rf3!r})")
    bytes.fromhex(rf2), bytes.fromhex(rf3)
    bits = d["value"]["chain_a_bit"]
    if any(b is not None and not (0 <= b <= 6) for b in bits):
        raise SystemExit(f"{path}: a chain A bit outside 0-6: {bits}")
    text = "\n".join([
        f"file: {os.path.basename(path)}",
        f"sha256: {hashlib.sha256(raw).hexdigest()}",
        f"P-RF-2: {rf2.lower()}",
        f"P-RF-3: {rf3.lower()}",
        "chain_a_bit: " + " ".join("-" if b is None else str(b) for b in bits),
    ]) + "\n"
    if "--write" in argv:
        open(FIXTURE, "w").write(text)
        print(f"written: {FIXTURE}")
    else:
        print(text, end="")
    arr = lambda h: "[" + ", ".join(f"0x{b:02x}" for b in bytes.fromhex(h)) + "]"
    print("\n// crates/radio/src/provisional_rf.rs")
    print(f"pub const P_RF_2: Option<[u8; 5]> = Some({arr(rf2)});")
    print(f"pub const P_RF_3: Option<[u8; 9]> = Some({arr(rf3)});")
    print("pub const CHAIN_A_BIT: [Option<u8>; TX_BANDS.len()] = [" + ", ".join("None" if b is None else f"Some({b})" for b in bits) + "];")


if __name__ == "__main__":
    main(sys.argv[1:])
