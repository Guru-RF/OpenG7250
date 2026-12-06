// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `RF_PATH_TEST` (0x0071, 0125) on the wire against a fake radio: a challenge, then the
//! authenticated 2-byte request, and no `END_WRITE_SESSION` after it (any other management
//! request would end the test state). The refusals name their reason. And `measure rfpath --step
//! filter|settle --dry-run` through the binary: the command sequence, nothing sent.

mod common;

use std::io::Write as _;
use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::unit::fake;
use common::{client, cmd_of, id_of, payload_of, radio, reply};
use g7250ctl::rfpathtest::{self, TestState};
use g7250ctl::secret::Secret;

const GET_CHALLENGE: [u8; 2] = [0x00, 0x10];

fn secret() -> Secret {
    Secret::from_hex(&"ab".repeat(32)).unwrap()
}

/// A radio that gives a challenge, then answers RF_PATH_TEST with `status` (uptime 123456789 µs
/// on 0).
fn rf_radio(status: u16) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<Vec<u8>>) {
    radio(Box::new(move |_, d| {
        let cmd = cmd_of(d);
        if u16::from_be_bytes(cmd) == rfpathtest::CODE {
            let p = if status == 0 { 123_456_789u64.to_be_bytes().to_vec() } else { Vec::new() };
            vec![reply(id_of(d), cmd, status, &p)]
        } else {
            vec![reply(id_of(d), cmd, 0, &[7; 16])]
        }
    }))
}

#[test]
fn a_test_state_on_the_wire() {
    let (to, seen) = rf_radio(0);
    let mut c = client();
    let up = rfpathtest::send(&mut c, to, &secret(), TestState::transmit(2)).unwrap();
    assert_eq!(up, 123_456_789);
    let first = seen.recv().unwrap();
    let second = seen.recv().unwrap();
    assert_eq!(cmd_of(&first), GET_CHALLENGE, "a fresh challenge first");
    assert_eq!(u16::from_be_bytes(cmd_of(&second)), 0x0071);
    assert_eq!(payload_of(&second), [0x84, 1], "frame (bit 2 and the T/R bit 7), T/R state 1");
    assert_eq!(second[7] & 1, 1, "authenticated (Table A1-1 flags)");
    assert_eq!(second.len(), 18 + 2 + 32, "header, payload, HMAC trailer");
    assert!(seen.recv_timeout(std::time::Duration::from_millis(200)).is_err(), "no END_WRITE_SESSION after it: it would end the test state (0125)");
}

