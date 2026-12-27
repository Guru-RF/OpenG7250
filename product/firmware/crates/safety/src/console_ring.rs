// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The console ring's send step (board/common console.rs `pump`): one byte per critical section.
//! `pump` takes the byte under the mask and writes it to the USART's transmit register after the
//! mask ends, so interrupts are masked for a few instructions per byte whatever the UART does.
//! Before, one critical section moved bytes while the transmit FIFO had room: on a UART model
//! whose register write stalls or whose FIFO never fills, it masked the DRDY interrupt for the
//! whole time (emu's T-B10-55 on 08e38ede: two services 271.6 and 273.2 us late, 13 edges, at
//! pump while the load line printed).

/// The byte to send from a ring of `cap` bytes holding `len` from `head`, when the transmit FIFO
/// has `room`: its index, then the ring's head and length after it. `None`: nothing waits, or no
/// room (the caller stops until the next pump).
pub const fn take_one(head: usize, len: usize, cap: usize, room: bool) -> Option<(usize, usize, usize)> {
    if len == 0 || !room {
        return None;
    }
    Some((head, (head + 1) % cap, len - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes in order, across the ring's end, one per step, and none without room or data.
    #[test]
    fn one_byte_per_step_in_order_across_the_wrap_and_none_without_room_or_data() {
        const CAP: usize = 8;
        let ring: [u8; CAP] = *b"efghabcd";
        // "abcdefg": 7 bytes from index 4, wrapping after "abcd".
        let (mut head, mut len) = (4usize, 7usize);
        let mut out = std::vec::Vec::new();
        while let Some((i, h, l)) = take_one(head, len, CAP, true) {
            out.push(ring[i]);
            (head, len) = (h, l);
        }
        assert_eq!(out, b"abcdefg");
        assert_eq!((head, len), (3, 0));
        assert_eq!(take_one(head, 0, CAP, true), None, "nothing waits");
        assert_eq!(take_one(2, 5, CAP, false), None, "no room: nothing taken, the ring as it was");
        assert_eq!(take_one(CAP - 1, 1, CAP, true), Some((CAP - 1, 0, 0)), "the last index wraps to 0");
    }
}
