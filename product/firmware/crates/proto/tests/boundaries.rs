// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The length and range gates of the protocol crate at their boundaries: each at the value, one
//! below and one above, so that a flipped comparison fails a test (the item 22 boundary sweep,
//! tools/boundary_mut.py). Received frames first (B11, A1.4, B3, A1.11, RFC 3927), then the
//! configuration and calibration decoders (A1.6, A1.12), then the encoders.

use g7250_proto::mgmt::{self, payload, tlv, Incoming, Status};
use g7250_proto::{dhcp, discovery, ipv4ll, netcfg};

/// A management frame of `len` bytes: magic, version 1.0, type `t`, flags, request id 7,
/// command 1 (IDENTIFY), then zeros.
fn frame(len: usize, t: u8) -> Vec<u8> {
    let mut d = vec![0u8; len.max(14)];
    d[..4].copy_from_slice(&mgmt::MAGIC.to_be_bytes());
    d[4] = 1;
    d[6] = t;
    d[8..12].copy_from_slice(&7u32.to_be_bytes());
    d[12..14].copy_from_slice(&1u16.to_be_bytes());
    d.truncate(len);
    d
}

#[test]
fn the_a1_4_frame_steps_at_their_boundaries() {
    // 7 bytes: the type byte is there, so a non-request is dropped and counted as one (0022 §73).
    assert!(matches!(mgmt::check(&frame(7, mgmt::TYPE_REPLY)), Incoming::DropNotRequest));
    assert!(matches!(mgmt::check(&frame(6, mgmt::TYPE_REPLY)), Incoming::Drop), "6 bytes: no type yet");
    // 12 bytes: the request id is there, so it is answered with it (Malformed, short of a header).
    assert!(matches!(mgmt::check(&frame(12, mgmt::TYPE_REQUEST)), Incoming::Answer { request_id: 7, status: Status::Malformed, .. }));
    assert!(matches!(mgmt::check(&frame(11, mgmt::TYPE_REQUEST)), Incoming::Drop), "11 bytes: no request id");
    // 14 bytes: the command is there and echoed; 13: not yet (0).
    assert!(matches!(mgmt::check(&frame(14, mgmt::TYPE_REQUEST)), Incoming::Answer { command: 1, .. }));
    assert!(matches!(mgmt::check(&frame(13, mgmt::TYPE_REQUEST)), Incoming::Answer { command: 0, .. }));
    // A reply of exactly a header parses (host end); one byte less does not.
    let mut b = [0u8; mgmt::MAX_REPLY];
    let n = mgmt::build_reply(&mut b, 7, 1, Status::Ok, &[]).unwrap();
    assert_eq!(n, mgmt::HEADER_LEN);
    assert!(mgmt::parse_reply(&b[..n]).is_some());
    assert!(mgmt::parse_reply(&b[..n - 1]).is_none());
}

#[test]
fn the_received_frame_gates_of_discovery_arp_and_dhcp() {
    // B3.9 Set IP: 15 bytes carry the MAC (5-10) and the address (11-14); 14 do not.
    let mut p = vec![0u8; 15];
    p[4] = discovery::CMD_SET_IP;
    assert!(matches!(discovery::classify(&p, 50000), discovery::Port1024::SetIp { .. }));
    assert!(!matches!(discovery::classify(&p[..14], 50000), discovery::Port1024::SetIp { .. }));
    // RFC 3927: an ARP frame is 42 bytes before padding.
    let f = ipv4ll::arp_request([2, 0, 0, 0, 0x72, 0x50], [169, 254, 1, 2], [169, 254, 1, 3]);
    assert!(ipv4ll::arp_parse(&f[..42]).is_some());
    assert!(ipv4ll::arp_parse(&f[..41]).is_none());
    // DHCP options that run to the end of the datagram without an end option: parsed without
    // reading past it.
    let mut r = vec![0u8; 240];
    (r[0], r[1], r[2]) = (2, 1, 6);
    r[236..240].copy_from_slice(&[99, 130, 83, 99]);
    r.extend_from_slice(&[53, 1, 5]); // the last option ends exactly at the datagram's end
    let _ = dhcp::parse(&r, 0, [0; 6]);
}

#[test]
fn dhcp_timers_given_by_the_server_must_be_strictly_inside_the_lease() {
    // RFC 2131 4.4.5: 0 < T1 < T2 < end, else the defaults (1/2 and 7/8 of the lease).
    let d = dhcp::Timers { t1: 50_000, t2: 87_500, end: 100_000 };
    assert_eq!(dhcp::Timers::of(Some(100), Some(40), Some(90)), dhcp::Timers { t1: 40_000, t2: 90_000, end: 100_000 });
    for (t1, t2, what) in [(0, 90, "T1 0"), (60, 60, "T1 = T2"), (40, 100, "T2 = the lease end")] {
        assert_eq!(dhcp::Timers::of(Some(100), Some(t1), Some(t2)), d, "{what}: the defaults");
    }
    assert_eq!(dhcp::Timers::of(Some(100), Some(1), Some(99)), dhcp::Timers { t1: 1_000, t2: 99_000, end: 100_000 }, "one inside each bound");
}

