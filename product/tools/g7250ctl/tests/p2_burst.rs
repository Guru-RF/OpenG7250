// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The B2.3 host note (0054) against the P2 fake, which notes when each datagram arrives: however
//! fast the session is asked for changes, its High Priority packets go out at least 1 ms apart,
//! so no three arrive within 2 ms, and each one carries the state in force when it went.

mod common;

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use common::p2::p2_fake;
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::session::{Session, Setup, HP_MIN_GAP};

#[test]
fn high_priority_packets_keep_1_ms_apart() {
    let f = p2_fake(Box::new(|_, _| vec![]));
    let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    s.setup_gap = Duration::from_millis(5);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 }).unwrap();
    // A burst of changes, as a host that sends on every change would make: 30 retunes, two TX
    // settings, a keepalive pump and the stop, all back to back.
    let t0 = Instant::now();
    for i in 0..30u64 {
        s.set_ddc0_hz(7_000_000 + i * 1000).unwrap();
    }
    s.set_tx(7_100_000, 0).unwrap();
    s.set_tx(7_200_000, 0).unwrap();
    s.stop().unwrap();
    let sent = 33;
    // Host side: 33 packets after the run packet need at least 33 gaps of 1 ms.
    assert!(t0.elapsed() >= HP_MIN_GAP * (sent - 1), "{:?}", t0.elapsed());
    std::thread::sleep(Duration::from_millis(100));
    let times = f.times_on(port::HIGH_PRIORITY);
    let hp = f.on(port::HIGH_PRIORITY);
    assert_eq!(hp.len(), 1 + sent as usize, "the run packet and every change: none merged away");
    // At the radio's side: never three within 2 ms, judged on the kernel's arrival stamps, which
    // a busy receive thread does not move (the fake's own receive times can bunch behind it).
    // The bound is the one this test always had. Where the system gives no stamps the window
    // rule is not judged here; the host-side gap above still is.
    let stamps = f.stamps_on(port::HIGH_PRIORITY);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    assert!(!stamps.is_empty(), "the kernel's stamps are on where the system has them");
    if !stamps.is_empty() {
        assert_eq!(stamps.len(), times.len(), "a stamp for every High Priority packet");
        for w in stamps.windows(3) {
            assert!(w[2] - w[0] >= Duration::from_millis(2) - Duration::from_micros(300), "three High Priority packets within {:?} by the kernel's stamps", w[2] - w[0]);
        }
    }
    // Each packet carries the state of its time: the last retune before the TX settings.
    assert_eq!(&hp[30][9..13], &packets::phase_word(7_029_000).to_be_bytes());
    assert_eq!(hp.last().unwrap()[4], 0, "the stop last");
}
