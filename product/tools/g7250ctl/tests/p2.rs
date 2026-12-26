// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The P2 host client against a fake radio that listens on every radio port at an offset, as
//! emu's instance does: set-up order, keepalive, stop on drop, never PTT, register reads
//! without a session, demultiplexing by source port, the arm handshake.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use g7250ctl::p2::packets::{self, port, Signal};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{self, ArmResult, Carrier, Incoming, KeyPermit, Radio, Session, Setup};

const PORTS: [u16; 8] = [1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251];
const TOKEN: u32 = 0x1234_0001;
const OWNER_NONE: u32 = 0;
const OWNER_CALLER: u32 = 1;
const OWNER_OTHER: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArmAnswer {
    Accept,
    /// Accept, but first push the state as it was, as a push already on its way would arrive.
    StaleThenAccept,
    Reject(u8),
}

/// (radio port, datagram, time of receipt).
type Seen = Arc<Mutex<Vec<(u16, Vec<u8>, Instant)>>>;

struct Fake {
    radio: Radio,
    /// (radio port, datagram, time) of everything received.
    seen: Seen,
    /// What SAFETY_STATE reads (0 normal, 1 fault); a test may set it.
    safety: Arc<AtomicU32>,
    /// The fake's TX_ARM_STATE, pushed with every status packet; a test may set it.
    arm: Arc<AtomicU32>,
    /// Set: with the next High Priority packet the fake sends fw/v2's takeover notice, TX_ARM_STATE
    /// alone in three copies.
    notice: Arc<AtomicBool>,
    /// IDENTIFY's owner (tag 14): OWNER_NONE (no session), OWNER_CALLER (the session's host, the
    /// sender of the last High Priority packet, as a radio names it) or
    /// OWNER_OTHER (another host).
    owner: Arc<AtomicU32>,
    /// Set: DDC0 packets of 238 samples are sent to the session back to back, so its socket is
    /// never empty (DDC0 at a high rate).
    flood: Arc<AtomicBool>,
}

fn bind_all() -> (u16, Vec<UdpSocket>) {
    for _ in 0..50 {
        let offset = 20_000 + (std::process::id() as u16 % 20_000) + rand_u16() % 5_000;
        let socks: Result<Vec<_>, _> = PORTS.iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
        if let Ok(s) = socks {
            return (offset, s);
        }
    }
    panic!("no free port set");
}

fn rand_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(0);
    h.finish() as u16
}

fn fake(arm: ArmAnswer) -> Fake {
    fake_with(arm, 0x7FF)
}

/// A fake whose record field `status_fill` (0x00B9) reads `fill`.
fn fake_with(arm: ArmAnswer, fill: u32) -> Fake {
    let (offset, socks) = bind_all();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let by_port: Vec<(u16, UdpSocket)> = PORTS.iter().copied().zip(socks).collect();
    let find = |p: u16| by_port.iter().find(|s| s.0 == p).unwrap().1.try_clone().unwrap();
    let (hp_status, regs_out) = (find(port::HP_STATUS), find(port::REGISTERS));
    let ddc_out = find(port::DDC0_IQ);
    // One TX_ARM_STATE for the whole fake, as one radio has: every port's thread pushes the
    // same TX_ARM_STATE.
    let arm_state = Arc::new(AtomicU32::new(0));
    let safety = Arc::new(AtomicU32::new(0));
    let (notice, owner) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(OWNER_NONE)));
    let session: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
    let flood = Arc::new(AtomicBool::new(false));
    {
        let (flood, session, out) = (flood.clone(), session.clone(), ddc_out.try_clone().unwrap());
        thread::spawn(move || {
            let mut dd = vec![0u8; 16 + 238 * 6];
            dd[12..14].copy_from_slice(&24u16.to_be_bytes());
            dd[14..16].copy_from_slice(&238u16.to_be_bytes());
            loop {
                let to = *session.lock().unwrap();
                match to {
                    Some(to) if flood.load(Ordering::SeqCst) => {
                        for _ in 0..50 {
                            let _ = out.send_to(&dd, to);
                        }
                    }
                    _ => thread::sleep(Duration::from_millis(1)),
                }
            }
        });
    }
    for (p, s) in by_port {
        let session = session.clone();
        let arm_state = arm_state.clone();
        let safety = safety.clone();
        let (notice, owner) = (notice.clone(), owner.clone());
        let seen = seen.clone();
        let (hp_status, regs_out, ddc_out) = (hp_status.try_clone().unwrap(), regs_out.try_clone().unwrap(), ddc_out.try_clone().unwrap());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                let d = buf[..n].to_vec();
                seen.lock().unwrap().push((p, d.clone(), Instant::now()));
                match p {
                    port::HIGH_PRIORITY if d[4] & 1 == 1 => {
                        *session.lock().unwrap() = Some(from);
                        // Status, a token push and one DDC0 packet of two samples.
                        let mut st = vec![0u8; 60];
                        st[14..16].copy_from_slice(&777u16.to_be_bytes());
                        let _ = hp_status.send_to(&st, from);
                        let _ = regs_out.send_to(&packets::registers(0, &[(regs::TX_ARM_TOKEN, TOKEN), (regs::TX_ARM_STATE, arm_state.load(Ordering::SeqCst))]), from);
                        let mut dd = vec![0u8; 16];
                        dd[12..14].copy_from_slice(&24u16.to_be_bytes());
                        dd[14..16].copy_from_slice(&2u16.to_be_bytes());
                        dd.extend([0, 0, 1, 0xFF, 0xFF, 0xFF, 0, 0, 2, 0, 0, 3]);
                        let _ = ddc_out.send_to(&dd, from);
                        if notice.swap(false, Ordering::SeqCst) {
                            for _ in 0..3 {
                                let _ = regs_out.send_to(&packets::registers(0, &[(regs::TX_ARM_STATE, arm_state.load(Ordering::SeqCst))]), from);
                            }
                        }
                    }
                    7251 => {
                        use g7250_proto::mgmt::{self, payload::Identify, Incoming as M, Status};
                        if let M::Request(q) = mgmt::check(&d) {
                            let owner = match owner.load(Ordering::SeqCst) {
                                OWNER_CALLER => {
                                    let at = session.lock().unwrap().unwrap_or(from);
                                    let IpAddr::V4(ip) = at.ip() else { continue };
                                    (ip.octets(), at.port())
                                }
                                OWNER_OTHER => ([192, 168, 1, 10], 50000),
                                _ => ([0; 4], 0),
                            };
                            let i = Identify { model: b"G7250", owner, ..Default::default() };
                            let mut p = [0u8; 600];
                            let n = i.encode(&mut p).unwrap();
                            let mut out = [0u8; 1500];
                            if let Ok(m) = mgmt::build_reply(&mut out, q.header.request_id, q.header.command, Status::Ok, &p[..n]) {
                                let _ = s.send_to(&out[..m], from);
                            }
                        }
                    }
                    port::REGISTERS => {
                        let mut out = Vec::new();
                        for (a, v) in packets::parse_registers(&d) {
                            match a {
                                regs::TX_ARM if v == TOKEN ^ regs::ARM_MAGIC => match arm {
                                    ArmAnswer::Accept | ArmAnswer::StaleThenAccept => {
                                        if arm == ArmAnswer::StaleThenAccept {
                                            let stale = packets::registers(0, &[(regs::TX_ARM_STATE, arm_state.load(Ordering::SeqCst))]);
                                            let _ = regs_out.send_to(&stale, from);
                                        }
                                        let v = ((arm_state.load(Ordering::SeqCst) >> 24) + 1) << 24 | 1;
                                        arm_state.store(v, Ordering::SeqCst);
                                        out.push((regs::TX_ARM_STATE, v));
                                    }
                                    // The reject reason stays in [15:8] (Table B8-2), so later pushes carry it.
                                    ArmAnswer::Reject(r) => {
                                        let v = (arm_state.load(Ordering::SeqCst) & 0xFFFF_00F0) | (r as u32) << 8;
                                        arm_state.store(v, Ordering::SeqCst);
                                        out.push((regs::TX_ARM_STATE, v));
                                    }
                                },
                                regs::TX_MODE_CLASS => out.push((a, v)),
                                // The state the power sweep's stop rules read: no fault, no limit,
                                // not keyed with last unkey reason 1 (released), the arm as it is.
                                regs::SAFETY_STATE | regs::FAULT_CODE | regs::LIMIT_STATUS | regs::TX_STATE | regs::TX_ARM_STATE => {
                                    let v = match a {
                                        regs::SAFETY_STATE => safety.load(Ordering::SeqCst),
                                        regs::TX_STATE => 1 << 16,
                                        regs::TX_ARM_STATE => arm_state.load(Ordering::SeqCst),
                                        _ => 0,
                                    };
                                    out.push((a, v));
                                    out.push((regs::WRITE_STATUS, (a as u32) << 16 | 2));
                                }
                                // Read-only: the value in force and READ_ONLY (B8.4).
                                _ => {
                                    out.push((a, if a == 0x00B9 { fill } else { 0x100 + a as u32 }));
                                    out.push((regs::WRITE_STATUS, (a as u32) << 16 | 2));
                                }
                            }
                        }
                        let _ = regs_out.send_to(&packets::registers(0, &out), from);
                    }
                    _ => {}
                }
            }
        });
    }
    Fake { radio: Radio { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), offset }, seen, safety, arm: arm_state, notice, owner, flood }
}

