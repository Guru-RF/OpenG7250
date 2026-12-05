// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Host tests for the radio-target M3 tests (analysis/m3-evidence.md section 3; PLAN 23): the
//! parts of each that the key path decides and that need no radio. A child of keypath.rs's
//! `mod tests`, so it uses its helpers (`path`, `atu_path`, `with_limits`, `drive`, `Rf`, ...);
//! kept in its own file so that the key path's own tests and these do not collide.

use super::*;

/// The unkey reason and limit id of `TX_STATE` ([23:16], [31:24]).
fn reason(k: &KeyPath) -> (u32, u32) {
    (k.tx_state() >> 16 & 0xFF, k.tx_state() >> 24)
}

#[test]
fn cw_break_in_with_gaps_inside_the_hang_delay_is_one_transmission_capped_by_the_maximum_tx_time_t_a3_34() {
    // T-A3-34 (B10.5b, Table A3-2): CW break-in with element gaps shorter than the hang delay for
    // 5 min is one transmission; the maximum TX time unkeys it (reason 4, LIMIT_TX_TIME) and the
    // arm stays.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    let mut unkeyed_at = None;
    for t in 0..301_000u64 {
        if t % 10 == 0 {
            k.on_high_priority(cwx(t % 150 < 20, false), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        if rf.log.contains(&"unkey") {
            unkeyed_at = Some(t);
            break;
        }
    }
    let at = unkeyed_at.expect("the maximum TX time unkeys");
    assert!((300_000..=300_002).contains(&at), "at {at} ms");
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "one transmission until then");
    assert_eq!(reason(&k), (UnkeyReason::Limit as u32, LIMIT_TX_TIME_ID as u32));
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "the arm stays");
}

#[test]
fn cw_gaps_longer_than_the_hang_delay_end_each_transmission_so_the_tx_time_restarts_t_a3_34() {
    // The second half of T-A3-34: a dot every 400 ms with a hang delay of 200 ms ends each
    // transmission (reason 1), so 10 minutes never reach the 5 min maximum.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    for t in 0..600_000u64 {
        if t % 10 == 0 {
            k.on_high_priority(cwx(t % 400 < 20, false), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        assert_ne!(reason(&k).0, UnkeyReason::Limit as u32, "never the TX time, at {t} ms");
    }
    let keys = rf.log.iter().filter(|e| **e == "key").count();
    assert_eq!(keys, 1500, "a transmission per dot");
}

/// Keyed by CWX with break-in and the given hang delay, one dot sent; returns at a time inside the
/// hang delay after the dot (no element on).
fn in_a_cw_gap(hang: u16) -> (TxCore, KeyPath, Rf, u64) {
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, hang));
    drive(&mut k, &mut tx, &mut rf, 0, 150, |t| cwx(t < 20, false));
    assert_eq!(k.keyed(), Some(Source::Cwx), "in the hang delay");
    assert!(k.cw.idle(), "no element on");
    (tx, k, rf, 150)
}

#[test]
fn events_in_a_cw_gap_atu_tune_is_keyed_mode_class_and_pa_enable_unkey_with_their_reasons_t_a3_48_49_55() {
    // T-A3-48, -49, -55 (A3.9b item 1, A3.9c, B10.10, A3.4d): in a gap between CW elements the
    // radio is keyed (the hang delay), so ATU_TUNE is KEYED and the transmission goes on; a mode
    // class change unkeys with reason 10; PA enable cleared unkeys with reason 7; the arm stays.
    let (mut tx, mut k, mut rf, t) = in_a_cw_gap(500);
    assert_eq!(k.atu_tune(1, t, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
    assert_eq!(k.keyed(), Some(Source::Cwx), "still keyed");
    assert_eq!(k.atu_tune_in_force(), 0, "no tune");

    let (mut tx, mut k, mut rf, _) = in_a_cw_gap(500);
    assert!(k.mode_class_changed(&mut tx, &mut rf));
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::ModeClass as u32));
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);

    let (mut tx, mut k, mut rf, t) = in_a_cw_gap(500);
    assert!(k.pa_enable(false, &mut tx, &mut rf));
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::PaDisabled as u32));
    // While PA enable is clear a press keys nothing (B10.10); set again, a new press keys.
    k.on_high_priority(cwx(true, false), t + 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "PA disabled: no key");
    k.on_high_priority(cwx(false, false), t + 20, &mut tx, &ctx(), &mut rf);
    k.pa_enable(true, &mut tx, &mut rf);
    k.on_high_priority(cwx(true, false), t + 30, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx), "a new press keys");
}

#[test]
fn a_duc0_change_out_of_every_tx_range_in_a_cw_gap_unkeys_with_limit_tx_freq_and_keeps_the_arm_t_a3_49() {
    // A3.9, Table A3-2 (TX frequency): DUC0 outside every TX range while keyed (the hang delay
    // included) unkeys with reason 4 and limit id 1; the arm stays.
    let (mut tx, mut k, mut rf, t) = in_a_cw_gap(500);
    let r = Requests { duc0: Some(word(21_500_000)), ..cwx(false, false) };
    k.on_high_priority(r, t, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
    assert_eq!(reason(&k), (UnkeyReason::Limit as u32, LIMIT_TX_FREQ_ID as u32));
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);
}

