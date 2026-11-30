// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Fuzzing of every receive parser with a fixed seed and a bounded count (B11; A1.4): no input
//! panics or reads past its buffer (Rust's bounds checks turn an overrun into a panic, so "no
//! panic" covers both), in debug and in release (`cargo test --release`; overflow checks off
//! there, so any arithmetic that relies on them shows as a wrong result, caught by the checks
//! below). Inputs are random bytes of random length and mutations of valid packets (bit flips,
//! cuts, extensions, header fields set to edge values).
//!
//! Parsers: port 1024 (discovery::classify, the General packet through the session), 1025-1027
//! (the session's DDC-specific, DUC-specific and High Priority packets, the key path's request
//! and DUC-settings parsers), 1029 (the DUC FIFO), 7250 (regmap pairs and the register map),
//! 7251 (mgmt::check, the whole management server, every payload decoder behind it), DHCP
//! replies and ARP frames.

use g7250_proto::mgmt::{self, payload, tlv, Command};
use g7250_proto::{dhcp, discovery, ipv4ll};
use g7250_radio::duc_fifo::DucFifo;
use g7250_radio::mgmt::{Ctx, NoUpdate, Server};
use g7250_radio::record::{build, Params};
use g7250_radio::regmap::{self, RegMap, WriteCtx};
use g7250_radio::session::{CnC, Session};
use g7250_safety::cw::DucSettings;
use g7250_safety::keypath::{KeyPath, Keyer, Requests};
use g7250_safety::tx::{ArmContext, KeyContext, MEASURED, TxCore};

/// Inputs per parser.
const N: usize = 20_000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let n = self.below(max as u64 + 1) as usize;
        (0..n).map(|_| self.next() as u8).collect()
    }
    /// A mutation of `seed`: bit flips, a cut, an extension, or an edge value at a random place.
    fn mutate(&mut self, seed: &[u8]) -> Vec<u8> {
        let mut v = seed.to_vec();
        for _ in 0..1 + self.below(4) {
            match self.below(5) {
                0 if !v.is_empty() => {
                    let i = self.below(v.len() as u64) as usize;
                    v[i] ^= 1 << self.below(8);
                }
                1 if !v.is_empty() => v.truncate(self.below(v.len() as u64) as usize),
                2 => {
                    let extra = self.bytes(64);
                    v.extend_from_slice(&extra);
                }
                3 if v.len() >= 4 => {
                    let i = self.below(v.len() as u64 - 3) as usize;
                    let edge = [0u32, 1, 0x7F, 0x80, 0xFF, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, u32::MAX][self.below(9) as usize];
                    v[i..i + 4].copy_from_slice(&edge.to_be_bytes());
                }
                _ if !v.is_empty() => {
                    let i = self.below(v.len() as u64) as usize;
                    v[i] = [0, 1, 0x7F, 0x80, 0xFF][self.below(5) as usize];
                }
                _ => {}
            }
        }
        v
    }
    /// Half random, half a mutation of one of `seeds`.
    fn input(&mut self, seeds: &[&[u8]], max: usize) -> Vec<u8> {
        if self.below(2) == 0 || seeds.is_empty() {
            self.bytes(max)
        } else {
            let s = seeds[self.below(seeds.len() as u64) as usize];
            self.mutate(s)
        }
    }
}

#[derive(Default)]
struct Rf {
    keys: u64,
}
impl g7250_safety::tx::RfActuator for Rf {
    fn unkey(&mut self) {}
}
impl Keyer for Rf {
    fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
        self.keys += 1;
        true
    }
    fn cw_element(&mut self, _on: bool) {}
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        None
    }
}

const HOSTS: [([u8; 4], u16); 3] = [([192, 168, 1, 5], 50000), ([192, 168, 1, 6], 50001), ([192, 168, 1, 5], 1024)];

#[test]
fn fuzz_port_1024_discovery_and_general() {
    let mut r = Rng(0x1024);
    let mut disc = vec![0u8; 60];
    disc[4] = 0x02;
    let mut general = vec![0u8; 60];
    general[37] = 0x08;
    let mut s = Session::new();
    for i in 0..N {
        let p = r.input(&[&disc, &general], 1500);
        let port = [discovery::PORT, 50000, 0][r.below(3) as usize];
        let _ = discovery::classify(&p, port);
        let _ = s.on_cnc(HOSTS[i % 3], CnC::General, &p, i as u64, r.below(10) != 0);
        let _ = s.tick(i as u64, r.below(2) == 0, true);
    }
}