fn client() -> UdpSocket {
    UdpSocket::bind("127.0.0.1:0").unwrap()
}

fn hp_packets(f: &Fake) -> Vec<Vec<u8>> {
    f.seen.lock().unwrap().iter().filter(|s| s.0 == port::HIGH_PRIORITY).map(|s| s.1.clone()).collect()
}

#[test]
fn setup_goes_before_run_and_keepalive_follows() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(96), ddc0_hz: 7_100_000 }).unwrap();
    let mut kinds = Vec::new();
    s.pump(Instant::now() + Duration::from_millis(450), &mut |i| kinds.push(std::mem::discriminant(i))).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let seen = f.seen.lock().unwrap().clone();
    let order: Vec<u16> = seen.iter().map(|x| x.0).filter(|p| *p != port::REGISTERS).collect();
    // The three set-up packets, in whatever order the fake's per-port threads take them (as
    // between a radio's ports, [P2] orders nothing), and only then the run bit (B5.1).
    let mut setup = order[..3].to_vec();
    setup.sort();
    assert_eq!((setup.as_slice(), order[3]), (&[1024, 1025, 1026][..], 1027));
    // The run bit came at least the set-up gap after the set-up packets.
    let t = |p: u16| seen.iter().find(|x| x.0 == p).unwrap().2;
    assert!(t(1027) - t(1026) >= Duration::from_millis(45));
    let by = |p: u16| &seen.iter().find(|x| x.0 == p).unwrap().1;
    let general = by(port::GENERAL);
    assert_eq!((general[38], general[37]), (1, 8), "hardware timer on, phase word");
    let ddc = by(port::DDC_SPECIFIC);
    assert_eq!((ddc[7], u16::from_be_bytes([ddc[18], ddc[19]])), (1, 96));
    let hp = hp_packets(&f);
    // About every 100 ms over 450 ms, then the stop.
    assert!((4..=7).contains(&hp.len()), "{} High Priority packets", hp.len());
    assert!(hp[..hp.len() - 1].iter().all(|p| p[4] == 1));
    assert_eq!(hp.last().unwrap()[4], 0, "stop: run clear");
    assert_eq!(packets::phase_hz(u32::from_be_bytes([hp[0][9], hp[0][10], hp[0][11], hp[0][12]])), 7_100_000);
    // Every kind of incoming packet was told apart.
    assert!(kinds.len() >= 3);
}

#[test]
fn dropping_a_running_session_stops_it() {
    let f = fake(ArmAnswer::Accept);
    {
        let mut s = Session::new(client(), f.radio);
        s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    }
    thread::sleep(Duration::from_millis(50));
    let hp = hp_packets(&f);
    assert_eq!(hp.last().unwrap()[4], 0, "the drop sent run clear");
}

#[test]
fn incoming_packets_are_told_apart_by_source_port() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 0 }).unwrap();
    let (mut hp, mut ddc, mut regs_seen) = (None, None, false);
    s.pump(Instant::now() + Duration::from_millis(200), &mut |i| match i {
        Incoming::HpStatus(h) => hp = Some(h.forward_power),
        Incoming::Ddc(d) => ddc = Some(d.samples.clone()),
        Incoming::Registers(_) => regs_seen = true,
        Incoming::Other { .. } => {}
    })
    .unwrap();
    assert_eq!(hp, Some(777));
    assert_eq!(ddc, Some(vec![(1, -1), (2, 3)]));
    assert!(regs_seen);
    assert_eq!(s.registers.get(&regs::TX_ARM_TOKEN), Some(&TOKEN));
}