#[test]
fn the_refusals_say_why() {
    for (status, why) in [(16u16, "not a measurement build"), (57, "a P2 session runs"), (50, "armed or keyed"), (58, "an update runs"), (48, "measure flag --clear"), (17, "not the two bytes")] {
        let (to, _seen) = rf_radio(status);
        let e = rfpathtest::send(&mut client(), to, &secret(), TestState::filter(0)).unwrap_err();
        assert!(e.to_string().contains(why), "{status}: {e}");
        assert_eq!(e.exit_code(), g7250ctl::exit::STATUS);
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-rftest-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rfpath(offset: u16, dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "rfpath", "127.0.0.1", "--port-offset", &offset.to_string(), "--rows", "rows.csv"])
        .args(args)
        .current_dir(dir)
        .env_remove("G7250_SECRET")
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn the_dry_runs_print_the_sequence_and_send_nothing() {
    // The fake answers every management request with IDENTIFY: an RF_PATH_TEST sent would fail to
    // decode, and no secret is given. A dry run needs neither.
    let offset = fake(Some("7250-0042"));
    let dir = scratch("dry");
    let (code, text) = rfpath(offset, &dir, &["--step", "filter", "--dry-run"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("RF_PATH_TEST (0x0071)") && text.contains("nothing sent"), "{text}");
    assert!(text.contains("band 0 (7000000-7200000 Hz), bit 0: frame 0x01, T/R receive [01 00]"), "{text}");
    assert!(text.contains("bit 6: frame 0x40, T/R receive [40 00]"), "{text}");
    assert!(text.contains("end: frame 0x00, T/R receive [00 00]"), "{text}");
    assert!(!dir.join("rows.csv").exists(), "a dry run writes no rows");
    // Settle needs check 1's rows; with bit 1 confirmed on the one band: rx to tx and back.
    let (code, text) = rfpath(offset, &dir, &["--step", "settle", "--dry-run"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("settle needs the rows of --step filter"), "{text}");
    std::fs::write(dir.join("rows.csv"), "check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us\n0.7-1,0,1,K2,8100000,,,\n").unwrap();
    let (code, text) = rfpath(offset, &dir, &["--step", "settle", "--dry-run"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("rx -> tx: frame 0x02, T/R receive [02 00], then frame 0x82, T/R transmit [82 01]"), "{text}");
    assert!(text.contains("tx -> rx: frame 0x82, T/R transmit [82 01], then frame 0x02, T/R receive [02 00]"), "{text}");
    // A band the record does not have.
    let (code, text) = rfpath(offset, &dir, &["--step", "filter", "--band", "3", "--dry-run"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("--band 3: the record has 1 tx_band entries"), "{text}");
    // Without --dry-run and without a secret: refused before anything is sent.
    let (code, text) = rfpath(offset, &dir, &["--step", "filter"]);
    assert_eq!(code, Some(2), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A measurement build for the filter step: the record on 7250 (one band), and on 7251 a
/// challenge for GET_CHALLENGE and the uptime for RF_PATH_TEST, whose payloads it keeps.
fn rf_unit() -> (u16, Arc<Mutex<Vec<Vec<u8>>>>) {
    let got = Arc::new(Mutex::new(Vec::new()));
    for i in 0..100u32 {
        let offset = 21_000 + ((std::process::id().wrapping_mul(104_729).wrapping_add(i * 577)) % 20_000) as u16;
        let (Ok(mgmt), Ok(caps)) = (UdpSocket::bind(("127.0.0.1", 7251 + offset)), UdpSocket::bind(("127.0.0.1", 7250 + offset))) else { continue };
        let g = got.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            let mut up = 1_000_000u64;
            while let Ok((n, from)) = mgmt.recv_from(&mut buf) {
                let d = &buf[..n];
                let p = if u16::from_be_bytes(cmd_of(d)) == rfpathtest::CODE {
                    g.lock().unwrap().push(payload_of(d).to_vec());
                    up += 1000;
                    up.to_be_bytes().to_vec()
                } else {
                    vec![7; 16]
                };
                let _ = mgmt.send_to(&reply(id_of(d), cmd_of(d), 0, &p), from);
            }
        });
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((_, from)) = caps.recv_from(&mut buf) {
                let _ = caps.send_to(&common::unit::record(1), from);
            }
        });
        return (offset, got);
    }
    panic!("no free port set");
}

#[test]
fn the_filter_step_holds_each_state_and_ends_safe() {
    let (offset, got) = rf_unit();
    let dir = scratch("filter");
    std::fs::write(dir.join("secret.txt"), "ab".repeat(32)).unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "rfpath", "127.0.0.1", "--port-offset", &offset.to_string(), "--rows", "rows.csv", "--step", "filter", "--secret-file", "secret.txt"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // Bit 0: the operator listens for 2.5 s (the state is renewed meanwhile), hears K2, then the
    // edge; bits 1 and 2: nothing heard; then q.
    std::thread::sleep(std::time::Duration::from_millis(2500));
    stdin.write_all(b"K2, 40 m\n8100000\n\n\nq\n").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{text}");
    let got = got.lock().unwrap().clone();
    let bit0 = got.iter().filter(|p| p.as_slice() == [0x01, 0]).count();
    assert!(bit0 >= 2, "bit 0's state renewed while the operator listened: {got:?}");
    assert_eq!(got.last().unwrap().as_slice(), [0, 0], "ends with frame 0, T/R 0: {got:?}");
    assert!(got.iter().any(|p| p.as_slice() == [0x08, 0]) && !got.iter().any(|p| p.as_slice() == [0x10, 0]), "stopped at bit 3's prompt: {got:?}");
    let rows = std::fs::read_to_string(dir.join("rows.csv")).unwrap();
    assert_eq!(rows, "check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us\n0.7-1,0,0,\"K2, 40 m\",8100000,,,\n0.7-1,0,1,,,,,\n0.7-1,0,2,,,,,\n");
    assert!(text.contains("3 rows added") && text.contains("stopped before the end"), "{text}");
    // The rows make a record: band 0 on bit 0.
    let csv = g7250ctl::measure::datafile::parse_csv(&rows).unwrap();
    let d = g7250ctl::measure::rfpath::derive(&csv, &[g7250ctl::measure::rfpath::Band { start_hz: 7_000_000, stop_hz: 7_200_000 }]).unwrap();
    assert_eq!(d.value.chain_a_bit, vec![Some(0)]);
    std::fs::remove_dir_all(&dir).unwrap();
}
