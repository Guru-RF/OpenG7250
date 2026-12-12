// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The sliding 100 ms forward-power window of A3.4c, with the PEP estimate's digital crest factor
//! (0022 §62): `CF = max(I² + Q²) / mean(I² + Q²)` of the samples fed to the DUC in the window,
//! whatever the TX source: the host's DUC I&Q as the DUC takes them (zeros while the FIFO runs
//! empty), or the constant envelope the keyer's CW waveform and the tune carrier have (on or off
//! each millisecond). The mean forward power is the mean of the coupler readings in the same
//! window. `limits::FwdWindow::pep_estimate_mw` gives mean × CF; no RF in the window (every
//! sample 0): CF 0, the estimate 0.
//!
//! One bin per millisecond, [`BINS`] of them, each tagged with its millisecond: a bin older than
//! the window is overwritten when its slot comes round again and never counts. The DUC input and
//! the coupler are aligned to the millisecond: P-TIM-1 (the delay from the DUC input to the
//! coupler, HIS-18; tb's simulated value 10 ns) is far below one bin. All-zero is the empty
//! window, so the board can keep it in its zeroed DTCM section.
//!
//! The measured PEP and the carrier estimate, for a detector that delivers them (P-SEN-1's
//! detector kind, HIS-11; the forward-power row uses what its kind has, limits.rs): a PEP
//! detector's reading is taken as the PEP of its interval, so the window's PEP is the largest
//! reading in it; with envelope samples each reading is one, and the carrier estimate is the
//! square of their mean amplitude (A3.4c), rounded up (the safe side).

use g7250_safety::limits::FwdWindow;

/// The window's length, ms (A3.4c).
pub const WINDOW_MS: u64 = 100;
/// One bin per millisecond of the window.
pub const BINS: usize = WINDOW_MS as usize;

/// The DUC's samples per millisecond (192 kHz, B10.7).
pub const SAMPLES_PER_MS: u32 = crate::duc_fifo::SAMPLES_PER_MS as u32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bin {
    ms: u64,
    /// Largest I² + Q² of the DUC samples of this millisecond.
    max: u64,
    /// Their sum, and how many.
    sum: u64,
    n: u32,
    /// Coupler readings of this millisecond: how many, and their sum, mW.
    fwd_n: u32,
    fwd_sum: u64,
    /// Their largest, mW, and the sum of their amplitudes, √mW × 256.
    fwd_max: u32,
    fwd_amp_sum: u64,
}

/// The window's bins (all-zero: empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FwdWindows {
    bins: [Bin; BINS],
    /// The last millisecond a constant envelope was fed up to ([`FwdWindows::constant`]).
    const_ms: u64,
}

impl Default for FwdWindows {
    fn default() -> Self {
        Self::new()
    }
}

/// The DUC's power of one sample as the P2 DUC I&Q carries it: 24-bit I then 24-bit Q, signed,
/// big-endian (6 bytes, B10.7): I² + Q².
pub fn iq_power(s: &[u8]) -> u64 {
    let v = |b: &[u8]| (((b[0] as i32) << 24 | (b[1] as i32) << 16 | (b[2] as i32) << 8) >> 8) as i64;
    let (i, q) = (v(&s[0..3]), v(&s[3..6]));
    (i * i + q * q) as u64
}

/// The largest I² + Q² of a DUC packet's samples and their sum ([`iq_power`] over a payload of
/// 6-byte samples). The board takes it when the packet arrives, before the DUC FIFO's lock, so the
/// per-sample work runs with interrupts enabled (DRDY, B11.7); the FIFO keeps it with the packet.
pub fn packet_power(payload: &[u8]) -> (u64, u64) {
    let (mut max, mut sum) = (0u64, 0u64);
    for smp in payload.as_chunks::<6>().0 {
        let p = iq_power(smp);
        max = max.max(p);
        sum = sum.saturating_add(p);
    }
    (max, sum)
}

impl FwdWindows {
    pub const fn new() -> Self {
        const Z: Bin = Bin { ms: 0, max: 0, sum: 0, n: 0, fwd_n: 0, fwd_sum: 0, fwd_max: 0, fwd_amp_sum: 0 };
        Self { bins: [Z; BINS], const_ms: 0 }
    }

