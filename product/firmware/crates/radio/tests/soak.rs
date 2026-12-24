// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A host-level soak of the P2 and management stack, as the board wires it (board/app p2.rs,
//! net.rs): the session (B5), the register map (B8), the key path with its order filter
//! (B10, B11.6a) and limit evaluator (Table A3-2, thresholds pending), the TX core with the lock
//! closed (`MEASURED`, nothing calibrated), and the management server (A1). Three hosts send a
//! random mix for a simulated hour with a fixed seed: General, DDC- and DUC-specific
//! packets, High Priority packets (runs, stops, takeovers, session restarts, PTT and CWX bits,
//! numbered with reorders and duplicates, or unnumbered), register writes (arms, faults, limits,
//! ATU, unknown addresses) and management requests (reads, challenges, authenticated writes,
//! RESTART). Checked after every step:
//! - no panic;
//! - the transmit lock holds: nothing ever keys, the keyer is never asked, TX_STATE bit 0 stays 0,
//!   the arm never takes, the ATU state stays unknown (5);
//! - the safe side of the pending limits: no cap, no unkey, no fault, no inhibit;
//! - every counter only rises: the management statistics, TRIP_COUNT, the B11.6a counters.
//!
//! Bounded (the step count is fixed), so it stays in the suite.

mod common;

use g7250_proto::mgmt::{self, payload::Identify, Command};
use g7250_radio::mgmt::{Ctx, NoUpdate, Server};
use g7250_radio::record::{build, Params};
use g7250_radio::regmap::{RegMap, WriteCtx, addr};
use g7250_radio::session::{CnC, Event, Session};
use g7250_safety::keypath::{KeyPath, Keyer, Requests};
use g7250_safety::limits::Sample;
use g7250_safety::tx::{ArmContext, ArmState, KeyContext, MEASURED, TxCore};

type Addr = ([u8; 4], u16);
const HOSTS: [Addr; 3] = [([192, 168, 1, 5], 50000), ([192, 168, 1, 6], 50001), ([192, 168, 1, 5], 50002)];
const SECRET: [u8; 32] = [7; 32];
/// Simulated time: one hour, a step per millisecond (about 2.5 s in a debug build).
const STEPS: u64 = 3_600_000;

/// xorshift64*, fixed seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, per_mille: u64) -> bool {
        self.below(1000) < per_mille
    }
}

/// The RF side: counts every call; with the lock closed none may come but unkeys.
#[derive(Default)]
struct Rf {
    keys: u64,
    elements: u64,
    atu_steps: u64,
}
impl g7250_safety::tx::RfActuator for Rf {
    fn unkey(&mut self) {}
}
impl Keyer for Rf {
    fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
        self.keys += 1;
        true
    }
    fn cw_element(&mut self, _on: bool) {
        self.elements += 1;
    }
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        self.atu_steps += 1;
        None
    }
}

struct Radio {
    session: Session,
    regs: RegMap,
    key: KeyPath,
    tx: TxCore,
    rf: Rf,
    server: Server,
    /// Numbering of each host's High Priority packets (0: unnumbered for now).
    seq: [u32; 3],
}

fn general(timer: bool) -> Vec<u8> {
    let mut p = vec![0u8; 60];
    p[37] = 0x08; // phase words (B3.8)
    p[38] = timer as u8;
    p[58] = 1; // PA enable
    p
}

fn hp(seq: u32, run: bool, ptt: bool, cwx: u8) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[..4].copy_from_slice(&seq.to_be_bytes());
    p[4] = run as u8 | (ptt as u8) << 1;
    p[5] = cwx;
    p
}

fn reg_packet(pairs: &[(u16, u32)]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 0];
    for (a, d) in pairs {
        v.extend_from_slice(&a.to_be_bytes());
        v.extend_from_slice(&d.to_be_bytes());
    }
    v
}

impl Radio {
    fn new() -> Self {
        Radio {
            session: Session::new(),
            regs: RegMap::new(build(&Params { fw_version: 1, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None })),
            key: KeyPath::new(),
            tx: TxCore::new(1, &MEASURED),
            rf: Rf::default(),
            server: Server::new(),
            seq: [0; 3],
        }
    }