#[test]
fn the_client_never_sets_ptt() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let r = s.arm(1, Duration::from_millis(500)).unwrap();
    assert!(r.armed);
    s.set_ddc0_hz(14_000_000).unwrap();
    s.pump(Instant::now() + Duration::from_millis(250), &mut |_| {}).unwrap();
    s.disarm().unwrap();
    drop(s);
    thread::sleep(Duration::from_millis(50));
    assert!(hp_packets(&f).iter().all(|p| p[4] & 0xFE == 0), "byte 4 bits 1-7 always clear");
}

#[test]
fn arm_reports_the_reject_reason() {
    let f = fake(ArmAnswer::Reject(12));
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let r = s.arm(1, Duration::from_millis(500)).unwrap();
    assert!(!r.armed);
    assert_eq!(regs::arm_reject(r.reject_reason()), "NOT_CALIBRATED");
    // The mode class went first, then the token XOR ARM_MAGIC (B10.2).
    let writes: Vec<(u16, u32)> = f.seen.lock().unwrap().iter().filter(|x| x.0 == port::REGISTERS).flat_map(|x| packets::parse_registers(&x.1)).collect();
    assert_eq!(writes, vec![(regs::TX_MODE_CLASS, 1), (regs::TX_ARM, TOKEN ^ regs::ARM_MAGIC)]);
}

#[test]
fn registers_are_read_without_a_session_and_only_read_only_ones() {
    let f = fake(ArmAnswer::Accept);
    let sock = client();
    let got = session::read_registers(&sock, f.radio, &[regs::SENSOR_VALID, regs::TLM_SWR], Duration::from_millis(500)).unwrap();
    assert_eq!(got.get(&regs::SENSOR_VALID), Some(&(0x100 + regs::SENSOR_VALID as u32)));
    assert_eq!(got.len(), 2, "WRITE_STATUS pairs are not taken as answers");
    let e = session::read_registers(&sock, f.radio, &[regs::TX_ARM], Duration::from_millis(100)).unwrap_err();
    assert!(e.to_string().contains("not a read-only register"), "{e}");
    // Nothing was written but the read-only addresses.
    let written: Vec<u16> = f.seen.lock().unwrap().iter().flat_map(|x| packets::parse_registers(&x.1)).map(|p| p.0).collect();
    assert!(written.iter().all(|a| regs::is_read_only(*a)), "{written:?}");
    assert!(f.seen.lock().unwrap().iter().all(|x| x.0 == port::REGISTERS), "no C&C packet: no session");
}

#[test]
fn packets_from_another_address_are_ignored() {
    // The radio is 127.0.0.3; a register packet from 127.0.0.1 is not the radio's.
    let s0 = client();
    let mut s = Session::new(s0, Radio { ip: IpAddr::V4(Ipv4Addr::new(127, 0, 0, 3)), offset: 0 });
    let me: SocketAddr = s.local_addr().unwrap();
    let other = client();
    other.send_to(&packets::registers(0, &[(regs::SENSOR_VALID, 1)]), me).unwrap();
    assert!(s.recv(Instant::now() + Duration::from_millis(150)).unwrap().is_none());
    assert!(s.registers.is_empty());
}

#[test]
fn the_sensor_logger_writes_one_row_per_point_and_keeps_the_session_alive() {
    use g7250ctl::measure::sen;
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let refs = vec!["supply_v".to_string()];
    let (tx, rx) = std::sync::mpsc::channel();
    // The operator types the first point after 350 ms: the keepalive must run meanwhile.
    let typist = thread::spawn(move || {
        thread::sleep(Duration::from_millis(350));
        tx.send("p1 supply_v=13.8".to_string()).unwrap();
        tx.send("oops nope=1".to_string()).unwrap();
        tx.send("p2".to_string()).unwrap();
    });
    let mut out = Vec::new();
    let mut said = String::new();
    let n = sen::log_points(&mut s, &rx, &refs, Duration::from_millis(150), &mut out, &mut |m| said.push_str(m)).unwrap();
    typist.join().unwrap();
    s.stop().unwrap();
    assert_eq!(n, 2);
    assert!(said.contains("not a reference name"), "{said}");
    let text = String::from_utf8(out).unwrap();
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].contains(",p1,13.8,"), "{}", rows[0]);
    // The fake's status packet carries forward power 777; its read-only answer is 0x100 + addr.
    assert!(rows[0].contains(",777.00,777,777,"), "{}", rows[0]);
    assert!(rows[0].ends_with(&format!(",{},,,,,", 0x100 + regs::SENSOR_VALID as u32)), "{}", rows[0]);
    // Keepalive: High Priority packets kept coming while the operator typed (B5.6).
    let hp = hp_packets(&f);
    assert!(hp.len() >= 4, "{} High Priority packets", hp.len());
    assert!(hp.iter().all(|p| p[4] & 0xFE == 0), "never PTT");
}

#[test]
fn the_supply_logger_takes_20_words_per_point() {
    use g7250ctl::measure::psen1;
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send("s1 supply_set_mV=13800 dmm_mV=13795".to_string()).unwrap();
    tx.send("s2 dmm_mV=1".to_string()).unwrap();
    drop(tx);
    let mut out = Vec::new();
    let mut said = String::new();
    let n = psen1::log_supply(&mut s, &rx, &mut out, &mut |m| said.push_str(m)).unwrap();
    s.stop().unwrap();
    assert_eq!(n, 1);
    assert!(said.contains("give supply_set_mV= and dmm_mV="), "{said}");
    let text = String::from_utf8(out).unwrap();
    // The fake's status packet carries supply word 0 (bytes 49-50).
    assert!(text.trim_end().ends_with(",s1,13800,13795,20,0.00,0,0"), "{text}");
    assert!(hp_packets(&f).iter().all(|p| p[4] & 0xFE == 0), "never PTT");
}

fn armed() -> ArmResult {
    ArmResult { armed: true, state: 1 << 24 | 1 }
}

#[test]
fn a_key_permit_needs_the_flag_calibration_and_the_arm() {
    assert!(KeyPermit::grant(false, true, &armed()).unwrap_err().contains("dry run"));
    assert!(KeyPermit::grant(true, false, &armed()).unwrap_err().contains("tx bit 4"));
    let rejected = ArmResult { armed: false, state: 12 << 8 };
    assert!(KeyPermit::grant(true, true, &rejected).unwrap_err().contains("NOT_CALIBRATED"));
    assert!(KeyPermit::grant(true, true, &armed()).is_ok());
}

/// (port, datagram) in the order the fake took them, from one port's view at a time.
fn by_port(f: &Fake, p: u16) -> Vec<(Vec<u8>, Instant)> {
    f.seen.lock().unwrap().iter().filter(|x| x.0 == p).map(|x| (x.1.clone(), x.2)).collect()
}

