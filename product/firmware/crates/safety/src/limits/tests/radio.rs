// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the radio-target M3 tests (analysis/m3-evidence.md section 3; PLAN 23): the
//! forward-power bounds of Table A3-3 and A3.4c. A child of limits.rs's `mod tests`, using its
//! helpers (`fwd`, `win`, `mean_cf`, `F`).

use super::*;

/// Whether one window over `l` mW in `class` asks to lower the drive (Table A3-3: REDUCE).
fn over(d: Detector, w: FwdWindow, l: u32, class: ModeClass) -> bool {
    fwd(d).step(&win(0, w, l, class)).lower_drive == F
}

#[test]
fn mean_only_am_is_held_to_25_w_ssb_with_6_db_to_p_ssb_mean_cw_and_fm_to_100_w_t_a3_33() {
    // T-A3-33 (A3.4c): with a detector without envelope samples, L = 100 W.
    let m = Detector::MeanOnly;
    // AM: a mean of 25 W (an unmodulated carrier, CF 1).
    assert!(!over(m, mean_cf(25_000, 1_000), 100_000, ModeClass::Am));
    assert!(over(m, mean_cf(25_001, 1_000), 100_000, ModeClass::Am));
    // SSB, 6 dB crest factor (CF 4): a mean of P_ssb_mean = 25 W.
    assert!(!over(m, mean_cf(25_000, 4_000), 100_000, ModeClass::Ssb));
    assert!(over(m, mean_cf(25_001, 4_000), 100_000, ModeClass::Ssb));
    // CW and FM, a constant envelope (CF 1): a mean of 100 W.
    assert!(!over(m, mean_cf(100_000, 1_000), 100_000, ModeClass::CwFm));
    assert!(over(m, mean_cf(100_001, 1_000), 100_000, ModeClass::CwFm));
}

#[test]
fn mean_only_with_l_10_w_holds_ssb_to_2_5_w_mean_cw_to_10_w_and_am_to_2_5_w_t_a3_36() {
    // T-A3-36 (Table A3-3) with L = 10 000 mW (a session value or the persistent value: the
    // evaluator gets the L in force, regmap's fwd_power_in_force).
    let m = Detector::MeanOnly;
    // SSB, 6 dB: a mean of 2.5 W, so its PEP stays at 10 W.
    assert!(!over(m, mean_cf(2_500, 4_000), 10_000, ModeClass::Ssb));
    assert!(over(m, mean_cf(2_501, 4_000), 10_000, ModeClass::Ssb));
    // CW: a mean of 10 W.
    assert!(!over(m, mean_cf(10_000, 1_000), 10_000, ModeClass::CwFm));
    assert!(over(m, mean_cf(10_001, 1_000), 10_000, ModeClass::CwFm));
    // AM: a mean of min(L / 4, 25 W) = 2.5 W.
    assert!(!over(m, mean_cf(2_500, 1_000), 10_000, ModeClass::Am));
    assert!(over(m, mean_cf(2_501, 1_000), 10_000, ModeClass::Am));
}

#[test]
fn mean_only_am_at_150_percent_is_held_by_its_pep_estimate_and_its_mean_at_100_percent_as_before_t_a3_41() {
    // T-A3-41 (A3.4c): a 25 W carrier modulated to 150 % has a PEP of 156.25 W and a mean of
    // 53.125 W (CF 2.941): over L = 100 W by its estimate and over 25 W by its mean.
    let m = Detector::MeanOnly;
    assert!(over(m, mean_cf(53_125, 2_941), 100_000, ModeClass::Am));
    // At 100 % sine modulation (PEP 4 x carrier, mean 1.5 x carrier, CF 2.667) the mean bound of
    // 25 W gives the same as before: 25 W taken, 25.001 W reduced.
    assert!(!over(m, mean_cf(25_000, 2_667), 100_000, ModeClass::Am));
    assert!(over(m, mean_cf(25_001, 2_667), 100_000, ModeClass::Am));
}

#[test]
fn with_an_envelope_detector_am_carrier_and_pep_are_bounded_and_the_modulated_carrier_is_not_cut_t_a3_32() {
    // T-A3-32 (A3.4c): in class AM at full drive, an unmodulated carrier and one with 100 %
    // sine modulation each give a carrier estimate of at most 25 W and a PEP of at most 100 W:
    // neither is reduced; a carrier above 25 W or a PEP above 100 W is.
    let e = Detector::PepEnvelope;
    let w = |pep: u32, carrier: u32, mean: u32| FwdWindow { mean_mw: mean, pep_mw: Some(pep), carrier_mw: Some(carrier), ..Default::default() };
    assert!(!over(e, w(25_000, 25_000, 25_000), 100_000, ModeClass::Am), "unmodulated 25 W");
    assert!(!over(e, w(100_000, 25_000, 37_500), 100_000, ModeClass::Am), "100 % sine: PEP 100 W, carrier 25 W, not cut");
    assert!(over(e, w(100_000, 25_001, 37_500), 100_000, ModeClass::Am), "carrier over 25 W");
    assert!(over(e, w(100_001, 25_000, 37_500), 100_000, ModeClass::Am), "PEP over L");
}

