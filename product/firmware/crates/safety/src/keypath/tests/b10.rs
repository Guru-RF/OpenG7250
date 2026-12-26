// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the M4 tests of Annex X3 (T-B10; spec analysis/m4-test-needs.md): the key
//! path's part, on a simulated complete calibration set. A child of keypath.rs's `mod tests`,
//! using its helpers. SEND, the pins and the RF itself stay the emulator's and the radio's; here
//! "keys" is the keyer's `key`, and RF of the keyer its `on`/`off` elements.

use super::*;

/// High Priority every 10 ms and a tick every ms from `from` to `to` (keyed timeout 500 ms,
/// maximum TX time `max_tx`), with the time of each keyer call.
fn timed(k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, from: u64, to: u64, max_tx: u32, r: impl Fn(u64) -> Requests) -> std::vec::Vec<(u64, &'static str)> {
    let mut out = std::vec::Vec::new();
    for t in from..to {
        let n = rf.log.len();
        if t % 10 == 0 {
            k.on_high_priority(r(t), t, tx, &ctx(), rf);
        }
        k.tick(t, 500, max_tx, tx, rf);
        out.extend(rf.log[n..].iter().map(|e| (t, *e)));
    }
    out
}

/// A High Priority packet's request bits from its bytes 4 and 5 ([P2]; `Requests::parse`).
fn hp(b4: u8, b5: u8) -> Requests {
    Requests::parse(&[0, 0, 0, 0, b4, b5])
}

/// A DUC-specific packet with DUC0's rate (bytes 14-15) and sample bits (byte 16).
fn duc_format(b5: u8, rate: u16, bits: u8) -> [u8; 60] {
    let mut p = duc(b5, 20, 0);
    p[14..16].copy_from_slice(&rate.to_be_bytes());
    p[16] = bits;
    p
}

fn reason(k: &KeyPath) -> u32 {
    k.tx_state() >> 16
}

#[test]
fn a_ptt_bit_already_1_at_the_arm_does_not_key_a_later_edge_does_t_b10_04() {
    // T-B10-04 (B10; A3.1a): PTT set before the arm is confirmed (refused, not latched), still
    // held after it: no key; the next 0->1 edge keys. The arm itself with the PTT bit at 1 in the
    // session is PTT_ACTIVE (B10.2 item 3).
    let mut tx = TxCore::new(1, &measured());
    let mut k = KeyPath::new();
    k.set_closed_bands(0);
    k.set_band_limits([u32::MAX; TX_RANGES.len()]);
    let mut rf = Rf::default();
    k.pa_enable(true, &mut tx, &mut rf);
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_none(), "not armed: refused");
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() };
    let v = tx.token() ^ ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &ArmContext { ptt_bit: true, ..a }, &mut rf), ArmOutcome::Rejected(Refusal::Arm(crate::tx::ArmReject::PttActive)));
    // The packets cross: the arm is confirmed while the PTT bit was last seen at 0 by the arm
    // check, and the held 1 arrives after it.
    assert_eq!(tx.write_tx_arm(v, &a, &mut rf), ArmOutcome::Armed);
    k.arm_confirmed(5);
    for t in [10, 20, 50, 90] {
        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none(), "the held bit at {t} ms does not key");
    }
    k.on_high_priority(ptt(false), 100, &mut tx, &ctx(), &mut rf);
    assert!(k.on_high_priority(ptt(true), 200, &mut tx, &ctx(), &mut rf));
    assert_eq!(k.keyed(), Some(Source::Ptt), "a later 0->1 edge keys");
    assert_eq!(rf.log, ["key"]);
}

#[test]
fn five_minutes_of_continuous_tx_unkey_with_limit_id_7_and_keep_the_arm_t_b10_09() {
    // T-B10-09 (B10; A3.4d): the built-in maximum continuous TX time, 300 s: keyed at 300 000 ms
    // after the key, unkeyed by 300 001 with LIMIT_TX_TIME, the arm kept; the held bit does not
    // key again.
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    let mut t = 0;
    while t < 300_000 {
        t += 50;
        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
        assert!(!k.tick(t, 500, 300_000, &mut tx, &mut rf), "keyed at {t}");
    }
    assert!(k.tick(300_001, 500, 300_000, &mut tx, &mut rf));
    assert_eq!(reason(&k), (LIMIT_TX_TIME_ID as u32) << 8 | UnkeyReason::Limit as u32);
    assert_eq!(tx.state(), crate::tx::ArmState::Armed, "arm kept");
    k.on_high_priority(ptt(true), 300_010, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_none(), "the held bit does not key again");
}

