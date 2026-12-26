// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Robustness of everything g7250ctl reads from a radio: random bytes and mutations of valid
//! samples go into every decoder, and whatever decodes is rendered as text and JSON. No input
//! may panic. Through the binary, a radio that answers with a valid header and a random payload
//! must give exit 0 or 4 (a reply that does not decode), never a panic.
//!
//! The generator is a fixed-seed xorshift, so every run feeds the same inputs; the counts are
//! bounded (`CASES` per decoder, `CLI_CASES` per command); `G7250_FUZZ_CASES=N` raises the
//! decoder count for a longer search.
//!
//! Every case runs under a watchdog (`bounded`): a decoder that loops forever fails the test
//! instead of hanging it. A running P2 session is fed random datagrams on every radio port,
//! IDENTIFY answers included, so its classification, the takeover check, the kept registers and
//! the telemetry read from them are reached as a measurement reaches them. The DDC0 samples that
//! decode go through the level and spectrum analysis.

mod common;

use std::net::SocketAddr;

use common::*;

use g7250_proto::mgmt::payload::{self, Config, Identify};
use g7250_proto::mgmt::{self, Command};
use g7250_proto::{caprec_host, discovery_host, mgmt_host};
use g7250ctl::p2::{packets, regs};
use g7250ctl::{caps, reads, render, transport};

const CASES: usize = 4000;