#[test]
fn a_sensor_missing_from_the_first_sample_after_start_is_sensor_implausible_class_2_and_never_code_18_t_a3_65() {
    // T-A3-65 (A3.5; 0089; Table A3-2 "Sensor plausibility", 0137): with the simulated
    // calibration set's checks (PA temperature and supply listed, 50 ms) and tx bit 4 = 1, a
    // sensor that gives no word from the very first sample after start (no earlier reading)
    // is missing once its detection time has passed since that first sample: SENSOR_IMPLAUSIBLE
    // (9), entered once. In the latch it is class 2 (not clearable), and code 18 is never
    // entered. Positive control: the same start with words from the first sample stays quiet.
    use crate::fault::code::{SELFTEST_FAILED, SENSOR_IMPLAUSIBLE};
    let t0 = 1_000;
    let none = |t| Sample { now_ms: t, tx_calibrated: true, ..Default::default() };
    let mut l = sensors_only();
    for t in t0..t0 + 50 {
        assert_eq!(l.step(&none(t)), Outcome::default(), "{t}: within the detection time");
    }
    let o = l.step(&none(t0 + 50));
    assert_eq!((o.fault, o.unkey), (Some(SENSOR_IMPLAUSIBLE), Some(id::SENSOR)), "missing at 50 ms after the first sample");
    assert_eq!(l.step(&none(t0 + 51)), Outcome::default(), "entered once");
    // Into the latch as the board enters a limit's fault.
    let mut f = crate::fault::Faults::new();
    assert!(f.raise_at(o.fault.unwrap(), t0 + 50));
    assert!(!f.raise(SELFTEST_FAILED), "18 is never entered");
    assert_eq!((f.first_code(), f.class(), f.flags()), (SENSOR_IMPLAUSIBLE as u32, 2, 1 << SENSOR_IMPLAUSIBLE));
    assert_eq!(f.clear(SENSOR_IMPLAUSIBLE as u32, t0 + 600_000, |_| true), Err(crate::fault::ClearReject::NotClearable), "class 2");
    // Positive control: words from the first sample, plausible and changing.
    let mut l = sensors_only();
    for t in t0..t0 + 1_000 {
        assert_eq!(l.step(&raw(t, [0, 0, 1_000 + (t % 3) as u16, 2_000 + (t % 5) as u16, 0])).fault, None, "{t}");
    }
}

/// The highest mean, mW, in 0..=`top` that one window at crest factor `cf` (×1000) is not reduced
/// at: the level the closed loop holds that signal to (A3.3: the drive is lowered while over).
fn held_mean(d: Detector, cf: u32, l: u32, class: ModeClass, top: u32) -> u32 {
    (0..=top).rev().find(|&mean| !over(d, mean_cf(mean, cf), l, class)).unwrap()
}

#[test]
fn mean_only_am_at_150_percent_is_held_to_a_mean_of_25_w_and_a_pep_estimate_within_l_and_the_estimate_alone_acts_at_a_higher_crest_factor_t_a3_41() {
    // T-A3-41 (A3.4c; Table A3-3, mean-only detector, class AM; L = 100 W, no margin): which
    // bound acts, and the level the signal is held at. A 25 W carrier at 150 % has CF 2.941.
    let m = Detector::MeanOnly;
    let (l, am) = (100_000, ModeClass::Am);
    // The 150 % window itself (mean 53.125 W): over by both bounds, the estimate and the mean.
    let w = mean_cf(53_125, 2_941);
    assert_eq!(w.pep_estimate_mw(), Some(156_240), "PEP estimate 156.24 W > L");
    assert!(over(m, w, l, am));
    // At CF 2.941 the mean bound acts: a mean of 25 W is taken (its estimate 73.5 W is within L),
    // 25.001 W is reduced although its estimate (73.5 W) is still within L.
    assert_eq!(mean_cf(25_000, 2_941).pep_estimate_mw(), Some(73_525));
    assert!(!over(m, mean_cf(25_000, 2_941), l, am), "mean 25 W taken");
    assert_eq!(mean_cf(25_001, 2_941).pep_estimate_mw(), Some(73_527));
    assert!(over(m, mean_cf(25_001, 2_941), l, am), "mean 25.001 W reduced by the mean bound alone");
    // The level it is held at: a mean of 25 W, so the PEP estimate is 73.5 W, at most L.
    let held = held_mean(m, 2_941, l, am, 60_000);
    assert_eq!(held, 25_000);
    assert!(mean_cf(held, 2_941).pep_estimate_mw().unwrap() <= l as u64);
    // At CF 4.1 the estimate acts alone: a mean of 25 W (at the mean bound, not above it) has an
    // estimate of 102.5 W and is reduced; the signal is held to a mean of 24.39 W (estimate
    // 99.999 W), below the mean bound.
    assert_eq!(mean_cf(25_000, 4_100).pep_estimate_mw(), Some(102_500));
    assert!(over(m, mean_cf(25_000, 4_100), l, am), "mean 25 W at CF 4.1: reduced by the estimate alone");
    let held = held_mean(m, 4_100, l, am, 60_000);
    assert_eq!(held, 24_390);
    assert_eq!(mean_cf(held, 4_100).pep_estimate_mw(), Some(99_999));
    assert!(over(m, mean_cf(24_391, 4_100), l, am), "estimate 100.003 W: over L");
    // Positive control: at CF 4.0 the same 25 W mean is exactly at both bounds and taken.
    assert!(!over(m, mean_cf(25_000, 4_000), l, am));
}