    fn key_ctx(&self) -> KeyContext {
        KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() }
    }

    fn events(&mut self, ev: &[Event]) {
        for e in ev {
            if let Event::Ended { .. } = e {
                self.key.session_end();
                self.regs.session_end();
            }
        }
    }

    fn cnc(&mut self, from: Addr, kind: CnC, p: &[u8], now: u64) {
        // As p2.rs: a short packet is discarded whole before anything acts on it (B11.3).
        if self.session.discard_short(kind, p) {
            return;
        }
        // As p2.rs: an owner's High Priority packet that the order filter discards (B11.6a)
        // goes to the key path alone; it feeds no session watchdog and stops nothing (B5.6).
        if kind == CnC::HighPriority && self.session.running() && self.session.owner() == Some(from) && !g7250_radio::session::hp_reaches_session(&self.key.order, p) {
            let ctx = self.key_ctx();
            self.key.on_high_priority(Requests::parse(p), now, &mut self.tx, &ctx, &mut self.rf);
            return;
        }
        let ev = self.session.on_cnc(from, kind, p, now, true);
        self.events(&ev);
        if self.session.owner() == Some(from) {
            match kind {
                CnC::HighPriority if self.session.running() => {
                    let ctx = self.key_ctx();
                    self.key.on_high_priority(Requests::parse(p), now, &mut self.tx, &ctx, &mut self.rf);
                }
                CnC::DucSpecific => {
                    self.key.on_duc_specific(p);
                }
                _ => {}
            }
        }
    }

    /// The counters into GET_STATS as net.rs copies them each pass (B11.1, B11.6a; 0078).
    fn copy_counters(&mut self) {
        let o = &self.key.order;
        self.server.stats.set_hp_order(o.stale, o.resync, o.release);
        self.server.stats.set_short_drops(self.session.short_by_port);
    }

    fn registers(&mut self, from: Addr, pairs: &[(u16, u32)], now: u64) {
        let owner = self.session.owner() == Some(from);
        let arm = ArmContext { run: self.session.running(), level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let key = self.key_ctx();
        let mut c = WriteCtx { from_owner: owner, busy: false, tx: &mut self.tx, rf: &mut self.rf, arm, key, path: &mut self.key, now };
        let _ = self.regs.handle(&reg_packet(pairs), &mut c);
    }

    fn mgmt(&mut self, from: Addr, d: &[u8], now: u64, n: &mut u8) -> Option<Vec<u8>> {
        let id = Identify { model: b"G7250", mac: [2, 0, 0, 0, 0x72, 0x50], versions: [1, 0, 44, 1, 1], active_level: 1, ..Default::default() };
        let mut rng = |c: &mut [u8; 16]| {
            *n = n.wrapping_add(1);
            *c = [*n; 16];
            true
        };
        let mut up = NoUpdate;
        let mut ctx = Ctx {
            secret: Some(&SECRET),
            p2_session: self.session.running(),
            armed: self.tx.state() != ArmState::Disarmed,
            ..common::ctx(now, &id, &mut rng, &mut up)
        };
        let mut out = [0u8; mgmt::MAX_REPLY];
        let r = self.server.handle(from, d, &mut ctx, &mut out).map(|len| out[..len].to_vec());
        self.server.reply_sent(from, now);
        let _ = self.server.take_effects();
        r
    }
}

/// Counters that may only rise, read after each step.
fn counters(r: &Radio) -> Vec<u64> {
    let s = &r.server.stats;
    let mut v = vec![s.mgmt_requests, s.mgmt_dropped_not_request, s.drop_port[6], r.key.trips as u64, r.regs.trip_count as u64, r.key.order.stale, r.key.order.resync, r.key.order.release, r.key.cw_hang_clamped, r.key.cw_speed_clamped, r.session.short_discarded];
    v.extend_from_slice(&s.fault_entries);
    v
}

