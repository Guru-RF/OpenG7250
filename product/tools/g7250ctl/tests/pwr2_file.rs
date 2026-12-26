// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure pwr2-file` (P-PWR-2, protocol 5; spec a4bceb42, e80c863a) through the binary on the
//! unit fake: the measured and chosen rows, Table P-3's bytes, and measure check.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;

const H: &str = "field,run,band_index,freq_hz,supply_mv,drive,fwd_mw,pep_mw,swr_meter,swr_radio,harmonic2_dbc,imd_dbc,tc_mc,chosen,value,rating_source,note,sensor_mc";

/// One row: the columns named, the rest empty.
fn row(cols: &[(&str, &str)]) -> String {
    H.split(',').map(|k| cols.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()).unwrap_or_default()).collect::<Vec<_>>().join(",")
}

/// Both runs and the chosen fields; `sensor` gives the temp row its sensor_mc (P-SEN-6 set).
fn rows(sensor: bool) -> String {
    let mut v = vec![H.to_string()];
    for (k, x) in [("s1", "1500"), ("s2", "3000"), ("t1_mc", "70000"), ("t2_mc", "80000"), ("t3_mc", "90000"), ("t4_mc", "100000"), ("temperature_hysteresis_mc", "5000"), ("p_swr_mw", "20000"), ("p_temp_mw", "30000"), ("overvoltage_mv", "15870")] {
        v.push(row(&[("field", k), ("chosen", "true"), ("value", x), ("rating_source", "HIS-12 PA rating")]));
    }
    for run in ["1", "2"] {
        // The fake's record has one band.
        for (b, s, f) in [("0", "1.85", "2000"), ("0", "1.6", "1000")] {
            v.push(row(&[("field", "p_min"), ("run", run), ("band_index", b), ("fwd_mw", f), ("swr_radio", s)]));
        }
        for (mv, fwd, h2, imd) in [("13800", "100000", "-60", "-35"), ("12000", "79000", "-55", "-30"), ("11400", "70000", "-53", "-28")] {
            v.push(row(&[("field", "uv"), ("run", run), ("band_index", "0"), ("supply_mv", mv), ("fwd_mw", fwd), ("harmonic2_dbc", h2)]));
            v.push(row(&[("field", "uv"), ("run", run), ("band_index", "0"), ("supply_mv", mv), ("fwd_mw", "100000"), ("imd_dbc", imd)]));
        }
        v.push(row(&[("field", "p_ssb_mean"), ("run", run), ("fwd_mw", "5000"), ("pep_mw", "25000"), ("note", "speech clip A")]));
        for (d, f, h) in [("4", "100", "-60"), ("8", "400", "-60"), ("12", "900", "-58"), ("16", "1600", "-55"), ("64", "15000", "-44")] {
            v.push(row(&[("field", "max_50mhz"), ("run", run), ("freq_hz", "50100000"), ("drive", d), ("fwd_mw", f), ("harmonic2_dbc", h)]));
        }
        v.push(row(&[("field", "s1_s2"), ("run", run), ("swr_meter", "2.0"), ("swr_radio", "2.1")]));
        v.push(row(&[("field", "temp"), ("run", run), ("tc_mc", "61000"), ("sensor_mc", if sensor { "57000" } else { "" })]));
    }
    v.join("\n") + "\n"
}

fn scratch(name: &str, sensor: bool) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-pwr2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("meta.txt"), "operator = ON8ST\nequipment = wattmeter, Bird 4421, 3, 2026-05-01\nequipment = spectrum analyser, SA, 4, 2026-05-01\n").unwrap();
    std::fs::write(d.join("limits.csv"), rows(sensor)).unwrap();
    d
}

fn run(offset: u16, dir: &Path) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "pwr2-file", "127.0.0.1", "--port-offset", &offset.to_string(), "--meta", "meta.txt", "--rows", "limits.csv", "--out-dir", "5"])
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn the_limits_file_and_its_bytes() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("pass", true);
    let (code, text) = run(offset, &dir);
    assert_eq!(code, Some(0), "{text}");
    for c in ["5-chosen", "5-temp", "5-swr", "5-a", "5-b", "5-c"] {
        assert!(text.lines().any(|l| l.starts_with(c) && l.contains(" pass ")), "{c}: {text}");
    }
    assert!(text.contains("Its Table P-3 bytes, for the spec change: 000005dc00000bb800000fa0"), "{text}");
    let f = std::fs::read_dir(dir.join("5")).unwrap().next().unwrap().unwrap().path();
    assert!(f.file_name().unwrap().to_string_lossy().starts_with("0200000000aa-P-PWR-2-"));
    let j = std::fs::read_to_string(&f).unwrap();
    assert!(j.contains("\"kind\": \"board\"") && !j.contains("\"encoded\"") && !j.contains("\"source\""), "{j}");
    assert!(j.contains("\"field\":\"s1\",") && j.contains("\"chosen\":true,\"value\":1500,\"rating_source\":\"HIS-12 PA rating\""), "{j}");
    assert!(j.contains("\"undervoltage_unkey_mv\":11700,\"undervoltage_reduce_mv\":12300"), "{j}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn before_p_sen_6_the_file_is_kept_open() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("open", false);
    let (code, text) = run(offset, &dir);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("5-temp       FAIL open: no temp row has sensor_mc; T1-T4 wait on P-SEN-6 (O4)"), "{text}");
    assert!(!text.contains("Table P-3 bytes"), "{text}");
    let f = std::fs::read_dir(dir.join("5")).unwrap().next().unwrap().unwrap().path();
    let j = std::fs::read_to_string(&f).unwrap();
    assert!(j.contains("\"t1_mc\":null") && j.contains("\"verdict\": \"fail\""), "{j}");
    // measure check takes the form: only the verdict is fail.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}
