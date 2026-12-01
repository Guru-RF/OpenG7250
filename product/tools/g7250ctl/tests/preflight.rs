// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `preflight HOST` through the binary against the bench fake (a calibrated record, DDC0 at 48
//! and 96 ksps, one 100 W band, no session, no fault).

mod common;

use common::bench::{bench_fake, Bench};

#[test]
fn preflight_shows_the_radio_and_what_can_start() {
    let f = bench_fake(Bench::test_build());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &f.radio.offset.to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for want in [
        "P2 discovery   127.0.0.1",
        "session        none",
        "safety         SAFETY_STATE 0, FAULT_CODE 0",
        "record tx      implemented yes, calibrated yes",
        "DDC0           not offered",
        "status words   forward filled, reverse filled, supply filled",
        "tx_band[0]     7000000-7200000 Hz, maximum 100 W",
        "calibration    0 entries; freeze rule set: none;",
        "  2.2      P-SEN-1 supply constant (no RF)",
        "  6.2      P-PWR-1 drive to power",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    // What the fake can start, and what nothing can start today.
    let line = |s: &str| text.lines().find(|l| l.starts_with(&format!("  {s} "))).unwrap_or_else(|| panic!("{s}\n{text}")).to_string();
    // DDC0 waits for a P-RX-2 (none stored yet); the candidate of 1.2 is what brings it.
    assert!(line("4a").ends_with("not now"), "{}", line("4a"));
    for s in ["1.2", "2.2", "2.3-2.5", "6.2"] {
        assert!(line(s).ends_with("can start"), "{}", line(s));
    }
    for s in ["6.1", "3", "4", "5"] {
        assert!(line(s).ends_with("not now"), "{}", line(s));
    }
    assert!(text.contains("- GET_SENSORS_RAW (0098) is proposed, not in force"), "{text}");
}
