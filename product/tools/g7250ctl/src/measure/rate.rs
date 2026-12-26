// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! DDC0 packet rate per offered sample rate (T-B6-08): packets per second against rate / 238,
//! and the sequence numbers' gaps, losses, duplicates and reorders over a capture (B2.7, B6.4,
//! B11.6). Read-only: it needs a receive session and never arms.

use std::time::Instant;

/// Samples per DDC0 packet (B6.4).
pub const SAMPLES_PER_PACKET: u32 = 238;

/// Offered DDC0 rates in ksps from the record field `ddc_rates` (B4.8: bit 0 48, bit 1 96,
/// bit 2 192, bit 3 384).
pub fn offered(ddc_rates: u32) -> Vec<u16> {
    [48u16, 96, 192, 384].into_iter().enumerate().filter(|(i, _)| ddc_rates >> i & 1 != 0).map(|(_, r)| r).collect()
}

/// What one capture saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RateStats {
    pub packets: u64,
    pub samples: u64,
    /// Packets whose count (bytes 14-15) is not 238.
    pub odd_counts: u64,
    /// Places where the number jumped forward by more than 1.
    pub gaps: u64,
    /// Packets missing in those jumps.
    pub lost: u64,
    /// Packets with a number already seen or older than the newest (RFC 1982).
    pub out_of_order: u64,
    newest: Option<u32>,
    first_at: Option<Instant>,
    last_at: Option<Instant>,
}

impl RateStats {
    pub fn add(&mut self, seq: u32, samples: usize, at: Instant) {
        self.packets += 1;
        self.samples += samples as u64;
        self.odd_counts += (samples as u32 != SAMPLES_PER_PACKET) as u64;
        self.first_at.get_or_insert(at);
        self.last_at = Some(at);
        match self.newest {
            None => self.newest = Some(seq),
            Some(n) => {
                let d = seq.wrapping_sub(n);
                if d == 0 || d >= 1 << 31 {
                    self.out_of_order += 1;
                } else {
                    if d > 1 {
                        self.gaps += 1;
                        self.lost += (d - 1) as u64;
                    }
                    self.newest = Some(seq);
                }
            }
        }
    }

    /// Packets per second between the first and the last arrival.
    pub fn packets_per_s(&self) -> Option<f64> {
        let span = self.last_at?.duration_since(self.first_at?).as_secs_f64();
        (self.packets > 1 && span > 0.0).then(|| (self.packets - 1) as f64 / span)
    }
}

/// The expected packet rate for `ksps` (T-B6-08: rate / 238 per second).
pub fn expected_per_s(ksps: u16) -> f64 {
    ksps as f64 * 1000.0 / SAMPLES_PER_PACKET as f64
}

/// One line and its verdict: the measured rate within `tolerance_pct` of the expected, no lost
/// packet, no reorder, and 238 samples in every packet.
pub fn verdict(ksps: u16, s: &RateStats, tolerance_pct: f64) -> (bool, String) {
    let want = expected_per_s(ksps);
    let Some(got) = s.packets_per_s() else {
        return (false, format!("{ksps:>4} ksps: {} packets, too few to measure: STOP", s.packets));
    };
    let off = (got - want) / want * 100.0;
    let rate_ok = off.abs() <= tolerance_pct;
    let ok = rate_ok && s.lost == 0 && s.out_of_order == 0 && s.odd_counts == 0;
    (
        ok,
        format!(
            "{ksps:>4} ksps: {got:.1} packets/s (expected {want:.1}, {off:+.2} %{}), {} packets, {} gaps, {} lost, {} out of order, {} with a count other than 238: {}",
            if rate_ok { "" } else { ", outside the tolerance" },
            s.packets,
            s.gaps,
            s.lost,
            s.out_of_order,
            s.odd_counts,
            if ok { "pass" } else { "STOP" }
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn run(seqs: &[u32], ksps: u16) -> RateStats {
        let t0 = Instant::now();
        let step = Duration::from_secs_f64(1.0 / expected_per_s(ksps));
        let mut s = RateStats::default();
        for (i, q) in seqs.iter().enumerate() {
            s.add(*q, 238, t0 + step * i as u32);
        }
        s
    }

    #[test]
    fn offered_rates_from_the_record() {
        assert_eq!(offered(0b0111), vec![48, 96, 192]);
        assert_eq!(offered(0b1000), vec![384]);
        assert!(offered(0).is_empty());
    }

    #[test]
    fn a_clean_stream_passes() {
        let s = run(&(0..200).collect::<Vec<_>>(), 48);
        assert!((s.packets_per_s().unwrap() - expected_per_s(48)).abs() < 0.5);
        assert!(verdict(48, &s, 1.0).0, "{}", verdict(48, &s, 1.0).1);
    }

    #[test]
    fn gaps_losses_and_reorders_are_counted() {
        let s = run(&[10, 11, 14, 15, 13, 15, 16, 0xFFFF_FFFF], 96);
        assert_eq!((s.gaps, s.lost, s.out_of_order), (1, 2, 3));
        assert!(!verdict(96, &s, 1.0).0);
        // The wrap is no gap.
        let s = run(&[0xFFFF_FFFE, 0xFFFF_FFFF, 0, 1], 96);
        assert_eq!((s.gaps, s.lost, s.out_of_order), (0, 0, 0));
    }

    #[test]
    fn a_rate_off_by_more_than_the_tolerance_stops() {
        // Packets 5 % too far apart.
        let t0 = Instant::now();
        let step = Duration::from_secs_f64(1.05 / expected_per_s(192));
        let mut s = RateStats::default();
        for i in 0..400u32 {
            s.add(i, 238, t0 + step * i);
        }
        let (ok, line) = verdict(192, &s, 1.0);
        assert!(!ok && line.contains("outside the tolerance"), "{line}");
        assert!(verdict(192, &s, 6.0).0);
        let mut few = RateStats::default();
        few.add(0, 238, t0);
        assert!(verdict(48, &few, 1.0).1.contains("too few"));
    }
}
