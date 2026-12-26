// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl p2 antenna` (0099) against the P2 fake: the write of `ANT_SELECT` in a
//! session of its own, `ANT_STATE` after it, and the refusals in words.

mod common;

use std::process::{Command, Output};

use common::p2::{p2_fake, P2Fake};
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;

fn antenna(f: &P2Fake, n: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["p2", "antenna", "127.0.0.1", "--port-offset", &f.radio.offset.to_string(), n]).output().unwrap()
}

/// A radio that refuses `ANT_SELECT` with `reason`, the answer carrying 0.
fn refusing(reason: u32) -> P2Fake {
    p2_fake(Box::new(move |a, _| if a == regs::ANT_SELECT { vec![(a, 0), (regs::WRITE_STATUS, 0x0501 << 16 | 1 << 8 | reason)] } else { vec![] }))
}

#[test]
fn selected_antenna_is_in_force_and_shown() {
    let f = p2_fake(Box::new(|a, v| match a {
        regs::ANT_SELECT => vec![(a, v)],
        regs::ANT_STATE => vec![(a, 2)],
        _ => vec![],
    }));
    let out = antenna(&f, "2");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("ANT_SELECT 2: in force (connector 2)"), "{text}");
    assert!(text.contains("ANT_STATE") && text.contains("connector 2"), "{text}");
    // One write of ANT_SELECT = 2; nothing else written but the read of ANT_STATE.
    let written: Vec<(u16, u32)> = f.on(port::REGISTERS).iter().flat_map(|d| packets::parse_registers(d)).collect();
    assert_eq!(written.iter().filter(|p| p.0 == regs::ANT_SELECT).count(), 1, "{written:?}");
    assert!(written.iter().all(|p| p.0 == regs::ANT_SELECT || regs::is_read_only(p.0)), "{written:?}");
}

#[test]
fn refusals_in_words() {
    for (reason, words) in [(2, "not available until P-ANT-1"), (8, "the radio is keyed"), (4, "there is no connector 3"), (3, "another host owns")] {
        let f = refusing(reason);
        let out = antenna(&f, "3");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{reason}: {err}");
        assert!(err.contains(regs::write_reject(reason as u8)) && err.contains(words), "{reason}: {err}");
        assert!(err.contains("in force: none selected"), "{err}");
    }
}

#[test]
fn connector_0_is_a_usage_error() {
    let f = refusing(2);
    assert_eq!(antenna(&f, "0").status.code(), Some(2));
    assert!(f.on(port::REGISTERS).is_empty() && f.on(port::HIGH_PRIORITY).is_empty(), "nothing sent");
}
