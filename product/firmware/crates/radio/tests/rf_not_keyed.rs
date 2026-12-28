// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! "RF while not keyed" end to end, unkeyed, as the board runs it (A3.9a item 6; Table A3-2;
//! P-SEN-1, P-SEN-3; 0090; T-A3-22, its unkeyed part; PLAN 34): a stored set with P-SEN-1 and
//! P-SEN-3 gives the row (`calset::rf_not_keyed_of_set`), a raw ADC1 reading becomes a sample
//! through the set's laws (`telemetry::limits_input`), and the key path judges it
//! (`KeyPath::on_sample`). Forward power above the threshold while not keyed is the fault
//! `RF_NOT_KEYED`, class 2, and the next arm is refused with `IN_FAULT`.
//!
//! This is the one Table A3-2 row live on today's image (it needs no board value), so the
//! emulator can judge it with a simulated set.

use g7250_radio::calset;
use g7250_radio::telemetry::{self, Raw};
use g7250_safety::fault::{code, Faults};
use g7250_safety::keypath::{KeyPath, Keyer};
use g7250_safety::keypath::Requests;
use g7250_safety::tx::{self, ArmContext, ArmOutcome, ArmReject, KeyContext, KeyPermit, Refusal, RfActuator, TxCore, MEASURED};

struct Rf;
impl RfActuator for Rf {
    fn unkey(&mut self) {}
}
impl Keyer for Rf {
    fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
        false
    }
    fn cw_element(&mut self, _on: bool) {}
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        None
    }
}

/// A `SET_CALIBRATION` payload with the given entries (A1.12; Table M-1).
fn set(entries: &[(&str, std::vec::Vec<u8>)]) -> std::vec::Vec<u8> {
    let mut s = std::vec![0, 0, 0, 1, 3, b'l', b'a', b'b'];
    for (id, v) in entries {
        s.push(id.len() as u8);
        s.extend_from_slice(id.as_bytes());
        s.extend_from_slice(&(v.len() as u16).to_be_bytes());
        s.extend_from_slice(v);
    }
    s
}

/// A valid P-SEN-1 (Table P-1's encoding; one constant set, as tests/mgmt.rs uses).
fn p_sen_1() -> std::vec::Vec<u8> {
    let mut v = std::vec![0u8, 1, 0b1011];
    v.extend_from_slice(&4095u16.to_be_bytes());
    v.extend_from_slice(&20_000_000u32.to_be_bytes());
    v.push(1);
    for c in [10_000_000u32, 1_000_000, 10_000_000, 1_000_000, 0, 0] {
        v.extend_from_slice(&c.to_be_bytes());
    }
    v
}

const THRESHOLD_MW: u32 = 100;

/// P-SEN-3: threshold 100 mW, t_blank 10 ms, shortest CW gap 10 ms.
fn p_sen_3() -> std::vec::Vec<u8> {
    [THRESHOLD_MW.to_be_bytes(), 10_000u32.to_be_bytes(), 10_000u32.to_be_bytes()].concat()
}

/// The forward word whose power through the set's law is the lowest one above `mw`, and the
/// highest one at or below it.
fn words_around(p: &calset::PSen1, mw: u32) -> (u16, u16) {
    let power = |w: u16| telemetry::limits_input(Some(&Raw { fwd: w, ..Default::default() }), Some(p), None, None, 0).0.fwd_mw;
    let above = (0..=4095u16).find(|w| power(*w).is_some_and(|f| f > mw)).expect("a word above the threshold");
    let at_or_below = (0..=4095u16).rev().find(|w| power(*w).is_some_and(|f| f <= mw)).expect("a word at or below it");
    (at_or_below, above)
}

