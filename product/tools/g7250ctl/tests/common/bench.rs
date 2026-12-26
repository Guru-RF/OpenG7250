// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A fake radio on a fake bench, for the radio-day rehearsal (tests/radio_day.rs). Not a model
//! of the G7250: it answers only what the measure commands ask, and its words follow the bench
//! state the test sets, so that the operator's typed readings and the radio's words agree.
//!
//! - Management (7251): IDENTIFY with a serial, GET_CHALLENGE, the calibration set (GET, SET
//!   with the HMAC checked against `SECRET`, CLEAR; the set id is the SHA-256 of the SET
//!   payload) and END_WRITE_SESSION.
//! - P2: discovery (1024), the record (7250: TX implemented and calibrated, DDC0 at 48 and
//!   96 ksps, one TX range 7.0-7.2 MHz at 100 W), the arm, the state registers, High Priority
//!   status every 20 ms while a session runs, and DDC0 while it is enabled.
//! - The laws: supply word = V / C × N; forward word = √W / K_FWD × N while keyed, W from the
//!   drive (`power_mw`); reverse word = √W_r / K_REV × N, W_r from `reflected_mw` (W / 9 into
//!   25 or 100 ohm, W / 10⁴ into 50); a peak detector (a two-tone key reads as CW at the same
//!   amplitude); the DDC0 tone at the generator's offset from DDC0, at generator dBm - FS_DBM
//!   dBFS.

use std::f64::consts::PI;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use g7250_proto::discovery::{self, Identity, Port1024, Status as DStatus};
use g7250_proto::mgmt::{self, auth, Command, Incoming, Status};
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::Radio;

pub const SECRET: [u8; 32] = [0x5a; 32];
pub const N: f64 = 4000.0;
/// Supply: full scale reads 20 V.
pub const C: f64 = 20.0;
/// c1 / √c2 of the forward and reverse detectors.
pub const K_FWD: f64 = 2.0;
pub const K_REV: f64 = 1.6;
/// The level at ADC full scale.
pub const FS_DBM: f64 = -53.0;
pub const BAND: (u64, u64, u32) = (7_000_000, 7_200_000, 1000);

/// Forward power at a drive level: 100 W at 255, square law.
pub fn power_mw(drive: u8) -> f64 {
    100_000.0 * (drive as f64 / 255.0).powi(2)
}

/// Reflected power into a load, from the forward power.
pub fn reflected_mw(fwd_mw: f64, load_ohm: u32) -> f64 {
    if load_ohm == 50 { fwd_mw * 1e-4 } else { fwd_mw / 9.0 }
}

/// What the test sets on the bench.
#[derive(Clone, Copy, Debug)]
pub struct Bench {
    pub supply_mv: u32,
    /// Generator frequency and level at the antenna port, if on.
    pub generator: Option<(u64, f64)>,
    pub load_ohm: u32,
    /// The build: a product build refuses a P-RX-2 candidate with 48; a prx2-candidate test
    /// build takes it into RAM (fw/v2 calset.rs).
    pub product_build: bool,
    /// The FPGA bus permit: DDC0 is offered only with it and a P-RX-2 (stored or candidate).
    pub gate_open: bool,
    /// The highest LIMIT_FWD_POWER the radio takes; above it the write gets LOOSER_LIMIT and the
    /// value in force stays.
    pub fwd_limit_max_mw: u32,
    /// Another host's P2 session runs (IDENTIFY tag 14 names its owner).
    pub other_owner: bool,
    /// How long after a stop (run clear) the radio still counts the session as running: a
    /// calibration write in that time gets 57.
    pub session_end_ms: u64,
    /// A build that stores a candidate as an ordinary set (a build without the candidate route
    /// that still takes the source): the stored id changes.
    pub stores_candidate: bool,
    /// The record's tlm_count (fw/v2: 3, with the descriptors of PA temperature 0, PA current
    /// and SWR).
    pub tlm_count: u32,
    /// The record has a second tx_band entry, 50-54 MHz at 0 W (0079: until P-PWR-2).
    pub band50: bool,
    /// IDENTIFY tag 23: 1 slot A, 2 slot B.
    pub running_slot: u8,
    /// IDENTIFY tag 10: 0 normal, 1 trial boot.
    pub update_state: u8,
    /// UPDATE_STATUS state: 0 idle, 1 receiving.
    pub update_status: u8,
    /// P2 discovery byte 23: non-zero in a measurement build (0105).
    pub beta: bool,
}

