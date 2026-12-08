// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! DDC0 sequence numbers and the overrun flag (B11.7, spec 568d4f0).
//!
//! Consecutive sequence numbers on port 1035 always mean contiguous samples. A skip is a gap:
//! the radio dropped the packets in it, either for a real overrun (High Priority status byte 30
//! bit 0 set) or for samples it discarded at a host's command, a DDC0 retune (B6.8) or rate
//! change (B6.5), where bit 0 stays clear. Neither is an error here. A skip counts as a gap and
//! its packets as lost; only bit 0 counts as an overrun; and samples on both sides of a skip are
//! never joined into one block.

use super::packets::{DdcPacket, HpStatus};

/// Where a DDC0 packet falls against the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The first packet seen.
    First,
    /// The next number: its samples follow the ones before.
    Next,
    /// A skip: `lost` packets are missing before it, and its samples start a new block.
    Skip { lost: u32 },
    /// The same number again or an older one: not used.
    Late,
}

/// Counts over a stream of DDC0 packets and High Priority status packets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tracker {
    next: Option<u32>,
    /// Skips in the sequence numbers.
    pub gaps: u64,
    /// Packets missing in those skips.
    pub lost: u64,
    /// Packets that came late or twice (not used).
    pub late: u64,
    /// High Priority status packets with byte 30 bit 0 set (a DDC FIFO overrun).
    pub overrun_flags: u64,
}

impl Tracker {
    pub fn ddc(&mut self, seq: u32) -> Step {
        let Some(want) = self.next else {
            self.next = Some(seq.wrapping_add(1));
            return Step::First;
        };
        let d = seq.wrapping_sub(want);
        if d >= 1 << 31 {
            self.late += 1;
            return Step::Late;
        }
        self.next = Some(seq.wrapping_add(1));
        if d == 0 {
            return Step::Next;
        }
        self.gaps += 1;
        self.lost += d as u64;
        Step::Skip { lost: d }
    }

    pub fn status(&mut self, h: &HpStatus) {
        self.overrun_flags += (h.fifo_flags & 1) as u64;
    }

    /// "N sequence gaps (M packets lost), K overrun flags (byte 30 bit 0)".
    pub fn text(&self) -> String {
        format!("{} sequence gaps ({} packets lost), {} overrun flags (byte 30 bit 0)", self.gaps, self.lost, self.overrun_flags)
    }
}

/// Up to `want` contiguous DDC0 samples: a skip starts the block again, a late packet is left
/// out, so the samples kept never span a gap.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub tracker: Tracker,
    pub samples: Vec<(i32, i32)>,
    want: usize,
}

impl Block {
    pub fn new(want: usize) -> Self {
        Self { tracker: Tracker::default(), samples: Vec::with_capacity(want), want }
    }

    pub fn full(&self) -> bool {
        self.samples.len() >= self.want
    }

    pub fn ddc(&mut self, d: &DdcPacket) {
        if self.full() {
            return;
        }
        match self.tracker.ddc(d.seq) {
            Step::Late => return,
            Step::Skip { .. } => self.samples.clear(),
            Step::First | Step::Next => {}
        }
        let room = self.want - self.samples.len();
        self.samples.extend(d.samples.iter().take(room));
    }

    pub fn status(&mut self, h: &HpStatus) {
        self.tracker.status(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkt(seq: u32, v: i32) -> DdcPacket {
        DdcPacket { seq, bits: 24, samples: vec![(v, -v); 4] }
    }

    fn hp(fifo_flags: u8) -> HpStatus {
        HpStatus { fifo_flags, ..Default::default() }
    }

    #[test]
    fn a_retune_skip_is_a_gap_without_an_overrun() {
        // DDC0 retuned after packet 11: the radio drops what it discards and goes on at 15,
        // byte 30 bit 0 clear (B11.7, 568d4f0).
        let mut b = Block::new(12);
        for (s, v) in [(10, 1), (11, 2)] {
            b.ddc(&pkt(s, v));
            b.status(&hp(0));
        }
        b.ddc(&pkt(15, 3));
        b.status(&hp(0));
        b.ddc(&pkt(16, 4));
        assert_eq!((b.tracker.gaps, b.tracker.lost, b.tracker.overrun_flags), (1, 3, 0));
        assert_eq!(b.samples, [vec![(3, -3); 4], vec![(4, -4); 4]].concat(), "no sample from before the skip");
        b.ddc(&pkt(17, 5));
        assert!(b.full());
        assert_eq!(b.tracker.text(), "1 sequence gaps (3 packets lost), 0 overrun flags (byte 30 bit 0)");
    }

    #[test]
    fn an_overrun_skip_is_a_gap_and_an_overrun() {
        // A real overrun: packets 21 and 22 dropped, byte 30 bit 0 set in the status.
        let mut b = Block::new(100);
        b.ddc(&pkt(20, 1));
        b.status(&hp(0));
        b.status(&hp(0b101));
        b.ddc(&pkt(23, 2));
        b.status(&hp(0));
        assert_eq!((b.tracker.gaps, b.tracker.lost, b.tracker.overrun_flags), (1, 2, 1));
        assert_eq!(b.samples, vec![(2, -2); 4]);
    }

    #[test]
    fn only_bit_0_is_an_overrun() {
        let mut t = Tracker::default();
        t.status(&hp(0b100)); // bit 2, DUC underflow
        t.status(&hp(0b001));
        assert_eq!(t.overrun_flags, 1);
        for s in 0..5 {
            assert_ne!(t.ddc(s), Step::Late);
        }
        assert_eq!((t.gaps, t.lost, t.overrun_flags), (0, 0, 1), "an overrun flag with no skip counts no gap");
    }

    #[test]
    fn late_and_repeated_packets_are_not_used() {
        let mut b = Block::new(100);
        b.ddc(&pkt(5, 1));
        b.ddc(&pkt(6, 2));
        b.ddc(&pkt(6, 9));
        b.ddc(&pkt(4, 9));
        b.ddc(&pkt(7, 3));
        assert_eq!((b.tracker.gaps, b.tracker.lost, b.tracker.late), (0, 0, 2));
        assert_eq!(b.samples.len(), 12);
        assert!(!b.samples.contains(&(9, -9)));
    }

    #[test]
    fn across_the_wrap() {
        let mut t = Tracker::default();
        assert_eq!(t.ddc(u32::MAX), Step::First);
        assert_eq!(t.ddc(0), Step::Next);
        assert_eq!(t.ddc(2), Step::Skip { lost: 1 });
        assert_eq!(t.ddc(u32::MAX), Step::Late);
    }
}
