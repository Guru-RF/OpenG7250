// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure sen2-file` (protocol 3, P-SEN-2) through the binary: a step 1 log of `measure
//! sensors-log` and the operator's sensor file give the data file of measurement-protocols.md
//! 0.5 and 3.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;
use g7250ctl::measure::sensorlog;
use g7250ctl::sensors::SensorRaw;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-sen23-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("meta.txt"), "operator = ON8ST\nequipment = oscilloscope, Rigol DS1104Z, 12, 2026-05-01\n").unwrap();
    d
}

/// 60 s of step 1 at 10 polls a second, the radio's uptime moving 101 ms a poll: forward power
/// read every 500 ms, PA temperature every second.
fn step1(path: &Path) {
    let mut t = sensorlog::header() + "\n";
    for n in 0..600u32 {
        let up = 10_000 + n * 101;
        let e = [SensorRaw { kind: 0, index: 0, raw: 100, read_ms: up - up % 500 }, SensorRaw { kind: 2, index: 0, raw: 2000, read_ms: up - up % 1000 }];
        t += &sensorlog::rows(1_797_328_800.0 + n as f64 / 10.0, n as f64 * 100.0, "3.1", up, &e);
    }
    std::fs::write(path, t).unwrap();
}

fn sen2(offset: u16, dir: &Path) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sen2-file", "127.0.0.1", "--port-offset", &offset.to_string()])
        .arg("--meta")
        .arg(dir.join("meta.txt"))
        .arg("--log")
        .arg(dir.join("log.csv"))
        .arg("--sensors")
        .arg(dir.join("sensors.csv"))
        .arg("--out-dir")
        .arg(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn data_file(dir: &Path, parameter: &str) -> String {
    let f = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_string_lossy().contains(parameter)).unwrap();
    std::fs::read_to_string(f).unwrap()
}

