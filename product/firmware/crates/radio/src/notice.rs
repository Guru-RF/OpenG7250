// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The notices to old owners after a takeover (A2.4 step 1, "Repeated notice", "Notice
//! destination", "Notice to every old owner"; 0022 §29, §48, §58, §87 item 2).
//!
//! Each takeover gives its old owner the final `TX_ARM_STATE` (`TAKEOVER`) three times about
//! 10 ms apart, then, for 5 s, one copy per packet from it that does not make it the owner again,
//! at most one per 100 ms. "The three copies of step 1 and the repeated notice MUST be sent to
//! every old owner": a second takeover within the 5 s does not end the first old owner's notice,
//! so the notices are kept per old owner, not in one slot.
//!
//! This module is the bookkeeping only; the board sends each copy (a register packet from local
//! port 7250 to [`Notice::to`], with the sequence number [`Notice::seq`], then
//! [`Notice::sent_one`]).

use crate::session::Addr;

/// Copies of step 1.
pub const COPIES: u8 = 3;
/// About 10 ms between the copies of step 1.
pub const SPACING_MS: u64 = 10;
/// The repeated notice runs for 5 s after the takeover.
pub const REPEAT_FOR_MS: u64 = 5000;
/// At most one repeated copy per 100 ms.
pub const REPEAT_MIN_MS: u64 = 100;
/// Old owners whose notices run at once. Each takeover needs a C&C packet from a different host
/// than the owner, so more than this many within 5 s means as many hosts taking the radio in
/// turn; then the notice that started first ends first, and that is logged by the caller
/// ([`Notices::start`] answers it).
pub const SLOTS: usize = 8;

/// The notice to one old owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The old session's register destination: General bytes 31-32 if non-zero, else its
    /// source port ("Notice destination").
    pub to: Addr,
    /// The old owner (source address and port), whose packets get the repeated notice.
    pub from: Addr,
    /// The register content, `TX_ARM_STATE` with drop reason `TAKEOVER`, identical in every copy.
    pub value: u32,
    /// Port 7250 sequence number of the next copy: it continues the old session's counter
    /// (consecutive, B2.7), independent of the new owner's, which restarts at 0.
    pub seq: u32,
    sent: u8,
    next_ms: u64,
    until_ms: u64,
    last_repeat_ms: Option<u64>,
}

impl Notice {
    /// Count one copy as sent: the next copy takes the next sequence number.
    pub fn sent_one(&mut self) {
        self.seq = self.seq.wrapping_add(1);
    }
}

/// The notices of every old owner within its 5 s.
#[derive(Clone, Debug, Default)]
pub struct Notices {
    slots: [Option<Notice>; SLOTS],
    /// The old owner of the latest takeover (for the takeover log's pair).
    latest: Option<Addr>,
}

impl Notices {
    pub const fn new() -> Self {
        Self { slots: [None; SLOTS], latest: None }
    }

    /// A takeover at `now`: `from` lost the radio. Starts the notice to `from` and returns it for
    /// the first copy, sent at once (the new session does not wait for the other two, which come
    /// from [`Notices::due`]). An earlier notice to `from` is replaced (it lost the radio again).
    /// The second value is the old owner whose notice had to end early because every slot was in
    /// use, if any. Call [`Notices::owner`] once the new owner's session starts.
    pub fn start(&mut self, to: Addr, from: Addr, value: u32, seq: u32, now: u64) -> (&mut Notice, Option<Addr>) {
        self.owner(from);
        let i = self.slots.iter().position(Option::is_none);
        let mut ended = None;
        let i = match i {
            Some(i) => i,
            None => {
                // Every slot in use: the notice that ends first (it started first) gives way.
                let (i, n) = self.slots.iter().enumerate().filter_map(|(i, s)| s.map(|n| (i, n))).min_by_key(|(_, n)| n.until_ms).expect("full");
                ended = Some(n.from);
                i
            }
        };
        self.latest = Some(from);
        let n = self.slots[i].insert(Notice { to, from, value, seq, sent: 1, next_ms: now + SPACING_MS, until_ms: now + REPEAT_FOR_MS, last_repeat_ms: None });
        (n, ended)
    }