#[test]
fn soak_one_simulated_hour_of_p2_and_management_with_the_lock_closed() {
    let mut rng = Rng(0x0067_2025_1130_5041);
    let mut r = Radio::new();
    let mut n = 0u8;
    let mut before = counters(&r);
    let (mut starts, mut ends, mut hp_sent, mut reg_writes, mut mgmt_sent, mut replies) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    for now in 1..=STEPS {
        // A host picks something to do, now and then.
        if rng.chance(300) {
            let h = rng.below(3) as usize;
            let from = HOSTS[h];
            match rng.below(100) {
                // High Priority: mostly runs, sometimes a stop; numbered with reorders, or not.
                0..=54 => {
                    let run = !rng.chance(30);
                    if rng.chance(2) {
                        r.seq[h] = if r.seq[h] == 0 { 1 } else { 0 }; // switch numbering on or off
                    }
                    let seq = match (r.seq[h], rng.below(10)) {
                        (0, _) => 0,
                        (s, 0 | 1) => s.wrapping_sub(rng.below(4) as u32), // a duplicate or an older one
                        (s, 2) if rng.chance(50) => s.wrapping_sub(70_000), // far older: a resync
                        (s, _) => {
                            r.seq[h] = s.wrapping_add(1).max(1);
                            r.seq[h]
                        }
                    };
                    let was = r.session.running();
                    let p = hp(seq, run, rng.chance(400), rng.below(8) as u8);
                    r.cnc(from, CnC::HighPriority, if rng.chance(5) { &p[..1000] } else { &p }, now);
                    starts += (!was && r.session.running()) as u64;
                    ends += (was && !r.session.running()) as u64;
                    hp_sent += 1;
                }
                55..=64 => r.cnc(from, CnC::General, &general(rng.chance(500)), now),
                65..=69 => {
                    let mut p = vec![0u8; 1444];
                    p[7] = rng.below(2) as u8;
                    r.cnc(from, CnC::DdcSpecific, &p, now);
                }
                70..=74 => {
                    let mut p = vec![0u8; 60];
                    p[5] = rng.below(256) as u8;
                    p[9] = rng.below(80) as u8;
                    p[11..13].copy_from_slice(&(rng.below(6000) as u16).to_be_bytes());
                    r.cnc(from, CnC::DucSpecific, &p, now);
                }
                // Register writes: arms with good and bad tokens, faults, limits, the ATU, junk.
                75..=89 => {
                    let token = r.tx.token();
                    let a = [addr::TX_ARM, addr::TX_MODE_CLASS, addr::KEYED_TIMEOUT, addr::FAULT_CLEAR, addr::LIMIT_TX_TIME, addr::LIMIT_FWD_POWER, addr::LIMIT_SWR, addr::LIMIT_PA_TEMP, addr::ATU_TUNE, addr::TLM_SWR, 0x0301, 0x0600, addr::CAP_REQUEST];
                    let pick = a[rng.below(a.len() as u64) as usize];
                    let v = match pick {
                        addr::TX_ARM if rng.chance(700) => token ^ g7250_safety::tx::ARM_MAGIC,
                        addr::TX_MODE_CLASS => rng.below(6) as u32,
                        _ => rng.next() as u32 % 400_000,
                    };
                    r.registers(from, &[(pick, v)], now);
                    reg_writes += 1;
                }
                // Management: reads, challenges, authenticated writes (with a fresh challenge),
                // and now and then a datagram that is no request.
                _ => {
                    let id = rng.next() as u32;
                    let reads = [Command::Identify, Command::GetStats, Command::GetConfig, Command::ReadLog, Command::UpdateStatus, Command::GetCalibration];
                    let d = match rng.below(4) {
                        0 => {
                            let c = reads[rng.below(reads.len() as u64) as usize];
                            let mut b = [0u8; 1000];
                            let len = mgmt::build_request(&mut b, id, c, if c == Command::ReadLog { &[0, 0, 0, 0] } else { &[] }, None).unwrap();
                            b[..len].to_vec()
                        }
                        1 | 2 => {
                            let mut b = [0u8; 1000];
                            let len = mgmt::build_request(&mut b, id, Command::GetChallenge, &[], None).unwrap();
                            let ch = r.mgmt(from, &b[..len], now, &mut n);
                            replies += ch.is_some() as u64;
                            let ch = ch.and_then(|rep| mgmt::parse_reply(&rep).map(|p| p.payload.to_vec())).filter(|p| p.len() == 16);
                            let writes = [Command::ClearLog, Command::EndWriteSession, Command::SwitchLevel, Command::ClearCalibration, Command::Restart, Command::SetConfig];
                            let c = writes[rng.below(writes.len() as u64) as usize];
                            let payload: Vec<u8> = match c {
                                Command::SwitchLevel => vec![1],
                                Command::SetConfig => vec![7, 4, 0, 1, 0x86, 0xA0], // C-3 TX time 100 s
                                _ => vec![],
                            };
                            let key = ch.map(|c| <[u8; 16]>::try_from(c).unwrap());
                            let len = mgmt::build_request(&mut b, id.wrapping_add(1), c, &payload, key.as_ref().map(|k| (&SECRET, k))).unwrap();
                            b[..len].to_vec()
                        }
                        _ => {
                            let mut junk = vec![0u8; rng.below(40) as usize];
                            for x in junk.iter_mut() {
                                *x = rng.next() as u8;
                            }
                            junk
                        }
                    };
                    replies += r.mgmt(from, &d, now, &mut n).is_some() as u64;
                    mgmt_sent += 1;
                }
            }
        }
        // Every millisecond: the session watchdog, the key path's timers and the limits.
        if let Some(e) = r.session.tick(now, r.regs.watchdog_effective(), true) {
            r.events(&[e]);
            ends += matches!(e, Event::Ended { .. }) as u64;
        }
        r.key.tick(now, r.regs.keyed_timeout_ms, r.regs.tx_time_in_force(), &mut r.tx, &mut r.rf);
        let hostile = Sample { now_ms: now, fwd_mw: Some(500_000), rev_mw: Some(400_000), pa_temp_mc: Some(150_000), supply_mv: Some(30_000), current_ma: Some(60_000), ..Default::default() };
        let s = r.key.on_sample(hostile, rng.chance(500), &mut r.tx, &mut r.rf);
        assert_eq!((s.fault, s.cap_mw, s.lower_drive), (None, None, 0), "{now} ms: a pending limit acted");

        // The lock holds.
        assert_eq!((r.rf.keys, r.rf.elements, r.rf.atu_steps), (0, 0, 0), "{now} ms: the RF side was asked");
        assert!(r.key.keyed().is_none() && r.tx.keyed().is_none(), "{now} ms: keyed");
        assert_eq!(r.key.tx_state() & 1, 0, "{now} ms: TX_STATE bit 0");
        assert_eq!(r.tx.state(), ArmState::Disarmed, "{now} ms: the arm took with nothing calibrated");
        assert_eq!(r.key.atu_state(&r.tx), 5, "{now} ms: ATU_STATE");
        assert_eq!(r.key.limit_inhibit(), 0, "{now} ms: an inhibit from pending limits");
        // Counters only rise.
        let after = counters(&r);
        for (i, (a, b)) in after.iter().zip(&before).enumerate() {
            assert!(a >= b, "{now} ms: counter {i} went back from {b} to {a}");
        }
        before = after;
    }
    eprintln!("soak: starts {starts}, ends {ends}, hp {hp_sent}, regs {reg_writes}, mgmt {mgmt_sent}, replies {replies}, stale {}, resync {}, release {}", r.key.order.stale, r.key.order.resync, r.key.order.release);
    // The run covered what it claims to (so a change that starves a path shows here).
    assert!(starts > 3_000 && ends > 3_000 && hp_sent > 300_000 && reg_writes > 80_000 && mgmt_sent > 50_000 && replies > 60_000, "starts {starts}, ends {ends}, hp {hp_sent}, regs {reg_writes}, mgmt {mgmt_sent}, replies {replies}");
    assert!(r.key.order.stale > 300 && r.key.order.resync > 0, "the B11.6a paths ran: stale {}, resync {}", r.key.order.stale, r.key.order.resync);
}