#[test]
fn forward_power_above_p_sen_3_while_not_keyed_is_rf_not_keyed_class_2_and_the_next_arm_is_in_fault_t_a3_22() {
    let stored = set(&[("P-SEN-1", p_sen_1()), ("P-SEN-3", p_sen_3())]);
    let p1 = calset::p_sen_1_of_set(&stored).expect("a valid P-SEN-1");
    let row = calset::rf_not_keyed_of_set(&stored).expect("the row of the set");
    assert_eq!(row.threshold_mw, THRESHOLD_MW);
    let (quiet, loud) = words_around(&p1, THRESHOLD_MW);

    let mut key = KeyPath::new();
    key.limits.set_rf_not_keyed(Some(row));
    let mut tx = TxCore::new(1, &MEASURED);
    let mut rf = Rf;
    let step = |key: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, w: u16, t: u64| {
        let (s, _) = telemetry::limits_input(Some(&Raw { fwd: w, ..Default::default() }), Some(&p1), None, key.tx_band(), t);
        key.on_sample(s, false, tx, rf).fault
    };
    // Not keyed, at or below the threshold: nothing, for a second of reads.
    for t in (0..1000).step_by(10) {
        assert_eq!(step(&mut key, &mut tx, &mut rf, quiet, t), None, "at {t} ms");
    }
    // Above it: RF_NOT_KEYED.
    assert_eq!(step(&mut key, &mut tx, &mut rf, loud, 1000), Some(code::RF_NOT_KEYED));
    // The board enters it in its latch (crate::fault::raise): class 2, until reset (A3.5).
    let mut faults = Faults::new();
    faults.raise(code::RF_NOT_KEYED);
    assert_eq!((faults.safety_state(), faults.class()), (1, 2));
    // The next arm: IN_FAULT, before NOT_CALIBRATED (B10.2 item 3, the order of the checks).
    let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, in_fault: faults.active(), ..Default::default() };
    let v = tx.token() ^ tx::ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::InFault)));
}

#[test]
fn without_p_sen_1_or_p_sen_3_in_the_set_the_row_is_not_live() {
    // Table P-1: the check runs with the forward-power sensor once P-SEN-1 is set, at the
    // threshold of P-SEN-3. Either missing: no row, so no reading can raise the fault.
    assert!(calset::rf_not_keyed_of_set(&set(&[("P-SEN-1", p_sen_1())])).is_none(), "no P-SEN-3");
    assert!(calset::rf_not_keyed_of_set(&set(&[("P-SEN-3", p_sen_3())])).is_none(), "no P-SEN-1");
    assert!(calset::rf_not_keyed_of_set(&[]).is_none(), "no set");
    // And without P-SEN-1 no reading has a forward power at all.
    let (s, regs) = telemetry::limits_input(Some(&Raw { fwd: 4095, ..Default::default() }), None, None, None, 0);
    assert_eq!((s.fwd_mw, regs.sensor_valid & 0b11), (None, 0));
    let mut key = KeyPath::new();
    let mut tx = TxCore::new(1, &MEASURED);
    assert_eq!(key.on_sample(s, false, &mut tx, &mut Rf).fault, None);
}

/// A calibrated, armed TX core, as a calibrated radio has it (every measured value held).
fn armed_core() -> TxCore {
    let m = tx::Measured {
        bias_words: Some([0, 0, 0]),
        drive_map: Some(()),
        power_detector: Some(()),
        swr_limits: Some(()),
        temperature: Some(()),
        supply: Some(()),
        rf_off: Some(()),
        tr_timing: Some(()),
        underrun_ms: Some(50),
        reset_ram_kept: Some(()),
        atu: None,
    };
    let mut c = TxCore::new(1, &m);
    let v = c.token() ^ tx::ARM_MAGIC;
    let arm = ArmContext { run: true, level1_active: true, watchdog_ok: true, mode_class_declared: true, ..Default::default() };
    assert_eq!(c.write_tx_arm(v, &arm, &mut Rf), ArmOutcome::Armed);
    c
}

/// A board that keys when asked.
struct Keys;
impl RfActuator for Keys {
    fn unkey(&mut self) {}
}
impl Keyer for Keys {
    fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
        true
    }
    fn cw_element(&mut self, _on: bool) {}
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        None
    }
}

/// What the host sends in the gap after the element.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gap {
    /// Zero samples (I = Q = 0).
    Zeros,
    /// Nothing: the FIFO runs empty, the DUC gets zeros (an underflow shorter than the underrun
    /// time).
    Underflow,
    /// Non-zero noise samples.
    Noise,
}