#[test]
fn fuzz_ports_1025_1026_1027_through_the_session_and_the_key_path() {
    let mut r = Rng(0x1027);
    let mut hp = vec![0u8; 1444];
    hp[4] = 0x03;
    let ddc = vec![1u8; 1444];
    let duc = vec![0x8Fu8; 60];
    let mut s = Session::new();
    let mut tx = TxCore::new(1, &MEASURED);
    let mut k = KeyPath::new();
    let mut rf = Rf::default();
    let ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
    for i in 0..N {
        let kind = [CnC::DdcSpecific, CnC::DucSpecific, CnC::HighPriority, CnC::General][r.below(4) as usize];
        let p = r.input(&[&hp, &ddc, &duc], 1600);
        let now = i as u64;
        let _ = s.on_cnc(HOSTS[r.below(3) as usize], kind, &p, now, true);
        // The key path's own parsers on the same bytes, as p2.rs calls them.
        let _ = DucSettings::parse(&p);
        let _ = k.on_duc_specific(&p);
        k.on_high_priority(Requests::parse(&p), now, &mut tx, &ctx, &mut rf);
        k.tick(now, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!(rf.keys, 0, "the lock is closed whatever the bytes");
}

#[test]
fn fuzz_port_1029_duc_fifo() {
    let mut r = Rng(0x1029);
    let mut f = DucFifo::<20>::new();
    let good = vec![0x11u8; g7250_radio::duc_fifo::PACKET_LEN];
    for i in 0..N {
        let p = r.input(&[&good], 1600);
        let now = i as u64;
        match r.below(20) {
            0 => f.key(now, r.below(2) == 0),
            1 => f.unkey(),
            _ => {}
        }
        f.push(&p, now);
        f.consume(now);
        f.idle(now);
        assert!(f.len_packets() <= 20);
        let _ = f.silent_since(now.saturating_sub(5));
    }
}

#[test]
fn fuzz_port_7250_register_packets() {
    let mut r = Rng(0x7250);
    let mut m = RegMap::new(build(&Params { fw_version: 1, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None }));
    let mut tx = TxCore::new(1, &MEASURED);
    let mut k = KeyPath::new();
    let mut rf = Rf::default();
    let mut seed = vec![0u8, 0, 0, 1];
    for a in [regmap::addr::TX_ARM, regmap::addr::CAP_REQUEST, regmap::addr::FAULT_CLEAR, regmap::addr::ATU_TUNE, regmap::addr::LIMIT_SWR] {
        seed.extend_from_slice(&a.to_be_bytes());
        seed.extend_from_slice(&1u32.to_be_bytes());
    }
    for i in 0..N {
        let p = r.input(&[&seed], 1500);
        assert!(regmap::pairs(&p).count() <= p.len() / 6);
        let arm = ArmContext { run: r.below(2) == 0, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
        let key = KeyContext { freq_in_range: true, ..Default::default() };
        let mut c = WriteCtx { from_owner: r.below(2) == 0, busy: r.below(10) == 0, tx: &mut tx, rf: &mut rf, arm, key, path: &mut k, now: i as u64 };
        let a = m.handle(&p, &mut c);
        assert!(a.pairs.len() <= regmap::MAX_PAIRS);
        let mut out = [0u8; regmap::MAX_LEN];
        assert!(regmap::encode(i as u32, &a.pairs, &mut out) <= regmap::MAX_LEN);
    }
    assert_eq!(rf.keys, 0);
}

#[test]
fn fuzz_port_7251_management_requests() {
    let mut r = Rng(0x7251);
    let mut s = Server::new();
    let secret = [7u8; 32];
    let mut seeds: Vec<Vec<u8>> = Vec::new();
    for c in Command::ALL {
        let mut b = [0u8; 1000];
        let p: &[u8] = match c {
            Command::ReadLog => &[0, 0, 0, 0],
            Command::SwitchLevel | Command::UpdateActivate => &[1],
            Command::SetFirstSecret | Command::ChangeSecret => &[9; 32],
            Command::SetConfig => &[7, 4, 0, 1, 0x86, 0xA0],
            Command::SetCalibration => &[0, 0, 0, 1, 0],
            _ => &[],
        };
        let auth = c.needs_auth().then_some((&secret, &[1u8; 16]));
        let n = mgmt::build_request(&mut b, 5, c, p, auth).unwrap();
        seeds.push(b[..n].to_vec());
    }
    let seed_refs: Vec<&[u8]> = seeds.iter().map(|v| v.as_slice()).collect();
    let mut n8 = 0u8;
    for i in 0..N {
        let d = r.input(&seed_refs, 1100);
        let _ = mgmt::check(&d);
        let _ = mgmt::parse_reply(&d);
        let id = payload::Identify { model: b"G7250", ..Default::default() };
        let mut rng = |c: &mut [u8; 16]| {
            n8 = n8.wrapping_add(1);
            *c = [n8; 16];
            true
        };
        let mut up = NoUpdate;
        let mut ctx = Ctx {
            now_ms: i as u64,
            own_ip: [192, 168, 1, 20],
            own_mask: [255, 255, 255, 0],
            identify: &id,
            config: &[1, 1, 0],
            calibration: &[0u8; 37],
            rng: &mut rng,
            secret: (r.below(2) == 0).then_some(&secret),
            p2_session: r.below(2) == 0,
            armed: false,
            c3_lost: r.below(10) == 0,
            update: &mut up,
            prx2_candidates: false,
        };
        let mut out = [0u8; mgmt::MAX_REPLY];
        if let Some(n) = s.handle(HOSTS[r.below(3) as usize], &d, &mut ctx, &mut out) {
            assert!(n <= mgmt::MAX_REPLY);
            assert!(mgmt::parse_reply(&out[..n]).is_some(), "every reply parses");
        }
        let _ = s.take_effects();
    }
}

#[test]
fn fuzz_management_payload_decoders() {
    // Every decoder behind the management server and the host side, on random and mutated bytes.
    let mut r = Rng(0x9A71);
    let pkg = payload::Package { header_version: payload::PACKAGE_HEADER_VERSION, component: 1, hardware_id: payload::HARDWARE_ID_G7250, min_hw_revision: 0, version: payload::Version { major: 1, minor: 0, build: 1 }, length: 1000, sha256: [3; 32], signature_len: 0, target_slot: 2 };
    let begin = payload::update_begin(0, &pkg);
    let cal = [0u8, 0, 0, 1, 3, b'c', b'a', b'p', 6, b'P', b'-', b'R', b'X', b'-', b'2', 0, 2, 0, 5];
    let cfg = [1u8, 1, 0, 6, 1, 0, 7, 4, 0, 4, 0x93, 0xE0];
    for _ in 0..N {
        let p = r.input(&[&begin, &cal, &cfg, &pkg.encode()], 1100);
        let _ = payload::Identify::decode(&p);
        let _ = payload::Config::decode(&p);
        let _ = payload::Package::decode(&p);
        let _ = payload::parse_update_begin(&p);
        let _ = payload::Block::decode(&p);
        let _ = payload::UpdateStatus::decode(&p);
        let _ = payload::parse_switch_level(&p);
        let _ = payload::parse_set_calibration(&p);
        let _ = payload::calibration_entries(&p).take(200).count();
        let _ = payload::calibration_value(&p, "P-RX-2");
        let _ = payload::log_entries(&p).take(200).count();
        let _ = payload::stats(&p).take(200).count();
        let _ = tlv::iter(&p).take(200).count();
        let _ = tlv::valid(&p);
        for c in Command::ALL {
            let _ = payload::well_formed(c, &p);
        }
        let _ = g7250_radio::calset::rx_cal(&p);
    }
}

#[test]
fn fuzz_dhcp_replies_and_arp_frames() {
    let mut r = Rng(0xD4C9);
    let mac = [2, 0, 0, 0, 0x72, 0x50];
    let mut reply = vec![0u8; 240];
    reply[0] = 2;
    reply[1] = 1;
    reply[2] = 6;
    reply[4..8].copy_from_slice(&7u32.to_be_bytes());
    reply[28..34].copy_from_slice(&mac);
    reply[236..240].copy_from_slice(&[99, 130, 83, 99]);
    reply.extend_from_slice(&[53, 1, 5, 1, 4, 255, 255, 255, 0, 51, 4, 0, 0, 0, 16, 58, 4, 0, 0, 0, 8, 255]);
    let arp = ipv4ll::arp_request(mac, [169, 254, 1, 2], [169, 254, 1, 3]);
    for _ in 0..N {
        let p = r.input(&[&reply, &arp], 700);
        if let Some(rep) = dhcp::parse(&p, 7, mac) {
            let t = rep.timers();
            assert!(t.end == u64::MAX || (t.t1 <= t.t2 && t.t2 <= t.end), "{t:?}");
        }
        let _ = ipv4ll::arp_parse(&p);
    }
}
