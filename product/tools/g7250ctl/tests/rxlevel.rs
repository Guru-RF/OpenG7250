// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure rxlevel` against a fake that streams a DDC0 tone: one row per point and rate, the
//! level at full scale from the tone, and a stop when DDC0 does not run.

mod common;

use std::f64::consts::PI;
use std::net::UdpSocket;
use std::sync::Arc;

use common::p2::{p2_fake_streaming, p2_fake_streaming_rated, DdcSource, RatedSource};
use g7250ctl::measure::rxlevel::{self, Plan};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{Session, Setup};

/// A tone at +1 kHz at -20 dBFS, taken at 48 kS/s.
fn tone() -> DdcSource {
    Arc::new(|n| {
        let ph = 2.0 * PI * 1_000.0 * n as f64 / 48_000.0;
        let a = 0.1 * 8_388_608.0;
        ((a * ph.cos()) as i32, (a * ph.sin()) as i32)
    })
}

fn session(stream_status: u32) -> (common::p2::P2Fake, Session) {
    let f = p2_fake_streaming(Box::new(move |a, _| if a == regs::STREAM_STATUS { vec![(a, stream_status)] } else { vec![] }), Some(tone()));
    let s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    (f, s)
}

#[test]
fn one_row_per_point_and_rate_with_the_level_at_full_scale() {
    let (f, mut s) = session(0x80);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 14_000_000 }).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    for l in ["p1 dbm=-73 hz=14001000", "bad dbm=3", "quiet off", "p1 off", ""] {
        tx.send(l.to_string()).unwrap();
    }
    let dir = std::env::temp_dir().join(format!("g7250ctl-rxlevel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let plan = Plan { ddc0_hz: 14_000_000, rates: &[48, 96], samples: 4096, iq_dir: Some(&dir) };
    let (mut out, mut said) = (Vec::new(), String::new());
    let rows = rxlevel::log_points(&mut s, &rx, &plan, &mut out, &mut |m| said.push_str(m)).unwrap();
    s.stop().unwrap();
    assert_eq!(rows.len(), 4, "two points at two rates: {said}");
    assert!(said.contains("give both dbm= and hz=") && said.contains("p1: label used already"), "{said}");
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].contains(",p1,-73.00,14001000,14000000,48,4096,0,"), "{}", lines[0]);
    assert!(lines[1].contains(",p1,-73.00,14001000,14000000,96,4096,"), "{}", lines[1]);
    assert!(lines[2].contains(",quiet,,,14000000,48,") && lines[2].ends_with("generator off"), "{}", lines[2]);
    // -73 dBm gives -20 dBFS at 48 kS/s: full scale is at -53 dBm.
    let fs = rows[0].fs_dbm().unwrap();
    assert!((fs + 53.0).abs() < 0.3, "{fs}");
    let summary = rxlevel::summary(&rows);
    assert!(summary[0].starts_with("  48 ksps: level at ADC full scale -5") && summary[0].contains("noise with the generator off"), "{summary:?}");
    // At 96 the fake's tone, made for 48 kS/s, lies at +2 kHz: not the generator's.
    assert_eq!(rows[1].offset_ok(), Some(false));
    let iq = std::fs::read_to_string(dir.join("p1-48k.txt")).unwrap();
    assert_eq!(iq.lines().count(), 1 + 4096);
    assert!(dir.join("quiet-96k.txt").exists());
    std::fs::remove_dir_all(&dir).unwrap();
    // Never keyed: no High Priority packet with PTT.
    assert!(f.on(1027).iter().all(|p| p[4] & 0xFE == 0));
}

#[test]
fn ddc0_not_running_ends_the_run_with_its_reason() {
    let (_f, mut s) = session(2);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 14_000_000 }).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send("p1 dbm=-73 hz=14001000".to_string()).unwrap();
    let plan = Plan { ddc0_hz: 14_000_000, rates: &[48], samples: 4096, iq_dir: None };
    let mut out = Vec::new();
    let e = rxlevel::log_points(&mut s, &rx, &plan, &mut out, &mut |_| {}).unwrap_err();
    s.stop().unwrap();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    assert!(e.to_string().contains("DDC0 does not run at 48 ksps: not offered"), "{e}");
    assert!(out.is_empty(), "no row");
}

#[test]
fn no_capture_holds_samples_of_two_rates() {
    // B11.7 and B6.5 (spec 4211d99): a DDC0 packet carries no rate, and the fake changes rate on
    // a packet boundary with no number skipped, so nothing in the stream shows the change. Each
    // sample says the rate it was made at (I = rate); every capture must hold one rate only, the
    // one its row names: the block starts after ctl's own rate command has settled.
    let src: RatedSource = Arc::new(|_, k| (k as i32 * 1000, -(k as i32)));
    let f = p2_fake_streaming_rated(Box::new(|a, _| if a == regs::STREAM_STATUS { vec![(a, 0x80)] } else { vec![] }), Some(src));
    let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 14_000_000 }).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    for l in ["a off", "b off", ""] {
        tx.send(l.to_string()).unwrap();
    }
    let dir = std::env::temp_dir().join(format!("g7250ctl-rxlevel-rates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    // 48, 96, then 48 and 96 again for the second point: four commanded changes.
    let plan = Plan { ddc0_hz: 14_000_000, rates: &[48, 96], samples: 4096, iq_dir: Some(&dir) };
    let (mut out, mut said) = (Vec::new(), String::new());
    let rows = rxlevel::log_points(&mut s, &rx, &plan, &mut out, &mut |m| said.push_str(m)).unwrap();
    s.stop().unwrap();
    assert_eq!(rows.len(), 4, "{said}");
    for (label, k) in [("a", 48), ("b", 48), ("a", 96), ("b", 96)] {
        let iq = std::fs::read_to_string(dir.join(format!("{label}-{k}k.txt"))).unwrap();
        let samples: Vec<&str> = iq.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(samples.len(), 4096, "{label} {k}");
        let want = format!("{} -{k}", k * 1000);
        assert!(samples.iter().all(|l| *l == want), "{label} at {k} ksps holds a sample of another rate");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
