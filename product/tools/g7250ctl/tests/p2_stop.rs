// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The stop packet (B5.4; 0108): run clear, PTT clear, the state in force kept in its other
//! fields (not defaults), and the next High Priority number. The radio applies none of those
//! other fields (0108; T-B5-24 judges that on the radio side).

mod common;

use std::net::UdpSocket;
use std::time::Duration;

use common::p2::p2_fake;
use g7250ctl::p2::packets::{self, port};
use g7250ctl::p2::session::{Session, Setup};

#[test]
fn stop_keeps_the_state_in_force() {
    let f = p2_fake(Box::new(|_, _| vec![]));
    let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), f.radio);
    s.setup_gap = Duration::from_millis(5);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 }).unwrap();
    s.set_ddc0_hz(14_200_000).unwrap();
    s.set_tx(14_200_000, 0).unwrap();
    let before = s.hp_last_number();
    s.stop().unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let hp = f.on(port::HIGH_PRIORITY);
    let (running, stop) = (&hp[hp.len() - 2], &hp[hp.len() - 1]);
    assert_eq!((running[4] & 1, stop[4]), (1, 0), "run and PTT clear in the stop");
    assert_eq!(&stop[9..13], &packets::phase_word(14_200_000).to_be_bytes(), "DDC0 of the running state, not 7.1 MHz");
    assert_eq!(&stop[5..], &running[5..], "every other field as in force");
    assert_eq!(u32::from_be_bytes(stop[0..4].try_into().unwrap()), before + 1, "numbered on (B11.6a)");
}
