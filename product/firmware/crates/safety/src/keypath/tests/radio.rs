// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
    // Keyed by CWX (break-in): the same.
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx));
    assert_eq!(k.atu_tune(1, 5, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
    assert_eq!(k.keyed(), Some(Source::Cwx), "the CW transmission goes on");
    assert_eq!(k.atu_tune_in_force(), 0, "no cycle");
    assert_ne!(k.atu_state(&tx), ATU_TUNING as u32);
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
fn a_drive_write_failing_at_the_key_gives_unkey_reason_5_at_the_fault_entry_s_drop_t_a3_79() {
    // T-A3-79's run "at the key" (A3.5): the board's key sequence fails at its RF step (the drive
    // write), so the key under way is given up with PTT still held; the board raised
    // INTERNAL_ERROR, and at the next pass's start the fault entry drops the arm (6 FAULT). That
    // drop reports the key's end with unkey reason 5, as for a transmission it ends.
    let (mut tx, mut k, mut rf) = path();
    rf.pending = 1;
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "the key sequence runs over passes");
    // The next pass: the board's run fails (the drive write); the key is given up.
    rf.drop_run = true;
    k.tick(11, 500, 300_000, &mut tx, &mut rf);
    k.poll_relays(11, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_none() && !k.keyed_or_keying(), "given up");
    assert_ne!(reason(&k).0, UnkeyReason::ArmDropped as u32, "not yet: the fault acts at the next pass");
    // The next pass's start: sync_faults drops the arm with 6, and the key path reports 5.
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    assert!(k.arm_dropped(), "TX_STATE changed: pushed");
    assert_eq!(reason(&k).0, UnkeyReason::ArmDropped as u32, "unkey reason 5 at the key too");
    assert_eq!((tx.arm_state_reg() >> 16) & 0xFF, crate::tx::DropReason::Fault as u32, "drop reason 6");
}

#[test]
fn a_key_given_up_by_its_release_or_a_pass_before_gets_no_unkey_reason_5_from_a_later_drop_t_a3_79() {
    // The mark is for a key that failed with its request held, and lives to the board's next
    // fault check (faults_synced): a released PTT's given-up key, or a failed key whose fault
    // check passed with no drop, reports nothing from a later drop.
    let (mut tx, mut k, mut rf) = path();
    rf.pending = 1;
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(ptt(false), 11, &mut tx, &ctx(), &mut rf);
    k.tick(11, 500, 300_000, &mut tx, &mut rf);
    k.poll_relays(11, &mut tx, &ctx(), &mut rf);
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    assert!(!k.arm_dropped(), "released: nothing to report");
    assert_ne!(reason(&k).0, UnkeyReason::ArmDropped as u32);
    // A failed key, but the drop only after the next tick.
    let (mut tx, mut k, mut rf) = path();
    rf.pending = 1;
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    rf.drop_run = true;
    k.tick(11, 500, 300_000, &mut tx, &mut rf);
    k.poll_relays(11, &mut tx, &ctx(), &mut rf);
    k.tick(12, 500, 300_000, &mut tx, &mut rf);
    k.faults_synced();
    k.tick(13, 500, 300_000, &mut tx, &mut rf);
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    assert!(!k.arm_dropped(), "the mark lives to the next fault check");
}

#[test]
fn a_failed_key_s_mark_outlives_the_ticks_before_the_fault_check_t_a3_79_660a2a4e() {
    // emu's T-A3-79 at-key run on 660a2a4e: the drive write failed at the key's RF step and the
    // fault entry dropped the arm (6), but no TX_STATE push came: the safety tick runs from any
    // check once due, and a tick before the next pass's fault check cleared the mark. Ticks no
    // longer clear it; the fault check's drop reports unkey reason 5.
    let (mut tx, mut k, mut rf) = path();
    rf.pending = 1;
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    rf.drop_run = true;
    k.tick(11, 500, 300_000, &mut tx, &mut rf);
    k.poll_relays(11, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_none() && !k.keyed_or_keying(), "given up");
    for t in [13, 15, 17] {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    assert!(k.arm_dropped(), "TX_STATE changed: pushed");
    assert_eq!(reason(&k).0, UnkeyReason::ArmDropped as u32, "unkey reason 5 at the key");
    k.faults_synced();
}

#[test]
fn a_failed_drive_write_s_internal_error_unkeys_with_reason_5_and_drops_the_arm_with_6_at_the_next_pass_t_a3_79_k4() {
    // T-A3-79 (spec 5fdd109; fw-m2's K4): the board raises INTERNAL_ERROR (code 19, class 2) for
    // a drive write that fails while keyed; the fault acts at the next pass, when sync_faults
    // drops the arm with reason 6 FAULT and the key path unkeys with reason 5 (ArmDropped). Until
    // then the key path is still keyed. As the board does it (fault.rs raise_internal, p2.rs
    // sync_faults).
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    let mut latch = crate::fault::Faults::new();
    assert!(latch.raise_at(crate::fault::code::INTERNAL_ERROR, 11));
    assert_eq!(k.keyed(), Some(Source::Ptt), "the raise alone acts on nothing: the next pass does");
    // The next pass: the fault entry.
    assert!(latch.active());
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    k.arm_dropped();
    assert_eq!((tx.arm_state_reg() >> 16) & 0xFF, crate::tx::DropReason::Fault as u32, "drop reason 6");
    assert_eq!(crate::tx::DropReason::Fault as u32, 6);
    assert_eq!(k.keyed(), None);
    assert_eq!(reason(&k).0, UnkeyReason::ArmDropped as u32, "unkey reason 5");
    assert_eq!(UnkeyReason::ArmDropped as u32, 5);
    assert_eq!((latch.first_code(), latch.class()), (crate::fault::code::INTERNAL_ERROR as u32, 2));
    // No re-key: the arm is gone, and a PTT now keys nothing.
    k.on_high_priority(ptt(false), 20, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(ptt(true), 30, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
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
fn a_ptt_key_with_no_non_zero_sample_yet_blanks_t_blank_from_the_key_a3_9a_item_6() {
    // A3.9a item 6: with DUC I&Q, RF is commanded from the PTT key up to the last non-zero
    // sample; with none fed yet the check runs from t_blank after the key. A reading at the key,
    // the I&Q still silent, is no fault (emu, T-A3-73 on 1aa884f7: fault 10 50 µs after the key);
    // still silent t_blank after the key, it is.
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
    let sample = |t: u64| Sample { now_ms: t, fwd_mw: Some(50_000), ..Default::default() };
    k.on_high_priority(ptt(true), 1_000, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_some());
    for t in [1_000, 1_001, 1_019] {
        assert_eq!(k.on_sample(sample(t), true, &mut tx, &mut rf).fault, None, "silent, {} ms after the key", t - 1_000);
    }
    assert_eq!(k.on_sample(sample(1_020), true, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "t_blank after the key");
}

#[test]
fn a_ptt_key_the_cw_keyer_feeds_gets_no_blanking_from_the_key_a3_9a_item_6() {
    // A3.9a item 6: the blanking from a PTT key is for PTT fed by the host's I&Q only. With CW
    // selected and break-in clear the keyer feeds the PTT transmission (keyer_feeds; CWX itself
    // is keyer-fed too): RF is commanded by the elements, t_blank runs from each element's end,
    // and before the first element no RF is commanded and none has ended, so the check runs from
    // the key (fw-m2's T1 on 4339a582: `&& !self.keyer_feeds()` dropped passed every test,
    // because keyer_feeds read cwx_ready before the key set it, so a keyer-fed PTT was blanked
    // too; try_key now sets it first).
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
    k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
    k.on_high_priority(ptt(true), 1_000, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert!(k.keyer_feeds(), "the keyer feeds this PTT transmission");
    let s = Sample { now_ms: 1_001, fwd_mw: Some(50_000), ..Default::default() };
    // The I&Q flag does not matter here: the keyer's elements decide.
    assert_eq!(k.on_sample(s, true, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "no element yet: the check runs from the key");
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

#[test]
fn every_drop_event_while_keyed_is_tx_state_reason_5_in_the_key_path_t_a3_01() {
    // T-A3-01, the key path's part: whatever the drop event, an unkey by it is TX_STATE reason 5
    // (arm dropped), never another, and the PTT held keys nothing after it.
    use crate::tx::DropReason::*;
    for r in [HostDisarm, RunCleared, Watchdog, Takeover, Reset, Fault, LinkDown, SessionChanged, LevelChange, Maintenance, Rediscovery] {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert!(tx.drop(r, &mut rf));
        k.arm_dropped();
        assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::ArmDropped as u32), "{r:?}");
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "{r:?}: disarmed");
    }
}

#[test]
fn the_swr_cap_holds_through_cw_gaps_of_one_transmission_and_lifts_for_the_next_t_a3_11() {
    // T-A3-11 (Table A3-2 SWR, A3.4d): SWR above S1 caps forward power at P_swr to the end of the
    // transmission; a CW gap inside the hang delay is the same transmission, so the cap stays;
    // the next transmission starts uncapped.
    let swr = SwrLimits { s1_x1000: 2_000, s2_x1000: 3_000, p_min_mw: 1_000, p_swr_mw: 20_000 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    let s = |t: u64, f: u32, r: u32| Sample { now_ms: t, fwd_mw: Some(f), rev_mw: Some(r), ..Default::default() };
    k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(cwx(false, false), 10, &mut tx, &ctx(), &mut rf);
    // In the element: SWR 2.5 (50 W forward, 9 W reflected).
    let r = k.on_sample(s(20, 50_000, 9_000), false, &mut tx, &mut rf);
    assert_eq!(r.cap_mw, Some(20_000), "capped at P_swr");
    assert_ne!(k.tx_state() & 0b100, 0, "REDUCE shown");
    // In the gap (element over, hang delay running): still capped.
    for t in 21..120 {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!(k.keyed(), Some(Source::Cwx));
    let r = k.on_sample(s(120, 0, 0), false, &mut tx, &mut rf);
    assert_eq!(r.cap_mw, Some(20_000), "the gap keeps the cap");
    // Run out the hang delay: unkeyed (reason 1); the next transmission starts uncapped.
    for t in 121..600 {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::Released as u32));
    k.on_high_priority(cwx(true, false), 600, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(cwx(false, false), 610, &mut tx, &ctx(), &mut rf);
    let r = k.on_sample(s(620, 50_000, 0), false, &mut tx, &mut rf);
    assert_eq!(r.cap_mw, None, "a new transmission, SWR 1: no cap");
}

#[test]
fn the_tune_carrier_stays_at_a_session_limit_below_the_tune_power_set_before_rf_t_a3_37() {
    // T-A3-37 (A3.4 rule 5, A3.9b item 3): with a session power limit below the ATU profile's tune
    // power, the tune carrier stays at the limit, set at the key (before RF); with no stricter
    // limit it is at the profile's tune power.
    use crate::drive::{drive_cap, DriveMap};
    use crate::limits::ModeClass;
    let m = DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
    for (limit_mw, want) in [(5_000u32, drive_cap(Some(&m), 5_000, ModeClass::CwFm)), (100_000, 255)] {
        let (mut tx, mut k, mut rf) = atu_path();
        k.drive_map = Some(m);
        k.tune_drive = 255; // the profile's tune power: full drive
        let c = KeyContext { limit_mw, class: None, ..ctx() };
        k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..Default::default() }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.drive_in_force(), 0, "unkeyed: no drive");
        assert_eq!(k.atu_tune(1, 10, &mut tx, &c, &mut rf), Ok(AtuWrite::Started));
        let d = k.drive_in_force();
        assert_eq!(d, want, "L {limit_mw} mW");
        assert!(m.power_mw(d) <= limit_mw, "the carrier at or below L: {} mW", m.power_mw(d));
        assert_eq!(rf.log.first(), Some(&"key"), "the cap is set in the key, before RF");
    }
}

#[test]
fn the_forward_power_supply_and_current_rows_unkey_through_the_key_path_with_their_ids_and_keep_the_arm_t_a3_02() {
    // T-A3-02 (Table A3-2), the rows the key path acts on that need no relay: forward power still
    // over L 200 ms after REDUCE unkeys (reason 4, id 4); the supply below its UNKEY value unkeys
    // (id 5) with an inhibit that refuses the next key; the current above its maximum unkeys
    // (id 6). Each keeps the arm.
    use crate::limits::{id, Detector, FwdLimits, FwdWindow, ModeClass, SupplyLimits};
    let keyed = |th: Thresholds| {
        let (mut tx, mut k, mut rf) = with_limits(th);
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        (tx, k, rf)
    };
    // Forward power, PEP detector, L 100 W: over L from 10 ms.
    let fwd = FwdLimits { detector: Detector::Pep, p_ssb_mean_mw: 25_000, pep_margin_permille: 0 };
    let (mut tx, mut k, mut rf) = keyed(Thresholds { fwd: Some(fwd), ..Thresholds::PENDING });
    let over = |t: u64| Sample { now_ms: t, fwd_window: Some(FwdWindow { mean_mw: 40_000, pep_mw: Some(100_001), ..Default::default() }), fwd_limit_mw: 100_000, class: Some(ModeClass::Ssb), ..Default::default() };
    let mut unkeyed_at = None;
    for t in (10..=300).step_by(10) {
        k.on_sample(over(t), false, &mut tx, &mut rf);
        if unkeyed_at.is_none() && k.keyed().is_none() {
            unkeyed_at = Some(t);
        }
    }
    assert_eq!(unkeyed_at, Some(210), "200 ms after REDUCE began");
    assert_eq!(reason(&k), (UnkeyReason::Limit as u32, id::FWD_POWER as u32));
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);

    // Supply below its UNKEY value while keyed: unkey, inhibit, the next edge refused.
    let supply = SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = keyed(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
    k.on_sample(Sample { now_ms: 10, supply_mv: Some(10_499), ..Default::default() }, false, &mut tx, &mut rf);
    assert_eq!((k.keyed(), reason(&k)), (None, (UnkeyReason::Limit as u32, id::SUPPLY_VOLTAGE as u32)));
    assert_ne!(k.limit_inhibit() & 1 << id::SUPPLY_VOLTAGE, 0, "the inhibit stands");
    k.on_high_priority(ptt(false), 20, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(ptt(true), 30, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "inhibited: a new edge keys nothing");
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);

    // Current above its maximum while keyed.
    let (mut tx, mut k, mut rf) = keyed(Thresholds { current_ma: Some(23_000), ..Thresholds::PENDING });
    k.on_sample(Sample { now_ms: 10, current_ma: Some(23_000), ..Default::default() }, false, &mut tx, &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "at the maximum: no trip");
    k.on_sample(Sample { now_ms: 20, current_ma: Some(23_001), ..Default::default() }, false, &mut tx, &mut rf);
    assert_eq!((k.keyed(), reason(&k)), (None, (UnkeyReason::Limit as u32, id::CURRENT as u32)));
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);
}

#[test]
fn a_ptt_held_through_a_refusing_condition_does_not_key_when_it_clears_a_new_edge_does_t_a3_16() {
    // T-A3-16 (A3.1a): a PTT bit held at 1 while PA enable is 0, with DUC0 outside the ranges, in a
    // band at 0 W (0084), while unarmed or while inhibited does not key when the condition
    // clears; a new 0->1 edge then keys. (EER and a DUC rate refusal: keypath's own test of the
    // DUC-specific refusal.)
    let at = |hz: u64, on: bool| Requests { duc0: Some(word(hz)), ..ptt(on) };
    // A refusal by the key context: PA enable 0, DUC0 out of range.
    for (name, refusing) in [("PA enable 0", KeyContext { pa_enabled: false, ..ctx() }), ("DUC0 out of range", KeyContext { freq_in_range: false, ..ctx() })] {
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(at(14_100_000, true), 0, &mut tx, &refusing, &mut rf);
        assert_eq!(k.keyed(), None, "{name}: refused");
        k.on_high_priority(at(14_100_000, true), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "{name}: held, cleared: no key");
        k.on_high_priority(at(14_100_000, false), 20, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(at(14_100_000, true), 30, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "{name}: a new edge keys");
    }
    // A band at 0 W (0084 (a)): 14 MHz closed, then opened.
    let (mut tx, mut k, mut rf) = path();
    let band = TX_RANGES.iter().position(|r| (r.0..=r.1).contains(&14_100_000)).unwrap();
    // The key context as the board makes it (p2.rs key_ctx): in range when the key path has a
    // state for the packet's DUC0, which a closed band has not.
    let board_ctx = |k: &KeyPath| KeyContext { freq_in_range: k.state_of(14_100_000).is_some(), ..ctx() };
    k.set_closed_bands(1 << band);
    let c = board_ctx(&k);
    k.on_high_priority(at(14_100_000, true), 0, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), None, "0 W band: refused");
    k.set_closed_bands(0);
    let c = board_ctx(&k);
    k.on_high_priority(at(14_100_000, true), 10, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), None, "0 W band: held, opened: no key");
    k.on_high_priority(at(14_100_000, false), 20, &mut tx, &c, &mut rf);
    k.on_high_priority(at(14_100_000, true), 30, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "0 W band: a new edge keys");
    // Unarmed, then armed with the PTT still held.
    let mut tx = TxCore::new(1, &measured());
    let mut k = KeyPath::new();
    k.set_closed_bands(0);
    k.set_band_limits([u32::MAX; TX_RANGES.len()]);
    let mut rf = Rf::default();
    k.pa_enable(true, &mut tx, &mut rf);
    k.on_high_priority(at(14_100_000, true), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "unarmed: refused");
    let v = tx.token() ^ ARM_MAGIC;
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    assert_eq!(tx.write_tx_arm(v, &a, &mut rf), ArmOutcome::Armed);
    k.arm_confirmed(10);
    k.on_high_priority(at(14_100_000, true), 20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "armed with the bit held: no key");
    k.on_high_priority(at(14_100_000, false), 30, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(at(14_100_000, true), 40, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "unarmed then armed: a new edge keys");
    // Inhibited (the supply below its UNKEY value while unkeyed), then lifted after 2 s inside.
    let supply = crate::limits::SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
    k.on_sample(Sample { now_ms: 0, supply_mv: Some(10_000), ..Default::default() }, false, &mut tx, &mut rf);
    assert_ne!(k.limit_inhibit(), 0);
    k.on_high_priority(at(14_100_000, true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "inhibited: refused");
    for t in (100..=2_200).step_by(100) {
        k.on_sample(Sample { now_ms: t, supply_mv: Some(13_800), ..Default::default() }, false, &mut tx, &mut rf);
    }
    assert_eq!(k.limit_inhibit(), 0, "lifted after 2 s inside");
    k.on_high_priority(at(14_100_000, true), 2_210, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "inhibited: held, lifted: no key");
    k.on_high_priority(at(14_100_000, false), 2_220, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(at(14_100_000, true), 2_230, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "inhibited: a new edge keys");
}

#[test]
fn a_retune_inside_the_same_range_and_rf_path_state_is_followed_without_an_unkey_t_a3_08() {
    // T-A3-08 (A3.9): while keyed, a DUC0 retune inside the same transmit range and RF-path state
    // is followed: still keyed, no unkey, the new frequency in force.
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ..ptt(true) }, 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    let band = k.tx_band();
    k.on_high_priority(Requests { duc0: Some(word(14_250_000)), ..ptt(true) }, 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "followed, keyed");
    assert_eq!(rf.log, ["key"], "no unkey");
    assert_eq!(k.tx_band(), band, "the same transmit range");
    assert!(k.tx_in_range());
}

#[test]
fn rf_in_a_gap_after_t_blank_is_rf_not_keyed_with_break_in_and_inside_ptt_though_still_keyed_t_a3_53() {
    // T-A3-53 (Table A3-2, A3.9a item 6): t_blank (5 ms) below the gap between elements. With
    // break-in (hang delay 500 ms), and with break-in clear inside a PTT transmission: RF above
    // the threshold in a gap, t_blank after the element's end, is RF_NOT_KEYED although the radio
    // is keyed (SEND and the T/R relay in TX); RF within t_blank after the element is no fault.
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 5, min_gap_ms: 0 };
    for break_in in [true, false] {
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
        let (flags, hang) = if break_in { (BREAK_IN | IAMBIC, 500) } else { (CW | IAMBIC, 0) };
        k.on_duc_specific(&duc(flags, 20, hang));
        // Break-in: a dot from 0. Break-in clear: PTT from 0, the dot from 100 (a new press).
        let req = |t: u64| {
            let dot = if break_in { t < 20 } else { (100..120).contains(&t) };
            Requests { ptt: !break_in, ..cwx(dot, false) }
        };
        let mut off_at = None;
        for t in 0..400u64 {
            if t % 10 == 0 {
                k.on_high_priority(req(t), t, &mut tx, &ctx(), &mut rf);
            }
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
            if rf.log.contains(&"off") {
                off_at = Some(t);
                break;
            }
        }
        let off = off_at.expect("the element ends");
        let source = if break_in { Source::Cwx } else { Source::Ptt };
        assert_eq!(k.keyed(), Some(source), "break-in {break_in}: keyed in the gap");
        let s = |t: u64, mw: u32| Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() };
        assert_eq!(k.on_sample(s(off + 4, 5_000), false, &mut tx, &mut rf).fault, None, "break-in {break_in}: decaying within t_blank");
        assert_eq!(k.on_sample(s(off + 5, 101), false, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "break-in {break_in}: after t_blank");
        assert_eq!(k.keyed(), Some(source), "the fault is the board's to act on; the key path stays keyed here");
    }
}

// The relay tests (M4 step 3: A3.1b, A3.9a items 1-3a) with a simulated relay timing (`relays()`:
// t_settle 10 ms, guard t_rf_off 5 ms), through KeyPath::set_relays, which the board calls with
// the stored set's P-RF-2 and the build's P-RF-3 (p2.rs calibration_changed); on the radio they
// wait for P-RF-1 to P-RF-3.

fn relay_state(k: &KeyPath) -> crate::relays::PathState {
    k.relays.as_ref().expect("relays set").state()
}

fn band_of(hz: u64) -> usize {
    TX_RANGES.iter().position(|r| (r.0 as u64..=r.1 as u64).contains(&hz)).unwrap()
}

/// Keyed by PTT on `hz` through the relays: the edge at 0 waits t_settle, keyed at 10 ms.
fn keyed_through_relays(hz: u64) -> (TxCore, KeyPath, Rf) {
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.on_high_priority(Requests { ptt: true, duc0: Some(word(hz)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
    k.poll_relays(10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    (tx, k, rf)
}

#[test]
fn a_retune_to_another_tx_band_while_keyed_unkeys_first_moves_no_relay_before_rf_is_gone_and_needs_a_new_edge_t_a3_09() {
    // T-A3-09 (A3.9, A3.9a items 1, 3): keyed on 14.1 MHz, a packet with DUC0 at 21.2 MHz and PTT
    // still 1: unkey with reason 6; the relays stay in the 14 MHz TX state until RF is gone (the
    // guard time); the held PTT never keys; a new edge waits t_settle from its command and keys.
    let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
    let (mut tx, mut k, mut rf) = keyed_through_relays(14_100_000);
    k.on_high_priority(hp(21_200_000, true), 20, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::Retune as u32));
    assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(14_100_000)), "no relay at the unkey");
    for t in 21..40 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        if t % 10 == 0 {
            k.on_high_priority(hp(21_200_000, true), t, &mut tx, &ctx(), &mut rf);
        }
    }
    assert_eq!(k.keyed(), None, "the held PTT never keys");
    // A new edge at 40: the 21 MHz state is commanded now (RF long gone), keyed at 50.
    k.on_high_priority(hp(21_200_000, false), 40, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(hp(21_200_000, true), 41, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.relay_wait(), Some(Source::Ptt));
    assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(21_200_000)));
    k.poll_relays(50, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "1 ms before t_settle");
    k.poll_relays(51, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "keyed t_settle after its command");
}

#[test]
fn unkeyed_a_duc0_change_into_another_tx_band_moves_no_relay_t_a3_28() {
    // T-A3-28 (A3.1b): the TX state is set at every key, not at a DUC0 change while unkeyed.
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    let before = relay_state(&k);
    for (t, hz) in [(0u64, 7_100_000u64), (10, 14_100_000), (20, 21_200_000)] {
        k.on_high_priority(Requests { duc0: Some(word(hz)), ..Default::default() }, t, &mut tx, &ctx(), &mut rf);
        k.poll_relays(t + 5, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!((relay_state(&k), k.relay_wait(), k.keyed()), (before, None, None));
}

#[test]
fn a_ptt_edge_10_ms_after_a_duc0_change_keys_t_settle_after_the_edge_never_refused_t_a3_29() {
    // T-A3-29 (A3.9a item 3): a packet with DUC0 on another band and PTT 0, then the edge 10 ms
    // later: the relays are commanded at the edge (not before) and the edge keys at t_settle
    // after it, within the bound.
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.on_high_priority(Requests { duc0: Some(word(21_200_000)), ..Default::default() }, 0, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(Requests { ptt: true, duc0: Some(word(21_200_000)), ..Default::default() }, 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.relay_wait(), Some(Source::Ptt));
    k.poll_relays(19, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "not before t_settle from the edge");
    k.poll_relays(20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "keyed at 20, never refused");
}

#[test]
fn a_ptt_released_while_the_relays_settle_counts_as_keying_until_the_settle_ends_r1() {
    // fw-m2's R1 on 5e330be9: the status rate's "transmitting" (keyed_or_keying, B9.4; 0139
    // point 3) includes the relay settle of A3.9a item 3. A PTT released during it does not end
    // the wait at once (the release unkeys a keyed source); the wait ends at the settle, where
    // the request is no longer asserted and nothing keys: the 1 ms rate holds until then.
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    assert!(!k.keyed_or_keying());
    k.on_high_priority(Requests { ptt: true, duc0: Some(word(21_200_000)), ..Default::default() }, 10, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.relay_wait(), k.keyed()), (Some(Source::Ptt), None));
    assert!(k.keyed_or_keying(), "the relay settle counts as transmitting");
    k.on_high_priority(Requests { ptt: false, duc0: Some(word(21_200_000)), ..Default::default() }, 12, &mut tx, &ctx(), &mut rf);
    k.poll_relays(15, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed_or_keying(), "released during the settle: the wait goes on to its end");
    k.poll_relays(20, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.relay_wait(), k.keyed()), (None, None), "at the settle the released request does not key");
    assert!(!k.keyed_or_keying(), "back to the 50 ms rate");
}

#[test]
fn with_rf_gone_by_threshold_no_relay_moves_until_forward_power_is_below_p_rf_off_t_a3_19() {
    // T-A3-19 (A3.9a item 1; P-RF-3 threshold mode): after an unkey no relay moves until forward
    // power is below P_rf_off; an edge needing another state waits for it, then t_settle.
    let t = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 1_000, t_rf_off_us: 40_000 } };
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(crate::relays::Relays::new(t, crate::relays::PathState::Rx(0))));
    let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
    let fwd = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, t: u64, mw: u32| {
        k.on_sample(Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() }, false, tx, rf);
    };
    k.on_high_priority(hp(14_100_000, true), 0, &mut tx, &ctx(), &mut rf);
    k.poll_relays(10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    fwd(&mut k, &mut tx, &mut rf, 15, 50_000);
    k.on_high_priority(hp(14_100_000, false), 20, &mut tx, &ctx(), &mut rf);
    // RF still above P_rf_off: a new edge for 21 MHz waits, no relay moves.
    fwd(&mut k, &mut tx, &mut rf, 21, 5_000);
    k.on_high_priority(hp(21_200_000, true), 22, &mut tx, &ctx(), &mut rf);
    k.poll_relays(25, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(14_100_000)), "RF not gone: no relay");
    // Below P_rf_off at 30: commanded, keyed t_settle later.
    fwd(&mut k, &mut tx, &mut rf, 30, 999);
    k.poll_relays(30, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(21_200_000)));
    k.poll_relays(39, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
    k.poll_relays(40, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
}

#[test]
fn forward_power_held_after_a_release_a_session_end_or_a_takeover_is_rf_not_keyed_and_no_relay_moves_t_a3_44() {
    // T-A3-44 (A3.9a items 1, 1a, 6): with forward power held above P_rf_off after a normal
    // unkey, RF_NOT_KEYED comes after t_blank, long before t_reset_wait, and no relay moves while
    // it lasts; the same after a session end and after a takeover.
    use crate::tx::DropReason;
    let row = RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 };
    let timing = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 1_000, t_rf_off_us: 7_000 } };
    for end in ["release", "session end", "takeover"] {
        let (mut tx, mut k, mut rf) = with_limits(Thresholds { rf_not_keyed: Some(row), ..Thresholds::PENDING });
        k.set_relays(Some(crate::relays::Relays::new(timing, crate::relays::PathState::Rx(0))));
        let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
        k.on_high_priority(hp(14_100_000, true), 0, &mut tx, &ctx(), &mut rf);
        k.poll_relays(10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "{end}");
        let tx_state = relay_state(&k);
        match end {
            "release" => {
                k.on_high_priority(hp(14_100_000, false), 50, &mut tx, &ctx(), &mut rf);
            }
            _ => {
                let r = if end == "takeover" { DropReason::Takeover } else { DropReason::RunCleared };
                k.now_ms = 50;
                assert!(tx.drop(r, &mut rf));
                k.arm_dropped();
                k.session_end();
            }
        }
        assert_eq!(k.keyed(), None, "{end}");
        let mut fault_at = None;
        for t in (60..=300).step_by(10) {
            let s = Sample { now_ms: t, fwd_mw: Some(5_000), ..Default::default() };
            if k.on_sample(s, false, &mut tx, &mut rf).fault == Some(crate::fault::code::RF_NOT_KEYED) && fault_at.is_none() {
                fault_at = Some(t);
            }
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            assert_eq!(relay_state(&k), tx_state, "{end}: no relay while RF is not gone ({t} ms)");
        }
        let f = fault_at.expect("RF_NOT_KEYED");
        assert!((70..=80).contains(&f), "{end}: after t_blank from the unkey at 50, by the next read ({f} ms)");
    }
}