#[test]
fn short_cnc_packets_from_the_owner_are_discarded_whole_before_the_key_path_b11_3() {
    // B11.3 through the p2 order (this model's cnc mirrors p2.rs): a High Priority or
    // DUC-specific packet shorter than its [P2] length from the running owner changes nothing in
    // the key path. Seen through the B11.6a order filter (three numbered packets engage numbered
    // mode) and the DUC settings (EER); the same packets at full length do act (the control).
    let o = HOSTS[0];
    let mut r = Radio::new();
    r.cnc(o, CnC::General, &general(true), 0);
    r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), 1);
    assert!(r.session.running());
    let before = r.session.short_discarded;
    // Three numbered run packets, cut to 10 bytes (bytes 0-5 intact: number, run, PTT).
    for n in 1..=3u32 {
        r.cnc(o, CnC::HighPriority, &hp(n, true, true, 0)[..10], 10 + n as u64);
    }
    assert!(!r.key.order.numbered(), "short packets never reached the order filter");
    assert!(r.key.keyed().is_none());
    // A DUC-specific packet with EER set (byte 5 bit 0), cut to 59 bytes.
    let mut duc = vec![0u8; 60];
    duc[5] = 0x01;
    r.cnc(o, CnC::DucSpecific, &duc[..59], 20);
    assert!(!r.key.duc().eer, "a short DUC-specific packet sets nothing");
    assert_eq!(r.session.short_discarded, before + 4, "each one counted");
    assert!(r.session.running(), "and the session runs on");
    // Control: the same packets at full length act.
    for n in 1..=3u32 {
        r.cnc(o, CnC::HighPriority, &hp(n, true, false, 0), 30 + n as u64);
    }
    assert!(r.key.order.numbered());
    r.cnc(o, CnC::DucSpecific, &duc, 40);
    assert!(r.key.duc().eer);
    assert_eq!(r.session.short_discarded, before + 4);
}

