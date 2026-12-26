// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Tone analysis of DDC0 I&Q for the T-B6-28 confirmation: a Hann-windowed FFT (radix 2,
//! written here), the strongest tone with its frequency interpolated between bins, its level
//! against full scale, and the level of its image at the mirrored frequency.

use std::f64::consts::PI;

/// Full scale of a 24-bit sample (B6.3).
pub const FULL_SCALE: f64 = 8_388_608.0;

/// In-place radix-2 FFT; `re.len()` must be a power of two.
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// The strongest tone of a capture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// Offset from the DDC0 centre in Hz: positive above, negative below.
    pub offset_hz: f64,
    /// Level in dB against a full-scale complex tone.
    pub level_dbfs: f64,
    /// How far the image (at minus the offset) lies below the tone, in dB.
    pub image_db: f64,
}

/// Power spectrum (|X|^2) of the first power-of-two samples, Hann window, bin 0 = DC.
fn power(samples: &[(i32, i32)]) -> (Vec<f64>, f64) {
    let n = 1usize << (usize::BITS - 1 - samples.len().leading_zeros());
    let w: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos()).collect();
    let mut re: Vec<f64> = samples[..n].iter().zip(&w).map(|(s, w)| s.0 as f64 * w).collect();
    let mut im: Vec<f64> = samples[..n].iter().zip(&w).map(|(s, w)| s.1 as f64 * w).collect();
    fft(&mut re, &mut im);
    let gain: f64 = w.iter().sum::<f64>() * FULL_SCALE;
    (re.iter().zip(&im).map(|(r, i)| (r * r + i * i) / (gain * gain)).collect(), n as f64)
}

/// Analyse a capture at `rate_hz`. Needs at least 1024 samples. Bins within `dc_guard_hz` of
/// the centre are not taken as the tone (the DC offset of a receiver).
pub fn strongest_tone(samples: &[(i32, i32)], rate_hz: f64, dc_guard_hz: f64) -> Option<Tone> {
    if samples.len() < 1024 {
        return None;
    }
    let (p, n) = power(samples);
    let nb = p.len();
    let hz = |bin: f64| if bin > nb as f64 / 2.0 { bin - nb as f64 } else { bin } * rate_hz / n;
    let guard = (dc_guard_hz * n / rate_hz).ceil() as usize;
    let peak = (0..nb).filter(|&b| b > guard && b < nb - guard).max_by(|a, b| p[*a].total_cmp(&p[*b]))?;
    // An empty spectrum (all samples 0, or only DC) has no tone.
    if p[peak] <= 0.0 {
        return None;
    }
    // Parabolic interpolation on the log magnitude.
    let l = |b: usize| p[b % nb].max(1e-30).ln();
    let (a, b, c) = (l(peak + nb - 1), l(peak), l(peak + 1));
    // A flat top (a - 2b + c = 0) gives no correction; it never moves more than half a bin.
    let d = (0.5 * (a - c) / (a - 2.0 * b + c)).clamp(-0.5, 0.5);
    let d = if d.is_finite() { d } else { 0.0 };
    // A Hann window spreads a tone over 3 bins: sum them for the level.
    let level: f64 = (0..3).map(|k| p[(peak + nb - 1 + k) % nb]).sum::<f64>() / 1.5;
    let image_bin = (nb - peak) % nb;
    let image: f64 = (0..5).map(|k| p[(image_bin + nb - 2 + k) % nb]).fold(0.0, f64::max);
    let peak_db = 10.0 * p[peak].max(1e-30).log10();
    Some(Tone { offset_hz: hz(peak as f64 + d), level_dbfs: 10.0 * level.max(1e-30).log10(), image_db: peak_db - 10.0 * image.max(1e-30).log10() })
}

/// The noise density of a capture in dB against full scale per Hz: the median bin power (a
/// tone and the DC offset fill a few bins only, so the median is the noise), scaled from the
/// median to the mean of the exponential distribution of a noise bin (1 / ln 2), and from the
/// bin to 1 Hz with the Hann window's noise bandwidth (1.5 bins). Needs at least 1024 samples.
pub fn noise_dbfs_hz(samples: &[(i32, i32)], rate_hz: f64) -> Option<f64> {
    if samples.len() < 1024 {
        return None;
    }
    let (mut p, n) = power(samples);
    let mid = p.len() / 2;
    let median = *p.select_nth_unstable_by(mid, f64::total_cmp).1;
    // No noise to measure: at least half the bins are empty (all samples 0, or a pure tone).
    if median <= 0.0 {
        return None;
    }
    let density = median / std::f64::consts::LN_2 / (1.5 * rate_hz / n);
    Some(10.0 * density.max(1e-30).log10())
}

