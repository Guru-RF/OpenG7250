//! The DUC FIFO of B10.7 and B11.7 (model extension; T-A3-26, T-B11-06).
//!
//! Unkeyed, the FIFO keeps only the owner's most recent DUC I&Q: at most 4800 samples (25 ms at 192 ksps) and only
//! samples received within the last 25 ms; a sample over the depth or 25 ms old is dropped, oldest first, and
//! counted (`duc_fifo_drop`, Table M-6). Keyed, it holds what the host sends up to its capacity, here a simulated
//! 9600 samples (P-TIM-2 pending; a placeholder, not from the HIS); a packet that finds it full is discarded whole
//! (B11.7). The DUC takes 192 samples per ms from the head once RF is enabled. The FIFO is emptied at every unkey,
//! session end and takeover (0022 §32).
//!
//! An underflow shorter than the underrun time feeds zeros: RF is commanded only up to the last non-zero sample
//! fed (radio.rs `last_nonzero_duc`, A3.9a item 6), so "RF while not keyed" judges the rest after t_blank.
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use std::collections::VecDeque;

pub const SAMPLES_PER_PACKET: usize = 240;
pub const DEPTH_UNKEYED: usize = 4800;
pub const AGE_UNKEYED_US: u64 = 25_000;
pub const CAPACITY_KEYED: usize = 9600; // P-TIM-2 pending: simulated
pub const SAMPLES_PER_MS: u64 = 192;
/// The underrun time of B10.5 (P-TIM-2 pending: simulated). Within the spec's bounds for the model's values: at least
/// the key latency t_rf_off + t_settle (30 + 20 ms) plus one packet period (1.25 ms), at most 100 ms; and never more
/// than the KEYED_TIMEOUT in force (radio.rs takes the lower).
pub const UNDERRUN_US: u64 = 75_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pkt {
    /// arrival time (us)
    t: u64,
    seq: u32,
    /// samples of it still in the FIFO (the oldest are dropped or sent first)
    n: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DucFifo {
    q: VecDeque<Pkt>,
    /// the time up to which the DUC has taken samples (keyed, RF enabled)
    drained_to: Option<u64>,
    /// samples the DUC has taken but not yet accounted (fractions of the per-ms rate)
    debt_us: u64,
    pub max_unkeyed: usize,
    pub accepted: u64,
    pub discarded: u64,
    pub dropped: u64,
    /// samples the DUC took since the last reset (whole packets and parts of them)
    pub sent: u64,
    /// at the last key (A3.1a): the age (us) and sequence number of the FIFO's head, the first sample sent at that
    /// key's RF (nothing is trimmed between the key and RF); None for an empty FIFO
    pub first: Option<(u64, u32)>,
    /// the capacity while keyed in samples; 0 means CAPACITY_KEYED (0124: a measurement build's provisional P-TIM-2
    /// sets the unkeyed depth, 4800)
    pub capacity_keyed: usize,
}

impl DucFifo {
    pub fn fill(&self) -> usize {
        self.q.iter().map(|p| p.n).sum()
    }

    /// Unkeyed: drop by age and by depth, oldest first; the number of samples dropped.
    fn trim(&mut self, now: u64) -> u64 {
        let mut dropped = 0u64;
        while let Some(p) = self.q.front() {
            if now >= p.t + AGE_UNKEYED_US {
                dropped += p.n as u64;
                self.q.pop_front();
            } else {
                break;
            }
        }
        let mut over = self.fill().saturating_sub(DEPTH_UNKEYED);
        while over > 0 {
            let p = self.q.front_mut().unwrap();
            let k = over.min(p.n);
            p.n -= k;
            over -= k;
            dropped += k as u64;
            if p.n == 0 {
                self.q.pop_front();
            }
        }
        self.dropped += dropped;
        dropped
    }

    /// A packet of the owner's DUC I&Q. `keyed`: the PA is keyed. Returns (accepted, samples dropped by age or
    /// depth); a packet not accepted was discarded whole (B11.7).
    pub fn push(&mut self, now: u64, seq: u32, keyed: bool) -> (bool, u64) {
        if keyed {
            self.drain(now);
            let cap = if self.capacity_keyed == 0 { CAPACITY_KEYED } else { self.capacity_keyed };
            if self.fill() + SAMPLES_PER_PACKET > cap {
                self.discarded += 1;
                return (false, 0);
            }
            self.q.push_back(Pkt { t: now, seq, n: SAMPLES_PER_PACKET });
            self.accepted += 1;
            return (true, 0);
        }
        self.q.push_back(Pkt { t: now, seq, n: SAMPLES_PER_PACKET });
        self.accepted += 1;
        let d = self.trim(now);
        self.max_unkeyed = self.max_unkeyed.max(self.fill());
        (true, d)
    }

    /// Unkeyed, every tick: the age rule also holds when no packet comes.
    pub fn tick_unkeyed(&mut self, now: u64) -> u64 {
        self.trim(now)
    }

    /// The key (A3.1a): the head's age is recorded, "when the key comes" (B10.7).
    /// The unkeyed rules hold up to the key itself: the FIFO is trimmed first. Returns the samples dropped.
    pub fn on_key(&mut self, now: u64) -> u64 {
        let d = self.trim(now);
        self.first = self.q.front().map(|p| (now.saturating_sub(p.t), p.seq));
        d
    }

    /// RF enabled: the DUC starts taking samples from the head.
    pub fn rf_on(&mut self, now: u64) {
        self.drained_to = Some(now);
        self.debt_us = 0;
    }

    /// Keyed with RF: the DUC takes 192 samples per ms.
    pub fn drain(&mut self, now: u64) {
        let Some(t0) = self.drained_to else { return };
        if now <= t0 {
            return;
        }
        self.debt_us += now - t0;
        self.drained_to = Some(now);
        let mut take = (self.debt_us * SAMPLES_PER_MS / 1000) as usize;
        self.debt_us -= (take as u64) * 1000 / SAMPLES_PER_MS;
        while take > 0 {
            let Some(p) = self.q.front_mut() else {
                break;
            };
            let k = take.min(p.n);
            p.n -= k;
            take -= k;
            self.sent += k as u64;
            if p.n == 0 {
                self.q.pop_front();
            }
        }
    }

    /// Every unkey, session end and takeover (0022 §32).
    pub fn clear(&mut self) {
        self.q.clear();
        self.drained_to = None;
        self.debt_us = 0;
    }

    /// duc.fifo {action: "reset"}: the counters and the maximum start again (the content stays).
    pub fn reset_counts(&mut self) {
        let q = std::mem::take(&mut self.q);
        let d = self.drained_to;
        *self = DucFifo { q, drained_to: d, ..Default::default() };
        self.max_unkeyed = self.fill();
    }
}
