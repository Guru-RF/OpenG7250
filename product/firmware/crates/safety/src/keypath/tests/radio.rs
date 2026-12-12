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
// t_settle 10 ms, guard t_rf_off 5 ms). They run now through KeyPath::set_relays; the board has
// no set_relays caller yet, so on the radio they wait for M4 step 3 and P-RF-1..3.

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
