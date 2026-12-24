// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the radio-target M3 tests (analysis/m3-evidence.md section 3; PLAN 23): the
//! TX core's part. A child of tx.rs's `mod tests`, using its helpers.

use super::*;

/// Every drop event of Table A3-1 the core takes.
const ALL: [DropReason; 11] = [
    DropReason::HostDisarm,
    DropReason::RunCleared,
    DropReason::Watchdog,
    DropReason::Takeover,
    DropReason::Reset,
    DropReason::Fault,
    DropReason::LinkDown,
    DropReason::SessionChanged,
    DropReason::LevelChange,
    DropReason::Maintenance,
    DropReason::Rediscovery,
];

#[test]
fn each_drop_event_while_keyed_unkeys_first_disarms_issues_a_new_token_and_reports_its_reason_t_a3_01() {
    // T-A3-01 (A3.2, Table A3-1): each drop event while armed and keyed unkeys first, then
    // disarms; a new token is issued; TX_ARM_STATE [23:16] carries the reason; the next TX
    // request is refused until a new arm.
    for r in ALL {
        let mut c = armed_core(false);
        assert!(c.tx_request(Source::Ptt, &key_ctx()).is_ok(), "{r:?}: keyed");
        let t0 = c.token();
        let mut rf = Rf::default();
        assert!(c.drop(r, &mut rf), "{r:?}: pushed");
        assert_eq!(rf.log, ["unkey"], "{r:?}: unkeyed, once");
        assert_eq!((c.state(), c.keyed()), (ArmState::Disarmed, None), "{r:?}");
        assert_ne!(c.token(), t0, "{r:?}: a new token");
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, r as u32, "{r:?}: the reason");
        assert_eq!(c.arm_state_reg() & 0xF, 0, "{r:?}: disarmed");
        assert!(matches!(c.tx_request(Source::Ptt, &key_ctx()), Err(Refusal::Arm(ArmReject::NotRunning))), "{r:?}: no key until a new arm");
    }
}

#[test]
fn each_drop_event_while_armed_but_not_keyed_disarms_without_a_second_unkey_and_the_codes_are_table_a3_1s() {
    // The same unkeyed: the unkey call is the safe-state assertion (A3.2 "unkey first" holds
    // trivially), and the reason codes are Table A3-1's numbers.
    let codes: std::vec::Vec<u32> = ALL.iter().map(|r| *r as u32).collect();
    assert_eq!(codes, [1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12]);
    for r in ALL {
        let mut c = armed_core(false);
        let mut rf = Rf::default();
        assert!(c.drop(r, &mut rf), "{r:?}");
        assert_eq!(c.state(), ArmState::Disarmed);
        assert_eq!((c.arm_state_reg() >> 16) & 0xFF, r as u32);
    }
}

#[test]
fn an_arm_during_maintenance_is_refused_with_maintenance_in_its_place_in_the_order_t_a1_24_t_a1_40() {
    // A1.8 (T-A1-24, -40): during an unconfirmed trial boot or an update, an arm is MAINTENANCE
    // (8); after it, accepted. In the order of B10.2 item 3: after LEVEL_NOT_ACTIVE, before
    // NO_MODE_CLASS.
    let m = test_measured(false);
    let mut c = TxCore::new(1, &m);
    let v = c.token() ^ ARM_MAGIC;
    let maint = ArmContext { maintenance: true, ..ok_ctx() };
    assert_eq!(c.write_tx_arm(v, &maint, &mut Rf::default()), ArmOutcome::Rejected(Refusal::Arm(ArmReject::Maintenance)));
    assert_eq!((c.arm_state_reg() & 0xF, c.arm_state_reg() >> 8 & 0xFF), (0, ArmReject::Maintenance as u32));
    // Before NO_MODE_CLASS, after LEVEL_NOT_ACTIVE.
    let both = ArmContext { maintenance: true, mode_class_declared: false, ..ok_ctx() };
    assert_eq!(c.write_tx_arm(v, &both, &mut Rf::default()), ArmOutcome::Rejected(Refusal::Arm(ArmReject::Maintenance)));
    let level = ArmContext { maintenance: true, level1_active: false, ..ok_ctx() };
    assert_eq!(c.write_tx_arm(v, &level, &mut Rf::default()), ArmOutcome::Rejected(Refusal::Arm(ArmReject::LevelNotActive)));
    // Confirmed (maintenance over): accepted.
    assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut Rf::default()), ArmOutcome::Armed);
}


#[test]
fn drop_events_while_not_armed_change_no_field_of_tx_arm_state_and_a_session_end_issues_only_a_new_token_t_a3_47() {
    // T-A3-47 (A3.2 "Drop events while not armed", A3.6): not armed, with every field of
    // TX_ARM_STATE set (a host disarm, then a refused arm): TX_ARM = 0 and a C-3 change
    // (MAINTENANCE) change no field and issue no token; the session-ending events (the watchdog
    // stop, RUN_CLEARED: the drop, then the session end) change no field but issue a new token.
    let mut c = armed_core(false);
    let mut rf = Rf::default();
    assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
    let v = c.token() ^ ARM_MAGIC;
    assert_eq!(c.write_tx_arm(v, &ArmContext { run: false, ..ok_ctx() }, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::NotRunning)));
    let reg = c.arm_state_reg();
    assert_eq!((reg & 0xF, reg >> 8 & 0xFF, reg >> 16 & 0xFF), (0, ArmReject::NotRunning as u32, DropReason::HostDisarm as u32), "every field set");
    let log = rf.log.len();
    // Not session-ending: nothing at all.
    let t0 = c.token();
    assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
    assert_eq!((c.token(), c.arm_state_reg()), (t0, reg), "TX_ARM = 0");
    assert!(!c.drop(DropReason::Maintenance, &mut rf), "nothing to push");
    assert_eq!((c.token(), c.arm_state_reg()), (t0, reg), "a C-3 change");
    // Session-ending: no field, but a new token at the session end.
    for r in [DropReason::Watchdog, DropReason::RunCleared] {
        let t = c.token();
        assert!(!c.drop(r, &mut rf), "{r:?}");
        assert_eq!((c.token(), c.arm_state_reg()), (t, reg), "{r:?}: the drop changes nothing");
        c.session_end(&mut rf);
        assert_ne!(c.token(), t, "{r:?}: a new token at the session end");
        assert_eq!(c.arm_state_reg(), reg, "{r:?}: no field of TX_ARM_STATE");
    }
    assert_eq!(rf.log.len(), log, "nothing was keyed, nothing unkeyed");
}