#[test]
fn a_key_starts_the_stream_before_ptt_and_ends_with_ptt_and_pa_enable_clear() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let car = Carrier { duc_hz: 7_100_000, drive: 40, amplitude: 0.5, duration: Duration::from_millis(200), signal: Signal::Cw };
    let keyed = s.key_carrier(&permit, &car, &mut |_| {}).unwrap();
    assert!(keyed >= Duration::from_millis(200) && keyed < Duration::from_millis(400), "{keyed:?}");
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let hp = by_port(&f, port::HIGH_PRIORITY);
    let first_ptt = hp.iter().find(|p| p.0[4] & 2 != 0).expect("PTT was set").1;
    let iq = by_port(&f, port::DUC_IQ);
    assert!(iq.first().unwrap().1 <= first_ptt, "I&Q before the PTT edge (B10.5)");
    // 200 ms at 1.25 ms a packet, plus the 8 primed ones.
    assert!((140..=190).contains(&iq.len()), "{} I&Q packets", iq.len());
    assert!(iq.iter().all(|p| p.0.len() == 1444));
    let keyed_hp: Vec<_> = hp.iter().filter(|p| p.0[4] & 2 != 0).collect();
    assert!(keyed_hp.len() >= 2, "a High Priority packet at least every 100 ms while keyed (B10.5)");
    assert!(keyed_hp.iter().all(|p| p.0[345] == 40 && packets::phase_hz(u32::from_be_bytes([p.0[329], p.0[330], p.0[331], p.0[332]])) == 7_100_000));
    assert_eq!(hp.last().unwrap().0[4] & 2, 0, "PTT clear at the end");
    let general = by_port(&f, port::GENERAL);
    assert_eq!(general.iter().map(|g| g.0[58]).collect::<Vec<_>>(), vec![0, 1, 0], "PA enable only around the key (B10.10)");
    // After the PTT went clear, no packet set it again.
    let last_ptt = hp.iter().rposition(|p| p.0[4] & 2 != 0).unwrap();
    assert!(hp[last_ptt + 1..].iter().all(|p| p.0[4] & 2 == 0));
    // PA enable is cleared only after the radio's wait for RF gone could have ended: a clear
    // while it still counts as keyed would end the key itself (reason 7, B10.10; seen on tb's
    // model ce76020 in the second rehearsal).
    let released = hp[last_ptt + 1].1;
    let pa_off = general.last().unwrap().1;
    assert!(pa_off.duration_since(released) >= session::PA_OFF_AFTER_UNKEY, "{:?}", pa_off.duration_since(released));
    assert!(session::PA_OFF_AFTER_UNKEY > Duration::from_micros(98_750), "longer than t_rf_off's bound");
}

#[test]
fn only_a_key_of_zero_samples_may_last_beyond_2_s() {
    // Protocol 4 step 1 keys zero I&Q for 10 s per band (section 4.1); every other key stays at
    // MAX_KEY.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let long = Duration::from_millis(2_600);
    let car = |amplitude| Carrier { duc_hz: 7_100_000, drive: 25, amplitude, duration: long, signal: Signal::Cw };
    let zero = s.key_carrier(&permit, &car(0.0), &mut |_| {}).unwrap();
    let cw = s.key_carrier(&permit, &car(0.1), &mut |_| {}).unwrap();
    s.stop().unwrap();
    assert!(zero >= long && zero < session::MAX_ZERO_IQ_KEY, "{zero:?}");
    assert!(cw >= session::MAX_KEY && cw < long, "{cw:?}");
    assert_eq!((session::MAX_KEY, session::MAX_ZERO_IQ_KEY), (Duration::from_secs(2), Duration::from_secs(10)));
}

#[test]
fn a_two_tone_key_sends_two_equal_tones_continuous_over_the_packets() {
    use g7250ctl::measure::spectrum::strongest_tone;
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let car = Carrier { duc_hz: 7_100_000, drive: 10, amplitude: 0.5, duration: Duration::from_millis(150), signal: Signal::TwoTone { spacing_hz: 1000.0 } };
    s.key_carrier(&permit, &car, &mut |_| {}).unwrap();
    s.disarm().unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    // The I&Q of the key, in order: 24-bit (I, Q) after the 4-byte sequence number.
    let i24 = |b: &[u8]| (u32::from_be_bytes([b[0], b[1], b[2], 0]) as i32) >> 8;
    let iq: Vec<(i32, i32)> = by_port(&f, port::DUC_IQ).iter().flat_map(|(p, _)| p[4..].chunks(6).map(|c| (i24(&c[0..3]), i24(&c[3..6]))).collect::<Vec<_>>()).collect();
    assert!(iq.len() >= 8 * packets::DUC_SAMPLES, "{} samples", iq.len());
    let amp = (0.5 * 8_388_607.0) as i32;
    assert_eq!(iq[0], (amp, 0), "the peak envelope is the amplitude, as CW");
    assert!(iq.iter().all(|x| x.0.abs() <= amp && x.1 == 0));
    // Two equal tones at +-500 Hz: the strongest at 500 Hz either side, its image as strong.
    let t = strongest_tone(&iq[..4096], packets::DUC_RATE as f64, 50.0).unwrap();
    assert!((t.offset_hz.abs() - 500.0).abs() < 2.0 && t.image_db.abs() < 0.5, "{t:?}");
    // Continuous over the packet edges: the samples are the generator's, start to end.
    assert_eq!(iq[..2400], packets::signal_samples(Signal::TwoTone { spacing_hz: 1000.0 }, amp, 0, 2400)[..]);
}

#[test]
fn a_key_is_capped() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let car = Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.1, duration: Duration::from_secs(30), signal: Signal::Cw };
    let keyed = s.key_carrier(&permit, &car, &mut |_| {}).unwrap();
    assert!(keyed < session::MAX_KEY + Duration::from_millis(100), "{keyed:?}");
}

fn sweep_plan<'a>(steps: &'a [g7250ctl::measure::pwr::Step], bands: &'a [g7250ctl::measure::pwr::Band], section: &'a str) -> g7250ctl::measure::pwr::Plan<'a> {
    g7250ctl::measure::pwr::Plan { steps, key_for: Duration::from_millis(150), amplitude: 0.5, window: Duration::from_millis(150), rest: Duration::from_millis(50), section, load_ohm: 50, bands, power_limit_mw: Some(50_000), signal: Signal::Cw, fwd_check: None }
}