impl Bench {
    /// A test build on an open bus gate, at 13.8 V, nothing on the antenna port but 50 ohm.
    pub fn test_build() -> Bench {
        Bench { supply_mv: 13_800, generator: None, load_ohm: 50, product_build: false, gate_open: true, fwd_limit_max_mw: 100_000, other_owner: false, session_end_ms: 0, stores_candidate: false, tlm_count: 3, band50: false, running_slot: 2, update_state: 0, update_status: 0, beta: true }
    }
}

/// The source of a P-RX-2 candidate (fw/v2).
const CANDIDATE: &[u8] = b"p-rx-2-candidate";

/// A SET_CALIBRATION payload's source and entry ids.
fn set_of(p: &[u8]) -> Option<(Vec<u8>, Vec<String>)> {
    use g7250_proto::mgmt::payload;
    let head = payload::parse_set_calibration(p).ok()?;
    let ids = payload::calibration_entries(head.entries).map(|e| e.map(|(k, _)| String::from_utf8_lossy(k).into_owned())).collect::<Result<Vec<_>, _>>().ok()?;
    Some((head.source.to_vec(), ids))
}

/// DDC0 is offered: the bus permit and a P-RX-2, stored or candidate (fw/v2 p2.rs).
fn offered(r: &RadioState, b: &Bench) -> bool {
    b.gate_open && (r.candidate.is_some() || r.calibration.as_deref().and_then(set_of).is_some_and(|(_, ids)| ids.iter().any(|i| i == "P-RX-2")))
}

#[derive(Default)]
struct RadioState {
    client: Option<SocketAddr>,
    running: bool,
    ptt: bool,
    drive: u8,
    ddc0_hz: f64,
    ddc_enabled: bool,
    ddc_ksps: u16,
    arm: u32,
    calibration: Option<Vec<u8>>,
    /// Until when a stopped session still counts as running (57 to a calibration write).
    ends_at: Option<std::time::Instant>,
    /// A P-RX-2 candidate in RAM: until the next calibration write (fw/v2).
    candidate: Option<Vec<u8>>,
    challenge: [u8; 16],
}

pub struct BenchFake {
    pub radio: Radio,
    pub bench: Arc<Mutex<Bench>>,
    /// Every register address written to 7250 (a read of a read-only one is a write).
    pub asked: Arc<Mutex<Vec<u16>>>,
    /// The radio's log (A1.7), its sequence the index; READ_LOG answers from it. It starts with
    /// the start entry of a power-on.
    pub log: Arc<Mutex<Vec<String>>>,
}

fn record(ddc0: bool, tlm_count: u32, band50: bool) -> Vec<(u16, u32)> {
    // To 0xCE, the record's end on fw/v2 (207 registers).
    let len = 0xCFu32;
    let mut v: Vec<(u16, u32)> = (0..len)
        .map(|a| {
            let x = match a {
                0 => 0x4737_3235,
                1 => 0x0001_0001,
                2 => len,
                0x0C => 0b10 | ddc0 as u32,
                0x10 => 0b11,
                0x20 => 0b1_0010,
                0x21 => 1 + band50 as u32,
                0x22 => BAND.0 as u32,
                0x23 => BAND.1 as u32,
                0x24 => BAND.2 << 16 | 250,
                0x25 if band50 => 50_000_000,
                0x26 if band50 => 54_000_000,
                0xB9 => 0x7FF,
                // tlm_desc as fw/v2 has it: PA temperature 0, PA current, SWR.
                0xBE => tlm_count,
                0xBF => 0x0300 << 16 | 100,
                0xC1 => 0x0304 << 16 | 100,
                0xC3 => 0x0306 << 16 | 100,
                _ => 0,
            };
            (a as u16, x)
        })
        .collect();
    v.insert(0, (regs::CAP_REQUEST, 1));
    v
}