    /// The copies of step 1 due at `now` (the second and third, about 10 ms apart): calls `send`
    /// for each, and ends every notice past its 5 s once its three copies are out.
    pub fn due(&mut self, now: u64, mut send: impl FnMut(&mut Notice)) {
        for s in self.slots.iter_mut() {
            if let Some(n) = s.as_mut() {
                if n.sent < COPIES && now >= n.next_ms {
                    n.sent += 1;
                    n.next_ms += SPACING_MS;
                    send(n);
                }
                if n.sent >= COPIES && now >= n.until_ms {
                    *s = None;
                }
            }
        }
    }

    /// A packet from `from`, not the owner, that does not make it the owner again (DUC I&Q, a
    /// register packet): within 5 s of its takeover, one copy, at most one per 100 ms. Its own
    /// limit, apart from the `NOT_OWNER` limit of B8.5 ("Notice destination").
    pub fn old_owner_packet(&mut self, from: Addr, now: u64) -> Option<&mut Notice> {
        let n = self.slots.iter_mut().flatten().find(|n| n.from == from)?;
        if now < n.until_ms && n.last_repeat_ms.is_none_or(|t| now.saturating_sub(t) >= REPEAT_MIN_MS) {
            n.last_repeat_ms = Some(now);
            Some(n)
        } else {
            None
        }
    }

    /// `owner` owns the radio (its session started, a takeover included): a notice to it ends,
    /// since none of its packets is an old owner's any more.
    pub fn owner(&mut self, owner: Addr) {
        for s in self.slots.iter_mut() {
            if s.is_some_and(|n| n.from == owner) {
                *s = None;
            }
        }
    }

    /// Whether a notice is still running (the tick has work).
    pub fn any(&self) -> bool {
        self.slots.iter().any(Option::is_some)
    }

    /// The old owner of the latest takeover, while its notice runs.
    pub fn latest(&self) -> Option<Addr> {
        self.latest.filter(|l| self.slots.iter().flatten().any(|n| n.from == *l))
    }

    /// End every notice (a reset of the session state).
    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

/// The takeover log limit (A2.4: "at most one log entry per second per pair of hosts, with a
/// count"; 0022 §3): under a ping-pong between two hosts, one entry a second for the pair, each
/// with the number of its takeovers not logged since the last entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TakeoverLog {
    /// The pair of the last entry (either order), its time, and its takeovers since, not logged.
    last: Option<(Addr, Addr, u64, u32)>,
}

impl TakeoverLog {
    pub const fn new() -> Self {
        Self { last: None }
    }