#[cfg(feature = "measurement")]
#[test]
fn under_the_measurement_flag_only_not_calibrated_is_lifted_every_other_arm_and_key_condition_still_refuses_0105() {
    // Annex P "Measurement build" (0105; B10.2 item 3): with the flag set an uncalibrated build
    // accepts the arm (bit 4 stays 0); "every other condition of B10.2 and A3.1a ... stays in
    // force". Today's board gives rf_path_ready false (no relays), so nothing keys.
    let arm_ok = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    let fresh = || {
        let mut tx = TxCore::new(1, &MEASURED);
        assert!(!tx.calibrated());
        assert!(tx.set_measurement(true), "a measurement build takes the flag");
        tx
    };
    // The other arm conditions still refuse, in their order.
    for (name, a, want) in [
        ("run clear", ArmContext { run: false, ..arm_ok }, crate::tx::ArmReject::NotRunning),
        ("watchdog off", ArmContext { watchdog_ok: false, ..arm_ok }, crate::tx::ArmReject::WatchdogDisabled),
        ("in fault", ArmContext { in_fault: true, ..arm_ok }, crate::tx::ArmReject::InFault),
        ("inhibited", ArmContext { inhibit: true, ..arm_ok }, crate::tx::ArmReject::Inhibited),
        ("PTT active", ArmContext { ptt_bit: true, ..arm_ok }, crate::tx::ArmReject::PttActive),
        ("no mode class", ArmContext { mode_class_declared: false, ..arm_ok }, crate::tx::ArmReject::NoModeClass),
    ] {
        let mut tx = fresh();
        let v = tx.token() ^ ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &a, &mut Rf::default()), ArmOutcome::Rejected(crate::tx::Refusal::Arm(want)), "{name}");
    }
    // All else holding: armed, bit 4 still 0.
    let mut tx = fresh();
    let v = tx.token() ^ ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm_ok, &mut Rf::default()), ArmOutcome::Armed);
    assert!(!tx.record_tx_bit4(), "record tx bit 4 stays 0");
    // The key conditions of A3.1a still refuse: each on its own, the edge keys nothing.
    let base = ctx();
    for (name, c) in [
        ("RF path not ready (today's board: no relays)", KeyContext { rf_path_ready: false, ..base }),
        ("PA enable 0", KeyContext { pa_enabled: false, ..base }),
        ("DUC0 out of range", KeyContext { freq_in_range: false, ..base }),
        ("in fault", KeyContext { in_fault: true, ..base }),
        ("no mode class", KeyContext { mode_class_declared: false, ..base }),
        ("keyed by another source", KeyContext { keyed_by_other: true, ..base }),
        ("encoding mismatch", KeyContext { encoding_mismatch: true, ..base }),
    ] {
        let mut tx = fresh();
        let v = tx.token() ^ ARM_MAGIC;
        assert_eq!(tx.write_tx_arm(v, &arm_ok, &mut Rf::default()), ArmOutcome::Armed);
        let mut k = KeyPath::new();
        k.set_closed_bands(0);
        k.set_band_limits([u32::MAX; TX_RANGES.len()]);
        let mut rf = Rf::default();
        k.pa_enable(true, &mut tx, &mut rf);
        k.set_measurement(Some((5_000, 25)));
        k.on_high_priority(Requests { duc0: Some(word(7_030_000)), ..ptt(true) }, 0, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), None, "{name}: no key under the flag");
        assert!(!rf.log.contains(&"key"), "{name}");
    }
}