#[test]
fn a_duc_rate_other_than_192_or_bits_other_than_24_refuse_the_ptt_edge_not_latched_t_b10_10() {
    // T-B10-10 (B10.6): rate 384, bits 16, and EER (12, before both), each refuse a PTT edge;
    // the edge is not latched, a valid packet does not key the held bit, a new edge keys. The
    // STREAM_STATUS reason and its order are stream.rs's (duc0_reasons_in_table_b8_3_order).
    for (p, what) in [(duc_format(0, 384, 24), "rate 384"), (duc_format(0, 192, 16), "bits 16"), (duc_format(0x01, 384, 16), "EER with both")] {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&p);
        assert!(k.duc().refused(), "{what}");
        k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none() && rf.log.is_empty(), "{what}: PA kept off");
        k.on_duc_specific(&duc_format(0, 0, 0)); // 0 read as 192 and 24 (T-B10-18)
        k.on_high_priority(ptt(true), 100, &mut tx, &ctx(), &mut rf);
        assert!(k.keyed().is_none(), "{what}: not latched");
        k.on_high_priority(ptt(false), 200, &mut tx, &ctx(), &mut rf);
        assert!(k.on_high_priority(ptt(true), 300, &mut tx, &ctx(), &mut rf), "{what}: a new edge keys");
    }
}

#[test]
fn the_underrun_check_holds_for_ptt_in_class_cw_and_never_for_cwx_t_b10_24() {
    // T-B10-24 (B10.5): PTT with CW select clear and TX_MODE_CLASS 2 (CW): an underflow longer
    // than the underrun time unkeys with reason 3, as in every other class; CWX: no underrun check.
    let cw_class = KeyContext { class: Some(crate::limits::ModeClass::CwFm), ..ctx() };
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(ptt(true), 0, &mut tx, &cw_class, &mut rf);
    assert!(k.duc_iq_in_use());
    assert!(!k.underrun(50, Some(0), 50, 500, &mut tx, &mut rf));
    assert!(k.underrun(51, Some(0), 50, 500, &mut tx, &mut rf));
    assert_eq!(reason(&k) & 0xFF, UnkeyReason::Underrun as u32);
    assert_eq!(tx.state(), crate::tx::ArmState::Armed);
    // CWX (break-in set): keyed by the keyer, never by DUC I&Q; an underflow changes nothing.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 500));
    k.on_high_priority(cwx(true, false), 0, &mut tx, &cw_class, &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx));
    assert!(!k.duc_iq_in_use());
    for t in [51, 100, 400] {
        assert!(!k.underrun(t, Some(0), 50, 500, &mut tx, &mut rf), "{t} ms");
    }
    assert_eq!(k.keyed(), Some(Source::Cwx));
}

#[test]
fn an_eer_or_rate_change_arriving_while_keyed_waits_for_the_unkey_and_then_refuses_ptt_t_b10_38() {
    // T-B10-38 (B10.6, refusal arriving while keyed; 0022 §87 item 8): with PTT and CW select
    // clear, DUC-specific packets with EER set, then DUC0 rate 384, arrive while keyed: the
    // transmission goes on on DUC I&Q; after the release the refusal is in force, a new edge does
    // not key until a valid DUC-specific packet, and then a new edge keys.
    let (mut tx, mut k, mut rf) = path();
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    k.on_duc_specific(&duc_format(0x01, 192, 24));
    k.on_duc_specific(&duc_format(0, 384, 24));
    for t in [10, 100, 200] {
        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
        k.tick(t, 500, 300_000, &mut tx, &mut rf);
        assert_eq!(k.keyed(), Some(Source::Ptt), "keyed at {t}");
        assert!(k.duc_iq_in_use() && !k.duc().refused(), "still transmitting DUC I&Q at {t}");
    }
    k.on_high_priority(ptt(false), 300, &mut tx, &ctx(), &mut rf);
    assert!(k.duc().refused(), "applied at the unkey");
    k.on_high_priority(ptt(true), 400, &mut tx, &ctx(), &mut rf);
    assert!(k.keyed().is_none(), "a new edge does not key");
    k.on_high_priority(ptt(false), 500, &mut tx, &ctx(), &mut rf);
    k.on_duc_specific(&duc_format(0, 192, 24));
    k.on_high_priority(ptt(true), 600, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.keyed(), Some(Source::Ptt), "after a valid packet a new edge keys");
}

