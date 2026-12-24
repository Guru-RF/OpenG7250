//! Forward-power bounds of A3.4c and Table A3-3 on the model's simulated linear PA (pa.rs; placeholders).
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use g7250_refmodel::pa::{Detector, Pa, AM_CARRIER_MW, P_SSB_MEAN_MW};

const L: f64 = 100_000.0;

/// 100 ms of samples whose envelope^2 (of full scale) follows `env2(k)`, at full drive, 192 ksps.
fn fill(pa: &mut Pa, env2: impl Fn(usize) -> f64) {
    for k in 0..19_200 {
        pa.push(k as u64 * 1_000_000 / 192_000, env2(k), 255);
    }
}
fn run(det: Detector, class: u8, l: f64, env2: impl Fn(usize) -> f64) -> g7250_refmodel::pa::Observe {
    let mut pa = Pa::default();
    pa.detector = det;
    fill(&mut pa, env2);
    pa.evaluate(99_999, l, class, None);
    pa.observe(99_999)
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= b * 0.02 + 1.0
}
/// A signal with crest factor cf (power): one sample in `cf` at full scale, the others at 0.
fn crest(cf: usize) -> impl Fn(usize) -> f64 {
    move |k| if k % cf == 0 { 1.0 } else { 0.0 }
}

#[test]
fn mean_only_ssb_6_db_is_held_to_p_ssb_mean_t_a3_33() {
    let o = run(Detector::Mean, 1, L, crest(4));
    assert!(near(o.mean_mw, P_SSB_MEAN_MW), "{o:?}");
    assert!(near(o.estimate_mw, L));
}

#[test]
fn mean_only_ssb_voice_12_db_is_held_by_the_estimate_t_a3_39() {
    let o = run(Detector::Mean, 1, L, crest(16));
    assert!(near(o.estimate_mw, L), "{o:?}");
    assert!(near(o.mean_mw, 6_250.0), "mean about 6.3 W, not the class bound of 25 W: {o:?}");
}

#[test]
fn mean_only_cw_declared_ssb_sent_t_a3_40() {
    let o = run(Detector::Mean, 2, L, crest(4));
    assert!(near(o.estimate_mw, L) && near(o.mean_mw, L / 4.0), "{o:?}");
}

#[test]
fn mean_only_with_l_10_w_t_a3_36() {
    for (class, want_mean) in [(1u8, 2_500.0), (2, 10_000.0), (3, 2_500.0)] {
        let env: Box<dyn Fn(usize) -> f64> = if class == 1 { Box::new(crest(4)) } else { Box::new(|_| 1.0) };
        let o = run(Detector::Mean, class, 10_000.0, env);
        assert!(near(o.mean_mw, want_mean), "class {class}: {o:?}");
    }
}

#[test]
fn am_carrier_and_pep_t_a3_32() {
    // unmodulated full-scale carrier, and 100 % sine modulation (envelope A(1 + sin), peak at full scale)
    let o = run(Detector::PepEnv, 3, L, |_| 1.0);
    assert!(near(o.carrier_mw, AM_CARRIER_MW), "{o:?}");
    let sine = |k: usize| {
        let a = 0.5 * (1.0 + (k as f64 * 2.0 * std::f64::consts::PI * 1000.0 / 192_000.0).sin());
        a * a
    };
    let o = run(Detector::PepEnv, 3, L, sine);
    assert!(near(o.carrier_mw, AM_CARRIER_MW), "the modulated carrier at 25 W, not below: {o:?}");
    assert!(o.pep_mw <= L * 1.02, "{o:?}");
}

#[test]
fn pep_detector_without_envelope_holds_am_to_a_mean_of_25_w_t_a3_33() {
    let o = run(Detector::Pep, 3, L, |_| 1.0);
    assert!(near(o.mean_mw, AM_CARRIER_MW), "{o:?}");
    let o = run(Detector::Pep, 2, L, |_| 1.0);
    assert!(near(o.mean_mw, L), "CW constant envelope to 100 W: {o:?}");
}

#[test]
fn the_window_slides_and_clear_lifts_reduce() {
    let mut pa = Pa::default();
    fill(&mut pa, |_| 1.0);
    assert!(pa.evaluate(99_999, L, 2, None));
    assert!(pa.observe(300_000).mean_mw == 0.0, "outside the 100 ms window nothing is left");
    pa.clear();
    assert_eq!(pa.reduce, 1.0);
}

#[test]
fn a_cap_holds_the_pep_to_it_a3_4a() {
    let mut pa = Pa::default();
    pa.detector = Detector::PepEnv;
    fill(&mut pa, |_| 1.0);
    pa.evaluate(99_999, L, 2, Some(g7250_refmodel::pa::P_SWR_MW));
    let o = pa.observe(99_999);
    assert!(near(o.pep_mw, g7250_refmodel::pa::P_SWR_MW) && o.cap_mw == g7250_refmodel::pa::P_SWR_MW, "{o:?}");
}
