// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The set-up packets count however fast the run bit follows them (B5.1a; B5.6): General
//! (byte 38 bit [0] = 1), DDC-specific and DUC-specific, then the High Priority run packet
//! less than 1 ms later, all waiting in their socket buffers when the net loop's pass begins.
//! The pass below reads the sockets in the order of board/app net.rs: the High Priority
//! socket after the tick, then 1024, then the P2 sockets with the High Priority socket between
//! each, all through `SetupFirst` as net.rs does.

use g7250_radio::record::{build, Params};
use g7250_radio::regmap::RegMap;
use g7250_radio::session::{CnC, Event, Session, SetupFirst, SETUP_FIRST_MS};
use std::collections::VecDeque;

type Addr = ([u8; 4], u16);
const HOST: Addr = ([192, 168, 1, 5], 50000);

#[derive(Default)]
struct Sockets {
    s1024: VecDeque<Vec<u8>>,
    s1025: VecDeque<Vec<u8>>,
    s1026: VecDeque<Vec<u8>>,
    s1027: VecDeque<Vec<u8>>,
}

impl Sockets {
    fn setup_pending(&self) -> bool {
        !(self.s1024.is_empty() && self.s1025.is_empty() && self.s1026.is_empty())
    }
}

struct Radio {
    s: Session,
    regs: RegMap,
    gate: SetupFirst,
    /// `WATCHDOG_STATE` as pushed at each session start.
    pushed: Vec<u32>,
}

impl Radio {
    fn new() -> Self {
        Radio { s: Session::new(), regs: regs(), gate: SetupFirst::new(), pushed: Vec::new() }
    }

    fn cnc(&mut self, kind: CnC, p: &[u8], now: u64) {
        let first_general = kind == CnC::General && self.s.owner() == Some(HOST);
        let ev = self.s.on_cnc(HOST, kind, p, now, true);
        for e in &ev {
            match e {
                Event::Started { .. } => {
                    // p2.rs: the start pushes carry WATCHDOG_STATE from the session's General.
                    self.regs.watchdog_written = self.s.general.map(|g| g.timer);
                    self.pushed.push(self.regs.watchdog_state());
                }
                Event::Ended { .. } => self.regs.session_end(),
                _ => {}
            }
        }
        if first_general {
            self.regs.watchdog_written = self.s.general.map(|g| g.timer);
        }
    }

    fn read_hp(&mut self, k: &mut Sockets, now: u64) {
        for _ in 0..2 {
            if !self.gate.hp_now(self.s.running(), k.setup_pending(), now) {
                return;
            }
            let Some(p) = k.s1027.pop_front() else { return };
            self.cnc(CnC::HighPriority, &p, now);
        }
    }

    /// One pass of the net loop (net.rs): tick and High Priority; 1024 (one datagram; the P2
    /// sockets only when 1024 had none); then HP, 1025, HP, 1026, HP.
    fn pass(&mut self, k: &mut Sockets, now: u64) {
        self.read_hp(k, now);
        if let Some(p) = k.s1024.pop_front() {
            self.cnc(CnC::General, &p, now);
            self.read_hp(k, now);
            return;
        }
        self.read_hp(k, now);
        if let Some(p) = k.s1025.pop_front() {
            self.cnc(CnC::DdcSpecific, &p, now);
        }
        self.read_hp(k, now);
        if let Some(p) = k.s1026.pop_front() {
            self.cnc(CnC::DucSpecific, &p, now);
        }
        self.read_hp(k, now);
    }
}

fn regs() -> RegMap {
    RegMap::new(build(&Params { fw_version: 0, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None }))
}

fn general(timer: bool) -> Vec<u8> {
    let mut p = vec![0u8; 60];
    p[4] = 0x00;
    p[37] = 0x08; // phase words (B3.8)
    p[38] = timer as u8;
    p
}

fn ddc() -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[7] = 0x01; // DDC0 enable
    p
}

fn duc() -> Vec<u8> {
    vec![0u8; 60]
}

fn hp(run: bool) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[4] = run as u8;
    p
}

/// The four packets arrive within a millisecond: all are waiting when the pass begins.
fn back_to_back(r: &mut Radio, now: u64) {
    let mut k = Sockets::default();
    k.s1024.push_back(general(true));
    k.s1025.push_back(ddc());
    k.s1026.push_back(duc());
    k.s1027.push_back(hp(true));
    for t in 0..4 {
        r.pass(&mut k, now + t);
    }
    assert!(k.s1027.is_empty() && !k.setup_pending(), "all read");
}

#[test]
fn t_b5_watchdog_set_up_then_run_within_1_ms() {
    let mut r = Radio::new();
    back_to_back(&mut r, 1000);
    assert!(r.s.running());
    assert_eq!(r.pushed, vec![0x3], "the start push: written 1, effective 1 (B5.6)");
    assert!(r.s.ddc.is_some_and(|d| d.enable), "the DDC-specific packet counts too");
    assert!(r.s.duc_setup.is_some(), "and the DUC-specific packet");
}

