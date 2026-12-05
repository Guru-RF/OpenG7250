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
    for s in ["1.2", "2.2", "2.3-2.5", "6.2", "6.1", "3", "4"] {
        assert!(line(s).ends_with("can start"), "{}", line(s));
    }
    assert!(line("5").ends_with("not now"), "{}", line("5"));
    assert!(text.contains("no ctl command yet for protocol 5"), "{text}");
    assert!(text.contains("GET_SENSORS_RAW (0098): a firmware without it answers 16"), "{text}");
}

#[test]
fn preflight_names_the_closed_bus_gate() {
    // A P-RX-2 stored (written with calibration add), the FPGA bus gate closed (fw/v2).
    let f = bench_fake(Bench { gate_open: false, ..Bench::test_build() });
    let dir = std::env::temp_dir().join(format!("g7250ctl-preflight-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("secret.txt"), common::bench::SECRET.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap();
    let addr = format!("127.0.0.1:{}", 7251 + f.radio.offset);
    let add = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .current_dir(&dir)
        .args(["calibration", "add", &addr, "--secret-file", "secret.txt", "--entry", "P-RX-2=0001030000000000000703", "--source", "the-bench", "--backup", "b.txt"])
        .output()
        .unwrap();
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &f.radio.offset.to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{text}");
    let line = |s: &str| text.lines().find(|x| x.starts_with(&format!("  {s} "))).unwrap().to_string();
    assert!(line("1.2").ends_with("not now") && text.contains("although the stored set holds a P-RX-2: the FPGA bus gate is closed"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn p2_regs_shows_what_the_radio_does_not_have_as_absent() {
    // The bench's record ends at 0x00CE (cap_length 0xCF), and 0x0301 is a register fw/v2 does
    // not have (UNKNOWN_ADDRESS).
    let f = bench_fake(Bench::test_build());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["p2", "regs", "127.0.0.1", "--port-offset", &f.radio.offset.to_string(), "0x00D0", "0x0301", "0x0300", "0x00BE"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x00d0") && l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x0301") && l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x0300") && !l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x00be") && l.contains("0x00000003")), "tlm_count: {text}");
}
