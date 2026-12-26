// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! T-B11-08, the firmware's half (B11.9; Table B2-1, B2-2; 0017): a datagram to port 1028 or any
//! other port the firmware does not open gets no reply from the firmware, because the CH394's
//! eight sockets are all given to the ports of Table B2-1 and the management port, and a UDP
//! socket only receives on its own port. Whether the CH394Q itself sends an ICMP port
//! unreachable is the radio's half (recorded there, not judged here).

use g7250_proto::sockets::TABLE;

/// The ports the firmware opens, one per socket (Table B2-1 and 7251).
fn open(port: u16) -> bool {
    TABLE.iter().any(|s| s.port == port)
}

#[test]
fn every_port_but_those_of_table_b2_1_and_7251_is_closed_1028_included_t_b11_08() {
    assert_eq!(TABLE.len(), 8, "every socket of the CH394 is taken: none is left to open another port");
    let opened: Vec<u16> = (0..=u16::MAX).filter(|&p| open(p)).collect();
    assert_eq!(opened, [1024, 1025, 1026, 1027, 1029, 1035, 7250, 7251], "exactly these ports are open");
    // Not judged here: the DHCP client's port 68, which borrows the management socket for at
    // most 2 s at a time (0041), and the link-local check on socket 0 at start (A1.11; tb's
    // T-B2-L01 note). The client ignores replies that are not its own (dhcp_client tests).
    for p in [1028u16, 1023, 1030, 1034, 1036, 1037, 1040, 7249, 7252, 0, 53, 161, 65535] {
        assert!(!open(p), "{p} is closed: no socket, so no reply from the firmware");
    }
    // Two of the open ports cannot answer either: no transmit buffer (Table B2-2), so a datagram
    // there gets no reply.
    for p in [1026u16, 1029] {
        let s = TABLE.iter().find(|s| s.port == p).unwrap();
        assert_eq!(s.tx_kb, 0, "{p} receives only");
    }
}