#[test]
fn short_and_stale_packets_together_feed_no_watchdog_and_each_is_counted_where_it_belongs() {
    // L1 and L2 together, through the p2 order of this model's cnc: a short packet is discarded
    // whole first (B11.3), never seen by the order filter; a stale full-length packet goes to the
    // key path alone (B11.6a). Neither feeds the session watchdog (B5.6) nor stops anything, so
    // with only those arriving the session ends 1 s after the last packet acted on. Each is a
    // discard of 1027 (B11.1: drop_1027, copied as net.rs does) beside its own counter
    // (short_discarded, hp_stale). Four stale ones at most: a fifth in a row resynchronises and is
    // acted on (B11.6a), so a stale stop then would stop the session, rightly.
    let o = HOSTS[0];
    let mut r = Radio::new();
    r.cnc(o, CnC::General, &general(true), 0);
    for n in 1..=4u32 {
        r.cnc(o, CnC::HighPriority, &hp(n, true, false, 0), n as u64 * 10);
    }
    assert!(r.key.order.numbered() && r.session.running());
    r.copy_counters();
    let (short0, stale0, drop0) = (r.session.short_discarded, r.key.order.stale, r.server.stats.drop_port[3]);
    // After the last packet acted on (40 ms): at 190, 440, 690 and 940 ms a short packet with a
    // newer number and a stale one numbered 2, run and stop alternating.
    for (i, t) in [190u64, 440, 690, 940].into_iter().enumerate() {
        let run = i % 2 == 0;
        r.cnc(o, CnC::HighPriority, &hp(100 + t as u32, run, false, 0)[..10], t);
        r.cnc(o, CnC::HighPriority, &hp(2, run, false, 0), t + 1);
        r.copy_counters();
        assert!(r.session.running(), "nothing stops it at {t}");
        assert_eq!(r.session.tick(t + 2, true, true), None, "the watchdog runs on at {t}");
    }
    // The watchdog counts from 40 ms: the session ends at 1040 ms, not later.
    assert_eq!(r.session.tick(1_039, true, true), None);
    assert!(matches!(r.session.tick(1_040, true, true), Some(Event::Ended { reason: g7250_radio::session::EndReason::Watchdog, .. })));
    // Counted where each belongs: four short ones (none reached the order filter, so the stale
    // count is exactly the four number-2 copies), and drop_1027 holds both kinds.
    assert_eq!(r.session.short_discarded - short0, 4);
    assert_eq!(r.session.short_by_port, [0, 0, 0, 4]);
    assert_eq!(r.key.order.stale - stale0, 4);
    assert_eq!(r.server.stats.hp_stale - stale0, 4);
    assert_eq!(r.server.stats.drop_port[3] - drop0, 8);
    // Short packets on the other ports count on theirs.
    r.cnc(o, CnC::General, &general(true)[..59], 1_100);
    r.cnc(o, CnC::DdcSpecific, &[0u8; 100], 1_101);
    r.cnc(o, CnC::DucSpecific, &[0u8; 59], 1_102);
    r.copy_counters();
    assert_eq!(r.session.short_by_port, [1, 1, 1, 4]);
    assert_eq!(&r.server.stats.drop_port[1..4], &[1, 1, drop0 + 8]);
}