/// `G7250_FUZZ_CASES` raises the count for a longer search; the default keeps `cargo test` quick.
fn cases() -> usize {
    std::env::var("G7250_FUZZ_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(CASES)
}
const CLI_CASES: u64 = 15;

/// The longest a case may run before it counts as a hang (debug builds, the default counts).
const HANG: std::time::Duration = std::time::Duration::from_secs(180);

/// Run `f` on its own thread: a panic is the test's, and running past `HANG` fails it as a hang.
fn bounded(f: fn()) {
    bounded_for(HANG, f)
}

fn bounded_for(limit: std::time::Duration, f: fn()) {
    let (tx, rx) = std::sync::mpsc::channel();
    let h = std::thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    match rx.recv_timeout(limit) {
        Ok(()) => h.join().unwrap(),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::panic::resume_unwind(h.join().unwrap_err()),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("no result after {limit:?}: a hang"),
    }
}

#[test]
#[should_panic(expected = "a hang")]
fn the_watchdog_fails_a_case_that_does_not_end() {
    bounded_for(std::time::Duration::from_millis(200), || loop {
        std::thread::sleep(std::time::Duration::from_millis(20));
    });
}

/// xorshift64*: small, fixed, and enough to spread inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

/// A random input: a third pure random (mostly short), the rest a valid sample mutated by byte
/// changes, a cut, an extension or an inserted run.
fn input(r: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    if seeds.is_empty() || r.below(3) == 0 {
        let n = if r.below(4) == 0 { r.below(1500) } else { r.below(80) };
        return r.bytes(n);
    }
    let mut v = seeds[r.below(seeds.len())].clone();
    for _ in 0..1 + r.below(4) {
        match r.below(5) {
            0 if !v.is_empty() => {
                let i = r.below(v.len());
                v[i] = r.next() as u8;
            }
            1 if !v.is_empty() => {
                let n = r.below(v.len());
                v.truncate(n);
            }
            2 => {
                let n = r.below(40);
                let extra = r.bytes(n);
                v.extend(extra);
            }
            3 => {
                let at = r.below(v.len() + 1);
                let n = 1 + r.below(8);
                let run = r.bytes(n);
                v.splice(at..at, run);
            }
            _ if !v.is_empty() => {
                let i = r.below(v.len());
                v[i] ^= 1 << r.below(8);
            }
            _ => {}
        }
    }
    v
}

fn each(seed: u64, seeds: &[Vec<u8>], f: &mut dyn FnMut(&[u8])) {
    let mut r = Rng(seed);
    for _ in 0..cases() {
        let d = input(&mut r, seeds);
        f(&d);
    }
}

fn from() -> SocketAddr {
    "127.0.0.1:7251".parse().unwrap()
}

#[test]
fn management_replies_and_their_payloads() {
    bounded(management_replies_and_their_payloads_cases);
}

fn management_replies_and_their_payloads_cases() {
    // Headers: the reply parser and the transport's matching.
    let hdr_seeds = vec![reply([0, 0, 0, 7], [0, 1], 0, &identify_payload(5, 1000)), reply([0, 0, 0, 7], [0, 2], 33, &[])];
    each(1, &hdr_seeds, &mut |d| {
        let _ = mgmt::parse_reply(d);
        if let Some(a) = transport::matching(d, from(), 7, Command::Identify, 1) {
            assert_eq!(a.request_id, 7, "matching took another request id");
            let _ = render::status_text(a.status_code);
        }
    });
    // IDENTIFY (Table M-2), rendered both ways.
    let mut ok = 0;
    each(2, &[identify_payload(5, 1000), identify_payload(0xFF, u32::MAX)], &mut |d| {
        if let Ok(i) = Identify::decode(d) {
            ok += 1;
            let _ = render::identify_human(&i);
            let _ = render::identify_json(&i);
        }
    });
    assert!(ok > 100, "IDENTIFY decoded {ok} times: the mutations must reach the renderer");
    // GET_STATS (Table M-6).
    let stats_seed = {
        let mut out = vec![0u8; 200];
        let mut at = 0;
        for (n, v) in [(&b"mg_rate_drop"[..], 3u64), (b"trip_count", u64::MAX)] {
            at = payload::stat(&mut out, at, n, v).unwrap();
        }
        out.truncate(at);
        out
    };
    each(3, &[stats_seed], &mut |d| {
        let entries: Vec<(String, u64)> = payload::stats(d).map_while(Result::ok).map(|(n, v)| (String::from_utf8_lossy(n).into_owned(), v)).collect();
        let _ = render::stats_human(&entries);
        let _ = render::stats_json(&entries);
    });
    // READ_LOG pages.
    let log_seed: Vec<u8> = [log_entry(0, 0, "start after power-on: log lost"), log_entry(1, 13_000, "config: C-3 lost, TX closed until rewritten")].concat();
    each(4, &[log_seed], &mut |d| {
        for e in payload::log_entries(d) {
            let Ok(e) = e else { break };
            let l = reads::LogLine { seq: e.seq, uptime_ms: e.uptime_ms, text: String::from_utf8_lossy(e.text).into_owned() };
            let _ = render::log_human(&l);
            let _ = render::log_json(&l);
        }
    });
    // GET_CONFIG (Table M-3).
    let mut ok = 0;
    each(5, &[vec![1, 1, 0, 2, 4, 10, 0, 0, 5, 8, 3, 0, 0x01, 0xF4]], &mut |d| {
        if let Ok(c) = Config::decode(d) {
            ok += 1;
            let _ = render::config_human(&c);
            let _ = render::config_json(&c);
        }
    });
    assert!(ok > 100, "GET_CONFIG decoded {ok} times");
    // GET_CALIBRATION (Tables M-1, M-5).
    let cal_seed = {
        let mut p = vec![9u8; 32];
        p.extend(1_700_000_000u32.to_be_bytes());
        p.push(5);
        p.extend(b"bench");
        p.extend([6]);
        p.extend(b"P-RF-2");
        p.extend([0, 2, 0, 10]);
        p
    };
    let mut ok = 0;
    each(6, &[cal_seed, vec![0; 37]], &mut |d| {
        if let Some(c) = reads::decode_calibration(d) {
            ok += 1;
            let _ = render::calibration_human(&c);
            let _ = render::calibration_json(&c);
        }
    });
    assert!(ok > 100, "GET_CALIBRATION decoded {ok} times");
    // Update and secret replies, and package files.
    each(7, &[vec![0; 8], vec![0; 32], vec![1], vec![0; 16]], &mut |d| {
        let _ = mgmt_host::parse_challenge(d);
        let _ = mgmt_host::parse_set_calibration_reply(d);
        let _ = mgmt_host::parse_block_reply(d);
        let _ = mgmt_host::parse_verify_reply(d);
        let _ = mgmt_host::parse_flag_reply(d);
        let _ = payload::UpdateStatus::decode(d);
        let _ = payload::BeginReply::decode(d);
    });
    let mut pkg = b"G7PK".to_vec();
    pkg.extend([1, 1, 0, 0xC8, 0, 0, 0, 1, 2, 0, 0, 0, 0, 4]);
    pkg.extend([0u8; 32]);
    pkg.extend([0, 0, 2, 1, 2, 3, 4]);
    each(8, &[pkg], &mut |d| {
        let _ = mgmt_host::parse_package_file(d);
    });
}

/// A capability record answer: (address, value) pairs from 0, with the magic, version and
/// length right, so that mutations reach the field decoders.
fn record_seed(len: u32) -> Vec<u8> {
    let mut regs: Vec<(u16, u32)> = (0..len).map(|a| (a as u16, 0)).collect();
    regs[0].1 = 0x4737_3235;
    regs[1].1 = 0x0001_0001;
    regs[2].1 = len;
    regs[0x21.min(len as usize - 1)].1 = 3;
    // The answer echoes the request (B4.4 item 1), then the record.
    let mut p = packets::registers(0, &[(0x0100, 1)]);
    for (a, v) in regs {
        p.extend(a.to_be_bytes());
        p.extend(v.to_be_bytes());
    }
    p
}

#[test]
fn capability_records() {
    bounded(capability_records_cases);
}

fn capability_records_cases() {
    let mut ok = 0;
    each(11, &[record_seed(207), record_seed(3), record_seed(64)], &mut |d| {
        if let Ok(r) = caprec_host::parse_answer(d) {
            ok += 1;
            let _ = caps::human(&r, true);
            let _ = caps::json(&r);
        }
    });
    assert!(ok > 100, "capability records decoded {ok} times");
}

#[test]
fn p2_discovery_status_streams_and_registers() {
    bounded(p2_discovery_status_streams_and_registers_cases);
}

fn p2_discovery_status_streams_and_registers_cases() {
    let mut disc = vec![0u8; 60];
    disc[4] = 2;
    disc[11] = 200;
    disc[12] = 44;
    let mut ok = 0;
    each(21, &[disc], &mut |d| {
        if let Some(r) = discovery_host::parse_reply(d) {
            ok += 1;
            let _ = render::p2_human(from(), &r);
            let _ = render::p2_json(from(), &r);
        }
    });
    assert!(ok > 100, "P2 discovery replies decoded {ok} times");
    each(22, &[vec![0u8; 60]], &mut |d| {
        let _ = packets::parse_hp_status(d);
    });
    let mut ddc = vec![0u8; 16];
    ddc[12..14].copy_from_slice(&24u16.to_be_bytes());
    ddc[14..16].copy_from_slice(&2u16.to_be_bytes());
    ddc.extend([0u8; 12]);
    each(23, &[ddc], &mut |d| {
        if let Some(p) = packets::parse_ddc(d) {
            assert_eq!(p.bits, 24);
        }
    });
    // Register pushes: every pair is decoded as its register says (TX_ARM_STATE included).
    let pushes = packets::registers(0, &[(regs::TX_ARM_STATE, 0x0105_0c01), (regs::STREAM_STATUS, 0x0202_0e82), (regs::WRITE_STATUS, 0x0201_0303), (regs::TLM_SWR, 1500)]);
    each(24, &[pushes], &mut |d| {
        for (a, v) in packets::parse_registers(d) {
            let _ = regs::describe(a, v);
            let _ = regs::name(a);
        }
    });
    let mut r = Rng(25);
    for _ in 0..CASES {
        let (a, v) = (r.next() as u16, r.next() as u32);
        let _ = regs::describe(a, v);
    }
}

/// The binary against a radio that answers every request with a valid header (id and command
/// echoed, status 0) and a random payload: exit 0 if it happens to decode, else 4; never a panic.
#[test]
fn the_binary_exits_cleanly_on_payloads_that_do_not_decode() {
    bounded(the_binary_exits_cleanly_on_payloads_that_do_not_decode_cases);
}

fn the_binary_exits_cleanly_on_payloads_that_do_not_decode_cases() {
    for (args, seed) in [(&["info"][..], 31u64), (&["stats"][..], 32), (&["config", "get"][..], 33), (&["calibration", "get"][..], 34), (&["logs"][..], 35)] {
        let mut decode_errors = 0;
        for case in 0..CLI_CASES {
            let mut r = Rng(seed * 1000 + case);
            let (addr, _rx) = radio(Box::new(move |_, d| {
                let n = if r.below(3) == 0 { r.below(400) } else { r.below(40) };
                vec![reply(id_of(d), cmd_of(d), 0, &r.bytes(n))]
            }));
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
                .args(["--interval", "30", "--retries", "2"])
                .args(args)
                .arg(addr.to_string())
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(!err.contains("panicked"), "{args:?} case {case}: {err}");
            assert!(matches!(out.status.code(), Some(0) | Some(4)), "{args:?} case {case}: exit {:?}: {err}", out.status.code());
            if out.status.code() == Some(4) {
                assert!(err.contains("does not decode") || err.contains("decode"), "{args:?} case {case}: {err}");
                decode_errors += 1;
            }
        }
        eprintln!("{args:?}: {decode_errors} of {CLI_CASES} cases gave exit 4");
        assert!(decode_errors > 0, "{args:?}: no case reached a decode error; the test proves nothing");
    }
}

/// The DDC0 samples that decode, through what measure rxlevel and the spectrum make of them.
#[test]
fn ddc0_samples_through_the_analysis() {
    bounded(ddc0_samples_through_the_analysis_cases);
}

fn ddc0_samples_through_the_analysis_cases() {
    use g7250ctl::measure::{rxlevel, spectrum};
    let mut ddc = vec![0u8; 16];
    ddc[12..14].copy_from_slice(&24u16.to_be_bytes());
    ddc[14..16].copy_from_slice(&40u16.to_be_bytes());
    let mut r = Rng(31);
    ddc.extend(r.bytes(240));
    let mut ok = 0;
    let n = cases() / 8;
    let mut i = 0;
    each(32, &[ddc], &mut |d| {
        i += 1;
        if i > n {
            return;
        }
        if let Some(p) = packets::parse_ddc(d) {
            ok += 1;
            for rate in [48_000.0, 192_000.0, 0.0] {
                let _ = rxlevel::analyse(&p.samples, rate);
                let _ = spectrum::strongest_tone(&p.samples, rate, 100.0);
                let _ = spectrum::noise_dbfs_hz(&p.samples, rate);
            }
        }
    });
    assert!(ok > 50, "DDC0 packets decoded {ok} times");
    // The extremes of 24 bits, one sample, and none.
    let full = (1 << 23) - 1;
    for s in [vec![], vec![(full, -full - 1)], vec![(-full - 1, -full - 1); 4096], vec![(full, full); 4096]] {
        let _ = rxlevel::analyse(&s, 192_000.0);
        let _ = spectrum::strongest_tone(&s, 192_000.0, 100.0);
        let _ = spectrum::noise_dbfs_hz(&s, 192_000.0);
    }
}

/// The radio ports a session hears, and 7251 for IDENTIFY.
const NOISE_PORTS: [u16; 8] = [1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251];

/// A radio that answers every datagram with random ones, from the port's own socket or any
/// other: registers (a lone TX_ARM_STATE with drop reason 4, tlm_desc pairs), HP status, DDC0
/// and management replies, all mutated. The answers are fixed by `seed`.
fn noise_radio(seed: u64) -> g7250ctl::p2::session::Radio {
    use std::net::{IpAddr, Ipv4Addr, UdpSocket};
    let (offset, socks) = (0..200u32)
        .find_map(|i| {
            // The highest port, 7251, plus the offset stays below 65536: offsets 30000 to 54999.
            let offset = 30_000 + ((std::process::id().wrapping_mul(7919).wrapping_add(i * 331)) % 25_000) as u16;
            let s: Result<Vec<_>, _> = NOISE_PORTS.iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
            s.ok().map(|s| (offset, s))
        })
        .expect("no free port set");
    let mut hp = vec![0u8; 60];
    hp[14..16].copy_from_slice(&777u16.to_be_bytes());
    let mut ddc = vec![0u8; 16];
    ddc[12..14].copy_from_slice(&24u16.to_be_bytes());
    ddc[14..16].copy_from_slice(&2u16.to_be_bytes());
    ddc.extend([0, 0, 1, 0xFF, 0xFF, 0xFF, 0, 0, 2, 0, 0, 3]);
    let seeds: Vec<(usize, Vec<u8>)> = vec![
        (6, packets::registers(0, &[(regs::TX_ARM_STATE, 4 << 16)])),
        (6, packets::registers(0, &[(regs::TX_ARM_TOKEN, 1), (regs::TX_ARM_STATE, 0x0001_0000)])),
        (6, packets::registers(0, &[(0x00BE, 3), (0x00BF, 0x0300_0000), (0x00C1, 0x0306_0000), (0x00C3, 0x0304_0000), (regs::SENSOR_VALID, 0b11)])),
        (6, packets::registers(0, &[(regs::WRITE_STATUS, 0x0201_0001), (regs::TLM_SWR, 0)])),
        (1, hp),
        (5, ddc),
    ];
    let all: Vec<UdpSocket> = socks.iter().map(|s| s.try_clone().unwrap()).collect();
    for (k, s) in socks.into_iter().enumerate() {
        let all: Vec<UdpSocket> = all.iter().map(|s| s.try_clone().unwrap()).collect();
        let seeds = seeds.clone();
        std::thread::spawn(move || {
            let mut r = Rng(seed ^ ((k as u64 + 1) * 0x9E37_79B9));
            let mut buf = [0u8; 2048];
            while let Ok((_, from)) = s.recv_from(&mut buf) {
                if NOISE_PORTS[k] == 7251 {
                    // A management reply: the request's id and command, a mutated IDENTIFY.
                    let id = [buf[4], buf[5], buf[6], buf[7]];
                    let cmd = [buf.get(8).copied().unwrap_or(0), buf.get(9).copied().unwrap_or(0)];
                    let ok = reply(id, cmd, 0, &identify_payload(5, 1000));
                    let d = input(&mut r, &[ok]);
                    let _ = s.send_to(&d, from);
                    continue;
                }
                for _ in 0..1 + r.below(4) {
                    let (port_k, seed) = &seeds[r.below(seeds.len())];
                    let d = input(&mut r, std::slice::from_ref(seed));
                    // Mostly from the port the kind belongs to, sometimes from any.
                    let at = if r.below(4) == 0 { r.below(all.len()) } else { *port_k };
                    let _ = all[at].send_to(&d, from);
                }
            }
        });
    }
    g7250ctl::p2::session::Radio { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), offset }
}

