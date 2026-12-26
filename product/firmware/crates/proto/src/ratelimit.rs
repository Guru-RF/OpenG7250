// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Reply rate limits (B3.2; B11.14; 0022 §16): at most `per_source` replies per second per
//! source IP address and port, and `total` per second in total. Requests above the limit are
//! dropped and counted. A real one-second window (the times of the last replies); a small table of
//! recent sources, whose entry is reused only once its window has passed, so the per-source limit
//! holds for any number of sources (A1.10). Sources with no entry while the table is full share
//! one window of `per_source` replies per second: each of them gets at most that, so the
//! per-source limit still holds, and a full table locks no one out (fw-m2's R1 on db1c2f94: 16
//! sources at one request a second each kept every other host, g7250ctl and the P2 owner
//! included, from any reply under every cap). The table-full case is the firmware's design, not
//! spec text; the totals bound amplification (B11.14).

/// The largest per-source limit a [`RateLimit`] counts exactly (A1.10: 20; B3.2: 10).
pub const MAX_PER_SOURCE: usize = 20;
/// The largest total limit a [`RateLimit`] counts exactly (A1.10: 100).
pub const MAX_TOTAL: usize = 100;

/// The times (ms, wrapping) of the last replies, oldest first, in a ring.
#[derive(Clone, Copy, Debug)]
struct Recent<const K: usize> {
    at: [u32; K],
    len: usize,
    head: usize,
}

impl<const K: usize> Recent<K> {
    const fn new() -> Self {
        Recent { at: [0; K], len: 0, head: 0 }
    }

    /// Fewer than `limit` replies in the 1000 ms up to `now`.
    fn room(&self, limit: usize, now: u32) -> bool {
        if self.len < limit {
            return true;
        }
        // The oldest of the last `limit` replies.
        let i = (self.head + self.len - limit) % K;
        now.wrapping_sub(self.at[i]) >= 1000
    }

    /// No reply in the 1000 ms up to `now`.
    fn quiet(&self, now: u32) -> bool {
        self.len == 0 || now.wrapping_sub(self.at[(self.head + self.len - 1) % K]) >= 1000
    }

