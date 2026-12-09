// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The unasked capability record (B4.4 item 2): sent once per session to the owner's register
//! destination, at the session start if the set-up held a General packet, otherwise after the
//! owner's first General packet of the session; at most once per 1 s per destination; in parts
//! of [`PART`] pairs, all within 50 ms of the first (0059), one part per tick, the rest at once
//! when late. This type decides which part goes where and when; the board sends it.

use crate::record;
use crate::session::Addr;
use g7250_proto::ratelimit::apart;

/// Pairs per part: 207 registers in three parts of up to 70 pairs (424 bytes each), so that one
/// send stays near a third of the whole (0054).
pub const PART: usize = 70;
/// All parts go within 50 ms of the first (0059); from 40 ms on, the rest goes at once.
pub const WINDOW_MS: u64 = 40;
/// At most one unasked record per 1 s per destination (B4.4 item 2).
pub const SPACING_MS: u64 = 1000;
/// Destinations whose last record time is kept, as A1.4's hosts. With all of them used within
/// the last [`SPACING_MS`], a record to yet another destination is held, not sent: no entry is
/// evicted that could still hold one back (T-B4-15).
pub const DESTS: usize = 4;

/// One part to send: record registers `at..end` (ascending addresses) to `dest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub dest: Addr,
    pub at: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unasked {
    /// Due at the next tick.
    due: bool,
    /// Sent in this session.
    sent: bool,
    /// The last record's time per destination, up to [`DESTS`] (B4.4 item 2: per destination;
    /// one slot let a takeover ping-pong A, B, A send to A again at once, T-B4-15).
    last: [Option<(Addr, u64)>; DESTS],
    /// The next part: destination, first register, time of the first part.
    next: Option<(Addr, usize, u64)>,
}

impl Unasked {
    pub const fn new() -> Self {
        Self { due: false, sent: false, last: [None; DESTS], next: None }
    }

    /// A session started: not sent yet in it.
    pub fn session_started(&mut self) {
        self.sent = false;
    }

    /// Due at the next tick: the session start when the set-up held a General packet, or the
    /// owner's first General packet of the session (B4.4 item 2). Sent once per session whatever
    /// marks it due.
    pub fn mark_due(&mut self) {
        self.due = true;
    }

    /// Parts are still to go (the board then holds management requests back, 0059).
    pub fn pending(&self) -> bool {
        self.due || self.next.is_some()
    }

    /// One tick: the first part when due (to `dest_now`, the session's register destination), or
    /// the next part of a record under way. A part goes only while the destination is the one the
    /// record started with.
    pub fn tick(&mut self, dest_now: Option<Addr>, now: u64) -> Option<Part> {
        if self.due {
            self.due = false;
            let dest = dest_now?;
            if self.sent {
                return None;
            }
            // The slot of this destination; else a free one; else the oldest that is more than
            // 1 s old. None: this destination within 1 s, or every slot another's within 1 s
            // (held).
            let slot = match self.last.iter().position(|l| l.is_some_and(|(a, _)| a == dest)) {
                Some(i) => self.last[i].is_some_and(|(_, t)| apart(t, now, SPACING_MS)).then_some(i),
                None => self.last.iter().position(Option::is_none).or_else(|| {
                    (0..DESTS).filter(|&i| self.last[i].is_some_and(|(_, t)| apart(t, now, SPACING_MS))).min_by_key(|&i| self.last[i].map_or(0, |(_, t)| t))
                }),
            };
            let slot = slot?;
            self.sent = true;
            self.last[slot] = Some((dest, now));
            return self.part(dest, 0, now, dest_now);
        }
        let (d, at, first) = self.next.take()?;
        self.part(d, at, first, dest_now)
    }

    /// After a long step: the next part at once if the record's first part went
    /// [`WINDOW_MS`] or more ago; the board calls it again after a read of 1027 (0054).
    pub fn catch_up(&mut self, dest_now: Option<Addr>, now: u64) -> Option<Part> {
        match self.next {
            Some((d, at, first)) if now.saturating_sub(first) >= WINDOW_MS => {
                self.next = None;
                self.part(d, at, first, dest_now)
            }
            _ => None,
        }
    }