#[test]
fn break_in_clear_ptt_without_elements_has_no_underrun_unkey_and_the_tx_time_counts_from_the_key_t_b10_40() {
    // T-B10-40 (B10.5, A3.4d; 0022 §88 items 2, 4): break-in clear, CW selected, PTT held by High
    // Priority packets every 50 ms, no element and no DUC I&Q: the underrun check does not apply;
    // the maximum continuous TX time (here 10 s) unkeys, counted from the key.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    assert!(!k.duc_iq_in_use());
    let mut t = 0;
    while t < 10_000 {
        t += 50;
        k.on_high_priority(ptt(true), t, &mut tx, &ctx(), &mut rf);
        assert!(!k.underrun(t, Some(0), 50, 500, &mut tx, &mut rf), "no underrun unkey at {t}");
        assert!(!k.tick(t, 500, 10_000, &mut tx, &mut rf), "keyed at {t}");
    }
    assert!(k.tick(10_001, 500, 10_000, &mut tx, &mut rf));
    assert_eq!(reason(&k), (LIMIT_TX_TIME_ID as u32) << 8 | UnkeyReason::Limit as u32);
    assert_eq!(rf.log, ["key", "unkey"], "no element formed");
}

#[test]
fn a_dash_held_720_ms_is_not_cut_and_over_1_s_unkeys_with_reason_9_also_while_the_keyer_forms_elements_t_b10_26() {
    // T-B10-26 (B10.5a): byte 5 bit [0] set. A dash bit held 720 ms is not cut (the transmission
    // ends by its hang delay, reason 1); held over 1 s it unkeys between 1000 and 1010 ms with
    // reason 9, the arm kept, with the iambic keyer forming dashes and with iambic clear; it keys
    // again only after both bits are 0 and a new edge.
    for b5 in [BREAK_IN | IAMBIC, BREAK_IN] {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(b5, 20, 100));
        let ev = timed(&mut k, &mut tx, &mut rf, 0, 1500, 300_000, |t| cwx(false, t < 720));
        assert!(ev.iter().filter(|e| e.1 == "on").count() >= 1, "elements formed ({b5:#x})");
        assert_eq!(reason(&k) & 0xFF, UnkeyReason::Released as u32, "720 ms: not cut ({b5:#x})");
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(b5, 20, 100));
        let ev = timed(&mut k, &mut tx, &mut rf, 0, 1100, 300_000, |_| cwx(false, true));
        let (at, _) = *ev.iter().find(|e| e.1 == "unkey").expect("unkeyed");
        assert!((1000..=1010).contains(&at), "unkey at {at} ms ({b5:#x})");
        assert_eq!(reason(&k) & 0xFF, UnkeyReason::CwxCap as u32);
        assert_eq!(tx.state(), crate::tx::ArmState::Armed, "arm kept");
        // Still held, then the dot added: no key; both 0, then a new edge: keys.
        timed(&mut k, &mut tx, &mut rf, 1100, 1300, 300_000, |t| cwx(t >= 1200, true));
        assert!(k.keyed().is_none());
        timed(&mut k, &mut tx, &mut rf, 1300, 1320, 300_000, |_| cwx(false, false));
        k.on_high_priority(cwx(false, true), 1320, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.keyed(), Some(Source::Cwx), "a new edge keys ({b5:#x})");
    }
}