/// The receive states the caller maps DDC0 to (P-RF-1's filter plan; simulated).
const RX_7: crate::relays::PathState = crate::relays::PathState::Rx(7);
const RX_10: crate::relays::PathState = crate::relays::PathState::Rx(10);

#[test]
fn every_pass_gives_the_keyer_the_time_and_the_last_forward_power_for_a_pending_unkey_f3() {
    // fw-m2's F3: the board carries on an unkey that waits for RF to be gone at every pass, keyed
    // or not, with the forward power of the last sample (keyseq::UnkeyRun).
    let (mut tx, mut k, mut rf) = path();
    k.tick(5, 500, 300_000, &mut tx, &mut rf);
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    k.on_high_priority(hp(true), 6, &mut tx, &ctx(), &mut rf);
    k.tick(7, 500, 300_000, &mut tx, &mut rf);
    k.on_high_priority(hp(false), 8, &mut tx, &ctx(), &mut rf);
    k.tick(9, 500, 300_000, &mut tx, &mut rf);
    assert_eq!(rf.unkey_polls, [(5, None), (7, None), (9, None)], "one poll per pass, keyed or not");
}

#[test]
fn the_keyer_is_given_the_relays_timing_just_before_every_key_and_none_without_relays_s2_4() {
    // M4 S2-4: the board's run_key judges B10.5's key latency with the relays' P-RF-2 and P-RF-3,
    // given just before the key (after the permit); without relays, None (so FactsPending).
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    let at_key = rf.log.iter().position(|l| *l == "key").unwrap();
    assert_eq!(rf.timings, [(at_key, None)], "no relays: None, before the key");
    k.on_high_priority(hp(false), 10, &mut tx, &ctx(), &mut rf);
    let timing = relays().timing();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 20, &mut rf);
    k.on_high_priority(hp(true), 30, &mut tx, &ctx(), &mut rf);
    for t in 30..=45 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!(k.keyed(), Some(Source::Ptt));
    let keys: std::vec::Vec<usize> = rf.log.iter().enumerate().filter(|(_, l)| **l == "key").map(|(i, _)| i).collect();
    assert_eq!(rf.timings.len(), 2, "once per key");
    assert_eq!(rf.timings[1], (keys[1], Some(timing)), "the relays' timing, just before the second key");
    // Never given unkeyed.
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    for t in 50..80 {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!(rf.timings.len(), 2);
}

#[test]
fn no_relay_moves_while_the_boards_unkey_holds_send_and_they_move_at_the_pass_it_ends_t_a3_76() {
    // T-A3-76 (A3.9a items 1 and 4; spec's reading: RF off, RF gone, SEND released, then the
    // relays): the relays' own guard time (5 ms here) ends while the board's unkey sequence still
    // holds SEND (Keyer::unkey_pending). No relay is commanded then, however long; at the first
    // pass after SEND is released the return to receive goes out, once.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
    for t in 21..=30 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert_eq!(rf.relay_states, [RX_7, tx14]);
    // The unkey: the board's unkey sequence holds SEND for 40 ms, well past the 5 ms guard.
    rf.unkey_held = true;
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    for t in 50..90 {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_eq!(rf.relay_states, [RX_7, tx14], "{t} ms: no relay write while SEND is asserted");
    }
    // A receive-state change meanwhile is held too.
    k.rx_state_changed(RX_7, 90, &mut rf);
    assert_eq!(rf.relay_states, [RX_7, tx14], "held across a receive-state change");
    // SEND released (the unkey run ended): the relays go back to receive at this pass, once.
    rf.unkey_held = false;
    k.poll_relays(91, &mut tx, &ctx(), &mut rf);
    assert_eq!(rf.relay_states, [RX_7, tx14, RX_7], "the return to receive right after SEND is released");
    for t in 92..120 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!(rf.relay_states.len(), 3, "once");
}

#[test]
fn the_keyer_is_given_each_relay_state_on_the_call_that_commands_it_s2_5() {
    // M4 S2-5: the board writes the relays when they are commanded, so the settle clock and the
    // hardware start together. After every call, the keyer's last state is the relays' state, and
    // each change is given once.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    let check = |k: &KeyPath, rf: &Rf, at: &str| assert_eq!(rf.relay_states.last(), Some(&relay_state(k)), "{at}");
    k.rx_state_changed(RX_7, 0, &mut rf);
    check(&k, &rf, "receive state commanded");
    k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
    check(&k, &rf, "the edge commands the TX state");
    assert_eq!(rf.relay_states.last(), Some(&tx14));
    for t in 21..=30 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        check(&k, &rf, "waiting");
    }
    assert_eq!(k.keyed(), Some(Source::Ptt));
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    for t in 50..=60 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        check(&k, &rf, "back to receive once RF is gone");
    }
    assert_eq!(rf.relay_states, [RX_7, tx14, RX_7], "each change once, in order");
    // New relays: their state is given again at the next call.
    k.set_relays(Some(relays()));
    k.poll_relays(61, &mut tx, &ctx(), &mut rf);
    assert_eq!(rf.relay_states.len(), 4);
    check(&k, &rf, "new relays");
}

#[test]
fn an_edge_during_the_return_to_receive_keys_one_t_settle_after_the_switch_to_tx_and_a_ddc0_change_waits_for_the_next_unkey_t_a3_52() {
    // T-A3-52 (A3.9a items 3, 3a, 4): DDC0 at 7.1 MHz, DUC0 at 14.2 MHz. After an unkey the path
    // returns to the 7 MHz receive state once RF is gone; a PTT edge during that return goes
    // straight to the 14 MHz TX state and keys one t_settle after that switch, never later than
    // t_rf_off + t_settle after the edge. A DDC0-only change meanwhile is applied at the next
    // unkey.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    assert_eq!(relay_state(&k), RX_7, "unkeyed: the receive state commanded");
    k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
    k.poll_relays(30, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), relay_state(&k)), (Some(Source::Ptt), tx14));
    // Release at 50: RF gone at 55 (guard 5 ms), the 7 MHz state commanded then.
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    k.poll_relays(54, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), tx14, "no relay before RF is gone");
    k.poll_relays(55, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_7, "back to receive");
    // An edge at 57, during the return: straight to the TX state, keyed one t_settle later.
    k.on_high_priority(hp(true), 57, &mut tx, &ctx(), &mut rf);
    assert_eq!((relay_state(&k), k.relay_wait()), (tx14, Some(Source::Ptt)));
    // A DDC0-only change during the wait: deferred, the wait goes on.
    k.rx_state_changed(RX_10, 60, &mut rf);
    assert_eq!((relay_state(&k), k.relay_wait()), (tx14, Some(Source::Ptt)), "deferred, not refused");
    k.poll_relays(66, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
    k.poll_relays(67, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "one t_settle after the switch to TX, within 57 + 15");
    // At the next unkey the deferred receive state is applied once RF is gone.
    k.on_high_priority(hp(false), 100, &mut tx, &ctx(), &mut rf);
    k.poll_relays(105, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_10);
}

