// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Reply rate limits (B3.2; B11.14; 0022 §16): at most `per_source` replies per second per
//! source IP address and port, and `total` per second in total. Requests above the limit are
//! dropped and counted. A real one-second window (the times of the last replies); a small table of
//! recent sources, whose entry is reused only once its window has passed, so the per-source limit
//! holds for any number of sources (A1.10; spec's answer on T-A1-42 (c)).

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
            dropped: 0,
        }
    }

    /// May a reply go to this source now? Records nothing ([`RateLimit::record`] does, once the
    /// reply goes out: A1.10, each limit counts replies sent, and a request dropped by one limit
    /// takes no place under the others). The per-source limit first, then the total: each dropped
    /// request is counted once, by the first limit that drops it. A source not in the table takes
    /// a free entry or one whose 1 s window has passed; with none, its rate cannot be kept, so
    /// it is dropped as over the per-source limit (A1.10 "a flood can delay management for other
    /// hosts"; spec's answer on T-A1-42 (c)). `now_ms` is a monotonic millisecond clock; a real
    /// one-second window (A1.10 "at most 20 replies per second per source"; T-A1-26).
    pub fn verdict(&self, ip: [u8; 4], port: u16, now_ms: u64) -> Verdict {
        let now = now_ms as u32;
        if self.per_source != u16::MAX {
            let ok = match self.table.iter().find(|e| e.used && e.ip == ip && e.port == port) {
                Some(e) => e.recent.room(self.per_source as usize, now),
                None => self.free_entry(now).is_some(),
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
            let i = match self.table.iter().position(|e| e.used && e.ip == ip && e.port == port) {
                Some(i) => Some(i),
                None => self.free_entry(now).inspect(|&i| self.table[i] = Entry { ip, port, recent: Recent::new(), used: true }),
            };
            if let Some(i) = i {
                self.table[i].recent.push(now);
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
        // Spec's answer on T-A1-42 (c), A1.10: a busy source among many keeps its count; a new
        // source with no entry free (every entry had a reply in the last 1000 ms) is dropped as
        // over the per-source limit, as its rate could not be kept.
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
        // 16 entries: the busy one and 15 new sources; the 16th new source has no entry free.
        assert_eq!(r.verdict([10, 0, 2, 0], 1, 900), Verdict::Source);
        // After a second with no reply an entry is free again.
        assert_eq!(r.verdict([10, 0, 2, 0], 1, 1900), Verdict::Ok);
        // A verdict records nothing.
        let mut r: RateLimit<1> = RateLimit::new(1, 100);
        for _ in 0..5 {
            assert_eq!(r.verdict([1, 2, 3, 4], 1, 0), Verdict::Ok);
        }
        r.record([1, 2, 3, 4], 1, 0);
        assert_eq!(r.verdict([1, 2, 3, 4], 1, 10), Verdict::Source);
    }
}
