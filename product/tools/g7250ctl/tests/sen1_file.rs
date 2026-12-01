// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `measure sen1-file` through the binary: a fake answers IDENTIFY (7251), P2 discovery (1024)
//! and the capability record (7250); the tool reads the CSVs, derives P-SEN-1 and writes the
//! data file of measurement-protocols.md 0.5, never over an existing one.

mod common;

use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::thread;

use g7250_proto::discovery::{self, Identity, Status};
use g7250ctl::measure::psen1::{POWER_COLUMNS, SUPPLY_COLUMNS};
use g7250ctl::p2::{packets, regs};

fn record(tx_band_count: u32) -> Vec<u8> {
    let len = 0x22u32;
    let mut pairs = vec![(regs::CAP_REQUEST, 1)];
    for a in 0..len {
        let v = match a {
            0 => 0x4737_3235,
            1 => 0x0001_0001,
            2 => len,
            0x21 => tx_band_count,
            _ => 0,
        };
        pairs.push((a as u16, v));
    }
    packets::registers(0, &pairs)
}

/// The fake: management, discovery and the record at one offset. Returns the offset.
fn fake(serial: Option<&'static str>) -> u16 {
    for i in 0..100u32 {
        let offset = 21_000 + ((std::process::id().wrapping_mul(7919).wrapping_add(i * 331)) % 20_000) as u16;
        let socks: Result<Vec<_>, _> = [7251u16, 1024, 7250].iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
        let Ok(mut socks) = socks else { continue };
        let (caps, disc, mgmt) = (socks.pop().unwrap(), socks.pop().unwrap(), socks.pop().unwrap());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = mgmt.recv_from(&mut buf) {
                let d = &buf[..n];
                let mut p = common::identify_payload(0xaa, 1000);
                if let Some(s) = serial {
                    p.extend([3, s.len() as u8]);
                    p.extend(s.as_bytes());
                }
                let _ = mgmt.send_to(&common::reply(common::id_of(d), common::cmd_of(d), 0, &p), from);
            }
        });
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((_, from)) = disc.recv_from(&mut buf) {
                let id = Identity { mac: [0x02, 0, 0, 0, 0, 0xaa], fw_major: 0, fw_minor: 1, beta: true, num_ddc: 1 };
                let _ = disc.send_to(&discovery::reply(&id, Status::Available), from);
            }
        });
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = caps.recv_from(&mut buf) {
                if packets::parse_registers(&buf[..n]).contains(&(regs::CAP_REQUEST, 1)) {
                    let _ = caps.send_to(&record(1), from);
                }
            }
        });
        return offset;
    }
    panic!("no free port set");
}

const N: f64 = 4000.0;

/// The inputs of a run that passes: seven supply points (c = 20), one band with five drive
/// points, the two loads of 2.5, and the CW and two-tone steps of 2.4 (a peak detector).
fn inputs(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    std::fs::create_dir_all(dir).unwrap();
    let mut s = SUPPLY_COLUMNS.join(",") + "\n";
    for (i, mv) in [11800u32, 12500, 13200, 13800, 14500, 15200, 15800].iter().enumerate() {
        let raw = *mv as f64 / 20_000.0 * N;
        s += &format!("{}.5,s{i},{mv},{mv},20,{raw:.2},{},{}\n", 1_797_328_800 + i, raw as u32, raw as u32 + 1);
    }
    let raw = |mw: f64, k: f64| (mw / 1000.0).sqrt() / k * N;
    let mut p = POWER_COLUMNS.join(",") + "\n";
    for i in 1..=5 {
        let mw = 5_000.0 * i as f64;
        p += &format!("1797329000,2.3,0,7100000,{},50,500,20,{mw},0,{:.2},0,0,{:.3},{:.2}\n", 20 * i, raw(mw, 0.5), raw(mw / 1e4, 0.4), raw(mw, 0.1));
    }
    for load in [25, 100] {
        p += &format!("1797329100,2.5,0,7100000,40,{load},500,20,12500,{:.1},{:.2},0,0,{:.2},{:.2}\n", 12_500.0 / 9.0, raw(12_500.0, 0.5), raw(12_500.0 / 9.0, 0.4), raw(12_500.0, 0.1));
    }
    p += "1797329200,2.4-cw,0,7100000,50,50,500,20,25000,,1000,0,0,,\n1797329201,2.4-two_tone,0,7100000,50,50,500,20,25000,,990,0,0,,\n";
    let meta = "operator = ON8ST\nsupply_mV = 13800\nambient_mC = 21000\nequipment = dmm, Fluke 87V, 1234, 2026-06-01\nequipment = wattmeter, Bird 43, 77, 2026-05-01\n";
    let (sp, pp, mp) = (dir.join("supply.csv"), dir.join("power.csv"), dir.join("meta.txt"));
    std::fs::write(&sp, s).unwrap();
    std::fs::write(&pp, p).unwrap();
    std::fs::write(&mp, meta).unwrap();
    (sp, pp, mp)
}

