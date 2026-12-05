// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