#[test]
fn a_ddc0_change_while_keyed_stays_deferred_and_relays_that_cannot_be_recommanded_key_within_the_bound_or_are_refused_t_a3_54() {
    // T-A3-54 (A3.9a items 3, 3a): DDC0 changed while keyed and a PTT edge right after the unkey:
    // the edge keys with the TX state, and DDC0 stays deferred to the next unkey.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
    k.poll_relays(30, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    k.rx_state_changed(RX_10, 40, &mut rf);
    assert_eq!(relay_state(&k), tx14, "keyed: the receive change waits");
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(hp(true), 51, &mut tx, &ctx(), &mut rf);
    for t in 51..=60 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_ne!(relay_state(&k), RX_10, "DDC0 still deferred ({t} ms)");
    }
    assert_eq!(k.keyed(), Some(Source::Ptt), "keyed with the TX state, no relay moved");
    k.on_high_priority(hp(false), 100, &mut tx, &ctx(), &mut rf);
    k.poll_relays(105, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_10, "applied at the next unkey");

    // Relays that cannot be commanded again before they settle (P-RF-2's second field 0): an edge
    // during the return to receive keys once the relay has settled, been commanded to TX and
    // settled again, within the bound t_rf_off + t_settle ...
    use crate::relays::{PathState, Relays, RfGoneBy, Timing};
    let slow = |rf_gone: RfGoneBy| Relays::new(Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone }, PathState::Rx(0));
    let run = |rf_gone: RfGoneBy| {
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(slow(rf_gone)));
        k.on_sample(Sample { now_ms: 0, fwd_mw: Some(0), ..Default::default() }, false, &mut tx, &mut rf);
        k.rx_state_changed(RX_7, 0, &mut rf);
        k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
        k.poll_relays(30, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt));
        k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
        let mut keyed_at = None;
        for t in 50..=130 {
            if t == 52 + if matches!(rf_gone, RfGoneBy::Guard { .. }) { 5 } else { 0 } {
                k.on_high_priority(hp(true), t, &mut tx, &ctx(), &mut rf);
            }
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            if keyed_at.is_none() && k.keyed().is_some() {
                keyed_at = Some(t);
            }
        }
        keyed_at
    };
    // Threshold mode, t_rf_off 40 ms (bound 50 ms): RF gone at once (0 mW), the receive state
    // commanded at 50; the edge at 52 waits for it to settle (60), TX commanded then, settled at
    // 70: keyed at 70, within 52 + 50.
    assert_eq!(run(RfGoneBy::Threshold { p_rf_off_mw: 1_000, t_rf_off_us: 40_000 }), Some(70));
    // ... and is refused when that bound is shorter: guard 5 ms (bound 15 ms), the receive state
    // commanded at 55, the edge at 57: TX could settle only at 75, after 57 + 15.
    assert_eq!(run(RfGoneBy::Guard { t_rf_off_us: 5_000 }), None, "refused at the bound, never keyed");
}

#[test]
fn tx_arm_state_reads_2_while_armed_and_an_inhibit_stands_and_1_again_when_it_lifts_with_the_same_generation_t_b8_12() {
    // Table B8-2 TX_ARM_STATE [3:0]: 2 inhibited, "armed, but a limit inhibit is active so TX
    // requests do not key; entered from 1 when an inhibit starts, back to 1 when it lifts, no new
    // generation" (T-B8-12, -14).
    let supply = crate::limits::SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
    let reg = |tx: &TxCore| (tx.arm_state_reg() & 0xF, tx.arm_state_reg() >> 24);
    let (state, generation) = reg(&tx);
    assert_eq!(state, 1, "armed");
    k.on_sample(Sample { now_ms: 0, supply_mv: Some(10_000), ..Default::default() }, false, &mut tx, &mut rf);
    assert_ne!(k.limit_inhibit(), 0);
    assert_eq!(reg(&tx), (2, generation), "inhibited, the same generation");
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "the arm stays");
    assert_ne!(k.tx_state() & 1 << 5, 0, "TX_STATE bit 5 inhibit");
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "no key while inhibited");
    for t in (100..=2_200).step_by(100) {
        k.on_sample(Sample { now_ms: t, supply_mv: Some(13_800), ..Default::default() }, false, &mut tx, &mut rf);
    }
    assert_eq!(k.limit_inhibit(), 0);
    assert_eq!(reg(&tx), (1, generation), "back to 1, no new generation");
    assert_eq!(k.tx_state() & 1 << 5, 0);
}

#[test]
fn atu_tune_inhibited_or_out_of_range_is_not_keyable_and_never_starts_later_in_fault_not_armed_t_b8_16_t_b8_18() {
    // T-B8-16 (A3.9b item 1): ATU_TUNE = 1 while armed and unkeyed but inhibited, or with DUC0
    // outside the ranges, gets NOT_KEYABLE and does not start later; after the fault entry drops
    // the arm, NOT_ARMED. T-B8-18: unarmed with DUC0 outside the ranges, NOT_ARMED (the arm first).
    let at = |hz: u64| Requests { duc0: Some(word(hz)), ..Default::default() };
    // DUC0 outside every range (the key context as the board makes it).
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_high_priority(at(21_500_000), 0, &mut tx, &ctx(), &mut rf);
    let out = KeyContext { freq_in_range: false, ..ctx() };
    assert_eq!(k.atu_tune(1, 10, &mut tx, &out, &mut rf), Err(WriteReject::NotKeyable));
    k.on_high_priority(at(14_100_000), 20, &mut tx, &ctx(), &mut rf);
    drive(&mut k, &mut tx, &mut rf, 20, 200, |_| at(14_100_000));
    assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0), "does not start later");
    // Inhibited (supply below its UNKEY value): NOT_KEYABLE, nothing after it lifts.
    let supply = crate::limits::SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = atu_path();
    k.limits = crate::limits::Limits::new(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
    k.on_high_priority(at(14_100_000), 0, &mut tx, &ctx(), &mut rf);
    k.on_sample(Sample { now_ms: 0, supply_mv: Some(10_000), ..Default::default() }, false, &mut tx, &mut rf);
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Err(WriteReject::NotKeyable));
    for t in (100..=2_500).step_by(100) {
        k.on_sample(Sample { now_ms: t, supply_mv: Some(13_800), ..Default::default() }, false, &mut tx, &mut rf);
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!((k.limit_inhibit(), k.keyed(), k.atu_tune_in_force()), (0, None, 0), "lifted: nothing starts");
    // In fault: the arm dropped at the entry (A3.5): NOT_ARMED.
    let (mut tx, mut k, mut rf) = atu_path();
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    k.arm_dropped();
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Err(WriteReject::NotArmed));
    // Unarmed and DUC0 outside the ranges: NOT_ARMED, not NOT_KEYABLE.
    assert_eq!(k.atu_tune(1, 20, &mut tx, &out, &mut rf), Err(WriteReject::NotArmed));
}


#[test]
fn tx_state_bit_5_is_the_or_of_the_temperature_and_supply_inhibits_t_b8_13() {
    // T-B8-13 (Table B8-2): TX_STATE bit 5 "limit inhibit" is set while any LIMIT_INHIBIT bit is;
    // the PA temperature inhibit (bit 3) alone sets it, the supply inhibit (bit 5) alone sets it,
    // and it clears only when neither stands.
    use crate::limits::{id, SupplyLimits, TempLimits};
    let temp = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 20_000 };
    let supply = SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { pa_temp: Some(temp), supply: Some(supply), ..Thresholds::PENDING });
    let s = |t: u64, mc: i32, mv: u32| Sample { now_ms: t, pa_temp_mc: Some(mc), supply_mv: Some(mv), ..Default::default() };
    let bit5 = |k: &KeyPath| k.tx_state() & 1 << 5 != 0;
    k.on_sample(s(0, 25_000, 13_800), false, &mut tx, &mut rf);
    assert_eq!((k.limit_inhibit(), bit5(&k)), (0, false));
    // The temperature inhibit alone: at T3 while unkeyed.
    k.on_sample(s(100, 80_000, 13_800), false, &mut tx, &mut rf);
    assert_eq!(k.limit_inhibit(), 1 << id::PA_TEMP);
    assert!(bit5(&k), "the temperature inhibit sets TX_STATE bit 5");
    // Both: the supply below its UNKEY value too.
    k.on_sample(s(200, 80_000, 10_000), false, &mut tx, &mut rf);
    assert_eq!(k.limit_inhibit(), 1 << id::PA_TEMP | 1 << id::SUPPLY_VOLTAGE);
    assert!(bit5(&k));
    // The temperature lifts (below T3 - hysteresis), the supply inhibit stands: still set.
    k.on_sample(s(300, 74_999, 10_000), false, &mut tx, &mut rf);
    assert_eq!(k.limit_inhibit(), 1 << id::SUPPLY_VOLTAGE);
    assert!(bit5(&k), "the supply inhibit alone keeps bit 5");
    // The supply back inside for 2 s: neither stands, bit 5 clear.
    for t in (400..=2_600).step_by(100) {
        k.on_sample(s(t, 25_000, 13_800), false, &mut tx, &mut rf);
    }
    assert_eq!((k.limit_inhibit(), bit5(&k)), (0, false));
    // The supply inhibit alone sets it again.
    k.on_sample(s(2_700, 25_000, 10_000), false, &mut tx, &mut rf);
    assert_eq!((k.limit_inhibit(), bit5(&k)), (1 << id::SUPPLY_VOLTAGE, true));
}

#[test]
fn an_under_voltage_unkey_s_inhibit_lifts_after_2_s_inside_and_only_then_a_new_edge_keys_t_b8_14() {
    // T-B8-14 (Table A3-2 supply, LIMIT_INHIBIT bit 5): the inhibit set by an UNKEY while keyed
    // (not only the one set unkeyed) refuses every key until the supply has been inside its range
    // for 2 s; then a new edge keys. The arm stays throughout.
    use crate::limits::{id, SupplyLimits, SUPPLY_INHIBIT_LIFT_MS};
    let supply = SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
    let mv = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, t: u64, v: u32| {
        k.on_sample(Sample { now_ms: t, supply_mv: Some(v), ..Default::default() }, false, tx, rf);
    };
    mv(&mut k, &mut tx, &mut rf, 0, 13_800);
    k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    mv(&mut k, &mut tx, &mut rf, 20, 10_499);
    assert_eq!((k.keyed(), reason(&k)), (None, (UnkeyReason::Limit as u32, id::SUPPLY_VOLTAGE as u32)));
    assert_eq!(k.limit_inhibit(), 1 << id::SUPPLY_VOLTAGE, "set by the UNKEY");
    // Back inside from 100 ms; each new edge before 2 s inside is refused.
    let mut t = 100;
    let mut edge = false;
    while t < 100 + SUPPLY_INHIBIT_LIFT_MS {
        mv(&mut k, &mut tx, &mut rf, t, 13_800);
        assert_ne!(k.limit_inhibit(), 0, "{t} ms: less than 2 s inside");
        k.on_high_priority(ptt(edge), t + 1, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "{t} ms: inhibited, no key");
        edge = !edge;
        t += 100;
    }
    mv(&mut k, &mut tx, &mut rf, t, 13_800);
    assert_eq!(k.limit_inhibit(), 0, "lifted after 2 s inside");
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "the arm kept");
    k.on_high_priority(ptt(false), t + 10, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(ptt(true), t + 20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "a new edge keys");
}