#[test]
fn five_sen1_stops_the_sweep_when_the_radio_and_the_wattmeter_part() {
    // 5-sen1 (spec 98b5fb00) at protocol 5's 50 MHz step, here on the fake's one band: the fake's
    // forward word is 777; with N 4000 and k 11.511 that reads about 5000 mW. A wattmeter at
    // 5000 mW passes; at 10000 mW the sweep stops after that step.
    use g7250ctl::measure::pwr::{self, Band, FwdCheck, Step};
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let bands = [Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }];
    let steps = [Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }, Step { duc_hz: 7_100_000, drive: 30 }];
    let check = FwdCheck { band: 0, n: 4000.0, k: 11.511 };
    assert!((check.mw(777.0) - 5000.0).abs() < 5.0, "{}", check.mw(777.0));
    let plan = pwr::Plan { fwd_check: Some(check), ..sweep_plan(&steps, &bands, "5") };
    let lines = typed(&["pa_C=25", "fwd_mW=5000 pa_C=26", "fwd_mW=10000 pa_C=26", "fwd_mW=10000 pa_C=26"]);
    let mut out = Vec::new();
    let sum = pwr::run(&mut s, &plan, Some(&permit), Some(&lines), &mut out, None, &mut |_| {}).unwrap();
    s.stop().unwrap();
    assert_eq!((sum.rows, sum.keyed_steps), (2, 2), "{:?}", sum.stopped);
    assert!(sum.stopped.as_deref().is_some_and(|w| w.starts_with("5-sen1:") && w.contains("the cap is not raised")), "{:?}", sum.stopped);
    let text = String::from_utf8(out).unwrap();
    assert!(text.lines().last().unwrap().contains("STOP: 5-sen1"), "{text}");
}

/// The runs of High Priority packets with PTT set: (first, last) time of each.
fn ptt_runs(f: &Fake) -> Vec<(Instant, Instant)> {
    let mut runs: Vec<(Instant, Instant)> = Vec::new();
    let mut on = false;
    for (p, t) in by_port(f, port::HIGH_PRIORITY) {
        match (p[4] & 2 != 0, on) {
            (true, false) => runs.push((t, t)),
            (true, true) => runs.last_mut().unwrap().1 = t,
            _ => {}
        }
        on = p[4] & 2 != 0;
    }
    runs
}

/// The readings, typed 200 ms apart after each step's key, from another thread.
fn typed(lines: &[&'static str]) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let lines = lines.to_vec();
    thread::spawn(move || {
        for l in lines {
            thread::sleep(Duration::from_millis(200));
            if tx.send(l.to_string()).is_err() {
                break;
            }
        }
    });
    rx
}

#[test]
fn the_power_sweep_dry_run_never_keys_and_the_keyed_one_does() {
    use g7250ctl::measure::pwr::{self, Band, Step};
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let bands = [Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }];
    let steps = [Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }];
    let mut out = Vec::new();
    let dry = pwr::run(&mut s, &sweep_plan(&steps, &bands, "dry"), None, None, &mut out, None, &mut |_| {}).unwrap();
    assert_eq!((dry.rows, dry.keyed_steps, dry.stopped), (2, 0, None));
    thread::sleep(Duration::from_millis(50));
    assert!(ptt_runs(&f).is_empty(), "dry run: no PTT");
    assert!(by_port(&f, port::DUC_IQ).is_empty(), "dry run: no I&Q");
    let col = |name: &str| pwr::csv_header().split(',').position(|h| h == name).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.lines().all(|l| l.split(',').nth(col("keyed_ms")) == Some("0") && l.split(',').nth(1) == Some("dry")), "{text}");

    // Keyed: three drives on 7.1 MHz and one on 7.15 MHz. The second reading (60 W) is above the
    // session limit of 50 W, so drive 30 on 7.1 MHz is skipped; 7.15 MHz still runs.
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let steps = [Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }, Step { duc_hz: 7_100_000, drive: 30 }, Step { duc_hz: 7_150_000, drive: 10 }];
    let lines = typed(&["pa_C=25", "fwd_mW=5000 rev_mW=20 pa_C=30", "nonsense", "fwd_mW=60000", "fwd_mW=60000 pa_C=31", "fwd_mW=5000 pa_C=31"]);
    let (mut out, mut said, mut words) = (Vec::new(), String::new(), Vec::new());
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&lines), &mut out, Some(&mut words), &mut |m| said.push_str(m)).unwrap();
    // The words file: every status packet of each keyed step, by its row and time from the edge.
    let words = String::from_utf8(words).unwrap();
    let steps_seen: std::collections::BTreeSet<&str> = words.lines().map(|l| l.split(',').next().unwrap()).collect();
    assert_eq!(steps_seen.into_iter().collect::<Vec<_>>(), ["1", "2", "3"], "{words}");
    assert!(words.lines().all(|l| l.split(',').count() == pwr::WORD_COLUMNS.len() && l.split(',').nth(2) == Some("777")), "{words}");
    assert!(words.lines().any(|l| l.split(',').nth(1).and_then(|t| t.parse::<f64>().ok()).is_some_and(|t| t > 50.0)), "{words}");
    assert_eq!((sum.rows, sum.keyed_steps, sum.skipped, sum.stopped.clone()), (3, 3, 1, None), "{said}");
    assert!(said.contains("expected fwd_mW=VALUE") && said.contains("pa_C= is needed after a keyed step") && said.contains("drive 30: skipped, the band limit"), "{said}");
    let keyed = String::from_utf8(out).unwrap();
    let rows: Vec<Vec<&str>> = keyed.lines().map(|l| l.split(',').collect()).collect();
    assert!(rows.iter().all(|r| r[col("keyed_ms")].parse::<u64>().is_ok_and(|ms| ms >= 150)), "{keyed}");
    assert_eq!(rows.iter().map(|r| r[col("meter_fwd_mW")]).collect::<Vec<_>>(), ["5000", "60000", "5000"]);
    assert_eq!(rows.iter().map(|r| r[col("pa_temp_C")]).collect::<Vec<_>>(), ["30", "31", "31"]);
    assert_eq!((rows[0][col("meter_rev_mW")], rows[0][col("band_index")], rows[0][col("section")], rows[0][col("band_limit_mW")]), ("20", "0", "2.3", "50000"));
    // The keyed rows carry the status words seen while keyed (the fake sends 777 forward).
    assert!(rows.iter().all(|r| r[col("raw_fwd_mean")] == "777.00"), "{keyed}");
    assert!(rows[1][col("note")].starts_with("band limit reached"), "{keyed}");
    // PTT only while a step lasts: one run per keyed step, none longer than the key, and PTT
    // clear while the operator typed (200 ms after each step).
    let runs = ptt_runs(&f);
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(runs.iter().all(|(a, b)| *b - *a <= Duration::from_millis(250)), "{runs:?}");
    assert!(runs.windows(2).all(|w| w[1].0 - w[0].1 >= Duration::from_millis(150)), "{runs:?}");
    s.disarm().unwrap();
    s.stop().unwrap();
}