#[test]
fn netmask_and_host_address_ranges_of_own_subnet() {
    // B11.15, A1.6: a usable mask is /1 to /30; a host address below 224.
    assert!(netcfg::valid_mask([128, 0, 0, 0]), "/1");
    assert!(netcfg::valid_mask([255, 255, 255, 252]), "/30");
    assert!(!netcfg::valid_mask([255, 255, 255, 254]) && !netcfg::valid_mask([0, 0, 0, 0]), "/31 and /0");
    assert!(netcfg::valid_host([223, 1, 1, 1], [255, 0, 0, 0]));
    assert!(!netcfg::valid_host([224, 1, 1, 1], [255, 0, 0, 0]), "multicast");
}

#[test]
fn the_configuration_and_calibration_decoders_at_their_bounds() {
    // A1.6: a stored configuration of exactly MAX_CONFIG bytes is used; one more is not.
    let zeros = [0u8; payload::MAX_CONFIG + 1];
    assert!(payload::Config::stored(Some(&zeros[..payload::MAX_CONFIG])).is_some());
    assert!(payload::Config::stored(Some(&zeros[..])).is_none());
    // The allow list: MAX_ALLOW entries are taken, one more is not.
    let list = |n: usize| {
        let mut v = vec![11u8, (5 * n) as u8];
        v.extend(std::iter::repeat_n([192u8, 168, 1, 7, 32], n).flatten());
        v
    };
    assert_eq!(payload::Config::decode(&list(payload::MAX_ALLOW)).unwrap().allow_count, Some(payload::MAX_ALLOW as u8));
    assert!(payload::Config::decode(&list(payload::MAX_ALLOW + 1)).is_err());
    // A1.12, Table M-5: an entry with an empty value that ends the set exactly is an entry.
    let e = [1u8, b'X', 0, 0];
    assert_eq!(payload::calibration_entries(&e).collect::<Vec<_>>(), [Ok((&b"X"[..], &b""[..]))]);
    assert!(payload::calibration_entries(&e[..3]).next().unwrap().is_err(), "one byte short");
    // A1.8 blocks: 1 to BLOCK_DATA bytes of data.
    let data = [5u8; mgmt::BLOCK_DATA + 1];
    let mut out = [0u8; 8 + mgmt::BLOCK_DATA];
    assert_eq!(payload::Block::encode(1, &data[..mgmt::BLOCK_DATA], &mut out), Some(8 + mgmt::BLOCK_DATA));
    assert_eq!(payload::Block::encode(1, &data, &mut [0u8; 9 + mgmt::BLOCK_DATA]), None, "BLOCK_DATA + 1");
    assert_eq!(payload::Block::encode(1, &data[..mgmt::BLOCK_DATA], &mut out[..7 + mgmt::BLOCK_DATA]), None, "out one short");
    assert!(payload::Block::decode(&out).is_ok() && payload::Block::decode(&out[..9]).is_ok());
    assert!(payload::Block::decode(&out[..8]).is_err());
    let mut long = out.to_vec();
    long.push(0);
    assert!(payload::Block::decode(&long).is_err());
}

#[test]
fn the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more() {
    let mut b = [0u8; mgmt::MAX_REPLY + 1];
    let p = [0u8; mgmt::MAX_REPLY];
    // A reply of exactly MAX_REPLY bytes; one more payload byte is too large.
    assert_eq!(mgmt::build_reply(&mut b, 1, 1, Status::Ok, &p[..mgmt::MAX_REPLY - mgmt::HEADER_LEN]), Ok(mgmt::MAX_REPLY));
    assert!(mgmt::build_reply(&mut b, 1, 1, Status::Ok, &p[..mgmt::MAX_REPLY - mgmt::HEADER_LEN + 1]).is_err());
    assert!(mgmt::build_reply(&mut b[..mgmt::HEADER_LEN + 9], 1, 1, Status::Ok, &p[..10]).is_err(), "out one short");
    assert_eq!(mgmt::build_reply(&mut b[..mgmt::HEADER_LEN + 10], 1, 1, Status::Ok, &p[..10]), Ok(mgmt::HEADER_LEN + 10));
    // A request of exactly MAX_REQUEST bytes (host end).
    let r = mgmt::MAX_REQUEST - mgmt::HEADER_LEN;
    assert_eq!(mgmt::build_request(&mut b, 1, mgmt::Command::Identify, &p[..r], None), Ok(mgmt::MAX_REQUEST));
    assert!(mgmt::build_request(&mut b, 1, mgmt::Command::Identify, &p[..r + 1], None).is_err());
    assert!(mgmt::build_request(&mut b[..mgmt::HEADER_LEN + 4], 1, mgmt::Command::Identify, &p[..5], None).is_err(), "out one short");
    // A log entry, a GET_STATS entry and a TLV list into a buffer of exactly their size.
    let e = payload::LogEntry { seq: 1, uptime_ms: 2, text: b"abc" };
    assert_eq!(e.encode(&mut [0u8; 12]), Some(12));
    assert_eq!(e.encode(&mut [0u8; 11]), None);
    let name = [b'n'; 255];
    assert_eq!(payload::stat(&mut [0u8; 264], 0, &name, 1), Some(264), "a 255-byte name, exactly in");
    assert_eq!(payload::stat(&mut [0u8; 263], 0, &name, 1), None);
    let v = [1u8; 255];
    let mut buf = [0u8; 257];
    assert_eq!(tlv::Writer::new(&mut buf).put(9, &v).finish(), Some(257), "a 255-byte value, exactly in");
    assert_eq!(tlv::Writer::new(&mut buf[..256]).put(9, &v).finish(), None);
    assert_eq!(tlv::Writer::new(&mut [0u8; 300]).put(9, &[1u8; 256]).finish(), None, "a value of 256");
}
