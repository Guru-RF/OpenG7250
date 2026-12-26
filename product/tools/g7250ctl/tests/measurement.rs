// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The measurement flag (SET_MEASUREMENT_FLAG 0x0070, 0105) through the binary against a
//! fake radio, the 0105 guards before anything is sent, and the measurement permit path.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::*;
use g7250ctl::p2::session::{ArmResult, KeyPermit};

/// A fake that answers GET_CHALLENGE, END_WRITE_SESSION and SET_MEASUREMENT_FLAG with `status`;
/// with 0 the reply is the caps in force: the lower of the requested power cap and 4000 mW (a band
/// maximum of 4 W, as a radio would give it), and the drive cap as asked (0105, spec a321d95). A
/// payload of another length than 5 gets 17.
fn fake(status: u16) -> (SocketAddr, Arc<Mutex<Vec<Vec<u8>>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let (addr, _rx) = radio(Box::new(move |_, d| {
        s2.lock().unwrap().push(d.to_vec());
        match cmd_of(d) {
            [0x00, 0x10] => vec![reply(id_of(d), cmd_of(d), 0, &[7; 16])],
            [0x00, 0x70] if payload_of(d).len() != 5 => vec![reply(id_of(d), cmd_of(d), 17, &[])],
            [0x00, 0x70] if status == 0 => {
                let p = payload_of(d);
                let asked = u32::from_be_bytes(p[..4].try_into().unwrap());
                let mut r = asked.min(4_000).to_be_bytes().to_vec();
                r.push(p[4]);
                vec![reply(id_of(d), cmd_of(d), 0, &r)]
            }
            [0x00, 0x70] => vec![reply(id_of(d), cmd_of(d), status, &[])],
            _ => vec![reply(id_of(d), cmd_of(d), 0, &[])],
        }
    }));
    (addr, seen)
}

fn flag(addr: SocketAddr, extra: &[&str]) -> (Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("g7250ctl-measurement-{}-{}", std::process::id(), addr.port()));
    std::fs::create_dir_all(&dir).unwrap();
    let key = dir.join("secret");
    std::fs::write(&key, "11".repeat(32)).unwrap();
    let offset = (addr.port() - 7251).to_string();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["--interval", "30", "--retries", "1", "measure", "flag", "127.0.0.1", "--port-offset", &offset, "--secret-file", key.to_str().unwrap()])
        .args(extra)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn the_flag_is_set_authenticated_with_its_cap_then_the_write_session_ends() {
    let (addr, seen) = fake(0);
    let (code, text) = flag(addr, &["--cap-mw", "5000"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("cap in force 4000 mW") && text.contains("drive cap in force 25"), "the reply, not the request, is shown: {text}");
    let seen = seen.lock().unwrap();
    let cmds: Vec<[u8; 2]> = seen.iter().map(|d| cmd_of(d)).collect();
    assert_eq!(cmds, vec![[0x00, 0x10], [0x00, 0x70], [0x00, 0x10], [0x00, 0x13]], "challenge, flag, then END_WRITE_SESSION with its own challenge");
    let req = &seen[1];
    assert_eq!(req[7] & 1, 1, "authenticated (A1.10)");
    assert_eq!(payload_of(req), &[0, 0, 0x13, 0x88, 25], "the power cap in mW, MSB first, then the drive cap (25 by default)");
    assert_eq!(req.len(), 18 + 5 + 32, "header, caps, HMAC trailer");
}

#[test]
fn clear_sends_a_zero_cap() {
    let (addr, seen) = fake(0);
    let (code, text) = flag(addr, &["--clear"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("cleared (cap in force 0 mW)"), "{text}");
    assert_eq!(payload_of(&seen.lock().unwrap()[1]), &[0, 0, 0, 0, 0]);
}

#[test]
fn a_release_answers_16_and_a_session_57() {
    let (addr, _) = fake(16);
    let (code, text) = flag(addr, &["--cap-mw", "1000"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("not a measurement build"), "{text}");
    let (addr, _) = fake(57);
    let (code, text) = flag(addr, &["--cap-mw", "1000"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("a P2 session runs"), "{text}");
}

#[test]
fn a_refused_cap_answers_48_and_an_armed_radio_50() {
    let (addr, _) = fake(48);
    let (code, text) = flag(addr, &["--cap-mw", "5000"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("status 48") && text.contains("above the highest tx_band maximum") && text.contains("a first drive cap above 25"), "{text}");
    let (addr, _) = fake(50);
    let (code, text) = flag(addr, &["--cap-mw", "5000"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("status 50") && text.contains("armed or keyed"), "{text}");
}

#[test]
fn a_cap_above_5_w_needs_raise_and_nothing_is_sent_without_it() {
    let (addr, seen) = fake(0);
    let (code, text) = flag(addr, &["--cap-mw", "6000"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("--raise"), "{text}");
    assert!(seen.lock().unwrap().is_empty(), "nothing sent");
    let (code, text) = flag(addr, &["--cap-mw", "6000", "--raise"]);
    assert_eq!(code, Some(0), "{text}");
    // The drive cap: above 25 only with --raise (between sessions, after the meter).
    let (addr, seen) = fake(0);
    let (code, text) = flag(addr, &["--cap-mw", "5000", "--drive-cap", "64"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("drive cap of 64 is above 25") && seen.lock().unwrap().is_empty(), "{text}");
    let (code, text) = flag(addr, &["--cap-mw", "5000", "--drive-cap", "64", "--raise"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("drive cap in force 64"), "{text}");
    assert_eq!(payload_of(&seen.lock().unwrap()[1])[4], 64);
}

#[test]
fn a_keyed_sweep_above_the_drive_cap_is_refused_before_anything_is_sent() {
    // Nothing listens on the address: the refusal must come before any packet.
    let pwr = |drive: &str, cap: &str| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
            .args(["measure", "pwr", "127.0.0.1", "--port-offset", "9", "--out", "/nonexistent/x.csv", "--freq", "7100000", "--drive", drive])
            .args(["--key", "--measurement", "--power-limit-mw", "1000", "--drive-cap", cap, "--meter", "--section", "2.3", "--secret-file", "/nonexistent/secret"])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    // A drive above the drive cap: refused by the sweep's own drive-cap rule.
    let (code, text) = pwr("30", "25");
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("--drive 30 is above the drive cap in force (25)"), "{text}");
    // A drive cap above 25 without --raise: refused by the measurement guard (0105 item 4).
    let (code, text) = pwr("20", "64");
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("a drive cap of 64 is above 25") && text.contains("--raise"), "{text}");
}

#[test]
fn the_measurement_permit_needs_the_key_flag_the_flag_and_the_arm() {
    let armed = ArmResult { armed: true, state: 1 << 24 | 1 };
    assert!(KeyPermit::grant_measurement(false, true, &armed).unwrap_err().contains("dry run"));
    assert!(KeyPermit::grant_measurement(true, false, &armed).unwrap_err().contains("measurement flag is not set"));
    let refused = ArmResult { armed: false, state: 4 << 8 };
    assert!(KeyPermit::grant_measurement(true, true, &refused).unwrap_err().contains("IN_FAULT"));
    assert!(KeyPermit::grant_measurement(true, true, &armed).is_ok());
}