#[test]
fn the_power_sweep_stops_on_a_fault_and_on_swr() {
    use g7250ctl::measure::pwr::{self, Band, Step};
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let bands = [Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }];
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let steps = [Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }, Step { duc_hz: 7_100_000, drive: 30 }];
    // SAFETY_STATE goes to 1 while the operator reads the first step: the second step's state
    // shows it, and the sweep stops there; the third step is never keyed.
    let (tx, rx) = std::sync::mpsc::channel();
    let safety = f.safety.clone();
    let mut prompted = false;
    let mut at_prompt = |m: &str| {
        if m.starts_with("thermometer:") {
            let _ = tx.send("pa_C=25".to_string());
        }
        if m.starts_with("wattmeter:") && !prompted {
            prompted = true;
            safety.store(1, Ordering::SeqCst);
            let _ = tx.send("fwd_mW=5000 pa_C=30".to_string());
        }
    };
    let mut out = Vec::new();
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&rx), &mut out, None, &mut at_prompt).unwrap();
    assert_eq!((sum.rows, sum.keyed_steps), (2, 2));
    assert!(sum.stopped.as_deref().is_some_and(|w| w.contains("SAFETY_STATE 1")), "{sum:?}");
    assert!(String::from_utf8(out).unwrap().lines().nth(1).unwrap().contains("STOP: SAFETY_STATE 1"));
    assert_eq!(ptt_runs(&f).len(), 2);
    // SWR above 2 into 50 ohm on the wattmeter (reflected above a ninth of forward): stop.
    f.safety.store(0, Ordering::SeqCst);
    let lines = typed(&["pa_C=25", "fwd_mW=9000 rev_mW=1100 pa_C=30"]);
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&lines), &mut Vec::new(), None, &mut |_| {}).unwrap();
    assert_eq!((sum.rows, sum.stopped.as_deref()), (1, Some("SWR above 2 into 50 ohm on the wattmeter")));
    // q at the meter prompt stops too.
    let lines = typed(&["pa_C=25", "q"]);
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&lines), &mut Vec::new(), None, &mut |_| {}).unwrap();
    assert_eq!((sum.rows, sum.stopped.as_deref()), (1, Some("the operator stopped the sweep")));
    // The PA above 60 degC (0.2): after a step, the sweep stops there; before the first key,
    // nothing is keyed.
    let lines = typed(&["pa_C=25", "fwd_mW=5000 pa_C=61"]);
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&lines), &mut Vec::new(), None, &mut |_| {}).unwrap();
    assert!(sum.rows == 1 && sum.stopped.as_deref().is_some_and(|w| w.contains("the PA at 61 degC after this step")), "{sum:?}");
    let keyed_before = sum.keyed_steps;
    let lines = typed(&["pa_C=65"]);
    let sum = pwr::run(&mut s, &sweep_plan(&steps, &bands, "2.3"), Some(&permit), Some(&lines), &mut Vec::new(), None, &mut |_| {}).unwrap();
    assert!(sum.rows == 0 && sum.keyed_steps == 0 && sum.stopped.as_deref().is_some_and(|w| w.contains("before the first key")), "{sum:?} {keyed_before}");
    s.disarm().unwrap();
    s.stop().unwrap();
}

#[test]
fn a_stale_arm_state_push_is_not_taken_as_the_answer() {
    // A TX_ARM_STATE push that was already on its way when the arm was written reads
    // "disarmed"; the answer follows it. The client must wait for the armed state (B10.2 item 4).
    let f = fake(ArmAnswer::StaleThenAccept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    for _ in 0..5 {
        let r = s.arm(4, Duration::from_millis(500)).unwrap();
        assert!(r.armed, "{:08x}", r.state);
        s.disarm().unwrap();
    }
    s.stop().unwrap();
}

fn hp_numbers(f: &Fake) -> Vec<u32> {
    by_port(f, port::HIGH_PRIORITY).iter().map(|p| u32::from_be_bytes([p.0[0], p.0[1], p.0[2], p.0[3]])).collect()
}

#[test]
fn high_priority_packets_are_numbered_from_1_per_session() {
    // B11.6a: numbered from 1 upwards, never 0, restarting at 1 only with a new session.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(350), &mut |_| {}).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    s.key_carrier(&permit, &Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.1, duration: Duration::from_millis(150), signal: Signal::Cw }, &mut |_| {}).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let first = hp_numbers(&f);
    assert!(first.len() >= 6, "{first:?}");
    assert_eq!(first, (1..=first.len() as u32).collect::<Vec<_>>(), "1, 2, 3, ... with no gap and no 0, keyed packets included");
    assert_eq!(s.hp_last_number(), *first.last().unwrap());
    // A new session starts again at 1.
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    assert_eq!(&hp_numbers(&f)[first.len()..], &[1, 2]);
}

#[test]
fn unnumbered_sends_0_in_every_high_priority_packet() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.hp_numbered = false;
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(250), &mut |_| {}).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let n = hp_numbers(&f);
    assert!(n.len() >= 3 && n.iter().all(|x| *x == 0), "{n:?}");
}

/// The live-tests feature's stale keyed copy: refused off loopback, before a key, while
/// unnumbered; after a key it carries PTT 1 under an old number.
#[cfg(feature = "live-tests")]
#[test]
fn the_stale_keyed_copy_is_fenced() {
    // Not loopback: refused before anything is sent.
    let mut far = Session::new(client(), Radio { ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)), offset: 0 });
    assert!(far.send_stale_keyed_copy().unwrap_err().to_string().contains("not a loopback"));
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    assert!(s.send_stale_keyed_copy().unwrap_err().to_string().contains("no key"));
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    s.key_carrier(&permit, &Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.1, duration: Duration::from_millis(120), signal: Signal::Cw }, &mut |_| {}).unwrap();
    let last = s.hp_last_number();
    let n = s.send_stale_keyed_copy().unwrap();
    assert!(n < last, "{n} is older than {last}");
    s.hp_numbered = false;
    assert!(s.send_stale_keyed_copy().unwrap_err().to_string().contains("unnumbered"));
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let hp = by_port(&f, port::HIGH_PRIORITY);
    let with_n = hp.iter().filter(|p| u32::from_be_bytes([p.0[0], p.0[1], p.0[2], p.0[3]]) == n && p.0[4] & 2 != 0).count();
    assert_eq!(with_n, 2, "the keyed packet and its one stale copy, both PTT 1 under number {n}");
}

