// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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

/// 60 s of step 1 at 10 polls a second: forward power read every 500 ms, PA temperature every
/// second.
fn step1(path: &Path) {
    let mut t = sensorlog::header() + "\n";
    for n in 0..600u32 {
        let up = 10_000 + n * 100;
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
    std::fs::write(dir.join("sensors.csv"), "kind,index,step,measured_us,detection_readings,reaction_us,processing_us,note\n0,0,3.2,800,3,1000000,1000,forward\n2,0,3.3,4000000,3,6000000,100000,\"temperature, heat spreader\"\n").unwrap();
    let (code, text) = sen2(offset, &dir);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("board value (0094 (b)): nothing is written to the radio") && text.contains("02000000"), "{text}");
    let j = data_file(&dir, "P-SEN-2");
    let v = g7250ctl::json::parse(&j).unwrap();
    assert_eq!(v.get("kind").and_then(|x| x.str()), Some("board"));
    assert_eq!(v.get("source").and_then(|x| x.str()), Some("get_sensors_raw"));
    assert_eq!(v.get("verdict").and_then(|x| x.str()), Some("pass"));
    assert!(v.get("encoded").is_none(), "a board value has no SET_CALIBRATION entry");
    assert!(j.contains("\"read_period_us\":500000,\"response_us\":500800,\"detection_ms\":1500"), "{j}");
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
    std::fs::write(dir.join("sensors.csv"), "kind,index,step,measured_us,detection_readings,reaction_us,processing_us,note\n0,0,3.2,800,3,1000000,1000,\n").unwrap();
    let (code, text) = sen2(offset, &dir);
    assert_eq!(code, Some(1), "{text}");
    let j = data_file(&dir, "P-SEN-2");
    assert!(j.contains("\"verdict\": \"fail\"") && j.contains("{\"id\":\"3-sensors\",\"pass\":false,\"detail\":\"kind 2 index 0\"}"), "{j}");
    std::fs::remove_dir_all(&dir).unwrap();
}