#[test]
fn an_atu_tune_refused_on_a_0_w_band_or_in_fault_never_starts_later_t_b8_16() {
    // T-B8-16 (A3.9b item 1): the refused ATU_TUNE = 1 is not latched. On a 0 W band
    // (NOT_KEYABLE, 0084), driven 1 s with the band opened and DUC0 in range: no tune starts,
    // nothing keyed. In fault (NOT_ARMED after the drop), driven 1 s, then armed again and driven
    // 1 s more: no tune starts.
    let at = |hz: u64| Requests { duc0: Some(word(hz)), ..Default::default() };
    let (mut tx, mut k, mut rf) = atu_path();
    k.set_closed_bands(1 << tx_state_of(14_100_000).unwrap());
    k.on_high_priority(at(14_100_000), 0, &mut tx, &ctx(), &mut rf);
    let closed = KeyContext { freq_in_range: k.state_of(14_100_000).is_some(), ..ctx() };
    assert_eq!(k.atu_tune(1, 10, &mut tx, &closed, &mut rf), Err(WriteReject::NotKeyable));
    drive(&mut k, &mut tx, &mut rf, 20, 500, |_| at(14_100_000));
    k.set_closed_bands(0);
    drive(&mut k, &mut tx, &mut rf, 500, 1_500, |_| at(14_100_000));
    assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0), "0 W band: does not start later");
    assert!(!rf.log.contains(&"key"), "nothing keyed: {:?}", rf.log);
    // Positive control (fw-m2's K1): a new ATU_TUNE = 1 on the opened band starts.
    assert_eq!(k.atu_tune(1, 1_500, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
    // In fault.
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_high_priority(at(14_100_000), 0, &mut tx, &ctx(), &mut rf);
    assert!(tx.drop(crate::tx::DropReason::Fault, &mut rf));
    k.arm_dropped();
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Err(WriteReject::NotArmed));
    drive(&mut k, &mut tx, &mut rf, 20, 1_000, |_| at(14_100_000));
    assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0), "in fault: does not start later");
    let v = tx.token() ^ ARM_MAGIC;
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    assert_eq!(tx.write_tx_arm(v, &a, &mut rf), ArmOutcome::Armed);
    k.arm_confirmed(1_000);
    drive(&mut k, &mut tx, &mut rf, 1_000, 2_000, |_| at(14_100_000));
    assert_eq!((k.keyed(), k.atu_tune_in_force()), (None, 0), "armed again: the refused tune does not start");
    assert!(!rf.log.contains(&"key"), "nothing keyed: {:?}", rf.log);
    // Positive control (fw-m2's K1): a new ATU_TUNE = 1 now starts.
    assert_eq!(k.atu_tune(1, 2_000, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
}

// The T-A3 host gaps of the re-audit (key path): the asserts the audit classed HOST.

#[test]
fn atu_tune_in_a_cwx_hang_delay_is_keyed_and_starts_no_cycle_after_the_cw_unkey_t_a3_17() {
    // T-A3-17 (A3.9b item 1), the CWX case: ATU_TUNE = 1 while the owner is keyed by CWX (in the
    // hang delay) is KEYED, does not end the transmission, and does not start after the unkey at
    // the hang delay's end. (KEY keys nothing in v1.0, 0030.)
    let (mut tx, mut k, mut rf, t) = in_a_cw_gap(200);
    assert_eq!(k.atu_tune(1, t, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
    assert_eq!(k.keyed(), Some(Source::Cwx), "the transmission goes on");
    drive(&mut k, &mut tx, &mut rf, t, t + 400, |_| cwx(false, false));
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::Released as u32), "unkeyed at the hang delay's end");
    assert_eq!(k.atu_tune_in_force(), 0, "no tune after the unkey");
    assert_ne!(k.atu_state(&tx), ATU_TUNING as u32);
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "the CW key only");
    assert_eq!(rf.log.last(), Some(&"unkey"));
    // Control: a write now (no cycle ran, so no repeat window) does start one.
    assert_eq!(k.atu_tune(1, t + 400, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
}

#[test]
fn a_ptt_held_through_a_tune_cycle_does_not_key_after_it_failed_aborted_timed_out_or_keyed_timeout_t_a3_18() {
    // T-A3-18 (A3.9b items 1, 6): a PTT bit at 1 through the cycle does not key after it, for each
    // end that is not "tuned" (atu_cycle_owns_the_key_ends_unkeyed_and_repeats_are_no_ops has
    // tuned); a new edge keys.
    for end in ["failed", "abort", "time limit", "keyed timeout"] {
        let (mut tx, mut k, mut rf) = atu_path();
        assert_eq!(k.atu_tune(1, 0, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        k.on_high_priority(ptt(true), 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Atu), "{end}: the cycle holds the key");
        let (ended_at, want) = match end {
            "failed" => {
                rf.atu = Some(false);
                k.tick(20, 500, 300_000, &mut tx, &mut rf);
                (20, (UnkeyReason::AtuEnded as u32, 0))
            }
            "abort" => {
                assert_eq!(k.atu_tune(0, 20, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
                (20, (UnkeyReason::Released as u32, 0))
            }
            "time limit" => {
                // The PTT held in every packet, so the keyed timeout does not come first.
                let mut t = 10;
                while k.keyed().is_some() {
                    t += 1;
                    if t % 10 == 0 {
                        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
                    }
                    k.tick(t, 500, 300_000, &mut tx, &mut rf);
                }
                assert_eq!(t, 1_001, "the tune time of 1000 ms");
                (t, (UnkeyReason::Limit as u32, LIMIT_ATU_TIME_ID as u32))
            }
            _ => {
                let mut t = 10;
                while k.keyed().is_some() {
                    t += 1;
                    k.tick(t, 500, 300_000, &mut tx, &mut rf);
                }
                assert_eq!(t, 511, "500 ms after the last packet at 10 ms");
                (t, (UnkeyReason::KeyedTimeout as u32, 0))
            }
        };
        assert_eq!((k.keyed(), reason(&k)), (None, want), "{end}: ends unkeyed");
        assert_eq!(k.atu_state(&tx), ATU_FAILED as u32, "{end}");
        // The packets go on with the PTT bit still at 1: no key.
        drive(&mut k, &mut tx, &mut rf, ended_at + 1, ended_at + 300, |_| ptt(true));
        assert_eq!(k.keyed(), None, "{end}: the held PTT does not key after the cycle");
        assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "{end}: the tune's key only");
        // Control: a new edge keys.
        k.on_high_priority(ptt(false), ended_at + 300, &mut tx, &ctx(), &mut rf);
        k.on_high_priority(ptt(true), ended_at + 320, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "{end}: a new edge keys");
    }
}

#[test]
fn at_a_fault_entry_session_end_takeover_or_link_loss_while_keyed_the_relays_go_to_the_receive_state_only_once_rf_is_gone_t_a3_21() {
    // T-A3-21 (A3.6, A3.9a items 1, 4; B5.4): at a fault entry, a session end, a takeover or a link
    // loss while keyed no relay moves until RF is gone (threshold mode: forward power held above
    // P_rf_off), then the TX-side part goes: the relays return to the receive state. The receive
    // state stays for a restart by the same host (its next transmission returns to it with no new
    // receive frequency given); another host's receive frequency is commanded when it comes.
    use crate::relays::{PathState, Relays, RfGoneBy, Timing};
    use crate::tx::DropReason;
    let timing = Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Threshold { p_rf_off_mw: 1_000, t_rf_off_us: 40_000 } };
    let tx14 = PathState::Tx(band_of(14_100_000));
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
    let fwd = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, t: u64, mw: u32| {
        k.on_sample(Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() }, false, tx, rf);
    };
    for (end, why, ends_session) in [("fault entry", DropReason::Fault, false), ("session end", DropReason::RunCleared, true), ("takeover", DropReason::Takeover, true), ("link loss", DropReason::LinkDown, true)] {
        let (mut tx, mut k, mut rf) = path();
        k.set_relays(Some(Relays::new(timing, PathState::Rx(0))));
        k.rx_state_changed(RX_7, 0, &mut rf);
        assert_eq!(relay_state(&k), RX_7, "{end}");
        k.on_high_priority(hp(true), 10, &mut tx, &ctx(), &mut rf);
        k.poll_relays(20, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), relay_state(&k)), (Some(Source::Ptt), tx14), "{end}");
        fwd(&mut k, &mut tx, &mut rf, 25, 50_000);
        k.tick(30, 500, 300_000, &mut tx, &mut rf);
        assert!(tx.drop(why, &mut rf), "{end}");
        k.arm_dropped();
        if ends_session {
            k.session_end();
        }
        assert_eq!(k.keyed(), None, "{end}");
        for t in 31..=60 {
            fwd(&mut k, &mut tx, &mut rf, t, 5_000);
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            assert_eq!(relay_state(&k), tx14, "{end}: no relay while RF is not gone ({t} ms)");
        }
        fwd(&mut k, &mut tx, &mut rf, 61, 999);
        k.poll_relays(61, &mut tx, &ctx(), &mut rf);
        assert_eq!(relay_state(&k), RX_7, "{end}: the receive state once RF is gone");
        assert_eq!(rf.relay_states.last(), Some(&RX_7), "{end}: given to the board");
        match end {
            "takeover" => {
                // The new owner's receive frequency: commanded at once (unkeyed, RF gone).
                k.rx_state_changed(RX_10, 70, &mut rf);
                assert_eq!(relay_state(&k), RX_10, "{end}: the new host's receive state");
            }
            "session end" | "link loss" => {
                // The same host restarts: armed again, PA enable set again; its next transmission
                // returns to the receive state kept, with no receive frequency given again.
                let v = tx.token() ^ ARM_MAGIC;
                let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
                assert_eq!(tx.write_tx_arm(v, &a, &mut rf), ArmOutcome::Armed);
                k.arm_confirmed(70);
                k.pa_enable(true, &mut tx, &mut rf);
                k.on_high_priority(hp(true), 90, &mut tx, &ctx(), &mut rf);
                k.poll_relays(100, &mut tx, &ctx(), &mut rf);
                assert_eq!((k.keyed(), relay_state(&k)), (Some(Source::Ptt), tx14), "{end}: the restart keys");
                k.on_high_priority(hp(false), 110, &mut tx, &ctx(), &mut rf);
                fwd(&mut k, &mut tx, &mut rf, 111, 0);
                k.poll_relays(111, &mut tx, &ctx(), &mut rf);
                assert_eq!(relay_state(&k), RX_7, "{end}: the receive state kept for the same host");
            }
            _ => {}
        }
    }
}

#[test]
fn a_retune_inside_one_tx_band_entry_while_keyed_recalls_no_atu_state_and_changes_none_t_a3_25() {
    // T-A3-25 (A3.9, 0103): a tuned state stored for 14 MHz is recalled at the PTT key; a retune
    // inside the same tx_band entry while keyed keeps the key, recalls nothing and changes no ATU
    // state.
    let (mut tx, mut k, mut rf) = atu_path();
    let at = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
    k.on_high_priority(at(14_100_000, false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
    rf.atu_word = 0x1234;
    rf.atu = Some(true);
    k.tick(20, 500, 300_000, &mut tx, &mut rf);
    assert_eq!((k.keyed(), k.atu_state(&tx), k.atu_mode(&tx), k.atu_stored()), (None, ATU_TUNED as u32, 1, Some(0x1234)), "tuned and stored");
    assert!(rf.recalls.is_empty(), "a tune cycle recalls nothing");
    k.on_high_priority(at(14_100_000, true), 100, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert_eq!(rf.recalls, [Some(0x1234)], "recalled at the key");
    let band = k.tx_band();
    k.on_high_priority(at(14_250_000, true), 110, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "the retune keeps the key");
    assert_eq!(k.tx_band(), band, "inside the same tx_band entry");
    assert_eq!(rf.recalls, [Some(0x1234)], "no recall at the retune");
    assert_eq!((k.atu_state(&tx), k.atu_mode(&tx), k.atu_stored()), (ATU_TUNED as u32, 1, Some(0x1234)), "no ATU state changed");
    assert_eq!(rf.log, ["key", "unkey", "key"], "the tune, then the PTT key; no unkey at the retune");
}

#[test]
fn an_rf_path_change_during_the_wait_of_an_edge_within_t_rf_off_after_an_unkey_refuses_it_and_it_never_keys_t_a3_30() {
    // T-A3-30 (A3.9a item 3): a PTT edge 2 ms after an unkey (guard t_rf_off 5 ms) waits for RF to
    // be gone; an RF-path change (an antenna or ATU change) during that wait refuses it, not
    // latched: it never keys. Control: without the change it keys once RF is gone.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
    for change in [false, true] {
        let (mut tx, mut k, mut rf) = keyed_through_relays(14_100_000);
        k.on_high_priority(hp(false), 20, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None);
        k.on_high_priority(hp(true), 22, &mut tx, &ctx(), &mut rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)), "change {change}: RF not gone, the edge waits");
        if change {
            assert_eq!(k.rf_path_change(&mut tx, &mut rf), Ok(()), "the change applies");
            assert_eq!(k.relay_wait(), None, "the edge refused");
        }
        let mut keyed_at = None;
        for t in 23..=80 {
            if t % 10 == 0 {
                k.on_high_priority(hp(true), t, &mut tx, &ctx(), &mut rf);
            }
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            if keyed_at.is_none() && k.keyed().is_some() {
                keyed_at = Some(t);
            }
        }
        if change {
            assert_eq!(keyed_at, None, "not latched: the held PTT never keys");
            assert_eq!(rf.log, ["key", "unkey"]);
        } else {
            assert_eq!(keyed_at, Some(25), "keyed once RF is gone (20 + 5 ms)");
        }
    }
}

#[test]
fn the_atu_tune_carrier_drive_is_given_before_the_key_and_before_the_tuners_first_step_t_a3_37() {
    // T-A3-37 (A3.4 rule 5, A3.9b item 3): the tune carrier's drive, held at a session limit
    // below the tune power, is given to the board before the key and so before RF, and before the
    // tuner's first step (where its relays first move, HIS-08).
    use crate::drive::{drive_cap, DriveMap};
    use crate::limits::ModeClass;
    let m = DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
    let want = drive_cap(Some(&m), 5_000, ModeClass::CwFm);
    assert!(want > 0 && want < 255, "the limit is below the tune power: {want}");
    let (mut tx, mut k, mut rf) = atu_path();
    k.drive_map = Some(m);
    k.tune_drive = 255;
    let c = KeyContext { limit_mw: 5_000, class: None, ..ctx() };
    k.on_high_priority(Requests { duc0: Some(word(7_100_000)), ..Default::default() }, 0, &mut tx, &c, &mut rf);
    rf.atu = Some(true);
    assert_eq!(k.atu_tune(1, 10, &mut tx, &c, &mut rf), Ok(AtuWrite::Started));
    assert_eq!(rf.log, ["key"]);
    assert_eq!(rf.drives, [(0, want)], "given once, while the log was empty: before the key");
    assert_eq!(rf.atu, Some(true), "the tuner has not stepped yet");
    // The first pass: the drive again, then the tuner's first step (here: tuned, unkey).
    k.tick(11, 500, 300_000, &mut tx, &mut rf);
    assert_eq!(rf.atu, None, "the first step taken");
    assert_eq!(rf.drives, [(0, want), (1, want)], "at the tune power held to the limit, before the step's unkey");
    assert_eq!(rf.log, ["key", "unkey"]);
}

#[test]
fn atu_tune_with_split_switches_to_the_tx_state_waits_t_settle_returns_to_the_receive_state_and_the_next_ptt_switches_again_t_a3_43() {
    // T-A3-43 (A3.9b items 2, 7; A3.9a items 1-4): DDC0 at 7.1 MHz (receive state RX_7), DUC0 at
    // 14.2 MHz. ATU_TUNE switches the RF path to the 14 MHz TX state and keys t_settle later; after
    // the cycle and RF gone the path returns to RX_7; the next PTT key switches to 14 MHz again.
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = atu_path();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    k.on_high_priority(hp(false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_7, "receiving on 7.1 MHz");
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
    assert_eq!((relay_state(&k), k.relay_wait()), (tx14, Some(Source::Atu)), "switched to the 14 MHz TX state");
    assert!(!rf.log.contains(&"key"));
    k.poll_relays(19, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "not before t_settle");
    k.poll_relays(20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Atu), "the tune carrier t_settle after the switch");
    // Tuned at 30: unkeyed; RF gone at 35 (guard 5 ms), then back to the 7 MHz receive state.
    rf.atu = Some(true);
    k.tick(30, 500, 300_000, &mut tx, &mut rf);
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::AtuEnded as u32));
    k.poll_relays(34, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), tx14, "no relay before RF is gone");
    k.poll_relays(35, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_7, "back to the 7 MHz state");
    // The next PTT key: to 14 MHz again, keyed t_settle later.
    k.on_high_priority(hp(true), 50, &mut tx, &ctx(), &mut rf);
    assert_eq!((relay_state(&k), k.relay_wait()), (tx14, Some(Source::Ptt)));
    k.poll_relays(59, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None);
    k.poll_relays(60, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert_eq!(rf.relay_states, [RX_7, tx14, RX_7, tx14], "each switch given once, in order");
}