    fn bin(&mut self, ms: u64) -> &mut Bin {
        let b = &mut self.bins[(ms % BINS as u64) as usize];
        if b.ms != ms {
            *b = Bin { ms, ..Bin::default() };
        }
        b
    }

    /// One sample the DUC took at `ms`, of power `power` (I² + Q², [`iq_power`]; a zero the DUC
    /// gets while the FIFO is empty is a sample of power 0).
    pub fn sample(&mut self, ms: u64, power: u64) {
        let b = self.bin(ms);
        b.max = b.max.max(power);
        b.sum = b.sum.saturating_add(power);
        b.n = b.n.saturating_add(1);
    }

    /// `n` samples taken at `ms` at once, their largest power `max` and their sum `sum` (the DUC
    /// pass sums each millisecond's run first: one bin update per run, not per sample, inside the
    /// DUC FIFO's critical section).
    pub fn run(&mut self, ms: u64, max: u64, sum: u64, n: u32) {
        let b = self.bin(ms);
        b.max = b.max.max(max);
        b.sum = b.sum.saturating_add(sum);
        b.n = b.n.saturating_add(n);
    }

    /// `n` samples of power 0 at `ms` (the DUC's zeros while the FIFO is empty).
    pub fn zeros(&mut self, ms: u64, n: u32) {
        let b = self.bin(ms);
        b.n = b.n.saturating_add(n);
    }

    /// The keyer's CW waveform or the tune carrier, a constant envelope (`on`, or off in a CW
    /// gap), for every millisecond after the last call up to `now`, at most the window: each
    /// millisecond [`SAMPLES_PER_MS`] samples of power 1 or 0 (the scale does not change CF).
    pub fn constant(&mut self, now: u64, on: bool) {
        let from = (self.const_ms + 1).max((now + 1).saturating_sub(WINDOW_MS));
        for ms in from..=now {
            let b = self.bin(ms);
            if on {
                b.max = b.max.max(1);
                b.sum = b.sum.saturating_add(SAMPLES_PER_MS as u64);
            }
            b.n = b.n.saturating_add(SAMPLES_PER_MS);
        }
        self.const_ms = self.const_ms.max(now);
    }

    /// A key: the constant envelope starts at `now` (nothing fed for the time before).
    pub fn keyed_at(&mut self, now: u64) {
        self.const_ms = now.saturating_sub(1);
    }

    /// One forward-power reading of the coupler at `ms`, mW.
    pub fn fwd(&mut self, ms: u64, mw: u32) {
        let b = self.bin(ms);
        b.fwd_n = b.fwd_n.saturating_add(1);
        b.fwd_sum = b.fwd_sum.saturating_add(mw as u64);
        b.fwd_max = b.fwd_max.max(mw);
        b.fwd_amp_sum = b.fwd_amp_sum.saturating_add(((mw as u64) << 16).isqrt());
    }

