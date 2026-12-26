// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A small P2 fake for the tests of owner writes: it listens on every radio port at an offset,
//! pushes `TX_ARM_TOKEN` when a High Priority packet with run set comes, and answers each
//! written register with what `answer` returns (for a read-only address where it returns
//! nothing: the value 0 and `READ_ONLY`, as B8.4a). Everything received is kept in `seen`, by radio port.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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
    /// (radio port, the kernel's arrival time since 1970) of every datagram, where the system
    /// gives one (`stamp`): not moved by when the fake's threads run.
    pub stamps: Arc<Mutex<Vec<(u16, Duration)>>>,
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

    /// The kernel's arrival times on one radio port; empty where the system gives none.
    pub fn stamps_on(&self, p: u16) -> Vec<Duration> {
        self.stamps.lock().unwrap().iter().filter(|s| s.0 == p).map(|s| s.1).collect()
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

/// The DDC0 samples a streaming fake sends: sample number to (I, Q).
pub type DdcSource = Arc<dyn Fn(u64) -> (i32, i32) + Send + Sync>;

/// As `DdcSource`, also given the DDC0 rate in force (ksps) for the packet being made.
pub type RatedSource = Arc<dyn Fn(u64, u16) -> (i32, i32) + Send + Sync>;

/// Samples per DDC0 packet at 24 bits (B6.4).
pub const DDC_PER_PACKET: usize = 238;

pub fn p2_fake(answer: Answer) -> P2Fake {
    p2_fake_streaming(answer, None)
}

/// As `p2_fake`, and while a session runs (High Priority byte 4 bit 0) it streams DDC0 from
/// `ddc`, one packet of 238 samples every millisecond, numbered from 0.
pub fn p2_fake_streaming(answer: Answer, ddc: Option<DdcSource>) -> P2Fake {
    p2_fake_streaming_rated(answer, ddc.map(|src| -> RatedSource { Arc::new(move |n, _| src(n)) }))
}

/// As `p2_fake_streaming`, with samples that depend on the DDC0 rate: a DDC-specific packet
/// (bytes 18-19) changes the rate from the next packet on, on a packet boundary, with no number
/// skipped. That is the change no DDC0 packet shows (B11.7, spec 4211d99): the hard case for a
/// host that must not mix two rates in one block. The rate starts at 48.
pub fn p2_fake_streaming_rated(answer: Answer, ddc: Option<RatedSource>) -> P2Fake {
    let (offset, socks) = bind_all();
    let rate = Arc::new(AtomicU16::new(48));
    let streaming = Arc::new(AtomicBool::new(false));
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let stamps = Arc::new(Mutex::new(Vec::new()));
    let answer = Arc::new(Mutex::new(answer));
    let by_port: Vec<(u16, UdpSocket)> = PORTS.iter().copied().zip(socks).collect();
    let regs_out = by_port.iter().find(|s| s.0 == port::REGISTERS).unwrap().1.try_clone().unwrap();
    let ddc_out = by_port.iter().find(|s| s.0 == port::DDC0_IQ).unwrap().1.try_clone().unwrap();
    for (p, s) in by_port {
        let (seen, stamps, answer, regs_out) = (seen.clone(), stamps.clone(), answer.clone(), regs_out.try_clone().unwrap());
        super::stamp::enable(&s);
        let (ddc, streaming, ddc_out, rate) = (ddc.clone(), streaming.clone(), ddc_out.try_clone().unwrap(), rate.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok((n, from, stamp)) = super::stamp::recv(&s, &mut buf) {
                let d = buf[..n].to_vec();
                seen.lock().unwrap().push((p, d.clone(), Instant::now()));
                if let Some(t) = stamp {
                    stamps.lock().unwrap().push((p, t));
                }
                match p {
                    port::HIGH_PRIORITY if d[4] & 1 == 1 => {
                        let _ = regs_out.send_to(&packets::registers(0, &[(regs::TX_ARM_TOKEN, TOKEN)]), from);
                        if let Some(src) = ddc.clone()
                            && !streaming.swap(true, Ordering::SeqCst)
                        {
                            let (streaming, out, rate) = (streaming.clone(), ddc_out.try_clone().unwrap(), rate.clone());
                            thread::spawn(move || stream(&out, from, &src, &streaming, &rate));
                        }
                    }
                    port::HIGH_PRIORITY => streaming.store(false, Ordering::SeqCst),
                    port::DDC_SPECIFIC if d.len() >= 20 => rate.store(u16::from_be_bytes([d[18], d[19]]), Ordering::SeqCst),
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
    P2Fake { radio: Radio { ip: IpAddr::V4(Ipv4Addr::LOCALHOST), offset }, seen, stamps }
}

fn stream(out: &UdpSocket, to: SocketAddr, src: &RatedSource, on: &AtomicBool, rate: &AtomicU16) {
    let mut n: u64 = 0;
    let mut seq: u32 = 0;
    while on.load(Ordering::SeqCst) {
        let k = rate.load(Ordering::SeqCst);
        let mut d = vec![0u8; 16];
        d[0..4].copy_from_slice(&seq.to_be_bytes());
        d[12..14].copy_from_slice(&24u16.to_be_bytes());
        d[14..16].copy_from_slice(&(DDC_PER_PACKET as u16).to_be_bytes());
        for _ in 0..DDC_PER_PACKET {
            let (i, q) = src(n, k);
            d.extend(&i.to_be_bytes()[1..]);
            d.extend(&q.to_be_bytes()[1..]);
            n += 1;
        }
        let _ = out.send_to(&d, to);
        seq = seq.wrapping_add(1);
        thread::sleep(Duration::from_millis(1));
    }
}