/// IDENTIFY of the radio with its secret set: as `identify_payload`, with a serial, tag 11 (secret
/// set) 1 and tag 14 the owner: another host, the session's client while one runs, else zeros.
fn identify(b: &Bench, client: Option<SocketAddr>) -> Vec<u8> {
    let other_owner = b.other_owner;
    let base = super::identify_payload(0xaa, 1000);
    let mut p = Vec::new();
    let mut i = 0;
    while i + 2 <= base.len() {
        let (t, n) = (base[i], base[i + 1] as usize);
        let v = &base[i + 2..i + 2 + n];
        match t {
            14 if other_owner => p.extend([14, 6, 192, 168, 1, 10, 0xC3, 0x50]),
            14 if client.is_some() => {
                let c = client.unwrap();
                let IpAddr::V4(ip) = c.ip() else { unreachable!() };
                p.extend([14, 6]);
                p.extend(ip.octets());
                p.extend(c.port().to_be_bytes());
            }
            14 => p.extend([14, 6, 0, 0, 0, 0, 0, 0]),
            23 => p.extend([23, 1, b.running_slot]),
            _ => p.extend([&[t, n as u8][..], v].concat()),
        }
        i += 2 + n;
    }
    p.extend([11, 1, 1]);
    p.extend([10, 1, b.update_state]);
    p.extend([3, 9]);
    p.extend(b"7250-0042");
    p
}

fn word(x: f64) -> u16 {
    x.round().clamp(0.0, 65_535.0) as u16
}

