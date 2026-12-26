#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
"""Test of p2-capture-check.py: on testdata/p2-faulty-capture.log, a capture with one clean
host session and deliberate faults, every fault must get its verdict. No sockets; run by
scripts/check.sh."""
import pathlib, subprocess, sys

here = pathlib.Path(__file__).resolve().parent
out = subprocess.run([sys.executable, "-I", str(here / "p2-capture-check.py"), str(here / "testdata" / "p2-faulty-capture.log")],
                     capture_output=True, text=True, check=True).stdout

expected = [
    # The clean part.
    ("OK", "General 37 bit 3 (phase word) = 1"),
    ("OK", "DDC-specific 18-19 (DDC0 rate, ksps) = 48"),
    ("OK", "DUC-specific 14-15 (DUC0 rate) = 192"),
    ("OK", "High Priority 9-12 (DDC0 phase word) = 7100000 Hz"),
    # The faults.
    ("REFUSED", "General 37 bit 3 (phase word) = 0"),
    ("NOTE", "General 38 bit 0 (hardware timer) = 0"),
    ("IGNORED", "DDC-specific 4 (number of ADCs) = 2"),
    ("IGNORED", "DDC-specific 7-16 (DDC1-79 enables) = non-zero"),
    ("REFUSED", "DDC-specific 18-19 (DDC0 rate, ksps) = 768"),
    ("IGNORED", "High Priority 1428-1435 (Alex 0-1)"),
    ("NOT-OPENED", "DDC audio = 260 bytes"),
    ("NOTE", "High Priority numbering (B11.6a), per session = from 1, 1 not newer"),
    ("NOTE", "High Priority bursts from 127.0.0.1:50001 (B2.3 host note) = 1x three or more within 2 ms"),
    ("OK", "High Priority bursts from 127.0.0.1:50000 (B2.3 host note) = none"),
]
failed = [f"{v} {f}" for v, f in expected if not any(f" {v} " in line and f in line for line in out.splitlines())]
if "# STREAM_STATUS seen: DDC0 running (rate not offered)" not in out:
    failed.append("the STREAM_STATUS summary")
if failed:
    print("p2-capture-check.py: missing verdicts:\n  " + "\n  ".join(failed) + "\n--- output:\n" + out)
    sys.exit(1)
print(f"p2-capture-check.py: {len(expected)} verdicts as expected")