#[test]
fn t_b5_watchdog_restart_set_up_then_run_within_1_ms() {
    // ctl's case: the same host again after a stop. The carried-over General has byte 38
    // bit [0] cleared (B5.4); the new General must count before the run starts.
    let mut r = Radio::new();
    back_to_back(&mut r, 1000);
    let mut k = Sockets::default();
    k.s1027.push_back(hp(false));
    r.pass(&mut k, 2000);
    assert!(!r.s.running());
    for n in 0..3 {
        back_to_back(&mut r, 3000 + 1000 * n);
        let mut k = Sockets::default();
        k.s1027.push_back(hp(false));
        r.pass(&mut k, 3500 + 1000 * n);
    }
    assert_eq!(r.pushed, vec![0x3; 4]);
}

#[test]
fn the_wait_for_set_up_is_bounded() {
    // A stream of set-up packets from another host does not hold a start back longer than
    // SETUP_FIRST_MS.
    let mut g = SetupFirst::new();
    assert!(!g.hp_now(false, true, 100));
    assert!(!g.hp_now(false, true, 100 + SETUP_FIRST_MS - 1));
    assert!(g.hp_now(false, true, 100 + SETUP_FIRST_MS));
    // Once the set-up sockets are empty, or with a session running, no wait.
    assert!(g.hp_now(false, false, 200));
    assert!(g.hp_now(true, true, 300));
    assert!(!g.hp_now(false, true, 400), "a new wait starts afresh");
}

#[test]
fn without_the_rule_the_run_comes_first() {
    // The order of net.rs without SetupFirst reads the run before the General packet: the
    // restart then starts with the carried-over General, written 0 (what ctl saw).
    let mut s = Session::new();
    let mut regs = regs();
    for _ in 0..2 {
        let _ = s.on_cnc(HOST, CnC::General, &general(true), 0, true);
        let _ = s.on_cnc(HOST, CnC::HighPriority, &hp(true), 1, true);
        let _ = s.on_cnc(HOST, CnC::HighPriority, &hp(false), 2, true);
    }
    let _ = s.on_cnc(HOST, CnC::HighPriority, &hp(true), 3, true);
    regs.watchdog_written = s.general.map(|g| g.timer);
    assert_eq!(regs.watchdog_state(), 0x0);
}

#[test]
fn plan_42_a_stop_and_the_next_set_up_in_one_pass_the_stop_acts_first() {
    // PLAN 42 (tb fixed its reference model for this in 8922ce7): from the same host and port,
    // the stop on 1027 and the next session's set-up on 1024-1026, then its run, all waiting when
    // one pass begins (1027 holds the stop and the run back to back, Table B2-2). With a session
    // running the pass reads 1027 first, so the stop ends it before the set-up is read; the run
    // then waits for the set-up (SetupFirst) and the new session starts with it.
    let mut r = Radio::new();
    back_to_back(&mut r, 1000);
    assert!(r.s.running());
    let mut k = Sockets::default();
    k.s1027.push_back(hp(false));
    k.s1027.push_back(hp(true));
    k.s1024.push_back(general(true));
    k.s1025.push_back(ddc());
    k.s1026.push_back(duc());
    for t in 0..4 {
        r.pass(&mut k, 2000 + t);
    }
    assert!(k.s1027.is_empty() && !k.setup_pending(), "all read");
    assert!(r.s.running(), "the next session runs");
    assert_eq!(r.pushed, vec![0x3, 0x3], "its start counts its own General: written 1, effective 1");
    assert!(r.s.ddc.is_some_and(|d| d.enable) && r.s.duc_setup.is_some(), "and its DDC- and DUC-specific packets");
}

#[test]
fn plan_42_the_set_up_taken_before_the_stop_would_be_lost() {
    // The fault this guards against, played by hand: the set-up read while the old session
    // still runs, then the stop, then the run. The restart then starts with the carried-over
    // General, byte 38 bit [0] cleared (B5.4): WATCHDOG_STATE 0, not 3. So the test above can
    // tell the two orders apart.
    let mut r = Radio::new();
    back_to_back(&mut r, 1000);
    r.cnc(CnC::General, &general(true), 2000);
    r.cnc(CnC::DdcSpecific, &ddc(), 2000);
    r.cnc(CnC::DucSpecific, &duc(), 2000);
    r.cnc(CnC::HighPriority, &hp(false), 2001);
    r.cnc(CnC::HighPriority, &hp(true), 2002);
    assert!(r.s.running());
    assert_eq!(r.pushed, vec![0x3, 0x0]);
}