#[test]
fn p_sen_2_from_the_step_1_log_and_the_sensor_file() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("sen2");
    step1(&dir.join("log.csv"));
    std::fs::write(dir.join("sensors.csv"), "kind,index,step,measured_us,detection_ms,reaction_us,processing_us,raw_low,raw_high,note\n0,0,3.2,800,1500,1000000,1000,0,4095,forward\n2,0,3.3,4000000,3000,6000000,100000,0,4095,\"temperature, heat spreader\"\n").unwrap();
    let (code, text) = sen2(offset, &dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("board value (0094 (b)): nothing is written to the radio") && text.contains("02000000"), "{text}");
    let j = data_file(&dir, "P-SEN-2");
    let v = g7250ctl::json::parse(&j).unwrap();
    assert_eq!(v.get("kind").and_then(|x| x.str()), Some("board"));
    assert_eq!(v.get("source").and_then(|x| x.str()), Some("get_sensors_raw"));
    assert_eq!(v.get("verdict").and_then(|x| x.str()), Some("pass"));
    assert!(v.get("encoded").is_none(), "a board value has no SET_CALIBRATION entry");
    assert!(j.contains("\"read_period_us\":499000,\"response_us\":499800,\"detection_ms\":1500,\"raw_low\":0,\"raw_high\":4095"), "{j}");
    assert!(j.contains("\"note\":\"temperature, heat spreader\""), "{j}");
    // The checks of the file pass measure check's form.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|x| x == "json")).unwrap()).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_sensor_without_its_row_fails_and_the_file_says_why() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("sen2-missing");
    step1(&dir.join("log.csv"));
    std::fs::write(dir.join("sensors.csv"), "kind,index,step,measured_us,detection_ms,reaction_us,processing_us,raw_low,raw_high,note\n0,0,3.2,800,1500,1000000,1000,0,4095,\n").unwrap();
    let (code, text) = sen2(offset, &dir);
    assert_eq!(code, Some(1), "{text}");
    let j = data_file(&dir, "P-SEN-2");
    assert!(j.contains("\"verdict\": \"fail\"") && j.contains("{\"id\":\"3-sensors\",\"pass\":false,\"detail\":\"kind 2 index 0\"}"), "{j}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Protocol 4's inputs for the fake's one tx_band: 20 keyed forward words, 50 unkeyed noise
/// words and 600 s of 4-c in the log; the leakage, the unkeys, and passing P-SEN-1 and P-SEN-2
/// data files.
fn protocol4(dir: &Path) {
    let mut t = sensorlog::header() + "\n";
    let w = |raw: u16| [SensorRaw { kind: 0, index: 0, raw, read_ms: 0 }];
    let mut ms = 0.0;
    let mut row = |t: &mut String, label: &str, raw: u16| {
        *t += &sensorlog::rows(1_797_328_800.0 + ms / 1000.0, ms, label, 0, &w(raw));
        ms += 100.0;
    };
    (0..20).for_each(|_| row(&mut t, "4.1-0", 400));
    (0..50).for_each(|n| row(&mut t, "4.2", if n % 2 == 0 { 10 } else { 12 }));
    (0..6000).for_each(|_| row(&mut t, "4.3", 11));
    std::fs::write(dir.join("log.csv"), t).unwrap();
    std::fs::write(dir.join("leakage.csv"), "band_index,freq_Hz,leakage_dBm,note\n0,7100000,-10,\"40 m, centre\"\n").unwrap();
    std::fs::write(dir.join("unkeys.csv"), "t_send_release_us,t_below_threshold_us,note\n0,3200,\n0,3500,\n").unwrap();
    // k = c1 / √c2 = 1 (c1 = c2 = 1·10⁶): W = (x / 4095)² × 1000 mW.
    std::fs::write(dir.join("p1.json"), r#"{"parameter":"P-SEN-1","verdict":"pass","value":{"n_divisor":4095,"sets":[{"fwd_c1":1000000,"fwd_c2":1000000}]}}"#).unwrap();
    std::fs::write(dir.join("p2.json"), r#"{"parameter":"P-SEN-2","verdict":"pass","value":{"sensors":[{"kind":0,"index":0,"read_period_us":500}]}}"#).unwrap();
}

fn sen3(offset: u16, dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sen3-file", "127.0.0.1", "--port-offset", &offset.to_string()])
        .args(["--meta", "meta.txt", "--log", "log.csv", "--leakage", "leakage.csv", "--unkeys", "unkeys.csv", "--psen1", "p1.json", "--psen2", "p2.json", "--out-dir", "."])
        .args(extra)
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn p_sen_3_as_a_unit_value_and_as_a_board_value() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("sen3-unit");
    protocol4(&dir);
    let (code, text) = sen3(offset, &dir, &["--kind", "unit", "--p-rf-off-mw", "100"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("calibration add ADDR") && text.contains("--entry P-SEN-3=00000001000013880000177"), "{text}");
    let j = data_file(&dir, "P-SEN-3");
    let v = g7250ctl::json::parse(&j).unwrap();
    assert_eq!((v.get("kind").and_then(|x| x.str()), v.get("verdict").and_then(|x| x.str())), (Some("unit"), Some("pass")));
    assert_eq!(v.get("encoded").and_then(|x| x.str()), Some("000000010000138800001770"));
    assert!(j.contains("\"value\": {\"threshold_mw\":1,\"t_blank_us\":5000,\"cw_gap_us\":6000}"), "{j}");
    assert!(j.contains("\"raw_fwd_mean\":400.0") || j.contains("\"raw_fwd_mean\":400"), "the per-band readings of 4: {j}");
    let path = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.to_string_lossy().contains("P-SEN-3")).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
    // As a board value: no encoded, the Table P-1 bytes printed.
    let dir = scratch("sen3-board");
    protocol4(&dir);
    let (code, text) = sen3(offset, &dir, &["--kind", "board", "--p-rf-off-mw", "100"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("nothing is written to the radio") && text.contains("000000010000138800001770"), "{text}");
    assert!(g7250ctl::json::parse(&data_file(&dir, "P-SEN-3")).unwrap().get("encoded").is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_p_rf_off_check_4_a_stays_open() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("sen3-open");
    protocol4(&dir);
    let (code, text) = sen3(offset, &dir, &["--kind", "unit"]);
    assert_eq!(code, Some(1), "{text}");
    let j = data_file(&dir, "P-SEN-3");
    assert!(j.contains("\"verdict\": \"fail\"") && j.contains("open: P-RF-3 (P_rf_off) is not set") && !j.contains("\"encoded\""), "{j}");
    std::fs::remove_dir_all(&dir).unwrap();
}
