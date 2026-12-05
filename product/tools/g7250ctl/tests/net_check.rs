// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl net-check` against a fake radio on 127.0.0.1: P2 discovery on one port, IDENTIFY and
//! GET_CONFIG on another. This host's address toward it is 127.0.0.1 on the loopback interface.

mod common;

use std::net::UdpSocket;

use common::*;
use g7250_proto::mgmt::payload::{Config, Identify};

/// Start the fake: (discovery port, management port). `config` is the C-1 it reports; `owner`
/// IDENTIFY's tag 14; `in_use` the discovery status.
fn radio(config: Config, in_use: bool, owner: ([u8; 4], u16)) -> (u16, u16) {
    let disc = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mgmt = UdpSocket::bind("127.0.0.1:0").unwrap();
    let ports = (disc.local_addr().unwrap().port(), mgmt.local_addr().unwrap().port());
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok((_, from)) = disc.recv_from(&mut buf) {
            let mut r = vec![0u8; 60];
            r[4] = if in_use { 3 } else { 2 };
            r[5..11].copy_from_slice(&[0x02, 0, 0, 0, 0, 5]);
            r[11] = 200;
            r[12] = 44;
            let _ = disc.send_to(&r, from);
        }
    });
    std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = mgmt.recv_from(&mut buf) {
            let d = &buf[..n];
            let payload = match cmd_of(d) {
                [0, 0x01] => {
                    let i = Identify { model: b"G7250", owner, ..Default::default() };
                    let mut p = [0u8; 600];
                    let n = i.encode(&mut p).unwrap();
                    p[..n].to_vec()
                }
                [0, 0x20] => {
                    let mut p = [0u8; 256];
                    let n = config.encode(&mut p).unwrap();
                    p[..n].to_vec()
                }
                _ => continue,
            };
            let _ = mgmt.send_to(&reply(id_of(d), cmd_of(d), 0, &payload), from);
        }
    });
    ports
}

fn net_check(ports: (u16, u16), json: bool) -> (Option<i32>, String) {
    let mut args = vec![];
    if json {
        args.push("--json".to_string());
    }
    args.extend(["net-check".into(), format!("127.0.0.1:{}", ports.1), "--p2-port".into(), ports.0.to_string(), "--wait".into(), "0.3".into()]);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(&args).output().unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn static_c1(addr: [u8; 4], mask: [u8; 4]) -> Config {
    Config { address_mode: Some(1), address: Some(addr), netmask: Some(mask), gateway: Some([0; 4]), ..Default::default() }
}

#[test]
fn a_radio_in_this_hosts_subnet() {
    let ports = radio(static_c1([127, 0, 0, 1], [255, 0, 0, 0]), false, ([0; 4], 0));
    let (code, text) = net_check(ports, false);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("this host (127.0.0.1") && text.contains("is in the radio's subnet 127.0.0.0/8: it can open a P2 session"), "{text}");
    assert!(text.contains("radio mask    255.0.0.0 (/8), from GET_CONFIG C-1, static"), "{text}");
    #[cfg(unix)]
    assert!(text.lines().any(|l| l.starts_with("  interface     lo") && l.ends_with("127.0.0.1/8")), "the loopback interface is named: {text}");
    let (code, j) = net_check(ports, true);
    assert_eq!(code, Some(0), "{j}");
    let v = g7250ctl::json::parse(j.trim()).unwrap();
    assert_eq!((v.get("p2_session").map(|x| x.write()), v.get("radio_mask_from").and_then(|x| x.str().map(String::from))), (Some("true".into()), Some("static".into())));
}

#[test]
fn one_fixed_local_port() {
    // PLAN 26's dry run on the refmodel: with --local-port, the management client held the port
    // while P2 discovery tried to bind it (exit 4). Discovery now comes first.
    let ports = radio(static_c1([127, 0, 0, 1], [255, 0, 0, 0]), false, ([0; 4], 0));
    let local = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let args = ["--local-port", &local, "net-check", &format!("127.0.0.1:{}", ports.1), "--p2-port", &ports.0.to_string(), "--wait", "0.3"];
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(args).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("it can open a P2 session"), "{text}");
}

#[test]
fn a_radio_whose_subnet_does_not_hold_this_host() {
    // On loopback this host is always 127.0.0.1, the radio's own address, so "outside" is shown
    // with a mask that holds no source: a /32 (fw/v2 fails closed). Exit 1. (The judgement for a
    // host behind a router, on other addresses, is in the netcheck unit tests.)
    let ports = radio(static_c1([127, 0, 0, 1], [255, 255, 255, 255]), false, ([0; 4], 0));
    let (code, text) = net_check(ports, false);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("outside the radio's subnet") && text.contains("no P2 session (B11.15)") && text.contains("not usable"), "{text}");
}

#[test]
fn dhcp_and_in_use() {
    // DHCP: the lease's mask is not reported, so this host's interface mask stands in.
    let ports = radio(Config { address_mode: Some(0), ..Default::default() }, true, ([127, 0, 0, 9], 50000));
    let (code, text) = net_check(ports, false);
    if cfg!(unix) {
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("from this host's interface (the radio does not report a DHCP lease's mask)"), "{text}");
    } else {
        assert_eq!(code, Some(1), "no interface listed: cannot be told: {text}");
    }
    assert!(text.contains("127.0.0.9:50000 holds its P2 session"), "{text}");
}

#[test]
fn no_radio_there() {
    // Two bound ports that never answer.
    let a = UdpSocket::bind("127.0.0.1:0").unwrap();
    let b = UdpSocket::bind("127.0.0.1:0").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["--interval", "100", "--retries", "0", "net-check", &format!("127.0.0.1:{}", b.local_addr().unwrap().port()), "--p2-port", &a.local_addr().unwrap().port().to_string(), "--wait", "0.2"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert!(text.contains("no answer to P2 discovery") && text.contains("or IDENTIFY"), "{text}");
}
