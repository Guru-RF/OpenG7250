// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure pwr1-file` through the binary: two 6.2 sweep files give the P-PWR-1 data file of
//! measurement-protocols.md 0.5 and 6.2.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;
use g7250ctl::measure::pwr::csv_header;

/// A 6.2 sweep on band 0, drives 0, 16 ... 64, power = drive² mW (× `scale`).
fn sweep(path: &Path, t0: u64, scale: f64) {
    let header = csv_header();
    let cols: Vec<&str> = header.split(',').collect();
    let mut t = header.clone() + "\n";
    for (i, d) in (0..=64).step_by(16).enumerate() {
        let row: Vec<String> = cols
            .iter()
            .map(|c| match *c {
                "unix_time" => (t0 + i as u64).to_string(),
                "section" => "6.2".into(),
                "band_index" => "0".into(),
                "freq_Hz" => "7100000".into(),
                "drive" => d.to_string(),
                "load_ohm" => "50".into(),
                "keyed_ms" => "300".into(),
                "meter_fwd_mW" => format!("{}", scale * (d * d) as f64),
                "tx_state" => "0x00010000".into(),
                "limit_status" => "0x00000000".into(),
                _ => String::new(),
            })
            .collect();
        t += &(row.join(",") + "\n");
    }
    std::fs::write(path, t).unwrap();
}

fn run(offset: u16, dir: &Path) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "pwr1-file", "127.0.0.1", "--port-offset", &offset.to_string()])
        .arg("--meta")
        .arg(dir.join("meta.txt"))
        .arg("--sweep")
        .arg(dir.join("a.csv"))
        .arg("--sweep")
        .arg(dir.join("b.csv"))
        .arg("--out-dir")
        .arg(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn scratch(name: &str, second: f64) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-pwr1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("meta.txt"), "operator = ON8ST\nequipment = wattmeter, Bird 43, 77, 2026-05-01\n").unwrap();
    sweep(&d.join("a.csv"), 1_797_328_800, 1.0);
    sweep(&d.join("b.csv"), 1_797_329_000, second);
    d
}

const NAME: &str = "0200000000aa-P-PWR-1-20261215T100000Z.json";

#[test]
fn two_runs_give_the_data_file_with_the_mean_per_drive() {
    let d = scratch("pass", 1.02);
    let (code, text) = run(fake(Some("7250-0042")), &d);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(&format!("{NAME} written: verdict pass")), "{text}");
    // n 1, k 5; drive 0 at 0 mW, drive 16 at the mean of 256 and 261.12 = 259 (0x103).
    assert!(text.contains("--entry P-PWR-1=01050000000000100000010320"), "{text}");
    let j = std::fs::read_to_string(d.join(NAME)).unwrap();
    assert!(j.contains("\"value\": {\"sets\":[{\"points\":[{\"drive\":0,\"power_mw\":0},{\"drive\":16,\"power_mw\":259},"), "{j}");
    assert!(j.contains("\"protocol\": \"measurement-protocols.md 6.2, spec/draft 6c0e125\""));
    assert_eq!(j.matches("\"used\":true").count(), 10);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_repeat_off_by_more_than_5_percent_fails() {
    let d = scratch("fail", 1.12);
    let (code, text) = run(fake(Some("7250-0042")), &d);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("6.2-b        FAIL"), "{text}");
    assert!(!std::fs::read_to_string(d.join(NAME)).unwrap().contains("encoded"));
    std::fs::remove_dir_all(&d).unwrap();
}