#[test]
fn a_flood_from_another_host_to_every_port_moves_the_session_watchdog_not_by_a_millisecond_t_a3_13() {
    // T-A3-13, the part a host test can show (A3; B5.6): what the firmware decides under a
    // flood, not how fast the board runs (the emulator's run of T-A3-13). Another host sends, every
    // millisecond, a short packet to each C&C port (discarded whole, B11.3, so no takeover,
    // B5.7), register writes (an arm, a fault clear, a limit, a read) and management requests
    // and junk. None of it feeds the session watchdog: with the owner's last packet at 40 ms the
    // session ends at 1040 ms, not later, and the owner stays the owner until then. The keyed
    // timeout and the limit actions are the key path's, with the lock closed here; the key path
    // never sees a packet of another host at all (cnc above, as p2.rs).
    let o = HOSTS[0];
    let x = HOSTS[1];
    let mut r = Radio::new();
    let mut n = 0u8;
    r.cnc(o, CnC::General, &general(true), 0);
    for t in [10u64, 20, 30, 40] {
        r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), t);
    }
    assert_eq!(r.session.owner(), Some(o));
    let mut b = [0u8; 1000];
    let id_len = mgmt::build_request(&mut b, 7, Command::Identify, &[], None).unwrap();
    let identify = b[..id_len].to_vec();
    let mut flooded = 0u64;
    for now in 41..2_000u64 {
        if r.session.running() {
            r.cnc(x, CnC::General, &general(true)[..59], now);
            r.cnc(x, CnC::DdcSpecific, &[0u8; 100], now);
            r.cnc(x, CnC::DucSpecific, &[0u8; 59], now);
            r.cnc(x, CnC::HighPriority, &hp(0, true, true, 1)[..10], now);
            let token = r.tx.token();
            r.registers(x, &[(addr::TX_ARM, token ^ g7250_safety::tx::ARM_MAGIC), (addr::FAULT_CLEAR, 1), (addr::KEYED_TIMEOUT, 2_000), (addr::CAP_REQUEST, 1)], now);
            r.mgmt(x, &identify, now, &mut n);
            r.mgmt(x, &[0xA5; 17], now, &mut n);
            flooded += 1;
            assert_eq!(r.session.owner(), Some(o), "{now} ms: no takeover by the flood");
        }
        let e = r.session.tick(now, r.regs.watchdog_effective(), true);
        if now < 1_040 {
            assert_eq!(e, None, "{now} ms: the watchdog ended early");
        } else if now == 1_040 {
            assert!(matches!(e, Some(Event::Ended { reason: g7250_radio::session::EndReason::Watchdog, .. })), "1040 ms: the watchdog ends the session, not later: {e:?}");
            r.events(&[e.unwrap()]);
        }
        r.key.tick(now, r.regs.keyed_timeout_ms, r.regs.tx_time_in_force(), &mut r.tx, &mut r.rf);
    }
    assert!(!r.session.running());
    assert_eq!(flooded, 1_000, "the flood ran from 41 ms to 1040 ms, the last one before the tick that ends the session");
    assert_eq!(r.regs.keyed_timeout_ms, 500, "a non-owner's KEYED_TIMEOUT write changes nothing");
    assert_eq!((r.rf.keys, r.tx.state()), (0, ArmState::Disarmed), "a non-owner's arm never takes");
}

