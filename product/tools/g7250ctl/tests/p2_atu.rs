// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl p2 atu` (0100) against the P2 fake: `ATU_MODE` 1 or 0 in a session of its
//! own, `ATU_STATE` after it, and the refusals in words.

mod common;

use std::process::{Command, Output};

use common::p2::{p2_fake, P2Fake};
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;

fn atu(f: &P2Fake, mode: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["p2", "atu", "127.0.0.1", "--port-offset", &f.radio.offset.to_string(), mode]).output().unwrap()
}

#[test]
fn in_and_out() {
    for (mode, v, state) in [("in", 1u32, "in line"), ("out", 0, "off or bypassed")] {
        let f = p2_fake(Box::new(move |a, w| match a {
            regs::ATU_MODE => vec![(a, w)],
            regs::ATU_STATE => vec![(a, v)],
            _ => vec![],
        }));
        let out = atu(&f, mode);
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{mode}: {text}{}", String::from_utf8_lossy(&out.stderr));
        assert!(text.contains(&format!("ATU_MODE {v}: in force")) && text.contains(state), "{text}");
        let written: Vec<(u16, u32)> = f.on(port::REGISTERS).iter().flat_map(|d| packets::parse_registers(d)).collect();
        assert_eq!(written.iter().filter(|p| **p == (regs::ATU_MODE, v)).count(), 1, "{written:?}");
        assert!(written.iter().all(|p| p.0 == regs::ATU_MODE || regs::is_read_only(p.0)), "{written:?}");
    }
}

#[test]
fn refusals_in_words() {
    for (reason, words) in [(11u32, "not usable until P-ATU-1"), (8, "a tune cycle runs"), (3, "another host owns")] {
        let f = p2_fake(Box::new(move |a, _| match a {
            regs::ATU_MODE => vec![(a, 0), (regs::WRITE_STATUS, 0x0402 << 16 | 1 << 8 | reason)],
            regs::ATU_STATE => vec![(a, 5)],
            _ => vec![],
        }));
        let out = atu(&f, "in");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{reason}: {err}");
        assert!(err.contains(regs::write_reject(reason as u8)) && err.contains(words) && err.contains("in force: bypass"), "{reason}: {err}");
    }
}

#[test]
fn other_words_are_a_usage_error() {
    let f = p2_fake(Box::new(|_, _| vec![]));
    assert_eq!(atu(&f, "1").status.code(), Some(2));
    assert!(f.on(port::HIGH_PRIORITY).is_empty(), "nothing sent");
}
