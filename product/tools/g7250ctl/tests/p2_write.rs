// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `Session::write_answered` against the P2 fake: the write waits for the token, takes the value
//! in force from the answer and the reject reason from a `WRITE_STATUS` for its address, and
//! refuses a read-only register.

mod common;

use std::net::UdpSocket;
use std::time::Duration;

use common::p2::p2_fake;
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{self, Session, Setup, WriteAnswer};

const REG: u16 = 0x0402;

fn session(f: &common::p2::P2Fake) -> Session {
    let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    s.setup_gap = Duration::from_millis(5);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 }).unwrap();
    s
}

#[test]
fn accepted_write_gives_the_value_in_force() {
    let f = p2_fake(Box::new(|a, v| vec![(a, v)]));
    let mut s = session(&f);
    let a = s.write_answered(REG, 1, Duration::from_secs(2)).unwrap();
    s.stop().unwrap();
    assert_eq!(a, WriteAnswer { value: Some(1), reject: None });
    // The write came after the run bit was answered by the token, once.
    let writes: Vec<_> = f.on(port::REGISTERS).iter().map(|d| packets::parse_registers(d)).filter(|p| p.contains(&(REG, 1))).collect();
    assert_eq!(writes.len(), 1);
}

#[test]
fn refused_write_gives_the_reason_and_the_value_in_force() {
    // NOT_CALIBRATED (11), the answer carrying 0, in two packets' worth: the pair, then the status.
    let f = p2_fake(Box::new(|a, _| vec![(a, 0), (regs::WRITE_STATUS, (a as u32) << 16 | 1 << 8 | 11)]));
    let mut s = session(&f);
    let a = s.write_answered(REG, 1, Duration::from_secs(2)).unwrap();
    s.stop().unwrap();
    assert_eq!(a, WriteAnswer { value: Some(0), reject: Some(11) });
    assert_eq!(regs::write_reject(a.reject.unwrap()), "NOT_CALIBRATED");
}

#[test]
fn no_answer_and_read_only() {
    let f = p2_fake(Box::new(|_, _| vec![]));
    let mut s = session(&f);
    let a = s.write_answered(REG, 1, Duration::from_millis(500)).unwrap();
    assert_eq!(a, WriteAnswer::default());
    let tries = f.on(port::REGISTERS).len();
    assert!((2..=5).contains(&tries), "repeated every 150 ms: {tries}");
    assert!(s.write_answered(regs::ATU_STATE, 1, Duration::from_millis(100)).is_err(), "read-only refused");
    s.stop().unwrap();
}

#[test]
fn write_once_starts_writes_reads_and_stops() {
    let f = p2_fake(Box::new(|a, v| if regs::is_read_only(a) { vec![] } else { vec![(a, v)] }));
    let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    s.setup_gap = Duration::from_millis(5);
    let (a, shown) = session::write_once(&mut s, REG, 1, &[regs::ATU_STATE], Duration::from_secs(2)).unwrap();
    assert_eq!(a.value, Some(1));
    assert!(shown.contains_key(&regs::ATU_STATE));
    // The fake's thread logs the stop after it is sent.
    std::thread::sleep(Duration::from_millis(100));
    let hp = f.on(port::HIGH_PRIORITY);
    assert_eq!(hp.first().map(|d| d[4] & 1), Some(1), "run first");
    assert_eq!(hp.last().map(|d| d[4] & 1), Some(0), "stopped at the end");
    assert!(!s.running());
}

#[test]
fn refusal_without_the_pair_ends_the_wait() {
    let f = p2_fake(Box::new(|a, _| vec![(regs::WRITE_STATUS, (a as u32) << 16 | 1 << 8 | 1)]));
    let mut s = session(&f);
    let t = std::time::Instant::now();
    let a = s.write_answered(0x0600, 1, Duration::from_secs(2)).unwrap();
    s.stop().unwrap();
    assert_eq!(a, WriteAnswer { value: None, reject: Some(1) });
    assert!(t.elapsed() < Duration::from_millis(500), "not repeated to the end: {:?}", t.elapsed());
    assert_eq!(f.on(port::REGISTERS).len(), 1, "one write");
}
