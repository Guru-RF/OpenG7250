// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Which memory-mapped packets get handled and which answers go (B8.5, B4.4 item 3, Table
//! B11-1): the board's register-packet gate, host-testable (PLAN 22).
//!
//! Before the register map sees a packet ([`before`]): a packet shorter than one pair is dropped
//! (Table B11-1), and a non-owner's packet from source port 7250 gets no answer at all, since
//! register packets of another G7250 come from that port and two radios must not answer each
//! other without end (B8.5; `reg7250_drop`). After the map has answered ([`AnswerLimits`]): a
//! non-owner's `CAP_REQUEST` answer at most once per 1 s per source and 10 per second in total
//! (B4.4 item 3), and its `NOT_OWNER` answers at most one per 100 ms per source (B8.5;
//! `notowner_drop`). The owner's answers are never limited.

use crate::session::Addr;
use g7250_proto::ratelimit::{RateLimit, Spaced};

/// The shortest register packet: a sequence number and one pair (B8.1; Table B11-1).
pub const MIN_LEN: usize = 10;

/// What to do with a register packet before the register map sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    /// Too short: dropped and counted (Table B11-1).
    Short,
    /// A non-owner's packet from port 7250: no answer at all, dropped and counted (B8.5).
    From7250,
    /// Handle it.
    Handle,
}

/// The gate before the register map. `owner`: the packet comes from the session's owner.
pub fn before(len: usize, owner: bool, from: Addr) -> Before {
    if len < MIN_LEN {
        Before::Short
    } else if !owner && from.1 == crate::regmap::PORT {
        Before::From7250
    } else {
        Before::Handle
    }
}

/// What to do with the register map's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Send,
    /// Over the record limit of B4.4 item 3: dropped and counted.
    DropRecord,
    /// Over the `NOT_OWNER` limit of B8.5: dropped and counted (`notowner_drop`).
    DropNotOwner,
}

/// The limits on answers to hosts that are not the owner.
pub struct AnswerLimits {
    record_last: Spaced<8>,
    record_total: RateLimit<1>,
    not_owner_last: Spaced<8>,
}

impl Default for AnswerLimits {
    fn default() -> Self {
        Self::new()
    }
}

impl AnswerLimits {
    pub const fn new() -> Self {
        Self { record_last: Spaced::new(), record_total: RateLimit::new(u16::MAX, 10), not_owner_last: Spaced::new() }
    }

    /// The answer to `from` at `now`: `record_sent` and `not_owner` as the register map's
    /// `Answer` says. The owner's answers always go.
    pub fn after(&mut self, owner: bool, from: Addr, now: u64, record_sent: bool, not_owner: bool) -> After {
        if owner {
            return After::Send;
        }
        if record_sent && (!self.record_last.allow(from.0, from.1, now, 1000) || !self.record_total.allow([0; 4], 0, now)) {
            return After::DropRecord;
        }
        if not_owner && !self.not_owner_last.allow(from.0, from.1, now, 100) {
            return After::DropNotOwner;
        }
        After::Send
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: Addr = ([192, 168, 1, 10], 50_000);
    const OTHER: Addr = ([192, 168, 1, 11], 50_000);
    const RADIO: Addr = ([192, 168, 1, 20], 7250);

    #[test]
    fn short_packets_and_a_non_owners_packets_from_port_7250_are_dropped_before_the_map_b8_5_t_b8_19() {
        assert_eq!(before(9, true, HOST), Before::Short, "Table B11-1: shorter than one pair");
        assert_eq!(before(10, true, HOST), Before::Handle);
        // Another G7250's register packet: no NOT_OWNER, no record answer, nothing.
        assert_eq!(before(10, false, RADIO), Before::From7250);
        assert_eq!(before(1000, false, RADIO), Before::From7250);
        // The owner on port 7250 (a host SHOULD NOT, but it is the owner) and a non-owner on any
        // other port are handled.
        assert_eq!(before(10, true, RADIO), Before::Handle);
        assert_eq!(before(10, false, HOST), Before::Handle);
    }

    #[test]
    fn not_owner_answers_at_most_one_per_100_ms_per_source_and_never_the_owners_t_b8_11() {
        let mut l = AnswerLimits::new();
        assert_eq!(l.after(false, HOST, 0, false, true), After::Send);
        assert_eq!(l.after(false, HOST, 50, false, true), After::DropNotOwner);
        assert_eq!(l.after(false, HOST, 100, false, true), After::DropNotOwner, "100 ms is not yet past");
        assert_eq!(l.after(false, HOST, 101, false, true), After::Send);
        // Per source: another host has its own.
        assert_eq!(l.after(false, OTHER, 60, false, true), After::Send);
        // A non-owner's answer that holds no NOT_OWNER is not limited by it.
        assert_eq!(l.after(false, HOST, 120, false, false), After::Send);
        // The owner: always.
        for t in 0..10 {
            assert_eq!(l.after(true, HOST, 200 + t, true, true), After::Send);
        }
    }

    #[test]
    fn a_non_owners_record_answer_at_most_once_a_second_per_source_and_10_a_second_in_all_b4_4() {
        let mut l = AnswerLimits::new();
        assert_eq!(l.after(false, HOST, 0, true, false), After::Send);
        assert_eq!(l.after(false, HOST, 500, true, false), After::DropRecord);
        assert_eq!(l.after(false, HOST, 1001, true, false), After::Send);
        // Ten other sources within one second: the tenth in all is the last.
        let mut l = AnswerLimits::new();
        let sent = (0..12u8).filter(|i| l.after(false, ([10, 0, 0, *i], 1024), 10 * *i as u64, true, false) == After::Send).count();
        assert_eq!(sent, 10);
    }
}
