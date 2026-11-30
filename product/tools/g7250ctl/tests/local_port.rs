// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `--local-port`: every request goes out from the chosen local port, and the replies to it
//! are read there (management, capability record, P2 discovery).

mod common;

use std::net::{SocketAddr, UdpSocket};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use common::*;

use g7250_proto::mgmt::Command;
use g7250ctl::transport::Client;
use g7250ctl::{caps, discover, transport};

/// A port that was free a moment ago.
fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A peer that reports the source of each datagram and answers it with `answer(datagram)`.
fn peer(answer: fn(&[u8]) -> Vec<u8>) -> (SocketAddr, mpsc::Receiver<SocketAddr>) {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = s.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = s.recv_from(&mut buf) {
            let _ = tx.send(from);
            let r = answer(&buf[..n]);
            if !r.is_empty() {
                let _ = s.send_to(&r, from);
            }
        }
    });
    (addr, rx)
}

#[test]
fn management_requests_go_out_from_the_chosen_port() {
    let (addr, rx) = peer(|d| reply(id_of(d), cmd_of(d), 0, &[]));
    let port = free_port();
    let mut c = Client::on_port(port).unwrap();
    c.policy = fast();
    c.request(addr, Command::GetStats, &[], None).unwrap();
    assert_eq!(rx.recv().unwrap().port(), port);
}

#[test]
fn a_port_in_use_is_named() {
    let held = UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let e = transport::bind(port).unwrap_err();
    assert!(e.to_string().contains(&format!("local port {port}")), "{e}");
}

#[test]
fn caps_uses_the_chosen_port_but_never_7250() {
    let port = free_port();
    assert_eq!(caps::socket_on(port).unwrap().local_addr().unwrap().port(), port);
    let e = caps::socket_on(7250).unwrap_err();
    assert!(e.to_string().contains("7250"), "{e}");
}

#[test]
fn p2_discovery_uses_the_chosen_port_but_never_1024() {
    let (addr, rx) = peer(|_| {
        let mut r = vec![0u8; 60];
        r[4] = 0x02;
        r[5..11].copy_from_slice(&[0x02, 1, 2, 3, 4, 5]);
        r[11] = 200;
        r[12] = 44;
        r[13] = 12;
        r[20] = 1;
        r[21] = 1;
        r
    });
    let port = free_port();
    let found = discover::p2_all_on(port, &[addr], addr.port(), Duration::from_millis(150), Duration::from_millis(30), 5).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(rx.recv().unwrap().port(), port);
    let e = discover::p2_all_on(1024, &[addr], addr.port(), Duration::from_millis(50), Duration::from_millis(30), 0).unwrap_err();
    assert!(e.to_string().contains("1024"), "{e}");
}