/// A complete calibration set (simulated values), so that the core arms and the key path keys.
fn calibrated() -> g7250_safety::tx::Measured {
    g7250_safety::tx::Measured {
        bias_words: Some([0, 0, 0]),
        drive_map: Some(()),
        power_detector: Some(()),
        swr_limits: Some(()),
        temperature: Some(()),
        supply: Some(()),
        rf_off: Some(()),
        tr_timing: Some(()),
        underrun_ms: Some(50),
        reset_ram_kept: Some(()),
        atu: None,
    }
}

impl Radio {
    /// The lock open: a calibrated core, armed, PA enable set in the key path (General byte 58 as
    /// the board gives it) and the bands open as at start.
    fn armed() -> Self {
        let mut r = Radio::new();
        r.tx = TxCore::new(1, &calibrated());
        let v = r.tx.token() ^ g7250_safety::tx::ARM_MAGIC;
        let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
        assert_eq!(r.tx.write_tx_arm(v, &a, &mut r.rf), g7250_safety::tx::ArmOutcome::Armed);
        r.key.set_closed_bands(0);
        r.key.pa_enable(true, &mut r.tx, &mut r.rf);
        r
    }

    /// One millisecond of the flood of the test above from host `x`: a short packet to each C&C
    /// port, register writes, a management request and junk.
    fn flood(&mut self, x: Addr, now: u64, identify: &[u8], n: &mut u8) {
        self.cnc(x, CnC::General, &general(true)[..59], now);
        self.cnc(x, CnC::DdcSpecific, &[0u8; 100], now);
        self.cnc(x, CnC::DucSpecific, &[0u8; 59], now);
        self.cnc(x, CnC::HighPriority, &hp(0, true, true, 1)[..10], now);
        let token = self.tx.token();
        self.registers(x, &[(addr::TX_ARM, token ^ g7250_safety::tx::ARM_MAGIC), (addr::FAULT_CLEAR, 1), (addr::KEYED_TIMEOUT, 2_000), (addr::CAP_REQUEST, 1)], now);
        self.mgmt(x, identify, now, n);
        self.mgmt(x, &[0xA5; 17], now, n);
    }
}

fn identify_request() -> Vec<u8> {
    let mut b = [0u8; 1000];
    let len = mgmt::build_request(&mut b, 7, Command::Identify, &[], None).unwrap();
    b[..len].to_vec()
}

#[test]
fn under_a_flood_to_every_port_the_keyed_timeout_unkeys_on_time_with_the_lock_open_t_a3_13() {
    // T-A3-13 (A3; B10.5): keyed by the owner's PTT with the lock open, the owner's last packet at
    // 40 ms, another host flooding every port each millisecond: the keyed timeout (500 ms) unkeys
    // at 541 ms, not later, with reason 2, and the arm stays.
    let (o, x) = (HOSTS[0], HOSTS[1]);
    let mut r = Radio::armed();
    let mut n = 0u8;
    let identify = identify_request();
    r.cnc(o, CnC::General, &general(true), 0);
    r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), 10);
    for t in [20u64, 30, 40] {
        r.cnc(o, CnC::HighPriority, &hp(0, true, true, 0), t);
    }
    assert_eq!(r.key.keyed(), Some(g7250_safety::tx::Source::Ptt), "the lock open: keyed");
    let mut unkeyed_at = None;
    for now in 41..=700u64 {
        if r.session.running() {
            r.flood(x, now, &identify, &mut n);
        }
        if let Some(e) = r.session.tick(now, r.regs.watchdog_effective(), true) {
            r.events(&[e]);
        }
        r.key.tick(now, r.regs.keyed_timeout_ms, r.regs.tx_time_in_force(), &mut r.tx, &mut r.rf);
        if unkeyed_at.is_none() && r.key.keyed().is_none() {
            unkeyed_at = Some(now);
        }
    }
    assert_eq!(unkeyed_at, Some(541), "500 ms after the last packet at 40 ms, not later");
    assert_eq!(r.key.tx_state() >> 16 & 0xFF, 2, "unkey reason 2, keyed timeout");
    assert_eq!((r.rf.keys, r.tx.state()), (1, ArmState::Armed), "one key; an unkey keeps the arm");
    assert_eq!(r.regs.keyed_timeout_ms, 500, "the flood's KEYED_TIMEOUT write changed nothing");
}

