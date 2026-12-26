// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `report day DIR` through the binary: one archive of the day's folder with SHA256SUMS and a
//! summary; the secret left out; a local path refused; an archive never overwritten.

use std::path::{Path, PathBuf};

use g7250_proto::mgmt::auth::sha256;

fn day(dir: &Path, home: &str, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).env("HOME", home).args(["report", "day"]).arg(dir).args(extra).output().unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The files of a ustar archive: (name, content).
fn untar(t: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    let mut at = 0;
    while at + 512 <= t.len() && t[at] != 0 {
        let h = &t[at..at + 512];
        let name = String::from_utf8_lossy(&h[..100]).trim_end_matches('\0').to_string();
        let size = usize::from_str_radix(std::str::from_utf8(&h[124..135]).unwrap(), 8).unwrap();
        at += 512;
        if h[156] == b'0' {
            v.push((name, t[at..at + size].to_vec()));
        }
        at += size.div_ceil(512) * 512;
    }
    v
}

fn folder(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("g7250ctl-reportday-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let d = base.join("day-1215");
    std::fs::create_dir_all(d.join("logs")).unwrap();
    std::fs::write(d.join("supply.csv"), "unix_time,label\n1,s0\n").unwrap();
    std::fs::write(d.join("logs/check.txt"), "check passed: no STOP\n").unwrap();
    std::fs::write(d.join("secret.txt"), "ab".repeat(32) + "\n").unwrap();
    std::fs::write(d.join("key-copy.txt"), "cd".repeat(32)).unwrap();
    std::fs::write(
        d.join("0200000000aa-P-SEN-1-20261215T100000Z.json"),
        "{\n  \"format\": \"g7250-measurement/1\",\n  \"parameter\": \"P-SEN-1\",\n  \"date\": \"2026-12-15T10:00:00Z\",\n  \"checks\": [\n    {\"id\":\"2.1-N\",\"pass\":false,\"detail\":\"N not given\"}\n  ],\n  \"verdict\": \"fail\"\n}\n",
    )
    .unwrap();
    d
}

#[test]
fn the_day_as_one_archive_with_sums_and_a_summary() {
    let d = folder("pack");
    let (code, text) = day(&d, "/home/bench-op", &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("  P-SEN-1   fail  2026-12-15T10:00:00Z  0200000000aa-P-SEN-1-20261215T100000Z.json  failed: 2.1-N"), "{text}");
    // One by its content, one by its name.
    assert!(text.contains("left out:\n  key-copy.txt: a secret (64 hex digits)\n  secret.txt: a secret or key file, by its name"), "{text}");
    let tar = std::fs::read(d.with_file_name("day-1215-day.tar")).unwrap();
    let files = untar(&tar);
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["day-1215-day/0200000000aa-P-SEN-1-20261215T100000Z.json", "day-1215-day/logs/check.txt", "day-1215-day/supply.csv", "day-1215-day/summary.txt", "day-1215-day/summary.json", "day-1215-day/SHA256SUMS"]);
    // Every line of SHA256SUMS holds for the file it names.
    let sums = String::from_utf8(files.last().unwrap().1.clone()).unwrap();
    assert_eq!(sums.lines().count(), 5);
    for l in sums.lines() {
        let (hex, name) = l.split_once("  ").unwrap();
        let data = &files.iter().find(|f| f.0 == format!("day-1215-day/{name}")).unwrap().1;
        assert_eq!(sha256(data).iter().map(|b| format!("{b:02x}")).collect::<String>(), hex, "{name}");
    }
    let summary = String::from_utf8(files.iter().find(|f| f.0.ends_with("summary.json")).unwrap().1.clone()).unwrap();
    assert!(summary.contains("\"folder\":\"day-1215\"") && summary.contains("\"failed\":[\"2.1-N\"]"), "{summary}");
    // Never over an existing archive.
    let (code, text) = day(&d, "/home/bench-op", &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("never overwritten"), "{text}");
    std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
}

#[test]
fn a_local_path_stops_the_archive() {
    let d = folder("local");
    std::fs::write(d.join("out.txt"), "written to /home/bench-op/day/rx.csv\n").unwrap();
    let (code, text) = day(&d, "/home/bench-op/", &["--out", "never.tar"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("the local home folder's path is in out.txt"), "{text}");
    assert!(!Path::new("never.tar").exists());
    std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
}

#[test]
fn report_needs_a_host_or_day() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).arg("report").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("<HOST>"));
    // `report day` is the subcommand, not a host called "day".
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["report", "day"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("<DIR>"));
}
