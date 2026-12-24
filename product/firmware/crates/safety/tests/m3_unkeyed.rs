// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! M3's unkeyed halves of the emulator tests of the key rule (spec A3.1a, A3.4, A3.6; Annex X3),
//! on the safety core's public interface only: the transmit gate (`tx`) and the key path
//! (`keypath`), as the board drives them. The keyed halves need the TX path (M4) and are the key
//! path's own tests. Nothing here keys outside a test double, and no build unlocks TX: the
//! calibration set below is a host test value, never in an image.

use g7250_safety::keypath::{KeyPath, Keyer, Requests, TX_RANGES};
use g7250_safety::tx::{self, ArmContext, ArmOutcome, KeyContext, KeyPermit, Measured, Refusal, RfActuator, TxCore};

/// A keyer that only counts: every key it is asked for, and the bias each permit carried.
#[derive(Default)]
struct Counting {
    keys: u32,
    biases: Vec<[u16; 3]>,
    elements: u32,
}

impl RfActuator for Counting {
    fn unkey(&mut self) {}
}

impl Keyer for Counting {
    fn key(&mut self, p: &KeyPermit<'_>) -> bool {
        self.keys += 1;
        self.biases.push(p.bias());
        true
    }
    fn cw_element(&mut self, on: bool) {
        if on {
            self.elements += 1;
        }
    }
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        None
    }
}

/// A complete calibration set for the host test (the values themselves are not judged here).
fn calibrated() -> Measured {
    Measured {
        bias_words: Some([0x100, 0x200, 0x300]),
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
    }
}

fn arm_ctx() -> ArmContext {
    ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }
}

/// Every key condition of A3.1a met but the arm: frequency in range, RF path ready, PA enabled.
fn key_ctx() -> KeyContext {
    KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, limit_mw: u32::MAX, ..Default::default() }
}

/// The key path as the board sets it at start, with PA enable set by the session.
fn path(tx: &mut TxCore, rf: &mut Counting) -> KeyPath {
    let mut k = KeyPath::new();
    k.set_closed_bands(0);
    k.set_band_limits([u32::MAX; TX_RANGES.len()]);
    k.pa_enable(true, tx, rf);
    k
}

fn ptt(on: bool) -> Requests {
    Requests { ptt: on, ..Default::default() }
}

fn cwx(dot: bool) -> Requests {
    Requests { cwx: true, dot, ..Default::default() }
}

/// High Priority packets every 10 ms and a tick every ms from `from` to `to`.
fn drive(k: &mut KeyPath, tx: &mut TxCore, rf: &mut Counting, from: u64, to: u64, r: impl Fn(u64) -> Requests) {
    for t in from..to {
        if t % 10 == 0 {
            k.on_high_priority(r(t), t, tx, &key_ctx(), rf);
        }
        k.tick(t, 500, 300_000, tx, rf);
    }
}

#[test]
fn a_ptt_or_cwx_edge_without_an_arm_and_after_a_refused_arm_with_tx_locked_keys_nothing_t_a3_69() {
    // T-A3-69, its unkeyed half (A3.1a): a PTT edge without an arm, and with TX locked one after
    // the refused arm, gives no SEND: the keyer is asked for nothing (so no permit, no bias: the
    // bias channels stay at their safe 0), TX_STATE bit 0 stays clear. The same for a CWX
    // element. The T/R lines at their RX levels are the board's safe state, judged on the
    // emulator; here no key reaches the board's keyer at all.
    let locked = Measured::NONE;
    for (name, measured, arm) in [("not armed, calibrated", calibrated(), false), ("not armed, TX locked", locked, false), ("refused arm, TX locked", locked, true)] {
        let mut rf = Counting::default();
        let mut tx = TxCore::new(1, &measured);
        let mut k = path(&mut tx, &mut rf);
        if arm {
            let v = tx.token() ^ tx::ARM_MAGIC;
            assert_eq!(tx.write_tx_arm(v, &arm_ctx(), &mut rf), ArmOutcome::Rejected(Refusal::NotCalibrated), "{name}: the arm is refused");
        }
        assert_eq!(tx.state(), tx::ArmState::Disarmed, "{name}");
        drive(&mut k, &mut tx, &mut rf, 0, 100, |_| ptt(false));
        drive(&mut k, &mut tx, &mut rf, 100, 400, |_| ptt(true));
        drive(&mut k, &mut tx, &mut rf, 400, 500, |_| ptt(false));
        drive(&mut k, &mut tx, &mut rf, 500, 800, |t| cwx(t % 40 < 20));
        assert_eq!((rf.keys, rf.elements, k.keyed(), tx.keyed()), (0, 0, None, None), "{name}: no key, no element");
        assert!(rf.biases.is_empty(), "{name}: no permit, so no bias");
        assert_eq!(k.tx_state() & 1, 0, "{name}: TX_STATE bit 0 clear");
    }
}

#[test]
fn unkeyed_in_a_session_with_pa_enable_and_an_arm_nothing_keys_and_no_bias_is_given_t_a3_71() {
    // T-A3-71, its unkeyed half (A3.4, A3.6): armed, in a session with PA enable, with every
    // key condition met but no request: over 5 s of High Priority packets with PTT and CWX
    // clear, nothing keys, and no permit (so no bias) reaches the keyer: the bias channels hold
    // their safe 0. TX_STATE bit 0 stays clear, the arm stands.
    let mut rf = Counting::default();
    let mut tx = TxCore::new(1, &calibrated());
    let mut k = path(&mut tx, &mut rf);
    let v = tx.token() ^ tx::ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &arm_ctx(), &mut rf), ArmOutcome::Armed);
    k.arm_confirmed(0);
    drive(&mut k, &mut tx, &mut rf, 0, 5_000, |_| Requests::default());
    assert_eq!((rf.keys, rf.elements, k.keyed(), tx.keyed()), (0, 0, None, None), "no key without a request");
    assert!(rf.biases.is_empty(), "no permit, so no bias");
    assert_eq!(k.tx_state() & 1, 0);
    assert_eq!(tx.state(), tx::ArmState::Armed, "the arm stands");
    // The double counts a key when one is asked for: the same path keys on a PTT edge (the
    // keyed half's subject, T-A3-71's TX path part), so the zero above is not the double's.
    drive(&mut k, &mut tx, &mut rf, 5_000, 5_100, |_| ptt(true));
    assert_eq!(rf.keys, 1, "the double sees a key when there is one");
}