#[test]
fn a_ptt_edge_comes_30_ms_after_the_arm_and_after_the_last_ptt() {
    // B11.6a: an edge less than 10 ms after the arm confirmation, or after the last packet with
    // PTT 1, is ignored by a radio in unnumbered mode. The client keeps 30 ms (EDGE_GAP).
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.hp_numbered = false;
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    let car = Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.1, duration: Duration::from_millis(100), signal: Signal::Cw };
    s.key_carrier(&permit, &car, &mut |_| {}).unwrap();
    s.key_carrier(&permit, &car, &mut |_| {}).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let arm_write = f.seen.lock().unwrap().iter().find(|x| x.0 == port::REGISTERS && packets::parse_registers(&x.1).iter().any(|p| p.0 == regs::TX_ARM)).unwrap().2;
    let hp = by_port(&f, port::HIGH_PRIORITY);
    let ptt: Vec<bool> = hp.iter().map(|p| p.0[4] & 2 != 0).collect();
    let edges: Vec<usize> = (1..hp.len()).filter(|&i| ptt[i] && !ptt[i - 1]).collect();
    assert_eq!(edges.len(), 2, "two keys, two edges");
    let gap = Duration::from_millis(28);
    assert!(hp[edges[0]].1 - arm_write >= gap, "first edge {:?} after the arm write", hp[edges[0]].1 - arm_write);
    let last_ptt_of_first = (0..edges[1]).rev().find(|&i| ptt[i]).unwrap();
    assert!(hp[edges[1]].1 - hp[last_ptt_of_first].1 >= gap, "second edge {:?} after the last PTT 1", hp[edges[1]].1 - hp[last_ptt_of_first].1);
}

#[test]
fn general_ddc_and_duc_specific_carry_sequence_number_0() {
    // B2.7: [P2] gives the host's number as 0 in these packets, also when they are sent again
    // (a rate change, the PA enable around a key); High Priority keeps its B11.6a numbering.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 0 }).unwrap();
    s.set_ddc0_rate(Some(96)).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    let permit = KeyPermit::grant(true, true, &arm).unwrap();
    s.key_carrier(&permit, &Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.1, duration: Duration::from_millis(100), signal: Signal::Cw }, &mut |_| {}).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let seq = |p: &Vec<u8>| u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
    for port in [port::GENERAL, port::DDC_SPECIFIC, port::DUC_SPECIFIC] {
        let packets = by_port(&f, port);
        assert!(!packets.is_empty(), "port {port}");
        assert!(packets.iter().all(|p| seq(&p.0) == 0), "port {port}: {:?}", packets.iter().map(|p| seq(&p.0)).collect::<Vec<_>>());
    }
    assert_eq!(by_port(&f, port::GENERAL).len(), 3, "start, PA enable, PA disable");
    assert_eq!(by_port(&f, port::DDC_SPECIFIC).len(), 2, "start and the rate change");
    let iq: Vec<u32> = by_port(&f, port::DUC_IQ).iter().map(|p| seq(&p.0)).collect();
    assert_eq!(iq, (0..iq.len() as u32).collect::<Vec<_>>(), "DUC I&Q counts per port");
    assert_eq!(hp_numbers(&f)[0], 1, "High Priority numbered from 1");
}

#[test]
fn set_tx_at_a_lower_range_edge_sends_a_word_inside_the_range() {
    // B3.8, spec 071057f: every check uses the frequency the word gives. At 7.000 MHz the
    // nearest word gives just below it; with the TX ranges known, the session rounds up.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.tx_ranges = vec![(7_000_000, 7_200_000)];
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.set_tx(7_000_000, 0).unwrap();
    s.stop().unwrap();
    thread::sleep(Duration::from_millis(50));
    let hp = by_port(&f, port::HIGH_PRIORITY);
    let w = u32::from_be_bytes([hp[1].0[329], hp[1].0[330], hp[1].0[331], hp[1].0[332]]);
    assert!((w as u128) * 122_880_000 >= 7_000_000u128 << 32, "word {w} gives a frequency below 7.000 MHz");
    assert_eq!(w, packets::phase_word(7_000_000) + 1, "the nearest word plus one");
}

/// The sensor logger's CSV with status_fill 0 (nothing filled) and with every bit set.
fn sen_row(fill: u32) -> String {
    use g7250ctl::measure::sen;
    let f = fake_with(ArmAnswer::Accept, fill);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send("p1".to_string()).unwrap();
    drop(tx);
    let mut out = Vec::new();
    sen::log_points(&mut s, &rx, &[], Duration::from_millis(250), &mut out, &mut |_| {}).unwrap();
    s.stop().unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn unfilled_status_words_leave_empty_csv_cells() {
    // B4.8 status_fill 0: no word is filled, so no word is logged as a value; the overload count
    // is empty too (Table B9-1 byte 5: 0 while not read).
    let row = sen_row(0);
    let f: Vec<&str> = row.trim().split(',').collect();
    // unix_time, label, hp_packets, then 5 words x (mean, min, max), then the overloads.
    assert!(f[2].parse::<u32>().unwrap() > 0, "status packets counted: {row}");
    assert!(f[3..19].iter().all(|c| c.is_empty()), "every word and the overload count empty: {row}");
    // Every bit set: the fake's forward word 777 and the other words (0) are values.
    let row = sen_row(0x7FF);
    let f: Vec<&str> = row.trim().split(',').collect();
    assert_eq!(&f[3..6], &["777.00", "777", "777"], "{row}");
    assert_eq!(&f[6..9], &["0.00", "0", "0"], "reverse is filled and 0: {row}");
    assert_eq!(f[18], "0", "overloads counted: {row}");
}

#[test]
fn p2_session_shows_unfilled_words_as_not_filled() {
    for (fill, want, not) in [(0u32, "forward not filled", "forward 777"), (0x7FF, "forward 777", "not filled")] {
        let f = fake_with(ArmAnswer::Accept, fill);
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
            .args(["p2", "session", "127.0.0.1", "--port-offset", &f.radio.offset.to_string(), "--seconds", "0.5"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{text}");
        assert!(text.contains(want) && !text.contains(not), "status_fill {fill:#x}: {text}");
    }
}

#[test]
fn a_takeover_ends_the_session_and_nothing_more_is_sent() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(250), &mut |_| {}).unwrap();
    // Another host takes the session: fw/v2 sends the old owner TX_ARM_STATE alone, three copies,
    // with drop reason 4 and the generation unchanged (TX never armed). IDENTIFY names the other
    // host.
    f.arm.store(4 << 16, Ordering::SeqCst);
    f.owner.store(OWNER_OTHER, Ordering::SeqCst);
    f.notice.store(true, Ordering::SeqCst);
    let e = s.pump(Instant::now() + Duration::from_millis(500), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("taken over by another host") && s.taken_over(), "{e}");
    thread::sleep(Duration::from_millis(50));
    let before = hp_packets(&f).len();
    s.stop().unwrap();
    assert!(s.set_ddc0_hz(7_000_000).is_err(), "nothing is sent after a takeover");
    drop(s);
    thread::sleep(Duration::from_millis(250));
    assert_eq!(hp_packets(&f).len(), before, "no keepalive, no stop packet: the session is the other host's");
}

#[test]
fn an_old_drop_reason_is_not_a_takeover_and_a_second_takeover_is_seen() {
    // fw/v2: after a first takeover since a reset, last_drop stays 4 in every push of every later
    // session. Pushes are not the notice: no takeover.
    let f = fake(ArmAnswer::Accept);
    f.arm.store(4 << 16, Ordering::SeqCst);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(400), &mut |_| {}).unwrap();
    assert!(!s.taken_over());
    // A notice IDENTIFY does not confirm (the owner is still this session): no takeover.
    f.owner.store(OWNER_CALLER, Ordering::SeqCst);
    f.notice.store(true, Ordering::SeqCst);
    s.pump(Instant::now() + Duration::from_millis(400), &mut |_| {}).unwrap();
    assert!(!s.taken_over(), "IDENTIFY names this session as the owner");
    // The second takeover since the reset: the notice equals every push before it, and is seen.
    f.owner.store(OWNER_OTHER, Ordering::SeqCst);
    thread::sleep(Duration::from_millis(1_100));
    f.notice.store(true, Ordering::SeqCst);
    let e = s.pump(Instant::now() + Duration::from_millis(800), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("taken over"), "{e}");
    s.stop().unwrap();
}