#[test]
fn byte_5_bit_0_gates_the_paddles_and_the_elements_follow_the_keyer_speed_t_b10_29() {
    // T-B10-29 (B10.5a): bit [0] clear: bits [1] and [2] never key; bit [0] set: a dot or dash
    // 0->1 keys the keyer, its elements at the speed of DUC-specific byte 9 (a dot is 1200/S ms);
    // bit [0] alone never keys.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 100));
    timed(&mut k, &mut tx, &mut rf, 0, 300, 300_000, |_| hp(0, 0x02 | 0x04));
    assert!(k.keyed().is_none() && rf.log.is_empty(), "paddles without bit [0]");
    timed(&mut k, &mut tx, &mut rf, 300, 600, 300_000, |_| hp(0, 0x01));
    assert!(k.keyed().is_none() && rf.log.is_empty(), "bit [0] alone");
    for (wpm, dot_ms) in [(20u8, 60u64), (30, 40)] {
        for paddle in [0x02u8, 0x04] {
            let (mut tx, mut k, mut rf) = path();
            k.on_duc_specific(&duc(BREAK_IN | IAMBIC, wpm, 100));
            let ev = timed(&mut k, &mut tx, &mut rf, 0, 30, 300_000, |t| hp(0, if t < 10 { 0x01 | paddle } else { 0x01 }));
            let ev2 = timed(&mut k, &mut tx, &mut rf, 30, 1000, 300_000, |_| hp(0, 0x01));
            let all: std::vec::Vec<_> = ev.into_iter().chain(ev2).collect();
            let on = all.iter().find(|e| e.1 == "on").expect("an element").0;
            let off = all.iter().find(|e| e.1 == "off").expect("its end").0;
            let mark = if paddle == 0x02 { dot_ms } else { 3 * dot_ms };
            assert_eq!(off - on, mark, "{wpm} wpm, paddle {paddle:#x}");
            assert_eq!(all[0], (0, "key"));
        }
    }
}

#[test]
fn cwx_keyer_modes_reverse_keys_straight_key_and_speed_0_t_b10_33() {
    // T-B10-33 (B10.5a), at 20 wpm: iambic, both held: alternating dots and dashes, the same with
    // reverse keys set (byte 5 bit [2] changes nothing); iambic clear, a dot held 300 ms: one
    // key-down of 300 ms; speed 0: CWX does not key in either mode. Mode B's added element and the
    // 1 s cap are T-B10-46's and T-B10-26's.
    let marks = |b5: u8| {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(b5, 20, 100));
        let ev = timed(&mut k, &mut tx, &mut rf, 0, 700, 300_000, |_| cwx(true, true));
        let ons: std::vec::Vec<u64> = ev.iter().filter(|e| e.1 == "on").map(|e| e.0).collect();
        let offs: std::vec::Vec<u64> = ev.iter().filter(|e| e.1 == "off").map(|e| e.0).collect();
        ons.iter().zip(&offs).map(|(a, b)| b - a).collect::<std::vec::Vec<u64>>()
    };
    let m = marks(BREAK_IN | IAMBIC);
    assert!(m.len() >= 3, "{m:?}");
    for w in m.windows(2) {
        assert!(matches!((w[0], w[1]), (60, 180) | (180, 60)), "alternating: {m:?}");
    }
    assert_eq!(marks(BREAK_IN | IAMBIC | 0x04), m, "reverse keys change nothing");
    // Iambic clear: straight key, one key-down while held.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(BREAK_IN, 20, 100));
    let ev = timed(&mut k, &mut tx, &mut rf, 0, 600, 300_000, |t| cwx(t < 300, false));
    let on: std::vec::Vec<_> = ev.iter().filter(|e| e.1 == "on").collect();
    let off: std::vec::Vec<_> = ev.iter().filter(|e| e.1 == "off").collect();
    assert_eq!((on.len(), off.len()), (1, 1), "{ev:?}");
    assert_eq!(off[0].0 - on[0].0, 300, "one key-down of 300 ms");
    // Speed 0: no key, iambic set or clear.
    for b5 in [BREAK_IN | IAMBIC, BREAK_IN] {
        let (mut tx, mut k, mut rf) = path();
        k.on_duc_specific(&duc(b5, 0, 100));
        timed(&mut k, &mut tx, &mut rf, 0, 300, 300_000, |_| cwx(true, false));
        assert!(k.keyed().is_none() && rf.log.is_empty(), "speed 0 ({b5:#x})");
    }
}

