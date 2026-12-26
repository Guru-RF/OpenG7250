// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the M5 checklist (T-A1-47). A child of mgmt's `mod tests`, using its `req`.

use super::*;

#[test]
fn a_datagram_longer_than_1000_bytes_whose_header_declares_less_is_17_not_19_t_a1_47() {
    // T-A1-47 (A1.4): 19 is decided from the declared length alone; a datagram over 1000 bytes
    // whose N declares less is a length mismatch: 17, not executed.
    let mut r = req(1, &[0; 10], 0); // declares 18 + 10
    r.resize(1_100, 0);
    assert!(matches!(check(&r), Incoming::Answer { status: Status::Malformed, request_id: 0xA1B2C3D4, .. }), "{:?}", check(&r));
    r.truncate(1_000);
    assert!(matches!(check(&r), Incoming::Answer { status: Status::Malformed, .. }), "exactly 1000 bytes, declaring 28");
    // Declared over 1000 and the datagram truncated: 19 still (the first rule).
    let mut r = req(1, &[], 0);
    r[16..18].copy_from_slice(&2_000u16.to_be_bytes());
    assert!(matches!(check(&r), Incoming::Answer { status: Status::TooLarge, .. }));
    // Declared over 1000 and the datagram whole (1001 bytes, as declared): 19.
    let r = req(1, &[0; 983], 0);
    assert_eq!(r.len(), 1_001);
    assert!(matches!(check(&r), Incoming::Answer { status: Status::TooLarge, .. }), "{:?}", check(&r));
    // With a trailer: 18 + N + 32 over 1000, the datagram whole: 19.
    let mut r = req(1, &[0; 951], FLAG_AUTH);
    r.extend_from_slice(&[0; 32]);
    assert_eq!(r.len(), 1_001);
    assert!(matches!(check(&r), Incoming::Answer { status: Status::TooLarge, .. }), "{:?}", check(&r));
}
