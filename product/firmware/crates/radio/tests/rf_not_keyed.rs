// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
use g7250_safety::tx::{self, ArmContext, ArmOutcome, ArmReject, KeyPermit, Refusal, RfActuator, TxCore, MEASURED};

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
    let power = |w: u16| telemetry::limits_input(Some(&Raw { fwd: w, ..Default::default() }), Some(p), None, 0).0.fwd_mw;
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
        let (s, _) = telemetry::limits_input(Some(&Raw { fwd: w, ..Default::default() }), Some(&p1), key.tx_band(), t);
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
    let (s, regs) = telemetry::limits_input(Some(&Raw { fwd: 4095, ..Default::default() }), None, None, 0);
    assert_eq!((s.fwd_mw, regs.sensor_valid & 0b11), (None, 0));
    let mut key = KeyPath::new();
    let mut tx = TxCore::new(1, &MEASURED);
    assert_eq!(key.on_sample(s, false, &mut tx, &mut Rf).fault, None);
}