    /// `new` took the radio from `old` at `now`: `Some(n)` to log it now, with `n` takeovers of
    /// this pair since its last entry that were not logged; `None` to count it only (an entry
    /// for the same pair less than 1 s ago).
    pub fn takeover(&mut self, old: Addr, new: Addr, now: u64) -> Option<u32> {
        let pair = |a: Addr, b: Addr| (a, b) == (old, new) || (a, b) == (new, old);
        match self.last.as_mut() {
            Some((a, b, t, n)) if pair(*a, *b) && now.saturating_sub(*t) < 1000 => {
                *n += 1;
                None
            }
            other => {
                let skipped = match other {
                    Some((a, b, _, n)) if pair(*a, *b) => *n,
                    _ => 0,
                };
                self.last = Some((old, new, now, 0));
                Some(skipped)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Addr = ([10, 0, 0, 1], 1024);
    const B: Addr = ([10, 0, 0, 2], 1024);
    const C: Addr = ([10, 0, 0, 3], 1024);
    const A_REG: Addr = ([10, 0, 0, 1], 5000);

    /// Runs the tick every ms from `from` to `to` (inclusive) and returns (ms, destination, seq)
    /// of every copy sent.
    fn tick(n: &mut Notices, from: u64, to: u64) -> std::vec::Vec<(u64, Addr, u32)> {
        let mut out = std::vec::Vec::new();
        for t in from..=to {
            n.due(t, |c| {
                out.push((t, c.to, c.seq));
                c.sent_one();
            });
        }
        out
    }

    #[test]
    fn three_copies_about_10_ms_apart_with_consecutive_sequence_numbers_to_the_register_destination_t_a2_10() {
        let mut n = Notices::new();
        // B takes over from A, whose session had General bytes 31-32 set (A_REG).
        let (first, ended) = n.start(A_REG, A, 0x0400_0000, 41, 1000);
        assert_eq!(ended, None);
        assert_eq!((first.to, first.seq), (A_REG, 41), "the first copy at once, continuing A's counter");
        first.sent_one();
        let copies = tick(&mut n, 1000, 1100);
        assert_eq!(copies, [(1010, A_REG, 42), (1020, A_REG, 43)], "copies 2 and 3, 10 ms apart, consecutive");
        // Identical register pairs in all three (T-A2-10): the same value each time.
        let mut values = std::vec![];
        let mut n = Notices::new();
        let (first, _) = n.start(A_REG, A, 0x0400_0000, 41, 1000);
        values.push(first.value);
        first.sent_one();
        for t in 1000..1100 {
            n.due(t, |c| {
                values.push(c.value);
                c.sent_one();
            });
        }
        assert_eq!(values, [0x0400_0000; 3], "three copies, identical");
        assert!(n.any(), "the repeated notice still runs");
    }

    #[test]
    fn repeats_at_most_once_per_100_ms_and_none_after_5_s_t_a2_11() {
        let mut n = Notices::new();
        n.start(A, A, 7, 0, 0).0.sent_one();
        tick(&mut n, 0, 30);
        assert!(n.old_owner_packet(A, 40).is_some(), "the first packet from A gets a copy");
        assert!(n.old_owner_packet(A, 139).is_none(), "99 ms later: none");
        assert!(n.old_owner_packet(A, 140).is_some(), "100 ms later: one");
        assert!(n.old_owner_packet(B, 300).is_none(), "the new owner is no old owner");
        assert!(n.old_owner_packet(C, 300).is_none(), "nor is a host that never owned");
        assert!(n.old_owner_packet(A, 4999).is_some(), "just inside the 5 s");
        assert!(n.old_owner_packet(A, 5100).is_none(), "5 s after the takeover: none");
        tick(&mut n, 31, 5000);
        assert!(!n.any(), "ended at 5 s");
    }

    #[test]
    fn a_second_takeover_within_5_s_keeps_the_first_old_owners_notice() {
        // "MUST be sent to every old owner": B takes over from A, then C from B 50 ms later.
        let mut n = Notices::new();
        n.start(A, A, 1, 100, 0).0.sent_one();
        n.owner(B);
        tick(&mut n, 0, 5);
        n.start(B, B, 2, 200, 5).0.sent_one();
        n.owner(C);
        let copies = tick(&mut n, 6, 40);
        // A's copies 2 and 3 at 10 and 20 ms, B's at 15 and 25 ms: neither cut short.
        assert_eq!(copies, [(10, A, 101), (15, B, 201), (20, A, 102), (25, B, 202)]);
        assert!(n.old_owner_packet(A, 1000).is_some_and(|c| c.value == 1), "A still gets its own notice");
        assert!(n.old_owner_packet(B, 1000).is_some_and(|c| c.value == 2));
        assert_eq!(n.latest(), Some(B), "the log's pair is the latest takeover's");
    }

    #[test]
    fn an_old_owner_that_takes_the_radio_back_has_no_notice_and_loses_it_again_afresh() {
        let mut n = Notices::new();
        n.start(A, A, 1, 0, 0).0.sent_one();
        // A's C&C takes the radio back from B (a new takeover by A, 0007 Decision 3).
        n.start(B, B, 2, 50, 100).0.sent_one();
        n.owner(A);
        assert!(n.old_owner_packet(A, 1000).is_none(), "A owns the radio: no notice to it");
        assert!(n.old_owner_packet(B, 1000).is_some());
        // B takes it again: B's notice ends (it owns), A's starts afresh with its new 5 s.
        n.start(A, A, 3, 10, 2000).0.sent_one();
        n.owner(B);
        assert!(n.old_owner_packet(B, 3000).is_none());
        assert!(n.old_owner_packet(A, 6999).is_some_and(|c| c.value == 3 && c.seq == 11));
        assert!(n.old_owner_packet(A, 7000).is_none());
    }

    #[test]
    fn the_new_owners_first_packet_does_not_wait_for_copies_2_and_3_t_a2_15() {
        // start answers the first copy at once; the others come only from the tick, so nothing
        // the new session sends is held behind them.
        let mut n = Notices::new();
        let (c, _) = n.start(A, A, 9, 0, 0);
        assert_eq!(c.value, 9);
        c.sent_one();
        assert!(tick(&mut n, 0, 9).is_empty(), "nothing before 10 ms");
    }

    #[test]
    fn more_old_owners_than_slots_end_the_oldest_notice_and_say_whose() {
        let mut n = Notices::new();
        let host = |i: u8| ([10, 0, 1, i], 1024);
        for i in 0..SLOTS as u8 {
            let (_, ended) = n.start(host(i), host(i), 0, 0, i as u64);
            assert_eq!(ended, None);
        }
        // One more old owner than slots.
        let (_, ended) = n.start(host(100), host(100), 0, 0, 50);
        assert_eq!(ended, Some(host(0)), "the notice that started first gives way");
        assert!(n.old_owner_packet(host(0), 60).is_none());
        assert!(n.old_owner_packet(host(1), 60).is_some());
    }

    #[test]
    fn notice_and_not_owner_limits_are_independent_t_a2_13() {
        // The notice keeps its own 100 ms limit and nothing else: a NOT_OWNER answer (B8.5) is
        // the caller's and does not touch it, so the same packet may get both.
        let mut n = Notices::new();
        n.start(A, A, 0, 0, 0).0.sent_one();
        assert!(n.old_owner_packet(A, 30).is_some());
        assert!(n.old_owner_packet(A, 130).is_some());
        assert!(n.old_owner_packet(A, 230).is_some());
    }

    #[test]
    fn a_ping_pong_is_counted_whole_and_logged_once_a_second_per_pair_t_a2_09() {
        // A2.4 (T-A2-09): two hosts alternating C&C every 50 ms for 2 s: 40 takeovers, every one
        // counted, at most one entry per second for the pair, each with the ones not logged.
        let mut log = TakeoverLog::new();
        let mut entries = std::vec::Vec::new();
        let mut counted = 0u32;
        let (mut owner, mut other) = (A, B);
        for i in 0..40u64 {
            let now = 1_000 + i * 50;
            counted += 1;
            if let Some(n) = log.takeover(owner, other, now) {
                entries.push((now, n));
            }
            core::mem::swap(&mut owner, &mut other);
        }
        assert_eq!(counted, 40);
        assert_eq!(entries, [(1_000, 0), (2_000, 19)], "one a second, the second with the 19 between");
        // Logged and not logged together are every takeover.
        let last_unlogged = log.takeover(A, B, 4_000).expect("over a second later: logged");
        assert_eq!(entries.len() as u32 + entries.iter().map(|e| e.1).sum::<u32>() + last_unlogged, 40);
        // Another pair is logged at once, with its own count.
        assert_eq!(log.takeover(A, C, 4_010), Some(0));
        assert_eq!(log.takeover(C, A, 4_020), None);
    }
}
