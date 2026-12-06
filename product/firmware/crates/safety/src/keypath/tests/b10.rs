// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