/// A session against the noise radio: start, pump, the telemetry read, stop. Each call gives a
/// value or an error; none may panic or hang.
#[test]
fn a_running_session_fed_random_datagrams() {
    bounded(a_running_session_fed_random_datagrams_cases);
}

fn a_running_session_fed_random_datagrams_cases() {
    use g7250ctl::measure::capture;
    use g7250ctl::p2::session::{Incoming, Session, Setup};
    use std::time::{Duration, Instant};
    let radio = noise_radio(41);
    let (mut seen, mut taken) = ([0u32; 4], 0);
    for round in 0..24 {
        let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut s = Session::new(sock, radio);
        let setup = Setup { hw_timer: true, ddc0_rate: (round % 2 == 0).then_some(192), ddc0_hz: 7_000_000 };
        if s.start(setup).is_ok() {
            let r = s.pump(Instant::now() + Duration::from_millis(80), &mut |i| {
                seen[match i {
                    Incoming::Registers(_) => 0,
                    Incoming::HpStatus(_) => 1,
                    Incoming::Ddc(_) => 2,
                    _ => 3,
                }] += 1;
            });
            if r.is_err() && s.taken_over() {
                taken += 1;
            }
            if !s.taken_over() {
                let _ = capture::telemetry(&mut s);
            }
        }
        for a in regs::TELEMETRY {
            let _ = regs::telemetry_value(&s.registers, a);
        }
        for (a, v) in s.registers.clone() {
            let _ = regs::describe(a, v);
            let _ = regs::beyond_record(a, s.registers.get(&regs::CAP_LENGTH).copied());
        }
        let _ = s.stop();
    }
    assert!(seen[0] > 0 && seen[1] > 0 && seen[2] > 0, "every kind reached the session: {seen:?}");
    eprintln!("noise: {seen:?} datagrams by kind, {taken} rounds ended as taken over");
}