#[test]
fn a_record_field_beyond_cap_length_is_not_asked() {
    // A version 1.0 record (cap_length 0xB9, B4.8): status_fill (0x00B9) lies beyond it.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.registers.insert(regs::CAP_LENGTH, 0xB9);
    let got = s.read_ro(&[0x00B9, regs::STREAM_STATUS], Duration::from_millis(500)).unwrap();
    s.stop().unwrap();
    assert!(!got.contains_key(&0x00B9) && got.contains_key(&regs::STREAM_STATUS), "{got:?}");
    let asked: Vec<u16> = by_port(&f, port::REGISTERS).iter().flat_map(|(p, _)| packets::parse_registers(p)).map(|(a, _)| a).collect();
    assert!(!asked.contains(&0x00B9) && asked.contains(&regs::STREAM_STATUS), "{asked:?}");
}

#[test]
fn a_restarted_session_keeps_nothing_of_the_last_one() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(200), &mut |_| {}).unwrap();
    assert!(s.registers.contains_key(&regs::TX_ARM_TOKEN), "the first session's token");
    s.stop().unwrap();
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    assert!(!s.registers.contains_key(&regs::TX_ARM_TOKEN), "the old token is gone: an arm waits for the new one");
    s.pump(Instant::now() + Duration::from_millis(200), &mut |_| {}).unwrap();
    assert!(s.registers.contains_key(&regs::TX_ARM_TOKEN), "the new session's token");
    s.stop().unwrap();
}

#[test]
fn the_answer_to_our_own_arm_is_not_a_takeover() {
    // fw/v2 answers a TX_ARM write with TX_ARM_STATE alone (the notice's shape). With last_drop at
    // 4 from an earlier takeover, a reject with a new code changes the value; IDENTIFY here names
    // another host, so only the skip keeps it from reading as a takeover.
    let f = fake(ArmAnswer::Reject(12));
    f.arm.store(4 << 16, Ordering::SeqCst);
    f.owner.store(OWNER_OTHER, Ordering::SeqCst);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let arm = s.arm(4, Duration::from_millis(500)).unwrap();
    assert!(!arm.armed && arm.reject_reason() == 12, "{:?}", arm);
    s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {}).unwrap();
    assert!(!s.taken_over());
    s.stop().unwrap();
}

#[test]
fn a_notice_waiting_when_the_keepalive_falls_due_is_seen_first() {
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(150), &mut |_| {}).unwrap();
    // The notice arrives while ctl does not read (it answers the High Priority packet below), and
    // stays in the socket until the keepalive is due.
    f.arm.store(4 << 16, Ordering::SeqCst);
    f.owner.store(OWNER_OTHER, Ordering::SeqCst);
    f.notice.store(true, Ordering::SeqCst);
    s.set_ddc0_hz(7_000_000).unwrap();
    let sent = Instant::now();
    thread::sleep(Duration::from_millis(200));
    let e = s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("taken over"), "{e}");
    thread::sleep(Duration::from_millis(50));
    let after: Vec<Instant> = by_port(&f, port::HIGH_PRIORITY).iter().map(|(_, t)| *t).filter(|t| *t > sent + Duration::from_millis(5)).collect();
    assert!(after.is_empty(), "no keepalive went out before the notice was seen: {} sent", after.len());
}

#[test]
fn the_keepalive_goes_out_while_ddc0_streams() {
    // DDC0 back to back: the socket is never empty. The keepalive must still go out every
    // 100 ms, or the radio's watchdog ends the session after 1 s.
    let f = fake(ArmAnswer::Accept);
    let mut s = Session::new(client(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    f.flood.store(true, Ordering::SeqCst);
    let from = Instant::now();
    let mut ddc = 0u32;
    s.pump(from + Duration::from_millis(1500), &mut |i| {
        if matches!(i, Incoming::Ddc(_)) {
            ddc += 1;
        }
    })
    .unwrap();
    f.flood.store(false, Ordering::SeqCst);
    s.stop().unwrap();
    let hp: Vec<Instant> = by_port(&f, port::HIGH_PRIORITY).iter().map(|(_, t)| *t).filter(|t| *t > from && *t < from + Duration::from_millis(1500)).collect();
    let gap = hp.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(Duration::MAX);
    assert!(ddc > 1000, "the flood reached the session: {ddc} DDC0 packets");
    assert!(hp.len() >= 10 && gap < Duration::from_millis(250), "{} keepalives, the longest gap {gap:?}", hp.len());
}
