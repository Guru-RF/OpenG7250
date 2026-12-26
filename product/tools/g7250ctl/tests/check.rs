// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl check` against nothing: a STOP on the first line and exit 1, without going on.

#[test]
fn check_stops_at_management_when_nothing_answers() {
    // A port where nothing listens (bound and dropped), so the management step times out.
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let offset = port.wrapping_sub(7251).to_string();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["--interval", "30", "--retries", "1", "check", "127.0.0.1", "--port-offset", &offset])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.starts_with("STOP  management:"), "{text}");
    assert!(!text.contains("session:"), "no session after a STOP at management: {text}");
    assert!(text.contains("1 STOP line"), "{text}");
}