/// T-A3-57's run, as the board does it (p2.rs): PTT keyed with DUC I&Q, a 60 ms element of
/// non-zero samples from 0, then the gap; the DUC takes its samples every ms; every 10 ms a read
/// of `fwd(t)` mW through the key path, with iq_silent and the last non-zero time from the FIFO.
/// Returns the time of the RF_NOT_KEYED fault, if any, and the last non-zero sample's time.
fn run(gap: Gap, gap_ms: u64, fwd: impl Fn(u64) -> u32) -> (Option<u64>, Option<u64>) {
    use g7250_radio::duc_fifo::{DucFifo, PACKET_LEN, PACKET_SAMPLES};
    let row = g7250_safety::limits::RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let mut key = KeyPath::new();
    key.set_closed_bands(0);
    key.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
    let mut tx = armed_core();
    let mut rf = Keys;
    key.pa_enable(true, &mut tx, &mut rf);
    key.limits.set_rf_not_keyed(Some(row));
    let ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
    let mut fifo: DucFifo<20> = DucFifo::new();
    let packet = |fill: u8| {
        let mut p = std::vec![fill; PACKET_LEN];
        p[..4].copy_from_slice(&[0; 4]);
        p
    };
    key.on_high_priority(Requests { ptt: true, ..Default::default() }, 0, &mut tx, &ctx, &mut rf);
    assert_eq!(key.keyed(), Some(g7250_safety::tx::Source::Ptt));
    fifo.key(0, true, 0);
    let mut fault = None;
    for t in 0..60 + gap_ms {
        // Keep about two packets ahead of the DUC.
        let fill = if t < 60 { Some(0x11) } else { match gap { Gap::Zeros => Some(0), Gap::Noise => Some(0x01), Gap::Underflow => None } };
        while let Some(f) = fill {
            if fifo.len_samples() >= 2 * PACKET_SAMPLES || !fifo.push(&packet(f), t) {
                break;
            }
        }
        fifo.consume(t);
        // Reads from 10 ms, once the element's first samples are in the DUC.
        if t % 10 == 0 && t > 0 && fault.is_none() {
            let silent = fifo.silent_since(t.saturating_sub(1));
            if let (true, Some(nz)) = (silent, fifo.last_nonzero_ms()) {
                key.iq_rf_ended(nz);
            }
            let s = g7250_safety::limits::Sample { now_ms: t, fwd_mw: Some(fwd(t)), ..Default::default() };
            if key.on_sample(s, silent, &mut tx, &mut rf).fault == Some(g7250_safety::fault::code::RF_NOT_KEYED) {
                fault = Some(t);
            }
        }
    }
    assert_eq!(key.keyed(), Some(g7250_safety::tx::Source::Ptt), "PTT stays set");
    (fault, fifo.last_nonzero_ms())
}

#[test]
fn rf_in_a_gap_of_zero_iq_samples_is_rf_not_keyed_within_t_blank_plus_10_ms_while_ptt_stays_set_t_a3_57() {
    // T-A3-57 (Table A3-2, A3.9a item 6; 0022 §88 item 1): CW as DUC I&Q with PTT, zero samples
    // in a 300 ms gap, t_blank 20 ms. RF injected in the gap is detected no later than t_blank +
    // 10 ms after the last non-zero sample; decaying RF within t_blank gives no fault; the same
    // with the zeros of an underflow; with noise in the gap the check does not run there.
    for gap in [Gap::Zeros, Gap::Underflow] {
        // Decaying RF: 5 W up to the read at 80 ms, 19 ms after the element's last non-zero sample
        // (61 ms), then nothing. t_blank counts from that sample, not from the read at 60 ms with
        // I&Q, after which 80 ms would be outside t_blank (PLAN 23, the I&Q side of G4).
        let (fault, nz) = run(gap, 300, |t| if t <= 80 { 5_000 } else { 0 });
        assert_eq!(nz, Some(61), "{gap:?}: the element's last non-zero sample");
        assert_eq!(fault, None, "{gap:?}: decaying RF within t_blank is no fault");
        // RF above the threshold throughout: the fault no later than t_blank + 10 ms after the
        // last non-zero sample.
        let (fault, nz) = run(gap, 300, |_| 101);
        let (f, nz) = (fault.expect("detected"), nz.expect("a non-zero sample"));
        assert!(f >= nz + 20, "{gap:?}: not inside t_blank ({f} ms, last non-zero {nz} ms)");
        assert!(f <= nz + 20 + 10, "{gap:?}: by t_blank + 10 ms ({f} ms, last non-zero {nz} ms)");
    }
    // Noise in the gap: RF is commanded there, so the check does not run (known limit).
    let (fault, _) = run(Gap::Noise, 300, |_| 101);
    assert_eq!(fault, None, "noise: no check");
}