#[test]
fn after_an_aborted_or_taken_over_tune_nothing_is_stored_atu_state_stays_4_and_a_tx_request_keys_t_b10_30() {
    // T-B10-30 (A3.9b item 7; the failed case is a_failed_tune_atu_state_4_...): a cycle aborted
    // by ATU_TUNE = 0, and one ended by a takeover, store nothing for the TX frequency (the band's
    // earlier state, or bypass where none is stored, is what the next key recalls); ATU_STATE stays
    // 4 until the next tune; a TX request still keys.
    let at = |hz: u64, on: bool| Requests { ptt: on, duc0: Some(word(hz)), ..Default::default() };
    // 14 MHz holds a tuned state from an earlier cycle; 7 MHz none.
    let (mut tx, mut k, mut rf) = atu_path();
    k.set_antenna(1);
    k.on_high_priority(at(14_100_000, false), 0, &mut tx, &ctx(), &mut rf);
    k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf).unwrap();
    rf.atu_word = 0xA5;
    rf.atu = Some(true);
    k.tick(20, 500, 300_000, &mut tx, &mut rf);
    assert_eq!(k.atu_stored(), Some(0xA5));
    // Each cycle more than 2 s after the end of the one before (a repeat within 2 s is a no-op).
    for (t0, hz, before) in [(3_000u64, 14_100_000u64, Some(0xA5)), (6_000, 7_100_000, None)] {
        k.on_high_priority(at(hz, false), t0, &mut tx, &ctx(), &mut rf);
        assert_eq!(k.atu_tune(1, t0 + 10, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
        rf.atu_word = 0x5A;
        assert_eq!(k.atu_tune(0, t0 + 20, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Aborted));
        assert_eq!((k.keyed(), k.atu_state(&tx)), (None, ATU_FAILED as u32), "{hz}: aborted");
        assert_eq!(k.atu_stored(), before, "{hz}: nothing stored by the aborted cycle");
        let n = rf.recalls.len();
        assert!(k.on_high_priority(at(hz, true), t0 + 100, &mut tx, &ctx(), &mut rf), "{hz}: a TX request keys");
        assert_eq!(rf.recalls[n..], [before], "{hz}: the stored state or bypass");
        assert_eq!(k.atu_state(&tx), ATU_FAILED as u32, "{hz}: 4 stays");
        k.on_high_priority(at(hz, false), t0 + 200, &mut tx, &ctx(), &mut rf);
    }
    // A takeover during a cycle: the arm drops (unkey first), the cycle ends, nothing stored,
    // ATU_STATE 4 over the session end; the next owner's TX request keys.
    let (mut tx, mut k, mut rf) = atu_path();
    k.set_antenna(1);
    k.on_high_priority(at(7_100_000, false), 0, &mut tx, &ctx(), &mut rf);
    assert_eq!(k.atu_tune(1, 10, &mut tx, &ctx(), &mut rf), Ok(AtuWrite::Started));
    assert!(tx.drop(crate::tx::DropReason::Takeover, &mut rf));
    assert!(k.arm_dropped());
    k.session_end();
    assert_eq!((k.keyed(), k.atu_state(&tx), k.atu_stored()), (None, ATU_FAILED as u32, None));
    let mut tx = armed();
    k.pa_enable(true, &mut tx, &mut rf);
    let n = rf.recalls.len();
    assert!(k.on_high_priority(at(7_100_000, true), 100, &mut tx, &ctx(), &mut rf), "the next owner keys");
    assert_eq!(rf.recalls[n..], [None], "bypass: nothing stored");
}

#[test]
fn a_paddle_raised_during_the_relay_settle_and_held_forms_no_rf_until_both_bits_are_0_and_a_new_rise_t_b10_39() {
    // T-B10-39 (B10.5b items 2.2, 2.3; 0022 §88 item 3), break-in clear, CW selected, t_settle
    // 20 ms: a PTT edge waits for the relays; a CWX paddle raised during the settle and held, and
    // the other raised while the first is held, form no RF; after both bits at 0 and a new rise
    // the keyer forms RF. CW not selected: a paddle edge in the PTT transmission forms no RF and is
    // not latched.
    let settle = || {
        let t = crate::relays::Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 5_000 } };
        crate::relays::Relays::new(t, crate::relays::PathState::Rx(0))
    };
    let req = |ptt: bool, dot: bool, dash: bool| Requests { ptt, cwx: dot || dash, dot, dash, duc0: Some(word(14_100_000)), ..Default::default() };
    let run = |k: &mut KeyPath, tx: &mut TxCore, rf: &mut Rf, from: u64, to: u64, r: &dyn Fn(u64) -> Requests| {
        for t in from..to {
            if t % 5 == 0 {
                k.on_high_priority(r(t), t, tx, &ctx(), rf);
            }
            k.poll_relays(t, tx, &ctx(), rf);
            k.tick(t, 500, 300_000, tx, rf);
        }
    };
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
    k.set_relays(Some(settle()));
    // PTT at 0, the dot at 5 (inside the settle), the dash at 10 with the dot held.
    run(&mut k, &mut tx, &mut rf, 0, 300, &|t| req(true, t >= 5, t >= 10));
    assert_eq!(k.keyed(), Some(Source::Ptt), "the PTT key after the settle");
    assert!(!rf.log.contains(&"on"), "no RF from the held paddles: {:?}", rf.log);
    // Both bits 0, then a new rise: RF.
    run(&mut k, &mut tx, &mut rf, 300, 320, &|_| req(true, false, false));
    run(&mut k, &mut tx, &mut rf, 320, 420, &|_| req(true, true, false));
    assert!(rf.log.contains(&"on"), "a new rise forms RF: {:?}", rf.log);
    // CW not selected: a paddle edge inside the PTT transmission forms no RF, not latched.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(IAMBIC, 20, 0));
    k.set_relays(Some(settle()));
    run(&mut k, &mut tx, &mut rf, 0, 100, &|_| req(true, false, false));
    run(&mut k, &mut tx, &mut rf, 100, 300, &|t| req(true, (100..150).contains(&t), false));
    run(&mut k, &mut tx, &mut rf, 300, 400, &|_| req(true, false, false));
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert!(!rf.log.contains(&"on"), "{:?}", rf.log);
}

