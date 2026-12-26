// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `sensors raw` (GET_SENSORS_RAW 0x0063, 0098) through the binary against a fake radio.

mod common;

use common::*;

/// fw-m2's example payload (prep/0098 note): uptime 123 456 ms, five entries read at 123 450 ms.
fn example() -> Vec<u8> {
    let mut p = vec![0x00, 0x01, 0xE2, 0x40, 0x05];
    for (k, raw) in [(0u8, 0x0123u16), (1, 0x0045), (2, 0x0ABC), (3, 0x0DEF), (5, 0x0789)] {
        p.extend([k, 0]);
        p.extend(raw.to_be_bytes());
        p.extend(0x0001_E23Au32.to_be_bytes());
    }
    p
}

fn run(addr: std::net::SocketAddr, json: bool) -> (Option<i32>, String) {
    let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"));
    c.args(["--interval", "30", "--retries", "1"]);
    if json {
        c.arg("--json");
    }
    let out = c.args(["sensors", "raw", &addr.to_string()]).output().unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn the_raw_words_are_shown_and_the_request_needs_no_secret() {
    let (addr, rx) = radio(Box::new(|_, d| vec![reply(id_of(d), cmd_of(d), 0, &example())]));
    let (code, text) = run(addr, false);
    assert_eq!(code, Some(0), "{text}");
    for want in ["forward power", "reverse power", "PA temperature", "supply voltage", "PA current", "raw  2748 (0xabc)", "read 6 ms before the reply"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    let req = rx.recv().unwrap();
    assert_eq!(cmd_of(&req), [0x00, 0x63], "command 0x0063");
    assert_eq!(req[7] & 1, 0, "no authentication flag (0098 item 1)");
    assert_eq!(req.len(), 18, "an empty request, no HMAC trailer");
    let (code, json) = run(addr, true);
    assert_eq!(code, Some(0), "{json}");
    assert!(json.contains("\"uptime_ms\":123456") && json.contains("\"name\":\"PA current\""), "{json}");
}

#[test]
fn a_firmware_without_0098_answers_16() {
    let (addr, _rx) = radio(Box::new(|_, d| vec![reply(id_of(d), cmd_of(d), 16, &[])]));
    let (code, text) = run(addr, false);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("status 16") && text.contains("no GET_SENSORS_RAW"), "{text}");
}

#[test]
fn a_reply_of_the_wrong_length_is_exit_4() {
    let (addr, _rx) = radio(Box::new(|_, d| {
        let mut p = example();
        p.push(0);
        vec![reply(id_of(d), cmd_of(d), 0, &p)]
    }));
    let (code, text) = run(addr, false);
    assert_eq!(code, Some(4), "{text}");
    assert!(text.contains("must be 5 + 8 x 5"), "{text}");
}

/// `measure sensors-log` against the fake: a reply per poll, with the read time moving on, every
/// third request unanswered.
#[test]
fn the_logger_writes_a_row_per_sensor_per_reply_and_counts_lost_replies() {
    let (addr, _rx) = radio(Box::new(|n, d| {
        if n % 3 == 2 {
            return vec![];
        }
        let mut p = example();
        // Uptime and every read time move on by 100 ms per request.
        let t = 123_456 + 100 * n as u32;
        p[..4].copy_from_slice(&t.to_be_bytes());
        for e in 0..5 {
            p[5 + 8 * e + 4..5 + 8 * e + 8].copy_from_slice(&(t - 6).to_be_bytes());
        }
        vec![reply(id_of(d), cmd_of(d), 0, &p)]
    }));
    let dir = std::env::temp_dir().join(format!("g7250ctl-sensors-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("log.csv");
    let offset = addr.port().wrapping_sub(7251).to_string();
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sensors-log", "127.0.0.1", "--port-offset", &offset, "--out", out.to_str().unwrap(), "--label", "3.1", "--rate", "20", "--seconds", "0.6"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_eq!(run.status.code(), Some(0), "{text}");
    let csv = g7250ctl::measure::datafile::parse_csv(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(csv.header, g7250ctl::measure::sensorlog::COLUMNS.map(String::from).to_vec());
    let polls: usize = text.split(" polls").next().and_then(|s| s.rsplit(' ').next()).and_then(|n| n.parse().ok()).unwrap();
    let replies: usize = text.split(" replies").next().and_then(|s| s.rsplit(' ').next()).and_then(|n| n.parse().ok()).unwrap();
    assert!((10..=13).contains(&polls), "20 polls per second for 0.6 s: {text}");
    assert!(replies < polls && replies >= polls * 2 / 3 - 1, "every third lost, counted, not retried: {text}");
    assert_eq!(csv.rows.len(), 5 * replies, "five sensors per reply");
    assert_eq!(g7250ctl::measure::sensorlog::sensors(&csv, "3.1").len(), 5);
    let s = g7250ctl::measure::sensorlog::series(&csv, "3.1", 2, 0);
    assert!(s.windows(2).all(|w| w[1].read_ms > w[0].read_ms), "the read times move on");
    // The file is never overwritten.
    let again = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sensors-log", "127.0.0.1", "--port-offset", &offset, "--out", out.to_str().unwrap(), "--label", "3.1", "--seconds", "0.2"])
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(2));
    // --append (protocol 4 keeps its steps in one file): a new label goes in after the rows
    // there; the same label again, or a file of other columns, is refused before any poll.
    let log = |label: &str, file: &std::path::Path| {
        std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
            .args(["measure", "sensors-log", "127.0.0.1", "--port-offset", &offset, "--out", file.to_str().unwrap(), "--label", label, "--seconds", "0.2", "--append"])
            .output()
            .unwrap()
    };
    let before = csv.rows.len();
    let added = log("4.2", &out);
    assert_eq!(added.status.code(), Some(0), "{}", String::from_utf8_lossy(&added.stderr));
    let text = std::fs::read_to_string(&out).unwrap();
    let csv = g7250ctl::measure::datafile::parse_csv(&text).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("unix_time")).count(), 1, "one header");
    assert_eq!(g7250ctl::measure::sensorlog::series(&csv, "3.1", 2, 0).len(), s.len(), "the 3.1 rows kept");
    assert!(csv.rows.len() > before && !g7250ctl::measure::sensorlog::series(&csv, "4.2", 2, 0).is_empty());
    let twice = log("4.2", &out);
    assert_eq!(twice.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&twice.stderr).contains("label \"4.2\" is in it already"));
    let other = dir.join("other.csv");
    std::fs::write(&other, "a,b\n1,2\n").unwrap();
    let wrong = log("4.3", &other);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("not a sensors-log file"));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "a,b\n1,2\n", "left as it was");
    assert_eq!(log("4.3", &dir.join("none.csv")).status.code(), Some(2), "--append needs the file");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_step_1_log_needs_the_stored_set_for_its_bias_codes() {
    // This fake answers every request with sensor words, so GET_CALIBRATION does not decode: a
    // protocol 4 step 1 run (label 4.1-B) stops before it polls (6.1-b; spec 5f440ce2).
    let (addr, _rx) = radio(Box::new(|_, d| vec![reply(id_of(d), cmd_of(d), 0, &example())]));
    let dir = std::env::temp_dir().join(format!("g7250ctl-sensors-log-41-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("log.csv");
    let offset = addr.port().wrapping_sub(7251).to_string();
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sensors-log", "127.0.0.1", "--port-offset", &offset, "--out", out.to_str().unwrap(), "--label", "4.1-0", "--seconds", "0.2"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stderr).into_owned();
    assert_ne!(run.status.code(), Some(0), "{text}");
    assert!(text.contains("the bias codes of a step 1 row come from the stored set"), "{text}");
    assert!(!out.exists(), "nothing written: the set is read before the file is made");
    std::fs::remove_dir_all(&dir).unwrap();
}