/// T-B6-28: a tone at f0 + delta appears at +delta within 10 Hz + 1 ppm of the tone frequency.
pub fn offset_ok(measured_hz: f64, expected_hz: f64, tone_hz: f64) -> bool {
    (measured_hz - expected_hz).abs() <= 10.0 + 1e-6 * tone_hz
}

/// T-B6-28: each image at least 30 dB down.
pub const IMAGE_MIN_DB: f64 = 30.0;
/// T-B6-28: the same tone at the same level within 1 dB at every rate.
pub const LEVEL_SPREAD_DB: f64 = 1.0;

#[cfg(test)]
pub(crate) fn synth(n: usize, rate_hz: f64, tone_hz: f64, amp: f64, image_amp: f64) -> Vec<(i32, i32)> {
    (0..n)
        .map(|i| {
            let t = i as f64 / rate_hz;
            let (ph, phi) = (2.0 * PI * tone_hz * t, -2.0 * PI * tone_hz * t);
            let re = amp * ph.cos() + image_amp * phi.cos();
            let im = amp * ph.sin() + image_amp * phi.sin();
            ((re * FULL_SCALE) as i32, (im * FULL_SCALE) as i32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_of_an_impulse_is_flat() {
        let mut re = vec![0.0; 8];
        let mut im = vec![0.0; 8];
        re[0] = 1.0;
        fft(&mut re, &mut im);
        assert!(re.iter().all(|v| (v - 1.0).abs() < 1e-12) && im.iter().all(|v| v.abs() < 1e-12));
    }

    #[test]
    fn a_tone_above_and_below_the_centre() {
        let rate = 48_000.0;
        for f in [1_234.5, -3_000.25, 10_007.0] {
            let t = strongest_tone(&synth(16_384, rate, f, 0.1, 0.001), rate, 100.0).unwrap();
            assert!((t.offset_hz - f).abs() < 1.0, "{f}: {t:?}");
            assert!((t.level_dbfs + 20.0).abs() < 0.5, "{f}: {t:?}");
            assert!((t.image_db - 40.0).abs() < 1.5, "{f}: {t:?}");
        }
    }

    #[test]
    fn noise_density_of_white_noise() {
        // Complex white noise of total power 1e-6 of full scale (-60 dBFS) at 48 kS/s:
        // -60 - 10 log10(48000) = -106.8 dBFS/Hz. A tone does not move the median.
        let rate = 48_000.0;
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        let mut gauss = || {
            // Box-Muller from a xorshift generator.
            let mut u = || {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 11) as f64 / (1u64 << 53) as f64
            };
            let (a, b) = (u().max(1e-12), u());
            (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos()
        };
        let sigma = (1e-6f64 / 2.0).sqrt() * FULL_SCALE;
        let tone = synth(16_384, rate, 3_000.0, 0.1, 0.0);
        let noisy: Vec<(i32, i32)> = tone.iter().map(|t| (t.0 + (gauss() * sigma) as i32, t.1 + (gauss() * sigma) as i32)).collect();
        let d = noise_dbfs_hz(&noisy, rate).unwrap();
        assert!((d + 106.8).abs() < 0.5, "{d}");
        assert!(noise_dbfs_hz(&noisy[..1000], rate).is_none());
        // All samples 0 (a stream without signal, as the reference model sends): no tone, no
        // noise value, rather than NaN and -300.
        let zero = vec![(0, 0); 4096];
        assert_eq!((strongest_tone(&zero, rate, 50.0), noise_dbfs_hz(&zero, rate)), (None, None));
    }

    #[test]
    fn limits() {
        assert!(offset_ok(1_009.0, 1_000.0, 14_001_000.0));
        assert!(offset_ok(1_023.9, 1_000.0, 14_001_000.0), "10 Hz + 14 Hz at 14 MHz");
        assert!(!offset_ok(1_025.0, 1_000.0, 14_001_000.0));
    }
}