#[test]
fn a_paddle_edge_in_a_ptt_transmission_with_cw_not_selected_forms_no_rf_keeps_the_iq_and_is_not_latched_t_b10_35_t_b10_39() {
    // T-B10-35 (5), (6) and T-B10-39 (4) (B10.5b items 2.2, 2.3): break-in clear, CW not
    // selected: a CWX paddle pressed and released inside a PTT transmission forms no RF, the
    // DUC I&Q stays the transmission's, and the edge is not latched: with CW selected after the
    // unkey, the next PTT transmission sends no element until a new paddle rise.
    let (mut tx, mut k, mut rf) = path();
    k.on_duc_specific(&duc(IAMBIC, 20, 0));
    drive(&mut k, &mut tx, &mut rf, 0, 50, |_| ptt(true));
    assert!(k.duc_iq_in_use(), "PTT with CW not selected: DUC I&Q");
    drive(&mut k, &mut tx, &mut rf, 50, 120, |_| Requests { ptt: true, ..cwx(true, false) });
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert!(k.duc_iq_in_use(), "the paddle edge leaves the DUC I&Q in use");
    drive(&mut k, &mut tx, &mut rf, 120, 200, |_| Requests { ptt: true, ..cwx(false, false) });
    assert_eq!(rf.log, ["key"], "no element");
    drive(&mut k, &mut tx, &mut rf, 200, 250, |_| ptt(false));
    assert_eq!(k.keyed(), None);
    // CW selected now (unkeyed: applies at once); a new PTT transmission, no paddle.
    k.on_duc_specific(&duc(CW | IAMBIC, 20, 0));
    drive(&mut k, &mut tx, &mut rf, 250, 600, |_| Requests { ptt: true, ..cwx(false, false) });
    assert_eq!(k.keyed(), Some(Source::Ptt));
    assert!(!rf.log.contains(&"on"), "the earlier edge is not latched: {:?}", rf.log);
    // A new rise forms RF.
    drive(&mut k, &mut tx, &mut rf, 600, 700, |_| Requests { ptt: true, ..cwx(true, false) });
    assert!(rf.log.contains(&"on"), "{:?}", rf.log);
}