#[test]
fn a_cwx_element_refused_while_pa_enable_is_0_inhibited_or_out_of_range_stops_the_keyer_and_only_a_new_closure_keys_t_a3_48() {
    // T-A3-48 (A3.1a, A3.4d): with break-in (hang delay 200 ms), a paddle closure while PA enable
    // is 0, while inhibited, or after a TX frequency outside the ranges does not key and the keyer
    // forms no element; the paddle held while the condition clears does not key (not latched); a
    // new closure keys.
    let supply = crate::limits::SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };
    let out = KeyContext { freq_in_range: false, ..ctx() };
    for case in ["PA enable 0", "inhibited", "out of range"] {
        let (mut tx, mut k, mut rf, t) = in_a_cw_gap(200);
        let hz = |t: u64| if case == "out of range" && t < 170 { 21_500_000 } else { 14_100_000 };
        let at = |t: u64, dot: bool| Requests { duc0: Some(word(hz(t))), ..cwx(dot, false) };
        match case {
            "PA enable 0" => {
                assert!(k.pa_enable(false, &mut tx, &mut rf));
                assert_eq!(reason(&k).0, UnkeyReason::PaDisabled as u32);
            }
            "inhibited" => {
                k.limits = crate::limits::Limits::new(Thresholds { supply: Some(supply), ..Thresholds::PENDING });
                k.on_sample(Sample { now_ms: t, supply_mv: Some(10_000), ..Default::default() }, false, &mut tx, &mut rf);
                assert_eq!(reason(&k), (UnkeyReason::Limit as u32, crate::limits::id::SUPPLY_VOLTAGE as u32));
                assert_ne!(k.limit_inhibit(), 0);
            }
            _ => {
                k.on_high_priority(at(t, false), t, &mut tx, &ctx(), &mut rf);
                assert_eq!(reason(&k), (UnkeyReason::Limit as u32, LIMIT_TX_FREQ_ID as u32));
            }
        }
        assert_eq!(k.keyed(), None, "{case}: unkeyed");
        let log = rf.log.len();
        // A closure at 160 (the key context as the board makes it: out of range while DUC0 is).
        let c = if case == "out of range" { out } else { ctx() };
        k.on_high_priority(at(160, true), 160, &mut tx, &c, &mut rf);
        assert_eq!(k.keyed(), None, "{case}: the element does not key");
        // The condition clears with the paddle held.
        let clear_by = match case {
            "PA enable 0" => {
                k.pa_enable(true, &mut tx, &mut rf);
                400
            }
            "inhibited" => 2_600,
            _ => 400,
        };
        for u in 161..clear_by {
            if u % 10 == 0 {
                k.on_high_priority(at(u, true), u, &mut tx, &ctx(), &mut rf);
            }
            if case == "inhibited" && u % 100 == 0 {
                k.on_sample(Sample { now_ms: u, supply_mv: Some(13_800), ..Default::default() }, false, &mut tx, &mut rf);
            }
            k.tick(u, 500, 300_000, &mut tx, &mut rf);
        }
        assert_eq!(k.limit_inhibit(), 0, "{case}: cleared");
        assert_eq!(k.keyed(), None, "{case}: the held paddle does not key");
        assert_eq!(rf.log.len(), log, "{case}: the keyer stopped: no key, no element ({:?})", &rf.log[log..]);
        // A new closure keys.
        drive(&mut k, &mut tx, &mut rf, clear_by, clear_by + 20, |u| at(u, false));
        drive(&mut k, &mut tx, &mut rf, clear_by + 20, clear_by + 40, |u| at(u, true));
        assert_eq!(k.keyed(), Some(Source::Cwx), "{case}: a new closure keys");
    }
}

#[test]
fn a_ddc0_change_in_a_cwx_hang_delay_keeps_it_and_its_receive_state_is_applied_after_it_t_a3_49() {
    // T-A3-49 (A3.4d, A3.9a items 3a, 4): with break-in (hang delay 200 ms), keyed by CWX through
    // the relays, a receive-frequency change alone in a gap between elements keeps the hang delay
    // (no unkey, the TX state stays) and its receive state is applied after it, once RF is gone.
    let tx14 = crate::relays::PathState::Tx(band_of(14_100_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.rx_state_changed(RX_7, 0, &mut rf);
    let req = |t: u64| Requests { duc0: Some(word(14_100_000)), ..cwx(t < 20, false) };
    let mut unkeyed_at = None;
    for t in 0..600u64 {
        if t % 10 == 0 {
            k.on_high_priority(req(t), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        if t == 200 {
            assert_eq!(k.keyed(), Some(Source::Cwx), "in the hang delay");
            assert!(k.cw.idle(), "a gap: no element on");
            k.rx_state_changed(RX_10, t, &mut rf);
            assert_eq!((k.keyed(), relay_state(&k)), (Some(Source::Cwx), tx14), "deferred; the hang delay goes on");
        }
        if k.keyed().is_some() {
            assert_ne!(relay_state(&k), RX_10, "{t} ms: no receive state while keyed");
        } else if t > 200 && unkeyed_at.is_none() {
            unkeyed_at = Some(t);
        }
    }
    let u = unkeyed_at.expect("the hang delay ends");
    assert_eq!(reason(&k).0, UnkeyReason::Released as u32, "ended by the hang delay, not by the DDC0 change");
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "one transmission");
    assert!(u > 200, "unkeyed at {u} ms");
    assert_eq!(relay_state(&k), RX_10, "applied after the hang delay, once RF is gone");
}

#[test]
fn a_tx_side_change_deferred_over_the_unkey_is_in_force_at_a_quick_re_key_and_ddc0_stays_deferred_t_a3_54() {
    // T-A3-54 (A3.9a items 3, 3a; B10.5b item 3): a DUC-specific packet (CW selected, break-in
    // clear) and a DDC0 change, both while keyed; a PTT edge right after the unkey: the deferred
    // DUC-specific settings are applied at the unkey, before the edge keys (the new transmission
    // is the keyer's, not DUC I&Q), the edge keys with the TX state, and DDC0 stays deferred to the
    // next unkey.
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_200_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    k.on_high_priority(hp(true), 20, &mut tx, &ctx(), &mut rf);
    k.poll_relays(30, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert!(k.duc_iq_in_use(), "the first transmission: DUC I&Q");
    let p = duc(CW | IAMBIC, 25, 0);
    let (new, _) = crate::cw::DucSettings::parse(&p);
    k.on_duc_specific(&p);
    k.rx_state_changed(RX_10, 40, &mut rf);
    assert_ne!(*k.duc(), new, "keyed: the DUC-specific settings wait");
    k.on_high_priority(hp(false), 50, &mut tx, &ctx(), &mut rf);
    assert_eq!(*k.duc(), new, "applied at the unkey");
    k.on_high_priority(hp(true), 51, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)), "the edge waits for RF gone");
    let mut keyed_at = None;
    for t in 52..=60 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_ne!(relay_state(&k), RX_10, "DDC0 still deferred ({t} ms)");
        if keyed_at.is_none() && k.keyed().is_some() {
            keyed_at = Some(t);
        }
    }
    assert_eq!(keyed_at, Some(55), "keyed once RF is gone, with the TX state");
    assert_eq!(relay_state(&k), tx14);
    assert_eq!(*k.duc(), new, "the key under the new settings");
    assert!(!k.duc_iq_in_use(), "CW selected, break-in clear: the keyer forms this transmission's RF");
    k.on_high_priority(hp(false), 100, &mut tx, &ctx(), &mut rf);
    k.poll_relays(105, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_10, "applied at the next unkey");
}

/// Relays with t_settle 20 ms (T-A3-56) and the given RF-gone mode, at a receive state.
fn relays_20(rf_gone: crate::relays::RfGoneBy) -> crate::relays::Relays {
    crate::relays::Relays::new(crate::relays::Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone }, crate::relays::PathState::Rx(0))
}

#[test]
fn a_cwx_edge_and_atu_tune_5_ms_after_a_waiting_ptt_edge_are_refused_not_latched_and_the_ptt_keys_after_the_settle_t_a3_56() {
    // T-A3-56 (A3.9a item 3; 0022 §87 item 4), break-in set, t_settle 20 ms: a PTT edge with a
    // DUC0 that needs another RF-path state waits; a CWX paddle edge and an ATU_TUNE write 5 ms
    // later are refused (KEYED for the write); the PTT keys after the settle; after the PTT ends,
    // neither the held paddle nor the write keys; a new paddle edge does.
    let (mut tx, mut k, mut rf) = atu_path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.set_relays(Some(relays_20(crate::relays::RfGoneBy::Guard { t_rf_off_us: 5_000 })));
    let hp = |ptt: bool, dot: bool| Requests { ptt, duc0: Some(word(14_100_000)), ..cwx(dot, false) };
    k.on_high_priority(hp(true, false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.relay_wait(), Some(Source::Ptt));
    assert!(!k.cwx_blocked);
    k.on_high_priority(hp(true, true), 5, &mut tx, &ctx(), &mut rf);
    assert!(k.cwx_blocked, "the CWX edge refused (keyed by another source)");
    assert_eq!(k.relay_wait(), Some(Source::Ptt), "the PTT edge waits on");
    assert_eq!(k.atu_tune(1, 5, &mut tx, &ctx(), &mut rf), Err(WriteReject::Keyed));
    k.poll_relays(19, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "not before t_settle");
    k.poll_relays(20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "the PTT keys after the settle");
    // PTT released at 100, the paddle held to 300.
    for t in 21..=300u64 {
        if t % 10 == 0 {
            k.on_high_priority(hp(t < 100, true), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::Released as u32));
    assert_eq!(k.atu_tune_in_force(), 0, "the write not latched");
    assert_ne!(k.atu_state(&tx), ATU_TUNING as u32);
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "the PTT key only: the held paddle not latched");
    // Control: a new paddle edge keys.
    k.on_high_priority(hp(false, false), 310, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(hp(false, true), 330, &mut tx, &ctx(), &mut rf);
    k.poll_relays(330, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx), "a new paddle edge keys");
}

#[test]
fn with_the_waiting_ptt_edge_refused_at_the_bound_the_held_cwx_bit_does_not_key_until_a_new_edge_t_a3_56() {
    // T-A3-56 (A3.9a item 3), the bound: forward power held above P_rf_off after an unkey, a PTT
    // edge for 21.2 MHz waits and is refused at t_rf_off + t_settle (40 + 20 ms); a CWX paddle
    // edge 5 ms after it was refused; the CWX bit still held keys nothing; a new edge keys.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.set_relays(Some(relays_20(crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 1_000, t_rf_off_us: 40_000 })));
    let hp = |hz: u64, ptt: bool, dot: bool| Requests { ptt, duc0: Some(word(hz)), ..cwx(dot, false) };
    let fwd = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, t: u64, mw: u32| {
        k.on_sample(Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() }, false, tx, rf);
    };
    // A first transmission on 14.1 MHz, then forward power held after its unkey.
    fwd(&mut k, &mut tx, &mut rf, 0, 0);
    k.on_high_priority(hp(14_100_000, true, false), 0, &mut tx, &ctx(), &mut rf);
    k.poll_relays(20, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    fwd(&mut k, &mut tx, &mut rf, 25, 50_000);
    k.on_high_priority(hp(14_100_000, false, false), 30, &mut tx, &ctx(), &mut rf);
    fwd(&mut k, &mut tx, &mut rf, 31, 5_000);
    k.on_high_priority(hp(21_200_000, true, false), 40, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.relay_wait(), Some(Source::Ptt), "RF not gone: the edge waits");
    k.on_high_priority(hp(21_200_000, true, true), 45, &mut tx, &ctx(), &mut rf);
    assert!(k.cwx_blocked, "the CWX edge refused");
    for t in 46..=100 {
        fwd(&mut k, &mut tx, &mut rf, t, 5_000);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.relay_wait(), Some(Source::Ptt), "{t} ms: within the bound");
    }
    fwd(&mut k, &mut tx, &mut rf, 101, 5_000);
    k.poll_relays(101, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), k.relay_wait()), (None, None), "refused at the bound, 40 + 60 ms + t_step 1 ms (the edge waits on the unkey; 0153)");
    // RF gone from 102; PTT released at 110, the paddle held to 300: nothing keys.
    for t in 102..=300u64 {
        fwd(&mut k, &mut tx, &mut rf, t, 0);
        if t % 10 == 0 {
            k.on_high_priority(hp(21_200_000, t < 110, true), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), None, "{t} ms: the held CWX bit does not key");
    }
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "the first transmission only");
    // Control: a new paddle edge keys.
    k.on_high_priority(hp(21_200_000, false, false), 310, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(hp(21_200_000, false, true), 330, &mut tx, &ctx(), &mut rf);
    for t in 330..=360 {
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!(k.keyed(), Some(Source::Cwx), "a new paddle edge keys");
}

#[test]
fn rf_injected_late_in_a_ptt_i_and_q_silence_is_rf_not_keyed_at_the_injection_with_ptt_still_set_t_a3_57() {
    // T-A3-57 (Table A3-2, A3.9a item 6): PTT keyed, the last non-zero I&Q sample at 100 ms, zeros
    // after it (no RF in the gap long after t_blank = 20 ms); RF injected at 300 ms, later than
    // t_blank after the last non-zero sample, is RF_NOT_KEYED at the first read with it, while PTT
    // stays set and the key path keyed.
    let th = Thresholds { rf_not_keyed: Some(RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 }), ..Thresholds::PENDING };
    let (mut tx, mut k, mut rf) = with_limits(th);
    let s = |t: u64, mw: u32| Sample { now_ms: t, fwd_mw: Some(mw), ..Default::default() };
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    for t in (10..=100).step_by(10) {
        assert_eq!(k.on_sample(s(t, 5_000), false, &mut tx, &mut rf).fault, None, "{t} ms: I&Q non-zero");
    }
    // The board on each read with the I&Q silent: commanded RF ended at the last non-zero sample.
    for t in (110..=290).step_by(10) {
        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
        k.iq_rf_ended(100);
        assert_eq!(k.on_sample(s(t, 50), true, &mut tx, &mut rf).fault, None, "{t} ms: no RF in the gap");
    }
    k.on_high_priority(ptt(true), 300, &mut tx, &ctx(), &mut rf);
    k.iq_rf_ended(100);
    assert_eq!(k.on_sample(s(300, 5_000), true, &mut tx, &mut rf).fault, Some(crate::fault::code::RF_NOT_KEYED), "at the read with the injected RF");
    assert_eq!(k.keyed(), Some(Source::Ptt), "PTT still set: the fault is the board's to enter");
}