    fn part(&mut self, dest: Addr, at: usize, first: u64, dest_now: Option<Addr>) -> Option<Part> {
        if dest_now != Some(dest) {
            return None;
        }
        let end = (at + PART).min(record::LEN);
        self.next = (end < record::LEN).then_some((dest, end, first));
        Some(Part { dest, at, end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Addr = ([192, 168, 1, 5], 50000);
    const B: Addr = ([192, 168, 1, 6], 50001);

    /// Every part of one record, ticking `step` ms apart from `now`.
    fn all(u: &mut Unasked, dest: Option<Addr>, mut now: u64, step: u64) -> std::vec::Vec<Part> {
        let mut v = std::vec::Vec::new();
        while let Some(p) = u.tick(dest, now) {
            v.push(p);
            now += step;
        }
        v
    }

    #[test]
    fn once_per_session_in_three_parts_to_the_register_destination_t_b4_07() {
        // B4.4-2a, -2b, -2f: due at the start (or the first General), the whole record 0..207 in
        // parts of 70 to the register destination, one per tick; not again in the same session.
        let mut u = Unasked::new();
        u.session_started();
        u.mark_due();
        assert!(u.pending());
        let parts = all(&mut u, Some(A), 0, 2);
        assert_eq!(parts, std::vec![Part { dest: A, at: 0, end: 70 }, Part { dest: A, at: 70, end: 140 }, Part { dest: A, at: 140, end: record::LEN }]);
        assert!(!u.pending());
        u.mark_due(); // the owner's first General after a start that already sent it
        assert_eq!(u.tick(Some(A), 5000), None, "once per session");
    }

    #[test]
    fn at_most_once_per_second_per_destination_b4_4_2c() {
        // A new session of the same destination within 1 s gets none; after 1 s it does; another
        // destination is not held back.
        let mut u = Unasked::new();
        u.session_started();
        u.mark_due();
        all(&mut u, Some(A), 0, 2);
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 500), None, "same destination within 1 s");
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(B), 600), Some(Part { dest: B, at: 0, end: 70 }), "another destination");
        all(&mut u, Some(B), 602, 2);
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 1000), None, "A again 1 s after its own record, B's between: still held (per destination)");
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 1001), Some(Part { dest: A, at: 0, end: 70 }), "more than 1 s after A's record");
        all(&mut u, Some(A), 1003, 2);
        // The same destination again: held within 1 s of its record, sent after it.
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 2001), None, "1 s exactly: still held (more than 1 s, ratelimit::apart)");
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 2002), Some(Part { dest: A, at: 0, end: 70 }), "after 1 s");
    }

    /// A takeover ping-pong: `hosts` take the session in turn every `every` ms from 0 to `to`,
    /// each new session's record due at once. The times each destination got a record.
    fn ping_pong(hosts: &[Addr], every: u64, to: u64) -> std::vec::Vec<(Addr, u64)> {
        let mut u = Unasked::new();
        let mut got = std::vec::Vec::new();
        let mut t = 0;
        let mut k = 0;
        while t <= to {
            let d = hosts[k % hosts.len()];
            u.session_started();
            u.mark_due();
            if u.tick(Some(d), t).is_some() {
                got.push((d, t));
            }
            for _ in 0..3 {
                u.tick(Some(d), t);
            }
            t += every;
            k += 1;
        }
        got
    }

    #[test]
    fn a_takeover_ping_pong_sends_each_destination_at_most_once_a_second_t_b4_15() {
        // T-B4-15: two hosts in turn every 200 ms for 3 s; then 4 and 5 hosts, the 5th beyond the
        // kept destinations.
        for (n, every) in [(2usize, 200u64), (4, 100), (5, 100), (5, 300)] {
            let hosts: std::vec::Vec<Addr> = (0..n).map(|i| ([192, 168, 1, 10 + i as u8], 50000 + i as u16)).collect();
            let got = ping_pong(&hosts, every, 3000);
            for h in &hosts {
                let ts: std::vec::Vec<u64> = got.iter().filter(|(d, _)| d == h).map(|&(_, t)| t).collect();
                assert!(ts.windows(2).all(|w| w[1] - w[0] > SPACING_MS), "{n} hosts every {every} ms: {h:?} at {ts:?}");
                if n <= DESTS || every * n as u64 > SPACING_MS {
                    assert!(!ts.is_empty(), "{n} hosts every {every} ms: {h:?} got none");
                }
            }
        }
        // Two hosts every 200 ms: each gets one record per 1.2 s (the first session after its 1 s).
        let got = ping_pong(&[A, B], 200, 3000);
        assert_eq!(got, std::vec![(A, 0), (B, 200), (A, 1200), (B, 1400), (A, 2400), (B, 2600)]);
        // All slots used within 1 s by other destinations: the next one is held, none evicted.
        let mut u = Unasked::new();
        for i in 0..DESTS as u8 {
            u.session_started();
            u.mark_due();
            assert!(u.tick(Some(([10, 0, 0, i], 1)), 10 * i as u64).is_some());
            while u.tick(Some(([10, 0, 0, i], 1)), 10 * i as u64).is_some() {}
        }
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(([10, 0, 0, 9], 1)), 500), None, "a 5th destination within 1 s of all four: held");
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(([10, 0, 0, 0], 1)), 900), None, "the first still held: its slot was not evicted");
        u.session_started();
        u.mark_due();
        assert!(u.tick(Some(([10, 0, 0, 9], 1)), 1001).is_some(), "the oldest slot more than 1 s old: taken");
    }

    #[test]
    fn no_destination_or_a_changed_one_stops_the_record_b4_4_2d_e() {
        // Due with no register destination (no owner): nothing, and not counted as sent.
        let mut u = Unasked::new();
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(None, 0), None);
        u.mark_due();
        assert_eq!(u.tick(Some(A), 10), Some(Part { dest: A, at: 0, end: 70 }));
        // The destination changed (General bytes 31-32, or a takeover) before the next part: the
        // rest is dropped.
        assert_eq!(u.tick(Some(B), 12), None);
        assert!(!u.pending());
    }

    #[test]
    fn a_late_record_goes_at_once_within_50_ms_t_b4_15() {
        // After a long step the rest goes from WINDOW_MS on, one part per call (0059, 0054).
        let mut u = Unasked::new();
        u.session_started();
        u.mark_due();
        assert_eq!(u.tick(Some(A), 100), Some(Part { dest: A, at: 0, end: 70 }));
        assert_eq!(u.catch_up(Some(A), 139), None, "not late yet");
        assert_eq!(u.catch_up(Some(A), 140), Some(Part { dest: A, at: 70, end: 140 }));
        assert_eq!(u.catch_up(Some(A), 140), Some(Part { dest: A, at: 140, end: record::LEN }));
        assert_eq!(u.catch_up(Some(A), 141), None);
        assert!(!u.pending());
    }
}
