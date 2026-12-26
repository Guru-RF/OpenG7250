// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl report` against a fake management port: the bundle holds every section the radio
//! answered, the log to its end, the check, the time and the version; the radio gets only read
//! commands; no secret goes in; a radio that does not answer still gives a bundle (exit 3).

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc;

use common::*;

const MARKER: &str = "report-test-secret-7f3a";

/// A fresh, not yet existing folder under cargo's temporary folder for tests.
fn out_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut t = d.as_os_str().to_os_string();
    t.push(".tar");
    let _ = std::fs::remove_file(t);
    d
}

fn report(port: u16, out: &Path, extra: &[&str]) -> Output {
    let offset = port.wrapping_sub(7251).to_string();
    let mut args = vec!["--interval", "30", "--retries", "1", "report", "127.0.0.1", "--port-offset", &offset, "--out", out.to_str().unwrap()];
    args.extend_from_slice(extra);
    Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(&args).env("G7250_SECRET", MARKER).output().unwrap()
}

/// A management port answering IDENTIFY, GET_STATS, GET_CONFIG, GET_CALIBRATION and READ_LOG
/// (two pages), and status 16 to anything else.
fn fake() -> (u16, mpsc::Receiver<Vec<u8>>) {
    let (addr, rx) = radio(Box::new(|_, d| {
        let ok = |p: &[u8]| vec![reply(id_of(d), cmd_of(d), 0, p)];
        match cmd_of(d) {
            [0x00, 0x01] => ok(&identify_payload(7, 5000)),
            [0x00, 0x02] => {
                let mut p = vec![7];
                p.extend(b"rx_good");
                p.extend(42u64.to_be_bytes());
                ok(&p)
            }
            [0x00, 0x20] => ok(&[1, 1, 0, 7, 4, 0, 0, 0x75, 0x30]),
            [0x00, 0x60] => ok(&[0u8; 32]),
            [0x00, 0x30] => {
                let from = u32::from_be_bytes(payload_of(d).try_into().unwrap());
                if from == 0 {
                    let mut p = log_entry(0, 100, "boot");
                    p.extend(log_entry(1, 200, "link up"));
                    let mut v = reply(id_of(d), cmd_of(d), 0, &p);
                    v[7] |= 0x02; // more blocks follow
                    vec![v]
                } else {
                    ok(&log_entry(2, 300, "fault: PA over temperature"))
                }
            }
            _ => vec![reply(id_of(d), cmd_of(d), 16, &[])],
        }
    }));
    (addr.port(), rx)
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn bundle_holds_every_section_and_no_secret() {
    let (port, rx) = fake();
    let dir = out_dir("report-full");
    let out = report(port, &dir, &["--tar"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{stdout}{}", String::from_utf8_lossy(&out.stderr));

    let summary = read(&dir, "report.txt");
    assert!(summary.contains(&format!("version     g7250ctl {}", env!("CARGO_PKG_VERSION"))), "{summary}");
    assert!(summary.contains("started     20") && summary.contains("finished    20"), "{summary}");
    for s in ["info", "stats", "config", "calibration", "log", "check"] {
        assert!(summary.contains(&format!("{s:<12}read\n")), "{s}: {summary}");
    }
    // Nothing listens on the register port of the fake.
    assert!(summary.contains("caps        NOT READ"), "{summary}");
    assert!(summary.contains("calibration read\n"), "a space after the longest name: {summary}");
    assert!(read(&dir, "report.json").contains("\"started_unix\":"));

    assert!(read(&dir, "info.txt").contains("02:00:00:00:00:07"));
    assert!(read(&dir, "stats.json").contains("rx_good"));
    assert!(read(&dir, "config.txt").contains("30000 ms"));
    assert!(read(&dir, "calibration.txt").contains("no calibration set"));
    let log = read(&dir, "log.txt");
    assert!(log.contains("boot") && log.contains("link up") && log.contains("PA over temperature"), "the whole log, both pages: {log}");
    assert_eq!(read(&dir, "log.json").matches("\"seq\"").count(), 3);
    let check = read(&dir, "check.txt");
    assert!(check.starts_with("pass  management answers"), "{check}");
    assert!(check.contains("STOP line(s)"), "the closing line: {check}");

    // Read commands only: IDENTIFY, GET_STATS, GET_CONFIG, READ_LOG, GET_CALIBRATION.
    for d in rx.try_iter() {
        assert!([[0, 1], [0, 2], [0, 0x20], [0, 0x30], [0, 0x60]].contains(&cmd_of(&d)), "a command other than a read: {:?}", cmd_of(&d));
    }

    // No secret anywhere in the bundle, nor in the tar.
    let mut tar = dir.as_os_str().to_os_string();
    tar.push(".tar");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.push(PathBuf::from(&tar));
    for f in &files {
        let b = std::fs::read(f).unwrap();
        assert!(!b.windows(MARKER.len()).any(|w| w == MARKER.as_bytes()), "{} holds the secret", f.display());
    }

    // The tar lists the folder and every file in it.
    let list = Command::new("tar").arg("-tf").arg(&tar).output().unwrap();
    let list = String::from_utf8_lossy(&list.stdout);
    let base = dir.file_name().unwrap().to_str().unwrap();
    assert!(list.lines().any(|l| l == format!("{base}/")), "{list}");
    assert_eq!(list.lines().count(), files.len(), "{list}");
    for f in ["info.txt", "log.json", "check.txt", "report.txt"] {
        assert!(list.lines().any(|l| l == format!("{base}/{f}")), "{f}: {list}");
    }
}

#[test]
fn silent_radio_still_gives_a_bundle_and_an_existing_folder_is_refused() {
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let dir = out_dir("report-silent");
    let out = report(port, &dir, &[]);
    assert_eq!(out.status.code(), Some(3), "{}", String::from_utf8_lossy(&out.stderr));
    let summary = read(&dir, "report.txt");
    for s in ["info", "stats", "config", "calibration", "log", "caps", "check"] {
        assert!(summary.contains(&format!("{s:<12}NOT READ")) || (s == "check" && summary.contains("check       read")), "{s}: {summary}");
    }
    assert!(read(&dir, "check.txt").starts_with("STOP  management:"));

    let again = report(port, &dir, &[]);
    assert_eq!(again.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&again.stderr).contains("must not exist yet"));
}
