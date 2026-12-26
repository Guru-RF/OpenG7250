// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A fake for the data-file commands: IDENTIFY on 7251 (MAC 02:00:00:00:00:aa, version 1.2.300)
//! and READ_LOG (fw's two start lines),
//! P2 discovery on 1024 (fw 0.1, beta) and the capability record on 7250 (one tx_band entry,
//! 7.0-7.2 MHz at 100 W),
//! all at one offset.

use std::net::UdpSocket;
use std::thread;

use g7250_proto::discovery::{self, Identity, Status};
use g7250ctl::p2::{packets, regs};

/// The fake's log (A1.7): a start, then a measurement build's two start lines.
pub const LOG: [&str; 3] = ["start after power-on: log kept", "measurement build: P-RF-2 00001a3600 P-RF-3 010000000000016788", "measurement build: chain A bits 1"];

pub fn record(tx_band_count: u32) -> Vec<u8> {
    // Band 0: 7.0-7.2 MHz, 100 W SSB/CW/FM, 25 W AM.
    let len = 0x25u32;
    let mut pairs = vec![(regs::CAP_REQUEST, 1)];
    for a in 0..len {
        let v = match a {
            0 => 0x4737_3235,
            1 => 0x0001_0001,
            2 => len,
            0x21 => tx_band_count,
            0x22 => 7_000_000,
            0x23 => 7_200_000,
            0x24 => 1000 << 16 | 250,
            _ => 0,
        };
        pairs.push((a as u16, v));
    }
    packets::registers(0, &pairs)
}

/// The fake: management, discovery and the record at one offset. Returns the offset.
pub fn fake(serial: Option<&'static str>) -> u16 {
    for i in 0..100u32 {
        let offset = 21_000 + ((std::process::id().wrapping_mul(7919).wrapping_add(i * 331)) % 20_000) as u16;
        let socks: Result<Vec<_>, _> = [7251u16, 1024, 7250].iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
        let Ok(mut socks) = socks else { continue };
        let (caps, disc, mgmt) = (socks.pop().unwrap(), socks.pop().unwrap(), socks.pop().unwrap());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = mgmt.recv_from(&mut buf) {
                let d = &buf[..n];
                // READ_LOG: a start, then a measurement build's two start lines (fw 0bb3282).
                if u16::from_be_bytes(super::cmd_of(d)) == g7250_proto::mgmt::Command::ReadLog as u16 {
                    let first = super::payload_of(d).get(..4).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()));
                    let p: Vec<u8> = LOG.iter().enumerate().skip(first as usize).flat_map(|(i, t)| super::log_entry(i as u32, 1000 * i as u32, t)).collect();
                    let _ = mgmt.send_to(&super::reply(super::id_of(d), super::cmd_of(d), 0, &p), from);
                    continue;
                }
                let mut p = super::identify_payload(0xaa, 1000);
                if let Some(s) = serial {
                    p.extend([3, s.len() as u8]);
                    p.extend(s.as_bytes());
                }
                let _ = mgmt.send_to(&super::reply(super::id_of(d), super::cmd_of(d), 0, &p), from);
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