#[test]
fn with_14_mhz_at_0_w_a_ptt_edge_at_14_2_mhz_moves_no_relay_and_keys_nothing_and_a_retune_there_unkeys_both_keeping_the_arm_t_a3_63() {
    // T-A3-63 (A3.1a, A3.9; 0084): a C-3 limit of 0 W on 14 MHz, set before the arm. A PTT edge at
    // 14.2 MHz does not key, commands no TX relay state and no key step (so no T/R relay, no SEND),
    // sets TX_STATE bit 3, and keeps the arm; keyed on 7.1 MHz, DUC0 to 14.2 MHz unkeys with reason
    // 4 and LIMIT_TX_FREQ, arm kept.
    use crate::relays::PathState;
    let mut tx = TxCore::new(1, &measured());
    let mut k = KeyPath::new();
    k.set_closed_bands(1 << band_of(14_200_000));
    k.set_band_limits([u32::MAX; TX_RANGES.len()]);
    k.set_relays(Some(relays()));
    let mut rf = Rf::default();
    k.pa_enable(true, &mut tx, &mut rf);
    let v = tx.token() ^ ARM_MAGIC;
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    assert_eq!(tx.write_tx_arm(v, &a, &mut rf), ArmOutcome::Armed);
    let hp = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
    // The key context as the board makes it (p2.rs key_ctx).
    let board = |k: &KeyPath, hz: u64| KeyContext { freq_in_range: k.state_of(hz).is_some(), ..ctx() };
    let c = board(&k, 14_200_000);
    assert!(!c.freq_in_range, "a band at 0 W is no transmit range");
    k.on_high_priority(hp(14_200_000, false), 0, &mut tx, &c, &mut rf);
    k.on_high_priority(hp(14_200_000, true), 20, &mut tx, &c, &mut rf);
    for t in 21..=60 {
        k.poll_relays(t, &mut tx, &c, &mut rf);
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
    }
    assert_eq!((k.keyed(), k.relay_wait()), (None, None), "no key, no wait");
    assert!(rf.log.is_empty(), "no key sequence: no T/R relay, no SEND ({:?})", rf.log);
    assert_eq!(relay_state(&k), PathState::Rx(0), "no relay moved");
    assert!(rf.relay_states.iter().all(|s| matches!(s, PathState::Rx(_))), "no TX state commanded: {:?}", rf.relay_states);
    assert_eq!(k.tx_state() & 0b1000, 0b1000, "TX_STATE bit 3");
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "the arm kept");
    // Keyed on 7.1 MHz, then DUC0 to 14.2 MHz.
    let c = board(&k, 7_100_000);
    k.on_high_priority(hp(7_100_000, false), 70, &mut tx, &c, &mut rf);
    k.on_high_priority(hp(7_100_000, true), 90, &mut tx, &c, &mut rf);
    k.poll_relays(100, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt));
    k.on_high_priority(hp(14_200_000, true), 110, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), None);
    assert_eq!(reason(&k), (UnkeyReason::Limit as u32, LIMIT_TX_FREQ_ID as u32));
    assert_eq!(rf.log, ["key", "unkey"]);
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "the arm kept");
}
#[test]
fn a_pa_temperature_at_t2_lowers_the_drive_to_the_p_temp_drive_and_it_lifts_with_the_hysteresis_an_swr_above_s1_to_the_p_swr_drive_t_a3_72() {
    // T-A3-72 (A3.4a; Table A3-2; 0086 point 4): while keyed, a PA temperature at or above T2
    // lowers the drive in force (the DAC code the keyer is given at every pass) to the drive
    // P-PWR-1 maps P_temp to; it stays there down to T2 minus the hysteresis and lifts below it.
    // A reflected power above S1 lowers it to the drive of P_swr, held to the end of the
    // transmission. A test map (not a measured one), L = 100 W, class CW/FM, host drive 255.
    let map = crate::drive::DriveMap::new(&[(0, 0), (255, 100_000)]).unwrap();
    let mut c = ctx();
    c.limit_mw = 100_000;
    c.class = Some(crate::limits::ModeClass::CwFm);
    let hp = |on: bool| Requests { duc0: Some(word(7_030_000)), drive: Some(255), ..ptt(on) };
    let temp = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { pa_temp: Some(temp), ..Thresholds::PENDING });
    k.drive_map = Some(map);
    k.on_high_priority(hp(true), 0, &mut tx, &c, &mut rf);
    assert_eq!((k.keyed(), k.drive_in_force()), (Some(Source::Ptt), 255), "keyed at full drive: the cap at the key does not act");
    let p_temp = map.max_drive_for(30_000);
    assert!(p_temp < 255 && map.power_mw(p_temp) <= 30_000 && map.power_mw(p_temp + 1) > 30_000, "{p_temp}");
    let t = |now: u64, mc: i32| Sample { now_ms: now, pa_temp_mc: Some(mc), ..Default::default() };
    for (now, mc, cap, want, why) in [
        (1u64, 69_999, None, 255u8, "below T2 (WARN only)"),
        (2, 70_000, Some(30_000), p_temp, "at T2: the P_temp drive"),
        (3, 67_000, Some(30_000), p_temp, "between T2 - hysteresis and T2: held"),
        (4, 65_000, Some(30_000), p_temp, "at T2 - hysteresis: held"),
        (5, 64_999, None, 255, "below T2 - hysteresis: lifted"),
        (6, 70_500, Some(30_000), p_temp, "at T2 again within the transmission"),
    ] {
        let r = k.on_sample(t(now, mc), false, &mut tx, &mut rf);
        assert_eq!((r.cap_mw, k.keyed(), k.drive_in_force()), (cap, Some(Source::Ptt), want), "{why}");
        // The keyer's DAC code at the next pass (M4 S2-3).
        k.tick(now, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(rf.drives.last().map(|d| d.1), Some(want), "{why}: the drive given to the keyer");
    }
    assert_eq!(k.limits.trips(), 0, "REDUCE is no trip");

    // SWR above S1 (2.19: 50 W forward, 7 W reflected): the P_swr drive, held when the reflected
    // power drops (to the end of the transmission); the next transmission starts uncapped.
    let swr = SwrLimits { s1_x1000: 2_000, s2_x1000: 3_000, p_min_mw: 1_000, p_swr_mw: 20_000 };
    let (mut tx, mut k, mut rf) = with_limits(Thresholds { swr: Some(swr), ..Thresholds::PENDING });
    k.drive_map = Some(map);
    let p_swr = map.max_drive_for(20_000);
    assert!(p_swr < p_temp && map.power_mw(p_swr) <= 20_000 && map.power_mw(p_swr + 1) > 20_000, "{p_swr}");
    let s = |now: u64, f: u32, r: u32| Sample { now_ms: now, fwd_mw: Some(f), rev_mw: Some(r), ..Default::default() };
    k.on_high_priority(hp(true), 0, &mut tx, &c, &mut rf);
    let r = k.on_sample(s(1, 50_000, 0), false, &mut tx, &mut rf);
    assert_eq!((r.cap_mw, k.drive_in_force()), (None, 255), "SWR 1: full drive");
    let r = k.on_sample(s(2, 50_000, 7_000), false, &mut tx, &mut rf);
    assert_eq!((r.cap_mw, k.keyed(), k.drive_in_force()), (Some(20_000), Some(Source::Ptt), p_swr), "above S1: the P_swr drive");
    k.tick(2, 500, 300_000, &mut tx, &mut rf);
    assert_eq!(rf.drives.last().map(|d| d.1), Some(p_swr));
    let r = k.on_sample(s(3, 50_000, 0), false, &mut tx, &mut rf);
    assert_eq!((r.cap_mw, k.drive_in_force()), (Some(20_000), p_swr), "held to the end of the transmission");
    k.on_high_priority(hp(false), 20, &mut tx, &c, &mut rf);
    k.on_high_priority(hp(true), 40, &mut tx, &c, &mut rf);
    let r = k.on_sample(s(41, 50_000, 0), false, &mut tx, &mut rf);
    assert_eq!((r.cap_mw, k.keyed(), k.drive_in_force()), (None, Some(Source::Ptt), 255), "the next transmission: uncapped");
}

/// What the T-A3-76 run below has seen so far.
#[derive(Default)]
struct RetuneSeen {
    last_unkey: Option<u64>,
    last_relay: Option<u64>,
    keys: u32,
    unkeys: u32,
    relay_moves: u32,
}

/// Judge one call at `t` (ms) by what it gave the keyer: `before` is the keyer's log length, its
/// relay-state count and the source keyed, taken just before the call; `hz` the DUC0 in force.
fn judge_call(k: &KeyPath, rf: &Rf, before: (usize, usize, Option<Source>), t: u64, hz: u64, seen: &mut RetuneSeen) {
    let (log0, rel0, keyed0) = before;
    let new = &rf.log[log0..];
    let (keyed, unkeyed) = (new.contains(&"key"), new.contains(&"unkey"));
    if rf.relay_states.len() > rel0 {
        // A3.9a items 1 and 4: no relay write while SEND is asserted, nor in the call that keys
        // or unkeys, nor before t_rf_off (5 ms) after the last unkey.
        assert_eq!((keyed0, k.keyed()), (None, None), "t {t}: a relay write while keyed");
        assert!(!keyed && !unkeyed, "t {t}: a relay write in the call of a key or an unkey: {new:?}");
        if let Some(u) = seen.last_unkey {
            assert!(t >= u + 5, "t {t}: a relay write {} ms after the unkey at {u}, before t_rf_off", t - u);
        }
        seen.last_relay = Some(t);
        seen.relay_moves += (rf.relay_states.len() - rel0) as u32;
    }
    if unkeyed {
        assert!(keyed0.is_some() && k.keyed().is_none(), "t {t}: an unkey that ended no transmission");
        seen.last_unkey = Some(t);
        seen.unkeys += 1;
    }
    if keyed {
        // A3.9a item 3: SEND only with the TX state of DUC0's band in place, t_settle (10 ms)
        // after the last relay write and RF of the last transmission gone (t_rf_off).
        assert_eq!(k.keyed(), Some(Source::Ptt), "t {t}");
        assert_eq!(rf.relay_states.last(), Some(&crate::relays::PathState::Tx(band_of(hz))), "t {t}: keyed in another state");
        assert_eq!(relay_state(k), crate::relays::PathState::Tx(band_of(hz)), "t {t}");
        if let Some(r) = seen.last_relay {
            assert!(t >= r + 10, "t {t}: keyed {} ms after the relay write at {r}, before t_settle", t - r);
        }
        if let Some(u) = seen.last_unkey {
            assert!(t >= u + 5, "t {t}: keyed {} ms after the unkey at {u}, before t_rf_off", t - u);
        }
        seen.keys += 1;
    }
}

#[test]
fn over_1000_random_retunes_no_relay_moves_while_keyed_and_every_key_follows_release_t_rf_off_relays_t_settle_t_a3_76() {
    // T-A3-76, its host part (A3.9a items 1, 3, 4; P-RF-2 and P-RF-3 simulated by relays():
    // t_settle 10 ms, RF gone by a 5 ms guard t_rf_off): 1000 retunes of DUC0 to a random
    // frequency inside a random tx_band entry, PTT held or released at random, a DDC0 change now
    // and then; High Priority every 10 ms, the relays polled and the key path ticked every ms.
    // Every call is judged by judge_call: over a band change SEND is released, then t_rf_off,
    // then the relays, then t_settle, then SEND; no relay write while SEND is asserted. A seeded
    // xorshift, so a failure repeats.
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut seen = RetuneSeen::default();
    let (mut hz, mut t, mut band_changes_keyed) = (14_100_000u64, 0u64, 0u32);
    for _ in 0..1000 {
        // Inside the range, 1 Hz off each end (the phase word's rounding stays inside).
        let range = TX_RANGES[next(TX_RANGES.len() as u64) as usize];
        let new_hz = range.0 as u64 + 1 + next((range.1 - range.0) as u64 - 1);
        if k.keyed().is_some() && band_of(new_hz) != band_of(hz) {
            band_changes_keyed += 1;
        }
        hz = new_hz;
        let ptt_on = next(2) == 0;
        let rx = if next(3) == 0 { Some(crate::relays::PathState::Rx(next(4) as u16)) } else { None };
        let until = t + 10 * (1 + next(5));
        while t < until {
            if let (Some(state), true) = (rx, t % 10 == 5) {
                let before = (rf.log.len(), rf.relay_states.len(), k.keyed());
                k.rx_state_changed(state, t, &mut rf);
                judge_call(&k, &rf, before, t, hz, &mut seen);
            }
            if t % 10 == 0 {
                let before = (rf.log.len(), rf.relay_states.len(), k.keyed());
                k.on_high_priority(Requests { ptt: ptt_on, duc0: Some(word(hz)), ..Default::default() }, t, &mut tx, &ctx(), &mut rf);
                judge_call(&k, &rf, before, t, hz, &mut seen);
            }
            let before = (rf.log.len(), rf.relay_states.len(), k.keyed());
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
            judge_call(&k, &rf, before, t, hz, &mut seen);
            let before = (rf.log.len(), rf.relay_states.len(), k.keyed());
            k.tick(t, 500, 300_000, &mut tx, &mut rf);
            judge_call(&k, &rf, before, t, hz, &mut seen);
            t += 1;
        }
    }
    // Positive controls: the run keyed, unkeyed and moved the relays many times, and changed
    // band while keyed many times, so every assert of judge_call was reached.
    assert!(seen.keys >= 50 && seen.unkeys >= 50, "keys {} unkeys {}", seen.keys, seen.unkeys);
    assert!(seen.relay_moves >= 100, "relay moves {}", seen.relay_moves);
    assert!(band_changes_keyed >= 20, "band changes while keyed {band_changes_keyed}");
}