#[test]
fn cw_speed_clamped_counts_each_clamped_packet_keyed_or_not_t_b10_43() {
    // T-B10-43 (6) (B10.6; GET_STATS cw_speed_clamped): +1 per DUC-specific packet whose speed
    // was clamped (70 used as 60), none for a speed in range; a packet deferred while keyed
    // counts at its arrival.
    let (mut tx, mut k, mut rf) = path();
    for (n, wpm) in [(1, 70u8), (2, 70), (2, 60), (2, 20), (3, 255)] {
        k.on_duc_specific(&duc(IAMBIC, wpm, 0));
        assert_eq!(k.cw_speed_clamped, n, "after {wpm} wpm");
    }
    k.on_high_priority(ptt(true), 0, &mut tx, &ctx(), &mut rf);
    k.on_duc_specific(&duc(IAMBIC, 70, 0));
    assert_eq!(k.cw_speed_clamped, 4, "keyed: deferred, counted");
}

#[test]
fn under_cwx_the_drive_is_capped_at_l_and_reduce_lowers_it_with_byte_345_unchanged_t_b10_48() {
    // T-B10-48 (0085, 0086 point 4): the keyer's transmission takes the one drive path: at the
    // key the drive is capped at the drive P-PWR-1 maps to L; REDUCE lowers the drive in force;
    // the host's byte 345 is not changed.
    let map = crate::drive::DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
    let mut c = ctx();
    c.limit_mw = 5_000;
    c.class = Some(crate::limits::ModeClass::CwFm);
    let (mut tx, mut k, mut rf) = path();
    k.drive_map = Some(map);
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.on_high_priority(Requests { duc0: Some(word(7_030_000)), cwx: true, dot: true, drive: Some(255), ..Default::default() }, 0, &mut tx, &c, &mut rf);
    assert_eq!(k.keyed(), Some(Source::Cwx));
    let d = k.drive_in_force();
    assert!(d < 255 && map.power_mw(d) <= 5_000, "CWX capped at L: {d}");
    assert_eq!(k.host_drive, 255, "byte 345 unchanged");
    // L of 100 W: the full drive; then REDUCE (forward-power row) lowers it, byte 345 unchanged.
    let (mut tx, mut k, mut rf) = path();
    k.drive_map = Some(map);
    c.limit_mw = 100_000;
    k.on_duc_specific(&duc(BREAK_IN | IAMBIC, 20, 200));
    k.on_high_priority(Requests { duc0: Some(word(7_030_000)), cwx: true, dot: true, drive: Some(200), ..Default::default() }, 0, &mut tx, &c, &mut rf);
    assert_eq!((k.keyed(), k.drive_in_force()), (Some(Source::Cwx), 200));
    k.fold_reduce(None, 1 << crate::limits::id::FWD_POWER);
    assert_eq!(k.drive_in_force(), 175, "REDUCE lowers the keyer's drive");
    assert_eq!(k.host_drive, 200, "byte 345 unchanged");
}

#[test]
fn the_underrun_check_reads_no_class_ssb_am_and_cw_fm_alike_t_b10_24() {
    // T-B10-24 (2) (B10.5): PTT with DUC I&Q unkeys on an underrun in every class.
    for class in [crate::limits::ModeClass::Ssb, crate::limits::ModeClass::Am, crate::limits::ModeClass::CwFm] {
        let c = KeyContext { class: Some(class), ..ctx() };
        let (mut tx, mut k, mut rf) = path();
        k.on_high_priority(ptt(true), 0, &mut tx, &c, &mut rf);
        assert!(!k.underrun(50, Some(0), 50, 500, &mut tx, &mut rf), "{class:?}");
        assert!(k.underrun(51, Some(0), 50, 500, &mut tx, &mut rf), "{class:?}");
        assert_eq!(reason(&k) & 0xFF, UnkeyReason::Underrun as u32, "{class:?}");
    }
}