    fn push(&mut self, now: u32) {
        let i = (self.head + self.len) % K;
        self.at[i] = now;
        if self.len < K {
            self.len += 1;
        } else {
            self.head = (self.head + 1) % K;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    ip: [u8; 4],
    port: u16,
    recent: Recent<MAX_PER_SOURCE>,
    used: bool,
}

/// Whether at least `min_ms` passed from `last_ms` to `now_ms`, for a limit of one per `min_ms`.
/// The clock counts whole milliseconds, so two times that many ticks apart may be up to one
/// tick closer in reality (T-A2-13: 99.6 ms measured for 100 ticks): one tick more is needed.
pub const fn apart(last_ms: u64, now_ms: u64, min_ms: u64) -> bool {
    now_ms.saturating_sub(last_ms) > min_ms
}

/// At most one event per interval and source (address and port): a real interval, not a fixed
/// window. A small table; the source seen longest ago gives way.
pub struct Spaced<const N: usize> {
    table: [Option<([u8; 4], u16, u64)>; N],
}

impl<const N: usize> Spaced<N> {
    pub const fn new() -> Self {
        Self { table: [None; N] }
    }

    pub fn allow(&mut self, ip: [u8; 4], port: u16, now_ms: u64, min_ms: u64) -> bool {
        if let Some(e) = self.table.iter_mut().flatten().find(|e| (e.0, e.1) == (ip, port)) {
            if !apart(e.2, now_ms, min_ms) {
                return false;
            }
            e.2 = now_ms;
            return true;
        }
        let i = (0..N).min_by_key(|&i| self.table[i].map_or(0, |e| e.2 + 1)).unwrap_or(0);
        self.table[i] = Some((ip, port, now_ms));
        true
    }
}

impl<const N: usize> Default for Spaced<N> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RateLimit<const N: usize> {
    per_source: u16,
    total: u16,
    recent: Recent<MAX_TOTAL>,
    table: [Entry; N],
    /// The replies to sources that had no entry (the table full): one window of `per_source`
    /// per second that they share.
    shared: Recent<MAX_PER_SOURCE>,
    /// Requests dropped by the limit since start.
    pub dropped: u32,
}

impl<const N: usize> RateLimit<N> {
    /// `per_source` at most [`MAX_PER_SOURCE`] (or `u16::MAX`: no per-source limit), `total` at
    /// most [`MAX_TOTAL`].
    pub const fn new(per_source: u16, total: u16) -> Self {
        assert!((per_source as usize <= MAX_PER_SOURCE || per_source == u16::MAX) && total as usize <= MAX_TOTAL);
        Self {
            per_source,
            total,
            recent: Recent::new(),
            table: [Entry { ip: [0; 4], port: 0, recent: Recent::new(), used: false }; N],
            shared: Recent::new(),
            dropped: 0,
        }
    }

    /// May a reply go to this source now? Records nothing ([`RateLimit::record`] does, once the
    /// reply goes out: A1.10, each limit counts replies sent, and a request dropped by one limit
    /// takes no place under the others). The per-source limit first, then the total: each dropped
    /// request is counted once, by the first limit that drops it. A source not in the table is
    /// limited by the shared window of the sources without an entry: with an entry free, it takes
    /// one at the reply, starting from that window's replies (any of its own may be among them, so
    /// it never gets `per_source` twice in one second); with none free, it is answered under that
    /// window. One untracked source thus never exceeds `per_source`, and a full table locks no
    /// one out (fw-m2's R1 on db1c2f94; the bounded table is in decision 0133, proposed). A drop
    /// by the shared window counts as over the per-source limit. `now_ms` is a monotonic
    /// millisecond clock; a real one-second window (A1.10 "at most 20 replies per second per
    /// source"; T-A1-26).
    pub fn verdict(&self, ip: [u8; 4], port: u16, now_ms: u64) -> Verdict {
        let now = now_ms as u32;
        if self.per_source != u16::MAX {
            let ok = match self.table.iter().find(|e| e.used && e.ip == ip && e.port == port) {
                Some(e) => e.recent.room(self.per_source as usize, now),
                None => self.shared.room(self.per_source as usize, now),
            };
            if !ok {
                return Verdict::Source;
            }
        }
        if !self.recent.room(self.total as usize, now) {
            return Verdict::Total;
        }
        Verdict::Ok
    }

    /// A reply to this source went out now (after [`RateLimit::verdict`] gave [`Verdict::Ok`]).
    pub fn record(&mut self, ip: [u8; 4], port: u16, now_ms: u64) {
        let now = now_ms as u32;
        if self.per_source != u16::MAX {
            // A new entry starts from the shared window: the source may have had replies there.
            let shared = self.shared;
            let i = match self.table.iter().position(|e| e.used && e.ip == ip && e.port == port) {
                Some(i) => Some(i),
                None => self.free_entry(now).inspect(|&i| self.table[i] = Entry { ip, port, recent: shared, used: true }),
            };
            match i {
                Some(i) => self.table[i].recent.push(now),
                None => self.shared.push(now),
            }
        }
        self.recent.push(now);
    }

    /// An entry a new source may take: an unused one, or one with no reply in the last 1000 ms
    /// (its count can no longer limit anything).
    fn free_entry(&self, now: u32) -> Option<usize> {
        self.table.iter().position(|e| !e.used).or_else(|| self.table.iter().position(|e| e.recent.quiet(now)))
    }

    /// [`RateLimit::verdict`], then [`RateLimit::record`] if it allows; a drop is counted.
    pub fn allow(&mut self, ip: [u8; 4], port: u16, now_ms: u64) -> bool {
        if self.verdict(ip, port, now_ms) != Verdict::Ok {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.record(ip, port, now_ms);
        true
    }
}

/// What [`RateLimit::verdict`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    /// Over the per-source limit, or a source the table cannot track now.
    Source,
    /// Over the total.
    Total,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_per_interval_also_with_truncated_times() {
        // T-A2-13: events at 0.999 ms and 100.6 ms (99.6 ms apart) are ticks 0 and 100.
        let tick = |us: u64| us / 1000;
        for phase in [0u64, 1, 500, 999] {
            for gap in [99_001u64, 99_600, 99_999] {
                assert!(!apart(tick(phase), tick(phase + gap), 100), "phase {phase} gap {gap}");
            }
            assert!(apart(tick(phase), tick(phase + 101_000), 100));
        }
        // Writes every 30 ms for 0.6 s: 5 answers, never closer than 100 ms.
        let mut s: Spaced<8> = Spaced::new();
        let mut sent = vec![];
        for k in 0..20u64 {
            let us = 999 + 30_000 * k;
            if s.allow([10, 0, 0, 1], 5000, tick(us), 100) {
                sent.push(us);
            }
        }
        assert!(sent.windows(2).all(|w| w[1] - w[0] >= 100_000), "{sent:?}");
        assert_eq!(sent.len(), 5);
        // Another source has its own interval; a full table drops the oldest source.
        assert!(s.allow([10, 0, 0, 2], 5000, 600, 100));
        for k in 0..8u16 {
            assert!(s.allow([10, 0, 0, 3], k, 601 + k as u64, 100));
        }
        assert!(!s.allow([10, 0, 0, 3], 7, 650, 100));
    }

    #[test]
    fn at_most_20_in_any_second_also_across_a_second_boundary_t_a1_26() {
        // 45 requests at once from one source, 1 ms apart, straddling a whole second of the
        // clock: 20 replies in that second, not 20 before the boundary and 20 after it.
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        let a = [169, 254, 0, 20];
        let ok: Vec<u64> = (0..45).map(|k| 5_990 + k).filter(|&t| r.allow(a, 38000, t)).collect();
        assert_eq!(ok.len(), 20, "{ok:?}");
        assert_eq!(r.dropped, 25);
        // In any 1000 ms at most 20, over a longer steady flood too.
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        let ok: Vec<u64> = (0..5_000).step_by(7).filter(|&t| r.allow(a, 38000, t)).collect();
        for (i, &t) in ok.iter().enumerate() {
            assert!(ok[i..].iter().take_while(|&&u| u < t + 1000).count() <= 20, "at {t}");
        }
        assert!(ok.len() >= 5 * 20 - 20, "{}", ok.len());
        // A source again 1000 ms after its first reply.
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        assert!((0..20).all(|_| r.allow(a, 1, 100)));
        assert!(!r.allow(a, 1, 1099));
        assert!(r.allow(a, 1, 1100));
        // No per-source limit (u16::MAX): only the total counts.
        let mut r: RateLimit<1> = RateLimit::new(u16::MAX, 10);
        assert_eq!((0..30).filter(|&k| r.allow([10, 0, 0, k as u8], 1, 500)).count(), 10);
    }

    #[test]
    fn a_hundred_discoveries_a_second_from_one_source_get_at_most_ten_replies_in_any_second_t_b3_31() {
        // T-B3-31 (B11.14): the discovery limiter as net.rs builds it (10 per source, 50 in
        // total): 100 discoveries per second from one source for three seconds; in every window of
        // 1000 ms at most 10 are answered, and every other one is counted.
        let mut r: RateLimit<16> = RateLimit::new(10, 50);
        let a = [192, 168, 1, 5];
        let answered: Vec<u64> = (0..300u64).map(|k| 10 * k).filter(|&t| r.allow(a, 50000, t)).collect();
        for &t0 in &answered {
            assert!(answered.iter().filter(|&&t| t >= t0 && t < t0 + 1000).count() <= 10, "window from {t0}");
        }
        assert_eq!(answered.len(), 30, "10 in each of the three seconds");
        assert_eq!(r.dropped as usize, 300 - answered.len(), "the excess counted");
    }

    #[test]
    fn ten_per_source_fifty_total() {
        let mut r: RateLimit<16> = RateLimit::new(10, 50);
        let a = [10, 0, 0, 1];
        let ok = (0..15).filter(|_| r.allow(a, 5000, 100)).count();
        assert_eq!(ok, 10);
        assert_eq!(r.dropped, 5);
        // Next second: allowed again.
        assert!(r.allow(a, 5000, 1100));
        // Another port of the same host is another source.
        assert!(r.allow(a, 5001, 1100));
        // Total cap across sources the table holds: 10 sources, 6 each, in one second.
        let mut r: RateLimit<16> = RateLimit::new(10, 50);
        let ok = (0..60u16).filter(|&i| r.allow([10, 0, 0, (i % 10) as u8], 6000, i as u64)).count();
        assert_eq!(ok, 50);
        assert_eq!(r.verdict([10, 0, 0, 1], 6000, 100), Verdict::Total, "the total, not the source");
    }

    #[test]
    fn an_entry_is_reused_only_after_its_window_so_20_per_source_holds_for_any_number_of_sources() {
        // A1.10: a busy source among many keeps its count; a new source with no entry free (every
        // entry had a reply in the last 1000 ms) is answered under the shared window of the
        // untracked sources (fw-m2's R1 on db1c2f94; 0133, proposed).
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        let busy = [10, 0, 0, 200];
        let mut busy_ok = 0;
        for t in 0..40u64 {
            // Each ms: the busy source and a new source, 40 new sources in all.
            busy_ok += r.allow(busy, 1, t * 20) as usize;
            r.allow([10, 0, 1, t as u8], 1, t * 20 + 1);
        }
        // 0-799 ms: within one second the busy source gets at most 20.
        assert_eq!(busy_ok, 20, "the busy source was never evicted");
        // 16 entries: the busy one and 15 new sources; the other 25 new sources had no entry free
        // and shared one window: 20 of them were answered within the second, 5 not.
        assert_eq!(r.dropped, 20 + 5, "the busy source's 20 over its limit, and 5 of the shared");
        assert_eq!(r.verdict([10, 0, 2, 0], 1, 900), Verdict::Source, "the shared window is full");
        // After a second the shared window has room again.
        assert_eq!(r.verdict([10, 0, 2, 0], 1, 1900), Verdict::Ok);
        // A verdict records nothing.
        let mut r: RateLimit<1> = RateLimit::new(1, 100);
        for _ in 0..5 {
            assert_eq!(r.verdict([1, 2, 3, 4], 1, 0), Verdict::Ok);
        }
        r.record([1, 2, 3, 4], 1, 0);
        assert_eq!(r.verdict([1, 2, 3, 4], 1, 10), Verdict::Source);
    }

    #[test]
    fn sixteen_sources_holding_the_table_lock_no_one_out_r1() {
        // fw-m2's R1 on db1c2f94: 16 (spoofed) sources at one request a second each keep every
        // entry busy; a 17th host (g7250ctl, the P2 owner) is still answered, under the shared
        // window, at up to 20 per second, and never more.
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        let mut host_ok = 0;
        for t in 0..5_000u64 {
            if t % 1000 < 16 {
                assert!(r.allow([10, 0, 9, (t % 1000) as u8], 1, t), "the 16 hold the table at {t}");
            }
            // From 16 ms on, once the 16 hold every entry (none goes quiet: each has a reply
            // less than 1000 ms old at every one of the host's requests).
            if t % 10 == 5 && t >= 16 {
                host_ok += r.allow([10, 0, 0, 2], 7, t) as usize;
            }
        }
        assert!(!r.table.iter().any(|e| e.used && e.ip == [10, 0, 0, 2]), "the host never had an entry");
        // 100 requests a second for 5 s: 20 answered in each of the 5 seconds.
        assert_eq!(host_ok, 100, "the 17th host is answered, 20 per second");
    }

    #[test]
    fn one_untracked_source_never_gets_more_than_its_limit_in_any_second_also_when_it_takes_an_entry() {
        // The shared window and the entry the source later takes count together: its replies in
        // any 1000 ms stay at most 20 (A1.10). The table is full from 15 to 1400 ms, then one entry
        // goes quiet and frees; the flooding source takes it at its next reply.
        let mut r: RateLimit<16> = RateLimit::new(20, 100);
        let flood = ([10, 0, 0, 77], 9);
        let mut at: Vec<u64> = Vec::new();
        for t in 0..4_000u64 {
            // Source 0 stops at 500 ms (free from 1500 ms); the other 15 stay busy.
            for k in 0..16u64 {
                if t % 400 == k && (k != 0 || t < 500) {
                    r.allow([10, 0, 8, k as u8], 1, t);
                }
            }
            // From 16 ms on, with the table full: the shared window first; source 0's entry is
            // free from 1400 ms (its last reply at 400 ms).
            if t >= 16 && r.allow(flood.0, flood.1, t) {
                at.push(t);
            }
        }
        for (i, &a) in at.iter().enumerate() {
            let in_window = at[i..].iter().take_while(|&&b| b < a + 1000).count();
            assert!(in_window <= 20, "{in_window} replies from {a} ms");
        }
        assert!(r.table.iter().any(|e| e.used && (e.ip, e.port) == flood), "it took the freed entry");
        assert!(at.len() >= 60, "{} replies in 4 s", at.len());
    }
}
