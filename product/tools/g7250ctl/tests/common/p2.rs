// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! A small P2 fake for the tests of owner writes: it listens on every radio port at an offset,
//! pushes `TX_ARM_TOKEN` when a High Priority packet with run set comes, and answers each
//! written register with what `answer` returns (for a read-only address where it returns
//! nothing: the value 0 and `READ_ONLY`, as B8.4a). Everything received is kept in `seen`, by radio port.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::Radio;

const PORTS: [u16; 7] = [1024, 1025, 1026, 1027, 1029, 1035, 7250];
pub const TOKEN: u32 = 0x1234_0001;

/// The pairs the fake sends back for one written pair (address, value).
pub type Answer = Box<dyn FnMut(u16, u32) -> Vec<(u16, u32)> + Send>;

/// (radio port, datagram, time of receipt).
pub type Seen = Arc<Mutex<Vec<(u16, Vec<u8>, Instant)>>>;

pub struct P2Fake {
    pub radio: Radio,
    pub seen: Seen,
}

impl P2Fake {
    /// The datagrams received on one radio port.
    pub fn on(&self, p: u16) -> Vec<Vec<u8>> {
        self.seen.lock().unwrap().iter().filter(|s| s.0 == p).map(|s| s.1.clone()).collect()
    }

    /// When the datagrams on one radio port were received.
    pub fn times_on(&self, p: u16) -> Vec<Instant> {
        self.seen.lock().unwrap().iter().filter(|s| s.0 == p).map(|s| s.2).collect()
    }
}

fn bind_all() -> (u16, Vec<UdpSocket>) {
    for i in 0..200u32 {
        let offset = 30_000 + ((std::process::id().wrapping_mul(7919).wrapping_add(i * 263)) % 20_000) as u16;
        let socks: Result<Vec<_>, _> = PORTS.iter().map(|p| UdpSocket::bind(("127.0.0.1", p + offset))).collect();
        if let Ok(s) = socks {
            return (offset, s);
        }
    }
    panic!("no free port set");
}

pub fn p2_fake(answer: Answer) -> P2Fake {
    let (offset, socks) = bind_all();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(answer));
    let by_port: Vec<(u16, UdpSocket)> = PORTS.iter().copied().zip(socks).collect();
    let regs_out = by_port.iter().find(|s| s.0 == port::REGISTERS).unwrap().1.try_clone().unwrap();
    for (p, s) in by_port {
        let (seen, answer, regs_out) = (seen.clone(), answer.clone(), regs_out.try_clone().unwrap());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                let d = buf[..n].to_vec();
                seen.lock().unwrap().push((p, d.clone(), Instant::now()));
                match p {
                    port::HIGH_PRIORITY if d[4] & 1 == 1 => {
                        let _ = regs_out.send_to(&packets::registers(0, &[(regs::TX_ARM_TOKEN, TOKEN)]), from);
                    }
                    port::REGISTERS => {
                        let mut out = Vec::new();
                        for (a, v) in packets::parse_registers(&d) {
                            let mine = (answer.lock().unwrap())(a, v);
                            if mine.is_empty() && regs::is_read_only(a) {
                                out.push((a, 0));
                                out.push((regs::WRITE_STATUS, (a as u32) << 16 | 2));
                            }
                            out.extend(mine);
                        }
                        if !out.is_empty() {
                            let _ = regs_out.send_to(&packets::registers(0, &out), from);
                        }
                    }
                    _ => {}
                }
            }
        });
    }
    P2Fake { radio: Radio { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), offset }, seen }
}