    /// The window ending at `now` (the last [`WINDOW_MS`] milliseconds): `None` without a coupler
    /// reading in it. The crest factor ×1000 is `None` without a sample fed to the DUC in it (a
    /// path with no estimate) and 0 when every sample was 0 (no RF).
    pub fn window(&self, now: u64) -> Option<FwdWindow> {
        let first = (now + 1).saturating_sub(WINDOW_MS);
        let (mut max, mut sum, mut n, mut fwd_n, mut fwd_sum) = (0u64, 0u64, 0u64, 0u64, 0u64);
        let (mut fwd_max, mut amp_sum) = (0u32, 0u64);
        for b in self.bins.iter().filter(|b| (first..=now).contains(&b.ms)) {
            max = max.max(b.max);
            sum = sum.saturating_add(b.sum);
            n += b.n as u64;
            fwd_n += b.fwd_n as u64;
            fwd_sum += b.fwd_sum;
            fwd_max = fwd_max.max(b.fwd_max);
            amp_sum = amp_sum.saturating_add(b.fwd_amp_sum);
        }
        if fwd_n == 0 {
            return None;
        }
        let crest_x1000 = match (n, sum) {
            (0, _) => None,
            (_, 0) => Some(0),
            _ => Some((max as u128 * 1000 * n as u128 / sum as u128).min(u32::MAX as u128) as u32),
        };
        // The mean amplitude rounded up, squared, rounded up: never below the carrier.
        let amp = amp_sum.div_ceil(fwd_n) as u128;
        let carrier = (amp * amp).div_ceil(1 << 16).min(u32::MAX as u128) as u32;
        Some(FwdWindow { mean_mw: (fwd_sum / fwd_n).min(u32::MAX as u64) as u32, pep_mw: Some(fwd_max), carrier_mw: Some(carrier), crest_x1000 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iq(i: i32, q: i32) -> [u8; 6] {
        let (i, q) = (i.to_be_bytes(), q.to_be_bytes());
        [i[1], i[2], i[3], q[1], q[2], q[3]]
    }

    #[test]
    fn the_power_of_a_sample_is_i2_plus_q2_of_its_signed_24_bit_halves() {
        assert_eq!(iq_power(&iq(3, 4)), 25);
        assert_eq!(iq_power(&iq(-3, -4)), 25);
        assert_eq!(iq_power(&iq(-8_388_608, 8_388_607)), 8_388_608u64 * 8_388_608 + 8_388_607u64 * 8_388_607, "full scale");
        assert_eq!(iq_power(&[0; 6]), 0);
    }

    #[test]
    fn a_packets_power_is_its_largest_sample_and_the_sum_of_all() {
        let mut p = std::vec::Vec::new();
        for (i, q) in [(3, 4), (-6, 8), (0, 0), (1, 0)] {
            p.extend_from_slice(&iq(i, q));
        }
        assert_eq!(packet_power(&p), (100, 25 + 100 + 1));
        assert_eq!(packet_power(&[]), (0, 0));
        assert_eq!(packet_power(&p[..10]), (25, 25), "a cut last sample is not one");
    }

    #[test]
    fn a_constant_envelope_has_cf_1_and_the_pep_estimate_is_the_mean_a3_4c() {
        let mut w = FwdWindows::new();
        for ms in 1000..1100 {
            for _ in 0..SAMPLES_PER_MS {
                w.sample(ms, iq_power(&iq(1_000_000, 0)));
            }
            w.fwd(ms, 50_000);
        }
        let f = w.window(1099).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000, f.pep_estimate_mw()), (50_000, Some(1000), Some(50_000)));
    }

    #[test]
    fn a_two_tone_has_cf_2_so_the_estimate_is_twice_the_mean_a3_4c() {
        // Two equal tones: the envelope's power goes 0 to 4 A² and averages 2 A²: CF 2.
        let mut w = FwdWindows::new();
        let a = 100_000.0f64;
        for ms in 0..100u64 {
            for k in 0..SAMPLES_PER_MS as u64 {
                let t = (ms * SAMPLES_PER_MS as u64 + k) as f64;
                let (f1, f2) = (2.0 * core::f64::consts::PI * t / 192.0, 2.0 * core::f64::consts::PI * t * 3.0 / 192.0);
                let (i, q) = (a * (f1.cos() + f2.cos()), a * (f1.sin() + f2.sin()));
                w.sample(ms, iq_power(&iq(i.round() as i32, q.round() as i32)));
            }
            w.fwd(ms, 40_000);
        }
        let f = w.window(99).unwrap();
        let cf = f.crest_x1000.unwrap();
        assert!((1990..=2010).contains(&cf), "{cf}");
        assert!((79_600..=80_400).contains(&f.pep_estimate_mw().unwrap()));
    }

    #[test]
    fn the_window_slides_over_the_last_100_ms_and_old_bins_never_count() {
        let mut w = FwdWindows::new();
        // A loud first 50 ms, then a quiet constant carrier.
        for ms in 0..50 {
            w.sample(ms, 400);
            w.fwd(ms, 10_000);
        }
        let quiet = |w: &mut FwdWindows, r: core::ops::Range<u64>| {
            for ms in r {
                w.sample(ms, 100);
                w.fwd(ms, 2_000);
            }
        };
        quiet(&mut w, 50..100);
        // At 99: half and half: max 400, mean 250: CF 1.6; mean power 6 W.
        let f = w.window(99).unwrap();
        assert_eq!((f.crest_x1000, f.mean_mw), (Some(1600), 6_000));
        // At 149: the loud part has left the window.
        quiet(&mut w, 100..150);
        let f = w.window(149).unwrap();
        assert_eq!((f.crest_x1000, f.mean_mw), (Some(1000), 2_000));
        quiet(&mut w, 150..200);
        // At 250: the bins of 151-199 and 250 (whose slot held 150, now forgotten).
        w.sample(250, 100);
        w.fwd(250, 1);
        let f = w.window(250).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000), ((49 * 2_000 + 1) / 50, Some(1000)));
        // At 400: every other bin is older than the window: 400 alone.
        w.sample(400, 5);
        w.fwd(400, 7);
        let f = w.window(400).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000), (7, Some(1000)));
    }

    #[test]
    fn the_window_gives_the_largest_reading_as_pep_and_the_mean_amplitude_squared_as_the_carrier_a3_4c() {
        // AM, 25 W carrier, 100 % sine modulation, envelope samples: amplitude √25 W × (1 + sin):
        // power 0 to 100 W, mean 37.5 W, PEP 100 W, carrier estimate 25 W (A3.4c's example).
        let mut w = FwdWindows::new();
        let n = 1000u64;
        for k in 0..n {
            let a = 1.0 + (2.0 * core::f64::consts::PI * k as f64 / 40.0).sin();
            w.fwd(k / 10, (25_000.0 * a * a).round() as u32);
        }
        let f = w.window(99).unwrap();
        assert_eq!(f.pep_mw, Some(100_000));
        assert!((37_400..=37_600).contains(&f.mean_mw), "{}", f.mean_mw);
        let c = f.carrier_mw.unwrap();
        assert!((25_000..=25_100).contains(&c), "the carrier, never below it: {c}");
        // A constant reading: PEP, mean and carrier the same, the carrier not below it.
        let mut w = FwdWindows::new();
        for ms in 0..100 {
            w.fwd(ms, 40_000);
        }
        let f = w.window(99).unwrap();
        assert_eq!((f.pep_mw, f.mean_mw), (Some(40_000), 40_000));
        assert!((40_000..=40_001).contains(&f.carrier_mw.unwrap()));
    }

    #[test]
    fn no_rf_gives_cf_0_no_sample_no_estimate_no_reading_no_window() {
        let mut w = FwdWindows::new();
        w.zeros(10, SAMPLES_PER_MS);
        w.fwd(10, 0);
        let f = w.window(10).unwrap();
        assert_eq!((f.crest_x1000, f.pep_estimate_mw()), (Some(0), Some(0)), "every sample 0: no RF, the estimate 0");
        let mut w = FwdWindows::new();
        w.fwd(10, 5_000);
        assert_eq!(w.window(10).unwrap().crest_x1000, None, "no sample fed to the DUC: no estimate (A3.4c: must not key)");
        let mut w = FwdWindows::new();
        w.sample(10, 7);
        assert_eq!(w.window(10), None, "no coupler reading");
        assert_eq!(FwdWindows::new().window(0), None);
    }

    #[test]
    fn underflow_zeros_and_cw_gaps_raise_the_crest_factor() {
        // DUC I&Q at constant power for 50 ms, then the FIFO runs empty: zeros for 50 ms.
        let mut w = FwdWindows::new();
        for ms in 0..100 {
            if ms < 50 {
                for _ in 0..SAMPLES_PER_MS {
                    w.sample(ms, 9);
                }
            } else {
                w.zeros(ms, SAMPLES_PER_MS);
            }
            w.fwd(ms, 1_000);
        }
        assert_eq!(w.window(99).unwrap().crest_x1000, Some(2000));
        // The keyer's CW: on 25 ms of every 100: CF 4 (a constant envelope keyed a quarter of the time).
        let mut w = FwdWindows::new();
        w.keyed_at(1000);
        for ms in 1000..1100u64 {
            w.constant(ms, (ms - 1000) < 25);
            w.fwd(ms, 1_000);
        }
        assert_eq!(w.window(1099).unwrap().crest_x1000, Some(4000));
        // The tune carrier: always on: CF 1, fed per pass with gaps between passes.
        let mut w = FwdWindows::new();
        w.keyed_at(500);
        for ms in (500..600u64).step_by(7) {
            w.constant(ms, true);
            w.fwd(ms, 10_000);
        }
        w.constant(599, true);
        assert_eq!(w.window(599).unwrap().crest_x1000, Some(1000));
    }
}
