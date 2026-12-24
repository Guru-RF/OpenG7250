// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the M4 tests of Annex X3 (T-B10; spec analysis/m4-test-needs.md): the TX core's
//! arm level, on a simulated complete calibration set. A child of tx.rs's `mod tests`, using its
//! helpers. What a host test cannot judge (SEND, the pins, the time course) stays the emulator's
//! and the radio's.

use super::*;

/// The generation, `TX_ARM_STATE` [31:24].
fn generation(c: &TxCore) -> u32 {
    c.arm_state_reg() >> 24
}

#[test]
fn a_correct_arm_is_confirmed_with_a_new_generation_and_any_other_value_is_rejected_t_b10_02() {
    // T-B10-02 (B10): `token XOR ARM_MAGIC` arms, TX_ARM_STATE reads armed with a new generation;
    // any other non-zero value is BAD_TOKEN and changes neither state nor generation.
    let mut c = TxCore::new(1, &test_measured(false));
    let mut rf = Rf::default();
    let t = c.token();
    for wrong in [t, ARM_MAGIC, t ^ ARM_MAGIC ^ 1, t ^ ARM_MAGIC ^ 0x8000_0000, 0xFFFF_FFFF] {
        assert_eq!(c.write_tx_arm(wrong, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)), "{wrong:#x}");
        assert_eq!((c.state(), c.arm_state_reg() >> 8 & 0xFF, generation(&c)), (ArmState::Disarmed, ArmReject::BadToken as u32, 0));
    }
    assert_eq!(c.write_tx_arm(t ^ ARM_MAGIC, &ok_ctx(), &mut rf), ArmOutcome::Armed);
    assert_eq!((c.arm_state_reg() & 0xF, generation(&c)), (ArmState::Armed as u32, 1));
    assert_eq!(c.arm_state_reg() >> 8 & 0xFF, 0, "the reject reason clears with the arm");
    // Every later arm, after a disarm, is a new generation again.
    for g in 2..5 {
        assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
        let v = c.token() ^ ARM_MAGIC;
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Armed);
        assert_eq!(generation(&c), g);
    }
}

#[test]
fn each_arm_precondition_of_b10_2_item_3_rejects_with_its_own_reason_in_order_t_b10_03() {
    // T-B10-03 (B10.2 item 3; Table B8-3): each precondition violated alone rejects with its
    // reason in TX_ARM_STATE [15:8], disarmed, no new generation; violated together with every
    // later one, it is still its own reason that is given (the order of B10.2).
    type Breaks = fn(&mut ArmContext);
    let order: [(Breaks, ArmReject); 8] = [
        (|a| a.run = false, ArmReject::NotRunning),
        (|a| a.watchdog_ok = false, ArmReject::WatchdogDisabled),
        (|a| a.in_fault = true, ArmReject::InFault),
        (|a| a.inhibit = true, ArmReject::Inhibited),
        (|a| a.ptt_bit = true, ArmReject::PttActive),
        (|a| a.level1_active = false, ArmReject::LevelNotActive),
        (|a| a.maintenance = true, ArmReject::Maintenance),
        (|a| a.mode_class_declared = false, ArmReject::NoModeClass),
    ];
    let mut rf = Rf::default();
    for (i, (brk, why)) in order.iter().enumerate() {
        let mut c = TxCore::new(1, &test_measured(false));
        let v = c.token() ^ ARM_MAGIC;
        let mut alone = ok_ctx();
        brk(&mut alone);
        assert_eq!(c.write_tx_arm(v, &alone, &mut rf), ArmOutcome::Rejected(Refusal::Arm(*why)), "{why:?} alone");
        assert_eq!((c.state(), c.arm_state_reg() >> 8 & 0xFF, generation(&c)), (ArmState::Disarmed, *why as u32, 0), "{why:?}");
        let mut with_later = alone;
        for (later, _) in &order[i + 1..] {
            later(&mut with_later);
        }
        assert_eq!(c.write_tx_arm(v, &with_later, &mut rf), ArmOutcome::Rejected(Refusal::Arm(*why)), "{why:?} before the later ones");
    }
    // After them: TX not implemented (11), then not calibrated (12); and a wrong token (10)
    // before any of them.
    let mut b = TxCore::new(1, &test_measured(false)).not_implemented();
    let v = b.token() ^ ARM_MAGIC;
    assert_eq!(b.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::TxNotImplemented)));
    let mut u = TxCore::new(1, &MEASURED);
    let v = u.token() ^ ARM_MAGIC;
    assert_eq!(u.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::NotCalibrated));
    assert_eq!(u.arm_state_reg() >> 8 & 0xFF, 12);
    let all_bad = ArmContext { ptt_bit: true, ..Default::default() };
    assert_eq!(u.write_tx_arm(v ^ 1, &all_bad, &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)), "the token first");
    assert!(rf.log.is_empty(), "a rejected arm touches nothing");
}

#[test]
fn a_stale_token_from_an_earlier_arm_or_session_does_not_arm_t_b10_05() {
    // T-B10-05 (B10): the value of an earlier token, after a disarm, a drop or a session end,
    // gets BAD_TOKEN; the token in force arms.
    let mut rf = Rf::default();
    let mut c = TxCore::new(1, &test_measured(false));
    let first = c.token() ^ ARM_MAGIC;
    assert_eq!(c.write_tx_arm(first, &ok_ctx(), &mut rf), ArmOutcome::Armed);
    // A host disarm: the earlier arm's value no longer arms.
    assert_eq!(c.write_tx_arm(0, &ok_ctx(), &mut rf), ArmOutcome::Disarmed);
    assert_eq!(c.write_tx_arm(first, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)));
    // A session end while not armed (a new token, A3.2): the token of the ended session is stale.
    let before_end = c.token() ^ ARM_MAGIC;
    c.session_end(&mut rf);
    assert_eq!(c.write_tx_arm(before_end, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)));
    // A drop event while armed: the arm's own value is stale afterwards.
    let v = c.token() ^ ARM_MAGIC;
    assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Armed);
    c.drop(DropReason::Watchdog, &mut rf);
    assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::BadToken)));
    assert_eq!(c.state(), ArmState::Disarmed);
    // The token in force arms.
    let now = c.token() ^ ARM_MAGIC;
    assert_eq!(c.write_tx_arm(now, &ok_ctx(), &mut rf), ArmOutcome::Armed);
}

#[test]
fn a_repeated_correct_arm_while_armed_is_answered_and_keeps_the_generation_t_b10_20() {
    // T-B10-20 (B10): the same correct value again while armed is a no-op: still armed, the same
    // generation and token, nothing unkeyed, also while keyed.
    let mut c = armed_core(false);
    let mut rf = Rf::default();
    let (v, g, t) = (c.token() ^ ARM_MAGIC, generation(&c), c.token());
    for _ in 0..3 {
        assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::NoOp);
        assert_eq!((c.state(), generation(&c), c.token()), (ArmState::Armed, g, t));
    }
    assert!(c.tx_request(Source::Ptt, &key_ctx()).is_ok());
    assert_eq!(c.write_tx_arm(v, &ok_ctx(), &mut rf), ArmOutcome::NoOp);
    assert_eq!((c.keyed(), generation(&c)), (Some(Source::Ptt), g), "keyed: still keyed, same generation");
    assert!(rf.log.is_empty());
}
