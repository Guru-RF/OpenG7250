// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The CH394's 8 sockets: their local ports (Table B2-1) and the division of the 16 + 16 KB
//! socket buffers (Table B2-2; 0053), in socket order. The board opens the ports on these
//! sockets and sets these sizes at bring-up (B2.3 "Socket budget").

/// One socket: its local UDP port, receive and transmit buffer in KB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Socket {
    pub port: u16,
    pub rx_kb: u8,
    pub tx_kb: u8,
}

const fn s(port: u16, rx_kb: u8, tx_kb: u8) -> Socket {
    Socket { port, rx_kb, tx_kb }
}

/// Tables B2-1 and B2-2, socket 0 to 7: 1024, 1025, 1026, 1027, 1029, 1035, 7250 for G7250-P2
/// and 7251 for the management channel.
pub const TABLE: [Socket; 8] = [s(1024, 1, 1), s(1025, 2, 1), s(1026, 1, 0), s(1027, 4, 2), s(1029, 4, 0), s(1035, 0, 8), s(7250, 2, 2), s(7251, 2, 2)];

/// The receive sizes in socket order, as the chip takes them.
pub const RX_KB: [u8; 8] = sizes(true);
/// The transmit sizes in socket order.
pub const TX_KB: [u8; 8] = sizes(false);

const fn sizes(rx: bool) -> [u8; 8] {
    let mut out = [0u8; 8];
    let mut i = 0;
    while i < 8 {
        out[i] = if rx { TABLE[i].rx_kb } else { TABLE[i].tx_kb };
        i += 1;
    }
    out
}

// Every size 0 or a power of two, 16 KB per direction in all (B2.3): checked when built.
const _: () = {
    let (mut rx, mut tx) = (0u32, 0u32);
    let mut i = 0;
    while i < 8 {
        assert!(RX_KB[i] == 0 || RX_KB[i].is_power_of_two(), "socket buffers: powers of two only");
        assert!(TX_KB[i] == 0 || TX_KB[i].is_power_of_two(), "socket buffers: powers of two only");
        rx += RX_KB[i] as u32;
        tx += TX_KB[i] as u32;
        i += 1;
    }
    assert!(rx == 16 && tx == 16, "socket buffers: 16 KB per direction");
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buffers_are_those_of_table_b2_2_b2_3_m() {
        // Table B2-2 (0053), port: receive KB, transmit KB.
        let want = [(1024, 1, 1), (1025, 2, 1), (1026, 1, 0), (1027, 4, 2), (1029, 4, 0), (1035, 0, 8), (7250, 2, 2), (7251, 2, 2)];
        for (i, (port, rx, tx)) in want.into_iter().enumerate() {
            assert_eq!(TABLE[i], Socket { port, rx_kb: rx, tx_kb: tx }, "socket {i}");
        }
        assert_eq!(RX_KB, [1, 2, 1, 4, 4, 0, 2, 2]);
        assert_eq!(TX_KB, [1, 1, 0, 2, 0, 8, 2, 2]);
        assert_eq!(RX_KB.iter().map(|&k| k as u32).sum::<u32>(), 16);
        assert_eq!(TX_KB.iter().map(|&k| k as u32).sum::<u32>(), 16);
        // Nothing is sent from 1026 and 1029, nothing received on 1035 (Table B2-2).
        assert_eq!((TABLE[2].tx_kb, TABLE[4].tx_kb, TABLE[5].rx_kb), (0, 0, 0));
        // Table B2-1: never 1028, nor 1036 and up; one socket each.
        assert!(TABLE.iter().all(|s| s.port != 1028 && !(1036..7250).contains(&s.port)));
        for i in 0..8 {
            assert!(TABLE[i + 1..].iter().all(|o| o.port != TABLE[i].port), "one socket per port");
        }
    }

    #[test]
    fn the_socket_budget_is_7_for_p2_and_1_for_management_b2_3_l() {
        // B2.3 "Socket budget": the CH394's 8 sockets, 7 for the P2 ports of Table B2-1 and the
        // last for the management channel (7251). The board's PORTS and S7251 (p2.rs) are checked
        // against this table when built, and its opens follow it.
        assert_eq!(TABLE.len(), 8, "the chip's 8 sockets, all in use");
        let p2 = [1024u16, 1025, 1026, 1027, 1029, 1035, 7250];
        for (i, port) in p2.into_iter().enumerate() {
            assert_eq!(TABLE[i].port, port, "socket {i}: P2");
        }
        assert_eq!(TABLE[7].port, 7251, "socket 7: management");
    }
}
