// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl p2 frontend` (0101) against the P2 fake: byte 1443 with the run bit,
//! `RX_PREAMP` as the owner, `FRONTEND_STATE` after it, and the refusals in words.

mod common;

use std::process::{Command, Output};

use common::p2::{p2_fake, P2Fake};
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;

fn frontend(f: &P2Fake, args: &[&str]) -> Output {
    let offset = f.radio.offset.to_string();
    let mut a = vec!["p2", "frontend", "127.0.0.1", "--port-offset", &offset];
    a.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(&a).output().unwrap()
}

fn written(f: &P2Fake) -> Vec<(u16, u32)> {
    f.on(port::REGISTERS).iter().flat_map(|d| packets::parse_registers(d)).collect()
}

#[test]
fn attenuator_and_preamplifier() {
    let f = p2_fake(Box::new(|a, v| match a {
        regs::RX_PREAMP => vec![(a, v)],
        regs::FRONTEND_STATE => vec![(a, 1 << 8 | 10)],
        _ => vec![],
    }));
    let out = frontend(&f, &["--att", "12", "--preamp", "on"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("byte 1443: 12 dB asked"), "{text}");
    assert!(text.contains("RX_PREAMP 1: in force (on)"), "{text}");
    assert!(text.contains("attenuation 10 dB, preamplifier on"), "{text}");
    // Byte 1443 = 12 in every High Priority packet, the run bit's included.
    std::thread::sleep(std::time::Duration::from_millis(100));
    let hp = f.on(port::HIGH_PRIORITY);
    assert!(hp.first().is_some_and(|d| d[4] & 1 == 1 && d[1443] == 12), "the run packet carries 12");
    assert!(hp.iter().all(|d| d[1443] == 12));
    let w = written(&f);
    assert_eq!(w.iter().filter(|p| **p == (regs::RX_PREAMP, 1)).count(), 1, "{w:?}");
}

#[test]
fn attenuator_alone_writes_no_register_and_says_when_group_6_is_absent() {
    // The fake answers nothing for FRONTEND_STATE beyond the read-only default, as a radio
    // without group 6 gives no pair: here an UNKNOWN_ADDRESS status only.
    let f = p2_fake(Box::new(|a, _| if a == regs::FRONTEND_STATE { vec![(regs::WRITE_STATUS, 0x0601 << 16 | 1 << 8 | 1)] } else { vec![] }));
    let out = frontend(&f, &["--att", "31"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("FRONTEND_STATE: no answer (group 6 is absent until P-RF-4"), "{text}");
    assert!(written(&f).iter().all(|p| regs::is_read_only(p.0)), "only reads");
}

#[test]
fn refusals_in_words() {
    for (reason, words) in [(1u32, "absent until P-RF-4"), (8, "the radio is keyed"), (3, "another host owns")] {
        let f = p2_fake(Box::new(move |a, _| if a == regs::RX_PREAMP { vec![(regs::WRITE_STATUS, 0x0600 << 16 | 1 << 8 | reason)] } else { vec![] }));
        let out = frontend(&f, &["--preamp", "on"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{reason}: {err}");
        assert!(err.contains(regs::write_reject(reason as u8)) && err.contains(words), "{reason}: {err}");
    }
}

#[test]
fn usage_errors_send_nothing() {
    let f = p2_fake(Box::new(|_, _| vec![]));
    for args in [&[][..], &["--att", "32"][..], &["--preamp", "1"][..]] {
        assert_eq!(frontend(&f, args).status.code(), Some(2), "{args:?}");
    }
    assert!(f.on(port::HIGH_PRIORITY).is_empty());
}