pub fn bench_fake(start: Bench) -> BenchFake {
    const PORTS: [u16; 8] = [1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251];
    let (offset, socks) = (0..200u32)
        .find_map(|i| {
            let offset = 22_000 + ((std::process::id().wrapping_mul(7919).wrapping_add(i * 389)) % 20_000) as u16;
            let s: Result<Vec<_>, _> = PORTS.iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
            s.ok().map(|s| (offset, s))
        })
        .expect("no free port set");
    let bench = Arc::new(Mutex::new(start));
    let st = Arc::new(Mutex::new(RadioState::default()));
    let find = |p: u16| socks[PORTS.iter().position(|x| *x == p).unwrap()].try_clone().unwrap();
    let (regs_out, status_out, ddc_out) = (find(port::REGISTERS), find(port::HP_STATUS), find(port::DDC0_IQ));
    let alive = Arc::new(AtomicBool::new(true));
    let asked: Arc<Mutex<Vec<u16>>> = Arc::new(Mutex::new(Vec::new()));
    let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec!["start after power-on: log kept".to_string()]));

    for (p, s) in PORTS.iter().copied().zip(socks.iter().map(|s| s.try_clone().unwrap())) {
        let (st, regs_out, bench, asked, log) = (st.clone(), regs_out.try_clone().unwrap(), bench.clone(), asked.clone(), log.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                let d = buf[..n].to_vec();
                let mut r = st.lock().unwrap();
                match p {
                    1024 if discovery::classify(&d, from.port()) == Port1024::Discovery => {
                        let id = Identity { mac: [0x02, 0, 0, 0, 0, 0xaa], fw_major: 0, fw_minor: 1, beta: bench.lock().unwrap().beta, num_ddc: 1 };
                        let _ = s.send_to(&discovery::reply(&id, DStatus::Available), from);
                    }
                    port::DDC_SPECIFIC if n > 19 => {
                        r.ddc_enabled = d[7] & 1 == 1;
                        r.ddc_ksps = u16::from_be_bytes([d[18], d[19]]);
                    }
                    port::HIGH_PRIORITY if n >= 346 => {
                        let was = r.running;
                        r.client = Some(from);
                        if was && d[4] & 1 == 0 {
                            r.ends_at = Some(std::time::Instant::now() + Duration::from_millis(bench.lock().unwrap().session_end_ms));
                        }
                        r.running = d[4] & 1 == 1;
                        r.ptt = d[4] & 2 != 0 && r.arm & 0xF == 1;
                        r.drive = d[345];
                        r.ddc0_hz = packets::phase_hz(u32::from_be_bytes([d[9], d[10], d[11], d[12]])) as f64;
                        if r.running && !was {
                            let _ = regs_out.send_to(&packets::registers(0, &[(regs::TX_ARM_TOKEN, 0x1234_0001)]), from);
                        }
                    }
                    port::REGISTERS => {
                        let b = *bench.lock().unwrap();
                        let ddc0 = offered(&r, &b);
                        let rec = record(ddc0, b.tlm_count, b.band50);
                        let mut out = Vec::new();
                        for (a, v) in packets::parse_registers(&d) {
                            asked.lock().unwrap().push(a);
                            match a {
                                regs::CAP_REQUEST => {
                                    let _ = s.send_to(&packets::registers(0, &rec), from);
                                }
                                regs::TX_ARM if v == 0x1234_0001 ^ regs::ARM_MAGIC => {
                                    r.arm = ((r.arm >> 24) + 1) << 24 | 1;
                                    out.push((regs::TX_ARM_STATE, r.arm));
                                }
                                regs::TX_ARM => {
                                    r.arm &= 0xFF00_0000;
                                    out.push((regs::TX_ARM_STATE, r.arm));
                                }
                                regs::LIMIT_FWD_POWER if v > b.fwd_limit_max_mw => {
                                    out.push((a, b.fwd_limit_max_mw));
                                    out.push((regs::WRITE_STATUS, (a as u32) << 16 | 5));
                                }
                                regs::TX_MODE_CLASS | regs::LIMIT_TX_TIME | regs::LIMIT_FWD_POWER => out.push((a, v)),
                                // Registers fw/v2 does not have: the value 0 and UNKNOWN_ADDRESS.
                                0x0301..=0x0303 | 0x0305 => {
                                    out.push((a, 0));
                                    out.push((regs::WRITE_STATUS, (a as u32) << 16 | 1));
                                }
                                _ if regs::is_read_only(a) => {
                                    let v = match a {
                                        regs::STREAM_STATUS => match (r.ddc_enabled, ddc0) {
                                            (true, true) => 0x80,
                                            (true, false) => 2,
                                            _ => 1,
                                        },
                                        regs::TX_STATE => (r.ptt as u32) | 1 << 16,
                                        regs::TX_ARM_STATE => r.arm,
                                        regs::SAFETY_STATE | regs::FAULT_CODE | regs::LIMIT_STATUS => 0,
                                        a if a < 0xCF => rec.iter().find(|x| x.0 == a).map(|x| x.1).unwrap_or(0),
                                        _ => 0,
                                    };
                                    out.push((a, v));
                                    out.push((regs::WRITE_STATUS, (a as u32) << 16 | 2));
                                }
                                _ => out.push((a, v)),
                            }
                        }
                        if !out.is_empty() {
                            let _ = s.send_to(&packets::registers(0, &out), from);
                        }
                    }
                    7251 => {
                        let Incoming::Request(q) = mgmt::check(&d) else { continue };
                        let cmd = q.command.unwrap();
                        let id = q.header.request_id;
                        let authed_ok = q.trailer.is_some_and(|t| auth::verify(&SECRET, &r.challenge, q.signed, t));
                        let (status, payload): (Status, Vec<u8>) = match cmd {
                            Command::Identify => (Status::Ok, identify(&bench.lock().unwrap(), r.client.filter(|_| r.running))),
                            Command::GetChallenge => {
                                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
                                r.challenge = auth::sha256(&t.to_be_bytes())[..16].try_into().unwrap();
                                (Status::Ok, r.challenge.to_vec())
                            }
                            Command::GetCalibration => (Status::Ok, match &r.calibration {
                                None => vec![0; 32],
                                Some(p) => [auth::sha256(p).to_vec(), p.clone()].concat(),
                            }),
                            Command::SetCalibration | Command::ClearCalibration | Command::EndWriteSession if !authed_ok => (Status::from_u16(32).unwrap_or(Status::Malformed), vec![]),
                            Command::SetCalibration if r.running || r.ends_at.is_some_and(|t| std::time::Instant::now() < t) => (Status::P2SessionRuns, vec![]),
                            Command::SetCalibration => match set_of(q.payload) {
                                // A candidate: P-RX-2 alone, into RAM; a product build refuses it.
                                Some((src, _)) if src == CANDIDATE && bench.lock().unwrap().stores_candidate => {
                                    r.calibration = Some(q.payload.to_vec());
                                    (Status::Ok, [auth::sha256(q.payload).to_vec(), vec![0]].concat())
                                }
                                Some((src, ids)) if src == CANDIDATE => {
                                    if bench.lock().unwrap().product_build || ids != ["P-RX-2"] {
                                        (Status::InvalidConfig, vec![])
                                    } else {
                                        r.candidate = Some(q.payload.to_vec());
                                        (Status::Ok, [auth::sha256(q.payload).to_vec(), vec![0]].concat())
                                    }
                                }
                                Some(_) => {
                                    r.calibration = Some(q.payload.to_vec());
                                    r.candidate = None;
                                    (Status::Ok, [auth::sha256(q.payload).to_vec(), vec![0]].concat())
                                }
                                None => (Status::InvalidConfig, vec![]),
                            },
                            Command::ClearCalibration => {
                                r.calibration = None;
                                r.candidate = None;
                                (Status::Ok, vec![])
                            }
                            Command::EndWriteSession => (Status::Ok, vec![]),
                            Command::ReadLog => {
                                let from = q.payload.get(..4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).unwrap_or(0);
                                let mut p = vec![0u8; 1400];
                                let mut n = 0;
                                for (seq, text) in log.lock().unwrap().iter().enumerate().skip(from as usize) {
                                    let e = g7250_proto::mgmt::payload::LogEntry { seq: seq as u32, uptime_ms: 1000 * seq as u32, text: text.as_bytes() };
                                    match e.encode(&mut p[n..]) {
                                        Some(k) => n += k,
                                        None => break,
                                    }
                                }
                                p.truncate(n);
                                (Status::Ok, p)
                            }
                            Command::UpdateStatus => (Status::Ok, g7250_proto::mgmt::payload::UpdateStatus { state: bench.lock().unwrap().update_status, received: 0, count: 0, sectors_written: 0 }.encode().to_vec()),
                            _ => (Status::UnknownCommand, vec![]),
                        };
                        let mut out = [0u8; 1500];
                        if let Ok(n) = mgmt::build_reply(&mut out, id, cmd as u16, status, &payload) {
                            let _ = s.send_to(&out[..n], from);
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    // High Priority status every 20 ms while a session runs: the words follow the bench.
    {
        let (st, bench, alive) = (st.clone(), bench.clone(), alive.clone());
        thread::spawn(move || {
            let mut seq = 0u32;
            let mut jitter = 0i32;
            while alive.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(20));
                let (to, ptt, drive) = {
                    let r = st.lock().unwrap();
                    match (r.running, r.client) {
                        (true, Some(c)) => (c, r.ptt, r.drive),
                        _ => continue,
                    }
                };
                let b = *bench.lock().unwrap();
                jitter = (jitter + 1) % 3;
                let fwd = if ptt { power_mw(drive) } else { 0.0 };
                let rev = reflected_mw(fwd, b.load_ohm);
                let mut p = vec![0u8; 60];
                p[0..4].copy_from_slice(&seq.to_be_bytes());
                seq += 1;
                let put = |p: &mut Vec<u8>, at: usize, w: u16| p[at..at + 2].copy_from_slice(&w.to_be_bytes());
                put(&mut p, 14, word((fwd / 1000.0).sqrt() / K_FWD * N));
                put(&mut p, 22, word((rev / 1000.0).sqrt() / K_REV * N));
                put(&mut p, 6, word((fwd / 1000.0).sqrt() * N / 10.0));
                put(&mut p, 49, word(b.supply_mv as f64 / 1000.0 / C * N + (jitter - 1) as f64));
                put(&mut p, 39, 1000);
                let _ = status_out.send_to(&p, to);
            }
        });
    }

    // DDC0 while enabled: the generator's tone, 238 samples a packet, one packet a millisecond.
    {
        let (st, bench, alive) = (st.clone(), bench.clone(), alive.clone());
        thread::spawn(move || {
            let (mut seq, mut n) = (0u32, 0u64);
            while alive.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(1));
                let (to, ksps, ddc0) = {
                    let r = st.lock().unwrap();
                    let on = offered(&r, &bench.lock().unwrap());
                    match (r.running && r.ddc_enabled && on, r.client) {
                        (true, Some(c)) => (c, r.ddc_ksps.max(48), r.ddc0_hz),
                        _ => continue,
                    }
                };
                let g = bench.lock().unwrap().generator;
                let mut d = vec![0u8; 16];
                d[0..4].copy_from_slice(&seq.to_be_bytes());
                d[12..14].copy_from_slice(&24u16.to_be_bytes());
                d[14..16].copy_from_slice(&238u16.to_be_bytes());
                for _ in 0..238 {
                    let (i, q) = match g {
                        Some((hz, dbm)) => {
                            let a = 10f64.powf((dbm - FS_DBM) / 20.0) * 8_388_607.0;
                            let ph = 2.0 * PI * (hz as f64 - ddc0) * n as f64 / (ksps as f64 * 1e3);
                            ((a * ph.cos()) as i32, (a * ph.sin()) as i32)
                        }
                        None => (0, 0),
                    };
                    d.extend(&i.to_be_bytes()[1..]);
                    d.extend(&q.to_be_bytes()[1..]);
                    n += 1;
                }
                let _ = ddc_out.send_to(&d, to);
                seq = seq.wrapping_add(1);
            }
        });
    }
    BenchFake { radio: Radio { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), offset }, bench, asked, log }
}
