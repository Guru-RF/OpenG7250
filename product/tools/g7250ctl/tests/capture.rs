// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl capture` through the binary, on synthetic scope captures: the readings file the
//! testbench's radio harness reads (tb/v1.1 readings.py `capture`), merged into an existing one.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use g7250ctl::json::{self, Value};

/// One trigger's capture at 10 µs a sample, from -0.5 ms to 5 ms: the T/R line PF4 (high in RX)
/// goes low at `key_ms`, the relay bits read `bits` and are latched at 2 ms.
fn scope(path: &Path, key_ms: Option<f64>, bits: u32) {
    let mut t = String::from("Model,SCOPE-1\nTIME,PF4,B0,B1,LATCH\n");
    for i in 0..550 {
        let ts = -0.0005 + i as f64 * 1e-5;
        let ms = ts * 1e3;
        let v = |on: bool| if on { 3.3 } else { 0.0 };
        let _ = writeln!(t, "{ts:.6},{},{},{},{}", v(key_ms.is_none_or(|k| ms < k)), v(bits & 1 != 0), v(bits & 2 != 0), v((2.0..2.1).contains(&ms)));
    }
    std::fs::write(path, t).unwrap();
}

const MAP: &str = "# the bench's map for T-A3-20\n\
    key = PF4!@PF4 threshold=1.65\n\
    tr = PF4!@PF4 threshold=1.65\n\
    relay = bits B0@A0 B1@A1 latch LATCH@PA11 threshold=1.65\n\
    relay.decode 0b01 = 3 source=the bench's observation\n\
    relay.decode 0b10 = 5 source=the bench's observation\n";

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-capture-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir(&d).unwrap();
    std::fs::write(d.join("map.txt"), MAP).unwrap();
    d
}

fn run(d: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).current_dir(d).args(["capture", "--map", "map.txt", "--test", "T-A3-20"]).args(extra).output().unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The events of one trigger as (kind, value, t_ms), as the bench would read them.
fn events(v: &Value, test: &str, n: u32) -> Option<Vec<(String, i64, f64)>> {
    let Value::Arr(evs) = v.get(test)?.get(&format!("scope T{n}"))? else { return None };
    Some(evs.iter().map(|e| (e.get("kind").unwrap().str().unwrap().to_string(), e.get("value").unwrap().int().unwrap(), match e.get("t_ms").unwrap() {
        Value::Num(n) => n.parse().unwrap(),
        _ => panic!(),
    })).collect())
}

#[test]
fn the_triggers_of_a_test_into_the_readings_file() {
    let d = dir("pass");
    scope(&d.join("t0.csv"), None, 0b01);
    scope(&d.join("t1.csv"), Some(1.0), 0b10);
    scope(&d.join("t2.csv"), None, 0b10);
    std::fs::write(d.join("readings.json"), "{\"*\": {\"loads keyed\": true}, \"T-A3-20\": {\"wattmeter\": true}}").unwrap();
    let (code, text) = run(&d, &["--scope", "0=t0.csv", "--scope", "1=t1.csv", "--scope", "2=t2.csv", "--into", "readings.json", "--out", "r.json"]);
    assert_eq!(code, Some(0), "{text}");
    let v = json::parse(&std::fs::read_to_string(d.join("r.json")).unwrap()).unwrap();
    // The operator's other answers are kept.
    assert_eq!(v.get("*").unwrap().get("loads keyed"), Some(&Value::Bool(true)));
    assert_eq!(v.get("T-A3-20").unwrap().get("wattmeter"), Some(&Value::Bool(true)));
    // Trigger 0: the state at t 0 (unkeyed, the 7 MHz state 3), then the latch at 2 ms.
    let t0 = events(&v, "T-A3-20", 0).unwrap();
    assert_eq!(t0.iter().map(|e| (e.0.as_str(), e.1)).collect::<Vec<_>>(), [("key", 0), ("tr", 0), ("relay", 3)], "the state at 0 in map order; the latch of the same 3 is no move: {t0:?}");
    // Trigger 1: changes only; the key at 1 ms, the relay to 5 at 2 ms.
    let t1 = events(&v, "T-A3-20", 1).unwrap();
    assert_eq!(t1.iter().map(|e| (e.0.as_str(), e.1, (e.2 * 10.0).round() / 10.0)).collect::<Vec<_>>(), [("key", 1, 1.0), ("tr", 1, 1.0), ("relay", 5, 2.0)], "{t1:?}");
    // Trigger 2: captured, and its latch holds trigger 1's 5: no move, so [].
    assert_eq!(events(&v, "T-A3-20", 2).unwrap(), vec![], "captured, nothing moved");
    // The map with the probes, the RX levels and the decode sources.
    let map = v.get("T-A3-20").unwrap().get("scope map").unwrap().write();
    assert!(map.contains("{\"channel\":\"PF4\",\"probe\":\"PF4\",\"rx_level\":\"high\"}") && map.contains("\"source\":\"the bench's observation\""), "{map}");
    // Never over an existing file.
    let (code, text) = run(&d, &["--scope", "0=t0.csv", "--out", "r.json"]);
    assert_eq!(code, Some(2), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn an_undecodable_trigger_is_left_out_whole() {
    let d = dir("left");
    scope(&d.join("t0.csv"), None, 0b01);
    scope(&d.join("t1.csv"), Some(1.0), 0b11);
    let (code, text) = run(&d, &["--scope", "0=t0.csv", "--scope", "1=t1.csv", "--out", "r.json"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("scope T1: LEFT OUT (relay at 2.000 ms: bits 0b11, not in the decode table"), "{text}");
    let v = json::parse(&std::fs::read_to_string(d.join("r.json")).unwrap()).unwrap();
    assert!(events(&v, "T-A3-20", 0).is_some() && events(&v, "T-A3-20", 1).is_none(), "trigger 1 not written at all, not written without relay");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn refusals() {
    let d = dir("bad");
    scope(&d.join("t0.csv"), None, 0b01);
    for (extra, why) in [(&["--scope", "x=t0.csv", "--out", "r.json"][..], "N is the trigger number"), (&["--scope", "0=t0.csv", "--scope", "0=t0.csv", "--out", "r.json"][..], "trigger 0 twice"), (&["--scope", "0=missing.csv", "--out", "r.json"][..], "missing.csv")] {
        let (code, text) = run(&d, extra);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains(why), "{why}: {text}");
    }
    std::fs::write(d.join("map.txt"), "tr = PF4!@PB12\n").unwrap();
    let (code, text) = run(&d, &["--scope", "0=t0.csv", "--out", "r.json"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("not a probe point of tr"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}