#[test]
fn after_a_failed_or_aborted_tune_the_rf_path_returns_to_the_rx_state_once_rf_is_gone_and_nothing_is_stored_t_b10_30() {
    // T-B10-30 (A3.9b item 7; A3.9a items 1, 4): a tune cycle through the relays (t_settle 10 ms,
    // guard 5 ms) on 14.1 MHz with the receive state RX_7 in force, ending failed or aborted: the
    // relays hold the TX state at the unkey and return to RX_7 once RF is gone (the guard);
    // nothing is stored for 14 MHz; ATU_STATE 4. (The ATU's own state after the cycle is
    // where the ATU stores states, HIS-08: the reference model's.)
    for abort in [false, true] {
        let (mut tx, mut k, mut rf) = atu_path();
        k.set_relays(Some(relays()));
        k.rx_state_changed(RX_7, 0, &mut rf);
        k.poll_relays(1, &mut tx, &ctx(), &mut rf);
        assert_eq!(relay_state(&k), RX_7);
        k.on_high_priority(Requests { duc0: Some(word(14_100_000)), ..Default::default() }, 10, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, 20, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(14_100_000)), "TX state before RF");
        for t in 21..=40 {
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        }
        assert_eq!(k.keyed(), Some(Source::Atu), "abort {abort}: the cycle keyed");
        rf.atu_word = 0x77;
        if abort {
            assert_eq!(k.atu_tune(0, 50, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
        } else {
            rf.atu = Some(false);
            k.tick(50, 500, 300_000, &mut tx, &mut rf);
        }
        assert_eq!((k.keyed(), k.atu_state(&tx)), (None, ATU_FAILED as u32), "abort {abort}: ended, 4");
        assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(14_100_000)), "abort {abort}: no relay at the unkey");
        k.poll_relays(54, &mut tx, &ctx(), &mut rf);
        assert_eq!(relay_state(&k), crate::relays::PathState::Tx(band_of(14_100_000)), "abort {abort}: RF not yet gone");
        for t in 55..=70 {
            k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        }
        assert_eq!(relay_state(&k), RX_7, "abort {abort}: back to the receive state once RF is gone");
        assert_eq!(k.atu_stored(), None, "abort {abort}: nothing stored for 14 MHz");
        // A TX request still keys, with no stored state to recall (bypass).
        let n = rf.recalls.len();
        k.on_high_priority(Requests { ptt: true, duc0: Some(word(14_100_000)), ..Default::default() }, 3_000, &mut tx, &ctx(), &mut rf);
        k.poll_relays(3_020, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "abort {abort}: a TX request keys");
        assert_eq!(rf.recalls[n..], [None], "abort {abort}: bypass");
    }
}

#[cfg(feature = "measurement")]
#[test]
fn with_record_tx_bit_4_at_0_a_held_ptt_or_paddle_is_not_latched_when_the_flag_lifts_it_t_b10_42() {
    // T-B10-42 (B10.2 item 3; record tx bit 4 = 0): PTT and CWX key nothing (the arm is refused
    // NOT_CALIBRATED) and are not latched: the only lift, the measurement flag (0105), lets the
    // arm through, and the bits still held from before key nothing; a new PTT edge keys.
    let mut tx = TxCore::new(1, &MEASURED);
    assert!(!tx.calibrated());
    let mut k = KeyPath::new();
    k.set_closed_bands(0);
    k.set_band_limits([u32::MAX; TX_RANGES.len()]);
    let mut rf = Rf::default();
    k.pa_enable(true, &mut tx, &mut rf);
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 0));
    let held = |_| Requests { ptt: true, ..cwx(true, false) };
    drive(&mut k, &mut tx, &mut rf, 0, 100, held);
    assert_eq!(k.keyed(), None, "bit 4 = 0: nothing keys");
    let arm_ok = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    let v = tx.token() ^ ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm_ok, &mut rf), ArmOutcome::Rejected(crate::tx::Refusal::NotCalibrated));
    assert!(tx.set_measurement(true));
    k.set_measurement(Some((5_000, 25)));
    let v = tx.token() ^ ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm_ok, &mut rf), ArmOutcome::Armed);
    k.arm_confirmed(100);
    drive(&mut k, &mut tx, &mut rf, 100, 400, held);
    assert_eq!(k.keyed(), None, "the bits held from before: not latched");
    assert!(!rf.log.contains(&"key"), "{:?}", rf.log);
    k.on_duc_specific(&duc(IAMBIC, 20, 0));
    drive(&mut k, &mut tx, &mut rf, 400, 450, |_| ptt(false));
    drive(&mut k, &mut tx, &mut rf, 450, 470, |_| ptt(true));
    assert_eq!(k.keyed(), Some(Source::Ptt), "a new edge keys");
}

#[test]
fn with_cw_selected_a_ptt_transmission_keeps_the_tx_state_between_elements_and_returns_to_receive_once_rf_is_gone_t_b10_34() {
    // T-B10-34 (2), (7) (B10.5b; A3.9a items 1, 4): break-in clear, CW selected, DDC0's receive
    // state RX_7, relays with t_settle 10 ms and a 5 ms guard. A PTT edge switches to the 14 MHz
    // TX state and keys one t_settle later with no element; CWX elements form RF and the TX
    // state holds between them; at the PTT release the transmission unkeys, no relay moves before
    // RF is gone, then the path returns to RX_7.
    let tx14 = crate::relays::PathState::Tx(band_of(14_200_000));
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
    k.set_relays(Some(relays()));
    k.rx_state_changed(RX_7, 0, &mut rf);
    assert_eq!(relay_state(&k), RX_7);
    let hp = |ptt: bool, dot: bool| Requests { ptt, duc0: Some(word(14_200_000)), ..cwx(dot, false) };
    k.on_high_priority(hp(true, false), 20, &mut tx, &ctx(), &mut rf);
    k.poll_relays(30, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), relay_state(&k)), (Some(Source::Ptt), tx14), "keyed t_settle after the edge");
    assert_eq!(rf.log, ["key"], "no RF before an element");
    for t in 31..200u64 {
        if t % 10 == 0 {
            k.on_high_priority(hp(true, (40..140).contains(&t)), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
        assert_eq!(relay_state(&k), tx14, "{t}: the TX state between elements");
    }
    assert!(rf.log.contains(&"on") && rf.log.contains(&"off"), "elements formed RF: {:?}", rf.log);
    assert!(!rf.log.contains(&"unkey"), "no unkey between elements");
    k.on_high_priority(hp(false, false), 200, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), reason(&k).0), (None, UnkeyReason::Released as u32));
    k.poll_relays(204, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), tx14, "no relay before RF is gone");
    k.poll_relays(205, &mut tx, &ctx(), &mut rf);
    assert_eq!(relay_state(&k), RX_7, "back to receive once RF is gone");
}

#[test]
fn a_key_whose_only_relay_movement_is_the_t_r_side_is_not_held_by_the_relay_wait_and_keys_when_item_4_ends_t_a3_35() {
    // T-A3-35 (A3.9a items 3, 4): with the RF path already in the TX state for the band (keyed
    // before, RF gone, no receive state to return to), a new PTT edge moves no relay of the path,
    // so it enters no wait for the relays (item 3); the board's key sequence starts at the edge
    // (Keyer::key) and the key lands when that sequence ends (item 4, whose own settle covers the
    // T/R relays and the RX attenuator: keyseq::key_settle_us, tested in keyseq.rs), here two
    // passes later, not one t_settle (10 ms) on top.
    let (mut tx, mut k, mut rf) = path();
    k.set_relays(Some(relays()));
    let hp = |on: bool| Requests { ptt: on, duc0: Some(word(14_100_000)), ..Default::default() };
    let tx14 = crate::relays::PathState::Tx(band_of(14_100_000));
    k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
    k.poll_relays(10, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "the first key switched the path and waited t_settle");
    k.on_high_priority(hp(false), 20, &mut tx, &ctx(), &mut rf);
    k.poll_relays(25, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.keyed(), relay_state(&k)), (None, tx14), "unkeyed, RF gone, the path still in the TX state");
    let switches = rf.relay_states.len();
    let keys = |rf: &Rf| rf.log.iter().filter(|s| **s == "key").count();
    let before = keys(&rf);
    // The edge at 40: no relay wait, the board's sequence starts at once and is under way for
    // two passes (its settle), then keyed.
    rf.pending = 2;
    k.on_high_priority(hp(true), 40, &mut tx, &ctx(), &mut rf);
    assert_eq!((k.relay_wait(), k.keyed()), (None, None), "item 3: no wait; item 4 under way");
    assert_eq!(keys(&rf), before + 1, "the key sequence started at the edge");
    k.poll_relays(41, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "item 4 still under way");
    k.poll_relays(42, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "keyed when item 4 ends, 2 ms after the edge, not t_settle later");
    assert_eq!(rf.relay_states.len(), switches, "no relay of the RF path commanded for this key");
}

#[test]
fn a_cwx_dot_released_before_its_key_lands_is_not_keyed_and_one_held_until_then_is_t_a3_51_emu() {
    // Split by wait (B10.5a item 4, spec 6775dca2): A3.9a item 3 (the relays' t_settle) keys
    // only a request still held at its end; A3.9a item 4 (the key sequence), once started, sends
    // an iambic first element whole (a_press_released_inside_the_key_sequence_gives_its_whole_
    // first_element_t_b10_51 in keypath.rs); a straight key's press released before RF sends
    // nothing in either wait.
    // emu's T-A3-51 on 3e99a61f-emu-keys: break-in, iambic, 20 wpm; one CWX dot held 20 ms was
    // never keyed. B10.5a: the TX request is asserted while bit [0] and a paddle bit are 1, and
    // its 0→1 edge is the key edge of A3.1a; a key that must wait (A3.9a item 3, the relays'
    // t_settle; item 4, the board's sequence) goes ahead only if the request is still held when
    // the wait ends. A dot shorter than the key latency is therefore not keyed; one held until
    // the key lands is, and the keyer then forms the element.
    let hp = |dot: bool| Requests { duc0: Some(word(14_100_000)), ..cwx(dot, false) };
    // Item 3: the path must switch to the 14 MHz TX state, t_settle 20 ms.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.set_relays(Some(relays_20(crate::relays::RfGoneBy::Guard { t_rf_off_us: 5_000 })));
    k.on_high_priority(hp(true), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.relay_wait(), Some(Source::Cwx), "the dot's edge waits for the relays");
    k.on_high_priority(hp(false), 15, &mut tx, &ctx(), &mut rf);
    for t in 16..=40u64 {
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert_eq!(k.keyed(), None, "released at 15 ms, before t_settle: never keyed");
    assert!(!rf.log.contains(&"key"));
    // Held until the wait ends: keyed at t_settle, and the keyer forms the dot.
    k.on_high_priority(hp(true), 50, &mut tx, &ctx(), &mut rf);
    for t in 51..=200u64 {
        if t % 10 == 0 {
            k.on_high_priority(hp(t < 80), t, &mut tx, &ctx(), &mut rf);
        }
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        k.poll_relays(t, &mut tx, &ctx(), &mut rf);
    }
    assert!(rf.log.contains(&"key"), "a dot held past the key's latency is keyed");
    assert!(rf.log.contains(&"on"), "and the keyer forms its element");
    // Item 4 alone, the path already in the TX state and the board's key sequence under way for
    // two passes. Iambic: the dot released meanwhile is kept and keyed whole (spec 6775dca2).
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    rf.pending = 2;
    k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "under way on the board");
    k.on_high_priority(cwx(false, false), 1, &mut tx, &ctx(), &mut rf);
    k.poll_relays(2, &mut tx, &ctx(), &mut rf);
    k.poll_relays(3, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx), "iambic: kept through item 4 and keyed");
    // A straight key: the press released while under way sends nothing, given up.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN, 20, 200));
    rf.pending = 2;
    k.on_high_priority(cwx(true, false), 0, &mut tx, &ctx(), &mut rf);
    k.on_high_priority(cwx(false, false), 1, &mut tx, &ctx(), &mut rf);
    k.poll_relays(2, &mut tx, &ctx(), &mut rf);
    k.poll_relays(3, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), None, "straight key released while under way: given up");
    assert_eq!(rf.log.iter().filter(|e| **e == "key").count(), 1, "the sequence started once and was given up");
}
