// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure rfpath` (protocol 0.7, 0123) through the binary: the operator's rows and the fake's
//! one tx_band (7.0-7.2 MHz) give the P-RF-path data file, which `measure check` passes;
//! `--dry-run` writes nothing.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-rfpath-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("meta.txt"), "operator = ON8ST\nequipment = oscilloscope, Rigol DS1104Z, 12, 2026-05-01\nequipment = signal generator, G, 3, 2026-05-01\n").unwrap();
    d
}

const HEADER: &str = "check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us\n";

fn rfpath(offset: u16, dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "rfpath", "127.0.0.1", "--port-offset", &offset.to_string()])
        .args(["--step", "record", "--meta", "meta.txt", "--rows", "rows.csv", "--check1-method", "receive_path", "--out-dir", "3b"])
        .args(extra)
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|r| r.map(|e| e.unwrap().path()).collect()).unwrap_or_default()
}

#[test]
fn the_record_of_step_3b_and_its_dry_run() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("pass");
    // Bit 0 has no click; bit 1's edge (8.1 MHz) confirms it; rx/tx settles in 6100 us.
    std::fs::write(dir.join("rows.csv"), format!("{HEADER}0.7-1,0,0,,8100000,,,\n0.7-1,0,1,K2 (40 m LPF),8100000,,,\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5900\n")).unwrap();
    // The dry run: the checks and the value, no file.
    let (code, text) = rfpath(offset, &dir, &["--dry-run"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("dry run: ") && text.contains("not written (verdict pass)"), "{text}");
    assert!(text.contains("P-RF-2 00001a3600, P-RF-3 010000000000016788"), "{text}");
    assert!(files(&dir.join("3b")).is_empty(), "a dry run writes nothing");
    // The run: the file, and measure check passes it.
    let (code, text) = rfpath(offset, &dir, &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("nothing is written to the radio"), "{text}");
    let f = files(&dir.join("3b"));
    assert_eq!(f.len(), 1);
    let name = f[0].file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("0200000000aa-P-RF-path-") && name.ends_with("Z.json"), "{name}");
    let j = std::fs::read_to_string(&f[0]).unwrap();
    let v = g7250ctl::json::parse(&j).unwrap();
    assert_eq!((v.get("kind").and_then(|x| x.str()), v.get("verdict").and_then(|x| x.str())), (Some("board"), Some("pass")));
    assert_eq!(v.get("check1_method").and_then(|x| x.str()), Some("receive_path"));
    assert!(v.get("source").is_none(), "{j}");
    assert!(j.contains("\"value\": {\"chain_a_bit\":[1],\"t_settle_us\":6710,\"recommand_before_settled\":0,\"mode\":1,\"p_rf_off_mw\":0,\"t_rf_off_us\":92040}"), "{j}");
    assert!(j.contains("{\"check\":\"0.7-1\",\"band_index\":0,\"band_start_hz\":7000000,\"band_stop_hz\":7200000,\"bit\":1,\"relay_clicked\":\"K2 (40 m LPF)\",\"edge_hz\":8100000,\"used\":true}"), "{j}");
    // No relay: "" (spec c54361ab).
    assert!(j.contains("\"relay_clicked\":\"\",\"edge_hz\":8100000,\"used\":false"), "{j}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f[0]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_guard_time_not_above_0_is_a_fail_with_no_bytes() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("fail");
    std::fs::write(dir.join("rows.csv"), format!("{HEADER}0.7-1,0,1,K2,8100000,,,\n0.7-2,,,,,rx,tx,89773\n")).unwrap();
    let (code, text) = rfpath(offset, &dir, &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("not above 0: stop and report") && !text.contains("P-RF-2 0"), "{text}");
    let j = std::fs::read_to_string(&files(&dir.join("3b"))[0]).unwrap();
    assert!(j.contains("\"verdict\": \"fail\"") && !j.contains("\"encoded\""), "{j}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_row_that_does_not_parse_is_a_usage_error() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("bad");
    std::fs::write(dir.join("rows.csv"), format!("{HEADER}0.7-1,1,1,K2,8100000,,,\n")).unwrap();
    let (code, text) = rfpath(offset, &dir, &["--dry-run"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("band_index \"1\": an integer 0-0"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn steps_5_and_6_go_into_the_file_as_facts() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("facts");
    let h = "check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us,latch,antenna_port,send_line,send_mv_rx,send_mv_tx,pull_up,note\n";
    std::fs::write(
        dir.join("rows.csv"),
        format!("{h}0.7-1,0,1,K2,8100000,,,,,,,,,,\n0.7-2,,,,,rx,tx,6100,,,,,,,\n0.7-2,,,,,tx,rx,5900,,,,,,,\n0.7-4,,,,,,,,all,,,,,,\n0.7-4,,4,K20,,,,,PD13,ANT2,,,,,\n0.7-4,,0,,,,,,PG2,,,,,,\n0.7-5,,,,,,,,,,PF6,0,4980,false,\n0.7-5,,,,,,,,,,,,,true,10k to 5 V\n"),
    )
    .unwrap();
    let (code, text) = rfpath(offset, &dir, &[]);
    assert_eq!(code, Some(0), "{text}");
    // The same value and bytes as without them: facts for the HIS, judged by no check (0127).
    assert!(text.contains("P-RF-2 00001a3600, P-RF-3 010000000000016788"), "{text}");
    let f = files(&dir.join("3b"));
    let j = std::fs::read_to_string(&f[0]).unwrap();
    assert!(j.contains("{\"check\":\"0.7-4\",\"latch\":\"PD13\",\"bit\":4,\"relay_clicked\":\"K20\",\"antenna_port\":\"ANT2\",\"used\":false}"), "{j}");
    assert!(j.contains("{\"check\":\"0.7-4\",\"latch\":\"PG2\",\"bit\":0,\"relay_clicked\":\"\",\"used\":false}"), "{j}");
    assert!(j.contains("{\"check\":\"0.7-4\",\"latch\":\"all\",\"bit\":null,\"relay_clicked\":\"\",\"used\":false}"), "the reference row (311fc288): {j}");
    assert!(j.contains("{\"check\":\"0.7-5\",\"send_line\":null,\"send_mv_rx\":null,\"send_mv_tx\":null,\"pull_up\":true,\"note\":\"10k to 5 V\",\"used\":false}"), "{j}");
    assert!(j.contains("{\"check\":\"0.7-5\",\"send_line\":\"PF6\",\"send_mv_rx\":0,\"send_mv_tx\":4980,\"pull_up\":false,\"note\":null,\"used\":false}"), "{j}");
    assert!(!j.contains("\"id\": \"0.7-4\"") && !j.contains("\"id\": \"0.7-5\""), "no check of their own");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f[0]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `measure rf3-file` (protocol 4 step 5, 0116; spec a4bceb42): P-RF-3 in mode 0 from the decays,
/// P_rf_off from a P-SEN-3 threshold or given, t_settle from the 0.7 file or given.
#[test]
fn the_p_rf_3_file_of_the_decay() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("rf3");
    // A 0.7 file first (t_settle 6710 us).
    std::fs::write(dir.join("rows.csv"), format!("{HEADER}0.7-1,0,1,K2,8100000,,,\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5900\n")).unwrap();
    assert_eq!(rfpath(offset, &dir, &[]).0, Some(0));
    let rf = files(&dir.join("3b")).remove(0);
    std::fs::write(dir.join("decays.csv"), "band_index,freq_hz,power_mw,t_unkey_us,t_below_p_rf_off_us,note\n0,7100000,100000,1000,4200,\n0,7150000,100000,1000,5000,second unkey\n").unwrap();
    let run = |extra: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
            .args(["measure", "rf3-file", "127.0.0.1", "--port-offset", &offset.to_string(), "--meta", "meta.txt", "--decays", "decays.csv"])
            .args(extra)
            .current_dir(&dir)
            .output()
            .unwrap();
        (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    };
    let (code, text) = run(&["--rf-path", rf.to_str().unwrap(), "--p-rf-off-mw", "40", "--out-dir", "4.5"]);
    assert_eq!(code, Some(0), "{text}");
    // Longest decay 4000 us + 10 % = 4400; 4400 + 6710 = 11110, at most 98750.
    assert!(text.contains("4-d          pass longest decay 4000 us, t_rf_off 4400 us; t_rf_off + t_settle 6710 us = 11110 us"), "{text}");
    assert!(text.contains("Its Table P-4 bytes, for the spec change: 000000002800001130"), "{text}");
    let f = files(&dir.join("4.5")).remove(0);
    let name = f.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("0200000000aa-P-RF-3-"), "{name}");
    let j = std::fs::read_to_string(&f).unwrap();
    assert!(j.contains("\"value\": {\"mode\":0,\"p_rf_off_mw\":40,\"t_rf_off_us\":4400}") && j.contains("\"kind\": \"board\""), "{j}");
    assert!(!j.contains("\"source\"") && !j.contains("\"encoded\""), "no raw words, a board value: {j}");
    assert!(j.contains("{\"band_index\":0,\"freq_hz\":7100000,\"power_mw\":100000,\"t_unkey_us\":1000,\"t_below_p_rf_off_us\":4200,\"note\":null,\"used\":true}"), "{j}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    // t_settle from the set, so large that 4-d fails: the file is kept with verdict fail, no bytes.
    let (code, text) = run(&["--t-settle-us", "95000", "--p-rf-off-mw", "40", "--out-dir", "4.5b"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("4-d          FAIL") && !text.contains("bytes, for the spec change"), "{text}");
    // P_rf_off needs a P-SEN-3 file that passed, or the value.
    let (code, text) = run(&["--rf-path", rf.to_str().unwrap(), "--psen3", rf.to_str().unwrap(), "--out-dir", "4.5c"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("not a P-SEN-3 data file that passed"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}