#[test]
fn under_a_flood_to_every_port_a_limit_unkeys_at_its_sample_with_the_lock_open_t_a3_13() {
    // T-A3-13 (A3; Table A3-2): keyed by the owner's PTT (its packets every 10 ms), another host
    // flooding every port each millisecond: the current row unkeys at the first sample above its
    // maximum (300 ms), not later, with reason 4 and its id, and the arm stays.
    use g7250_safety::limits::{id, Limits, Thresholds};
    let (o, x) = (HOSTS[0], HOSTS[1]);
    let mut r = Radio::armed();
    r.key.limits = Limits::new(Thresholds { current_ma: Some(23_000), ..Thresholds::PENDING });
    let mut n = 0u8;
    let identify = identify_request();
    r.cnc(o, CnC::General, &general(true), 0);
    r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), 10);
    r.cnc(o, CnC::HighPriority, &hp(0, true, true, 0), 20);
    assert!(r.key.keyed().is_some());
    for now in 21..=400u64 {
        if now % 10 == 0 {
            r.cnc(o, CnC::HighPriority, &hp(0, true, true, 0), now);
        }
        r.flood(x, now, &identify, &mut n);
        r.key.tick(now, r.regs.keyed_timeout_ms, r.regs.tx_time_in_force(), &mut r.tx, &mut r.rf);
        let ma = if now < 300 { 23_000 } else { 23_001 };
        r.key.on_sample(Sample { now_ms: now, current_ma: Some(ma), ..Default::default() }, false, &mut r.tx, &mut r.rf);
        assert_eq!(r.key.keyed().is_some(), now < 300, "{now} ms");
    }
    assert_eq!(r.key.tx_state() >> 16, (id::CURRENT as u32) << 8 | 4, "reason 4 with the current's id");
    assert_eq!((r.rf.keys, r.tx.state()), (1, ArmState::Armed));
}

#[test]
fn a_truncated_high_priority_packet_with_ptt_set_does_not_key_an_armed_radio_t_b11_02() {
    // T-B11-02 (B11.3): with a calibrated core (a complete Measured, as the regmap tests build it;
    // no new seam) armed and a board that keys when asked, a High Priority packet cut short with
    // PTT set does not key; the same edge at full length does (the control).
    let complete = calibrated();
    let o = HOSTS[0];
    let mut r = Radio::new();
    r.tx = TxCore::new(1, &complete);
    r.cnc(o, CnC::General, &general(true), 0);
    r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), 1);
    r.key.pa_enable(true, &mut r.tx, &mut r.rf);
    let v = r.tx.token() ^ g7250_safety::tx::ARM_MAGIC;
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    assert_eq!(r.tx.write_tx_arm(v, &a, &mut r.rf), g7250_safety::tx::ArmOutcome::Armed);
    r.key.arm_confirmed(10);
    r.cnc(o, CnC::HighPriority, &hp(0, true, false, 0), 20);
    // PTT set, the packet cut to 10 bytes: discarded whole, no key.
    r.cnc(o, CnC::HighPriority, &hp(0, true, true, 0)[..10], 30);
    assert!(r.key.keyed().is_none(), "a truncated packet does not key");
    assert_eq!(r.tx.state(), ArmState::Armed, "and the arm stands");
    // Control: the edge at full length keys.
    r.cnc(o, CnC::HighPriority, &hp(0, true, true, 0), 40);
    assert!(r.key.keyed().is_some(), "the full packet keys (the control)");
}