#[test]
fn a_ddc0_only_change_in_a_cw_gap_keeps_the_hang_delay_t_a3_55() {
    // T-A3-55 (A3.4d): a High Priority packet in a gap that changes only the receive frequency
    // (bytes 9-12) is no RF-path change of the key path: the transmission goes on.
    // Keyed by CWX on 14.1 MHz, every packet carrying DUC0 as a host sends it.
    let tx_word = word(14_100_000);
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 500));
    drive(&mut k, &mut tx, &mut rf, 0, 150, |t| Requests { duc0: Some(tx_word), ..cwx(t < 20, false) });
    assert_eq!(k.keyed(), Some(Source::Cwx));
    let t = 150;
    let mut p = std::vec![0u8; 1444];
    p[5] = 0x01; // CWX selected, paddles released
    p[9..13].copy_from_slice(&word(7_100_000).to_be_bytes());
    p[329..333].copy_from_slice(&tx_word.to_be_bytes());
    let before = Requests::parse(&p);
    p[9..13].copy_from_slice(&word(7_150_000).to_be_bytes());
    assert_eq!(Requests::parse(&p), before, "DDC0 is not a key-path input");
    k.on_high_priority(Requests::parse(&p), t, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx));
}

#[test]
fn atu_tune_while_keyed_by_ptt_or_cwx_is_keyed_and_starts_no_cycle_t_a3_17() {
    // T-A3-17 (A3.9b item 1): ATU_TUNE = 1 while the owner is keyed is KEYED; the transmission
    // goes on and no tune starts, also not after the release.
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.atu_tune(1, 5, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
    assert_eq!(k.keyed(), Some(Source::Ptt));
    k.on_high_priority(ptt(false), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0), "nothing left to start");
    assert_ne!(k.atu_state(&tx), ATU_TUNING as u32);
    assert_eq!(rf.log, ["key", "unkey"]);
}

#[test]
fn a_drop_event_in_the_hang_delay_ends_it_at_once_with_reason_5_t_a3_46() {
    // T-A3-46 (A3.2, A3.4d): a drop event during the hang delay unkeys in that call; TX_STATE
    // shows reason 5 (arm dropped); nothing keys again.
    let (mut tx, mut k, mut rf, t) = in_a_cw_gap(200);
    assert!(tx.drop(crate::tx::DropReason::HostDisarm, &mut rf));
    k.arm_dropped();
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::ArmDropped as u32));
    drive(&mut k, &mut tx, &mut rf, t, t + 300, |_| cwx(true, false));
    assert_eq!(k.keyed(), None, "disarmed: the paddle keys nothing");
}

#[test]
fn a_pa_temperature_above_t4_is_a_fault_that_drops_the_arm_with_reason_6_and_tx_state_reason_5_t_a3_31() {
    // T-A3-31 (Table A3-2 PA temperature, A3.5): above T4 while keyed the limits ask for the
    // fault PA_OVERTEMP; the board enters it in its latch and drops the arm with FAULT (6); the
    // key path reports the unkey as reason 5, never as a limit unkey (4).
    let temp = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 20_000 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { pa_temp: Some(temp), ..Default::default() });
    k.on_sample(Sample { now_ms: 0, pa_temp_mc: Some(25_000), ..Default::default() }, false, &mut tx, &mut rf);
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    let r = k.on_sample(Sample { now_ms: 20, pa_temp_mc: Some(95_000), ..Default::default() }, false, &mut tx, &mut rf);
    assert_eq!(r.fault, Some(crate::fault::code::PA_OVERTEMP));
    // As the board does with it (fault.rs raise, p2.rs sync_faults).
    let mut latch = crate::fault::Faults::new();
    latch.raise_at(crate::fault::code::PA_OVERTEMP, 20);
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    k.arm_dropped();
    assert_eq!((tx.arm_state_reg() >> 16) & 0xFF, crate::tx::DropReason::Fault as u32);
    assert_eq!((latch.first_code(), latch.class()), (crate::fault::code::PA_OVERTEMP as u32, 1));
    assert_eq!(k.keyed(), None);
    assert_ne!(reason(&k).0, UnkeyReason::Limit as u32, "not a limit unkey");
}

#[test]
fn rf_decaying_within_t_blank_after_an_unkey_between_samples_is_no_fault_and_after_it_is_t_a3_22() {
    // T-A3-22 (A3.9a item 6; P-SEN-3): decaying RF within t_blank after a normal unkey gives no
    // RF_NOT_KEYED; RF above the threshold after t_blank while not keyed does. The unkey falls
    // between two reads (read period 10 ms): t_blank counts from the unkey itself, not from the
    // last read while keyed (PLAN 23 G4).
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
    let sample = |t: u64, mw: u32| Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() };
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    for t in (0..=100).step_by(10) {
        assert_eq!(k.on_sample(sample(t, 5_000), false, &mut tx, &mut rf).fault, None, "keyed, {t} ms");
    }
    // Released at 109, 9 ms after the last read while keyed.
    k.on_high_priority(ptt(false), 109, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
    for t in [110, 119, 128] {
        assert_eq!(k.on_sample(sample(t, 5_000), false, &mut tx, &mut rf).fault, None, "decaying, {} ms after the unkey", t - 109);
    }
    assert_eq!(k.on_sample(sample(129, 101), false, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "t_blank over");
}

#[test]
fn the_blanking_after_a_cw_element_counts_from_the_element_end_not_from_the_unkey_after_the_hang_delay() {
    // A3.9a item 6: t_blank after each element; in the hang delay no RF is commanded, so the
    // unkey at its end does not start another t_blank.
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    let mut t = 0;
    k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
    while !(k.cw.idle() && k.cw.last_end().is_some()) {
        t += 1;
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    let end = k.cw.last_end().unwrap();
    // Run through the hang delay to the unkey.
    for u in t + 1..end + 201 {
        k.tick(u, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!(k.keyed(), None, "unkeyed at the hang delay's end");
    let s = Sample { now_ms: end + 205, fwd_mw: Some(101), ..Default::default() };
    assert_eq!(k.on_sample(s, false, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "t_blank ran from the element end");
}

