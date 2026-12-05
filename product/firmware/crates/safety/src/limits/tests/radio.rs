// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
