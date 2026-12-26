// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `p2 rate` (T-B6-08) and `measure rxlevel` through the binary against a fake radio that streams DDC0 at the rate the
//! host asks for (rate / 238 packets per second, deadline-paced), optionally losing packets.

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;

const PORTS: [u16; 6] = [1024, 1025, 1026, 1027, 1035, 7250];

/// The capability record answer: echo, magic, version 1.1, length, streams bit 0, ddc_rates.
fn record(ddc_rates: u32, streams: u32) -> Vec<u8> {
    let len = 0x11u32;
    let mut pairs = vec![(regs::CAP_REQUEST, 1)];
    for a in 0..len {
        let v = match a {
            0 => 0x4737_3235,
            1 => 0x0001_0001,
            2 => len,
            0x0C => streams,
            0x10 => ddc_rates,
            _ => 0,
        };
        pairs.push((a as u16, v));
    }
    packets::registers(0, &pairs)
}

fn random_u16() -> u16 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u8(0);
    h.finish() as u16
}

/// A fake that streams DDC0 while run is set. `drop_every`: leave out every n-th packet (0: none).
fn streaming_fake(streams: u32, drop_every: u32) -> u16 {
    for _ in 0..50 {
        let offset = 20_000 + random_u16() % 20_000;
        let socks: Result<Vec<_>, _> = PORTS.iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
        let Ok(socks) = socks else { continue };
        let find = |p: u16| socks[PORTS.iter().position(|x| *x == p).unwrap()].try_clone().unwrap();
        let rate = Arc::new(AtomicU16::new(48));
        let running = Arc::new(AtomicBool::new(false));
        let client: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
        // Registers: the record on CAP_REQUEST, DDC0 running in STREAM_STATUS.
        let regs_sock = find(port::REGISTERS);
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = regs_sock.recv_from(&mut buf) {
                let pairs = packets::parse_registers(&buf[..n]);
                if pairs.contains(&(regs::CAP_REQUEST, 1)) {
                    let _ = regs_sock.send_to(&record(0b11, streams), from);
                } else {
                    let out: Vec<(u16, u32)> = pairs.iter().map(|(a, _)| (*a, if *a == regs::STREAM_STATUS { 0x80 } else { 0 })).collect();
                    let _ = regs_sock.send_to(&packets::registers(0, &out), from);
                }
            }
        });
        let ddc_spec = find(port::DDC_SPECIFIC);
        let r2 = rate.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, _)) = ddc_spec.recv_from(&mut buf) {
                if n > 19 {
                    r2.store(u16::from_be_bytes([buf[18], buf[19]]), Ordering::SeqCst);
                }
            }
        });
        let hp = find(port::HIGH_PRIORITY);
        let (run2, client2) = (running.clone(), client.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((_, from)) = hp.recv_from(&mut buf) {
                *client2.lock().unwrap() = Some(from);
                run2.store(buf[4] & 1 == 1, Ordering::SeqCst);
            }
        });
        let ddc_out = find(port::DDC0_IQ);
        thread::spawn(move || {
            let mut seq = 0u32;
            let mut next = Instant::now();
            loop {
                let to = *client.lock().unwrap();
                match to.filter(|_| running.load(Ordering::SeqCst)) {
                    Some(to) => {
                        let period = Duration::from_secs_f64(238.0 / (rate.load(Ordering::SeqCst) as f64 * 1000.0));
                        if drop_every == 0 || !(seq + 1).is_multiple_of(drop_every) {
                            let mut p = vec![0u8; 16 + 6 * 238];
                            p[0..4].copy_from_slice(&seq.to_be_bytes());
                            p[12..14].copy_from_slice(&24u16.to_be_bytes());
                            p[14..16].copy_from_slice(&238u16.to_be_bytes());
                            let _ = ddc_out.send_to(&p, to);
                        }
                        seq = seq.wrapping_add(1);
                        next += period;
                        if let Some(d) = next.checked_duration_since(Instant::now()) {
                            thread::sleep(d);
                        } else if Instant::now() - next > Duration::from_millis(50) {
                            next = Instant::now();
                        }
                    }
                    None => {
                        next = Instant::now();
                        thread::sleep(Duration::from_millis(2));
                    }
                }
            }
        });
        // Keep the 1024 and 1026 sockets open so the set-up packets have somewhere to go.
        let keep = (find(1024), find(1026));
        thread::spawn(move || {
            let _keep = keep;
            thread::sleep(Duration::from_secs(60));
        });
        return offset;
    }
    panic!("no free port set");
}

fn rate(offset: u16, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["p2", "rate", "127.0.0.1", "--port-offset", &offset.to_string(), "--seconds", "1", "--tolerance", "3"])
        .args(extra)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_clean_stream_passes_at_every_offered_rate() {
    let (code, text) = rate(streaming_fake(1, 0), &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("  48 ksps:") && text.contains("  96 ksps:"), "every offered rate: {text}");
    assert_eq!(text.matches(": pass").count(), 2, "{text}");
}

#[test]
fn lost_packets_stop_the_check() {
    let (code, text) = rate(streaming_fake(1, 10), &["--rate", "96"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains(" lost") && text.contains("STOP") && !text.contains(" 0 lost"), "{text}");
}

#[test]
fn ddc0_not_offered_stops_before_any_session() {
    let (code, text) = rate(streaming_fake(0, 0), &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("DDC0 is not offered"), "{text}");
}

#[test]
fn a_rate_the_record_does_not_offer_is_refused() {
    let (code, text) = rate(streaming_fake(1, 0), &["--rate", "192"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("192 ksps is not offered"), "{text}");
}

fn rxlevel(offset: u16, dir: &std::path::Path, points: &str, extra: &[&str]) -> (Option<i32>, String) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("points.txt"), points).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "rxlevel", "127.0.0.1", "--port-offset", &offset.to_string(), "--f0", "14000000", "--samples", "2048"])
        .arg("--out")
        .arg(dir.join("rx.csv"))
        .arg("--points")
        .arg(dir.join("points.txt"))
        .args(extra)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-rate-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn rxlevel_logs_every_offered_rate_from_a_points_file() {
    let d = scratch("rxlevel");
    let (code, text) = rxlevel(streaming_fake(1, 0), &d, "p1 dbm=-73 hz=14001000\nquiet off\n", &[]);
    assert_eq!(code, Some(0), "{text}");
    let csv = std::fs::read_to_string(d.join("rx.csv")).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 1 + 4, "header and two points at 48 and 96: {csv}");
    assert!(lines[0].starts_with("unix_time,label,gen_dbm,") && lines[0].ends_with(",fs_dbm,note"));
    assert!(lines[1].contains(",p1,-73.00,14001000,14000000,48,2048,0,") && lines[2].contains(",96,2048,0,"), "{csv}");
    // The fake sends zeros: no tone, so no level at full scale.
    assert!(text.contains("  48 ksps: no point gives the level at full scale") && text.contains("4 rows written"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn rxlevel_stops_before_the_csv_when_ddc0_is_not_offered() {
    let d = scratch("rxlevel-off");
    let (code, text) = rxlevel(streaming_fake(0, 0), &d, "p1 off\n", &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("DDC0 is not offered"), "{text}");
    assert!(!d.join("rx.csv").exists(), "no CSV made");
    let (code, text) = rxlevel(streaming_fake(1, 0), &d, "p1 off\n", &["--rate", "192"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("192 ksps is not offered"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}