fn run(offset: u16, dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let (sp, pp, mp) = (dir.join("supply.csv"), dir.join("power.csv"), dir.join("meta.txt"));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "sen1-file", "127.0.0.1", "--port-offset", &offset.to_string(), "--coupler", "1"])
        .arg("--meta")
        .arg(mp)
        .arg("--supply")
        .arg(sp)
        .arg("--power")
        .arg(pp)
        .arg("--out-dir")
        .arg(dir)
        .args(extra)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-sen1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

const NAME: &str = "0200000000aa-P-SEN-1-20261215T100000Z.json";

#[test]
fn a_run_that_passes_writes_the_file_with_the_encoded_value() {
    let d = scratch("pass");
    inputs(&d);
    let (code, text) = run(fake(Some("7250-0042")), &d, &["--n-divisor", "4000"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(&format!("{NAME} written: verdict pass")), "{text}");
    assert!(text.contains("--entry P-SEN-1=01010b0fa001312d0001"), "the Table P-2 bytes: {text}");
    let j = std::fs::read_to_string(d.join(NAME)).unwrap();
    for want in [
        "\"unit\": {\"mac\":\"0200000000aa\",\"serial\":\"7250-0042\"}",
        "\"build\": {\"fw_version\":1,\"beta\":1,\"version_string\":\"1.2.300\"}",
        "\"date\": \"2026-12-15T10:00:00Z\"",
        "\"conditions\": {\"supply_mV\":13800,\"ambient_mC\":21000}",
        "{\"role\":\"wattmeter\",\"model\":\"Bird 43\",\"serial\":\"77\",\"cal_date\":\"2026-05-01\"}",
        "\"label\":\"s0\",\"supply_set_mV\":11800,",
        "\"section\":\"2.4-two_tone\",",
        "\"supply_c\":20000000",
        "\"verdict\": \"pass\"",
        "\"encoded\": \"01010b0fa001312d0001",
    ] {
        assert!(j.contains(want), "{want}\n{j}");
    }
    assert_eq!(j.matches("\"used\":true").count(), 7 + 5 + 2 + 2, "every row used");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn without_n_the_file_says_fail_and_a_second_run_does_not_overwrite_it() {
    let d = scratch("noN");
    inputs(&d);
    let off = fake(Some("7250-0042"));
    let (code, text) = run(off, &d, &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("2.1-N        FAIL N not given"), "{text}");
    let j = std::fs::read_to_string(d.join(NAME)).unwrap();
    assert!(j.contains("\"verdict\": \"fail\"") && !j.contains("encoded"), "{j}");
    let (code, text) = run(off, &d, &["--n-divisor", "4000"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("never overwritten"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn the_serial_comes_from_the_meta_file_or_the_radio_and_they_must_agree() {
    let d = scratch("serial");
    inputs(&d);
    let (code, text) = run(fake(None), &d, &["--n-divisor", "4000"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("give serial = LABEL"), "{text}");
    std::fs::write(d.join("meta.txt"), std::fs::read_to_string(d.join("meta.txt")).unwrap() + "serial = 7250-0099\n").unwrap();
    let (code, text) = run(fake(Some("7250-0042")), &d, &["--n-divisor", "4000"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("the meta file says 7250-0099, the radio 7250-0042"), "{text}");
    std::fs::remove_dir_all(&d).unwrap();
}
