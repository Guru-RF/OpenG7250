// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The encodings g7250ctl prints (a data file's `encoded`, or the "Table P-n bytes" line of a
//! board value) decode with this firmware's own decoders, to the values ctl was given
//! (docs/radio-day-build.md). One sample per value. The hex strings come from ctl's encoders
//! (g7250-ctl ctl/main 37b6ba9b, product/tools/g7250ctl/src/measure: psen1, rx, psen3, pwr5,
//! pwr1, rfpath, prf3, pwr2, psen2), printed by a generator kept outside this tree
//! (fw-m2 .work/tools/ctlgen); P-SEN-3, P-PWR-5 and both P-RF-path parts are also the strings
//! ctl's own tests assert. Should ctl's encoding change, regenerate them and this test says
//! whether the firmware still reads them.

use g7250_radio::calset::{self, p4, values, PPwr2, PSen1};
use g7250_safety::limits::Detector;
use g7250_safety::relays::RfGoneBy;
use g7250_safety::rx_frame::RxCal;

fn bytes(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "{hex}");
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
}

/// A set's entries (Table M-5): id length, id, value length (u16), value.
fn entries(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut v = Vec::new();
    for (id, val) in parts {
        v.push(id.len() as u8);
        v.extend_from_slice(id.as_bytes());
        v.extend_from_slice(&(val.len() as u16).to_be_bytes());
        v.extend_from_slice(val);
    }
    v
}

// Unit values (a data file's `encoded`, written to the radio with SET_CALIBRATION).
/// P-SEN-1 (2.6), one set: PEP detector, coupler 1, forward and reverse filled, N 4095, no supply
/// law; forward and reverse c1 20.0, c2 50.0 (ctl's C2), exciter not filled.
const P_SEN_1_ONE: &str = "0101030fff000000000101312d0002faf08001312d0002faf0800000000000000000";
/// P-SEN-1, one set per `tx_band` entry (10): mean-only detector, coupler 2,
/// exciter and supply laws filled.
const P_SEN_1_PER_BAND: &str = "00020f0fff01312d000a0112a88002faf0800103664002faf080000f424002faf08001142f2002faf0800104ece002faf080000f424002faf0800115b5c002faf0800106738002faf080000f424002faf08001173c6002faf0800107fa2002faf080000f424002faf0800118c30002faf080010980c002faf080000f424002faf080011a49a002faf080010b076002faf080000f424002faf080011bd04002faf080010c8e0002faf080000f424002faf080011d56e002faf080010e14a002faf080000f424002faf080011edd8002faf080010f9b4002faf080000f424002faf0800120642002faf080011121e002faf080000f424002faf080";
/// P-RX-2 (1): flags 0, tuning word at offset 1, other word 0x03000000, word 19 = 7; frames for
/// 48 kS/s (index 3) and 96 kS/s (index 2).
/// 0060's correction (spec/draft 9b27f505): an entry's rate is its byte 18 bits 7:6, so the 48
/// kS/s entry's byte 18 is 0xe0 (3); the 96 kS/s entry's 0xb0 already names 2. Byte 23 stays the
/// entry's first byte, as captured (3 and 2 here).
const P_RX_2: &str = "000103000000000000070311a0a0a0a0a0a0a0a0a0e00211b0b0b0b0b0b0b0b0b0b0";
/// P-SEN-3 (4, kind unit): threshold 1 mW, t_blank 5 000 µs, CW gap 6 000 µs.
const P_SEN_3: &str = "000000010000138800001770";
/// P-PWR-5 (6.1): bias codes 40, 20, 10 of channels 2, 7, 8.
const P_PWR_5: &str = "00280014000a";
/// P-PWR-1 (6.2), one set of 4 points: (0, 0), (64, 5 W), (128, 40 W), (255, 100 W).
const P_PWR_1_ONE: &str = "0104000000000040000013888000009c40ff000186a0";
// Board values and the measurement build's provisional ones (0.7's `encoded` object; the
// "Table P-n bytes" line of a board file): built in, never written to the radio.
/// 0.7's P-RF-2: t_settle 6 710 µs (the longest 6 100 µs + 10 %, rounded up), no re-command.
const P_RF_2_RFPATH: &str = "00001a3600";
/// 0.7's P-RF-3: mode 1, P_rf_off 0, t_rf_off 91 040 µs (97 750 - 6 710: 0153's budget, B10.5's
/// 98.75 ms less t_step; ctl's `measure rfpath` derivation with it).
const P_RF_3_RFPATH: &str = "0100000000000163a0";
/// Protocol 4's P-RF-3 (kind board): mode 0, P_rf_off 40 mW, t_rf_off 4 400 µs.
const P_RF_3_MODE_0: &str = "000000002800001130";
/// P-PWR-2 (5; Table P-3's 60 bytes): the reference model's test values.
const P_PWR_2: &str = "000007d000000bb8000003e80000ea60000111700001388000015f90000013880000290400002dd200003dfe00004e2000007530000061a800000000";
/// P-SEN-2 (3; ctl 182681ce, 0137's 18-byte entries): two sensors, (0, 0) read every 1 ms,
/// response 2 ms, detection 50 ms; (2, 0) read every 100 ms, response 5 s, detection 2 s; both
/// raw range 0 to 4095.
const P_SEN_2: &str = "020000000003e8000007d00000003200000fff0200000186a0004c4b40000007d000000fff";

#[test]
fn p_sen_1_as_ctl_encodes_it_decodes_to_its_constants() {
    let p = PSen1::decode(&bytes(P_SEN_1_ONE)).unwrap();
    assert_eq!((p.detector, p.coupler, p.filled, p.n, p.supply_c, p.set_count), (Detector::Pep, 1, 3, 4095, 0, 1));
    assert_eq!(p.sets[0], [20_000_000, 50_000_000, 20_000_000, 50_000_000, 0, 0]);
    let p = PSen1::decode(&bytes(P_SEN_1_PER_BAND)).unwrap();
    assert_eq!((p.detector, p.coupler, p.filled, p.supply_c, p.set_count), (Detector::MeanOnly, 2, 0b1111, 20_000_000, 10));
    for b in 0..10u32 {
        assert_eq!(p.sets[b as usize], [18_000_000 + b * 100_000, 50_000_000, 17_000_000 + b * 100_000, 50_000_000, 1_000_000, 50_000_000], "set {b}");
    }
}

#[test]
fn p_rx_2_as_ctl_encodes_it_decodes_to_its_words_and_frames() {
    let r = RxCal::decode(&bytes(P_RX_2)).unwrap();
    assert_eq!((r.flags, r.ddc0_offset, r.other_word, r.word_19), (0, 1, [3, 0, 0, 0], [0, 0, 0, 7]));
    assert_eq!(r.rate_mask(), 0b0011, "48 and 96 kS/s offered, 192 and 384 not");
    assert_eq!((r.rate_index(48), r.rate_index(96), r.rate_index(192)), (Some(3), Some(2), None));
    let f = r.rates[3].unwrap();
    assert_eq!((f.byte23, f.byte0, f.bytes_9_18), (3, 0x11, [0xa0, 0xa0, 0xa0, 0xa0, 0xa0, 0xa0, 0xa0, 0xa0, 0xa0, 0xe0]));
    assert_eq!(r.rates[2].unwrap().bytes_9_18, [0xb0; 10]);
}

#[test]
fn the_other_unit_values_as_ctl_encodes_them_decode_to_their_fields() {
    let s3 = calset::p_sen_3(&bytes(P_SEN_3)).unwrap();
    assert_eq!((s3.threshold_mw, s3.t_blank_ms), (1, 5), "t_blank 5 000 µs");
    assert_eq!(p4::p_pwr_5(&bytes(P_PWR_5)), Ok([40, 20, 10]));
    assert_eq!(p4::p_pwr_1(&bytes(P_PWR_1_ONE)), Ok(()));
    // ctl's one-set-per-band form: 10 sets of the same points.
    let per_band = [&[10u8][..], &bytes(P_PWR_1_ONE)[1..].repeat(10)].concat();
    assert_eq!(p4::p_pwr_1(&per_band), Ok(()));
    assert_eq!(p4::p_rf_2(&bytes(P_RF_2_RFPATH)), Ok(()));
}

#[test]
fn a_set_of_ctl_s_unit_values_is_taken_whole_and_each_entry_held() {
    // As SET_CALIBRATION judges it (A1.12 items 1 and 2; 0120): every Table P-4 value decodes,
    // each entry is held on its own, and the set holds no value without an encoding.
    let (s1, rx, s3, p5, p1, rf2) = (bytes(P_SEN_1_ONE), bytes(P_RX_2), bytes(P_SEN_3), bytes(P_PWR_5), bytes(P_PWR_1_ONE), bytes(P_RF_2_RFPATH));
    let parts: [(&str, &[u8]); 6] = [("P-SEN-1", &s1), ("P-RX-2", &rx), ("P-SEN-3", &s3), ("P-PWR-5", &p5), ("P-PWR-1", &p1), ("P-RF-2", &rf2)];
    let e = entries(&parts);
    assert_eq!(calset::check_table_p4(&e), Ok(()));
    assert!(!calset::holds_unencoded_value(&e));
    for (id, v) in parts {
        assert_eq!(values::kind(id.as_bytes()), Some(values::Kind::Unit), "{id}");
        assert!(calset::entry_held(id.as_bytes(), v, values::set_value_encoded, values::BUILD_P_RF_3), "{id}");
    }
}

#[test]
fn the_board_values_as_ctl_prints_them_decode_as_the_build_would_hold_them() {
    // P-PWR-2: Table P-3's 60 bytes, as BUILD_P_PWR_2 takes them (values::build_value_ok).
    let p = PPwr2::decode(&bytes(P_PWR_2)).unwrap();
    assert_eq!((p.s1_x1000, p.s2_x1000, p.p_min_mw, p.t_mc), (2000, 3000, 1000, [60_000, 70_000, 80_000, 90_000]));
    assert_eq!((p.uv_unkey_mv, p.uv_reduce_mv, p.ov_mv, p.max_50mhz_mw), (10_500, 11_730, 15_870, 0));
    // P-SEN-2 (BUILD_P_SEN_2), 0137's 18-byte entries.
    let s2 = calset::p_sen_2(&bytes(P_SEN_2)).unwrap();
    assert_eq!(s2.len(), 2);
    assert_eq!((s2[0].kind, s2[0].index, s2[0].read_period_us, s2[0].response_us, s2[0].detect_ms, s2[0].low, s2[0].high), (0, 0, 1_000, 2_000, 50, 0, 4_095));
    assert_eq!((s2[1].kind, s2[1].index, s2[1].read_period_us, s2[1].response_us, s2[1].detect_ms), (2, 0, 100_000, 5_000_000, 2_000));
    assert_eq!((s2[1].low, s2[1].high), (0, 4_095));
    for id in ["P-PWR-2", "P-SEN-2", "P-RF-3"] {
        assert_eq!(values::kind(id.as_bytes()), Some(values::Kind::Board), "{id}");
    }
    // P-RF-3 in both modes (BUILD_P_RF_3), each with 0.7's P-RF-2 into the relays' timing.
    let rf2 = bytes(P_RF_2_RFPATH);
    let guard = calset::relay_timing(&rf2, &bytes(P_RF_3_RFPATH)).unwrap();
    assert_eq!((guard.t_settle_us, guard.recommand_before_settled, guard.rf_gone), (6_710, false, RfGoneBy::Guard { t_rf_off_us: 91_040 }));
    let threshold = calset::relay_timing(&rf2, &bytes(P_RF_3_MODE_0)).unwrap();
    assert_eq!(threshold.rf_gone, RfGoneBy::Threshold { p_rf_off_mw: 40, t_rf_off_us: 4_400 });
}

#[cfg(feature = "measurement")]
#[test]
fn the_measurement_build_takes_0_7_s_encoded_pair_unchanged() {
    // 0123 (a), built in as ctl prints it (provisional_rf::P_RF_2, P_RF_3): the firmware only
    // decodes the pair, so the relays' timing is exactly the bytes' (no second + 10 %).
    use g7250_radio::provisional_rf::relays_with;
    let (rf2, rf3) = (bytes(P_RF_2_RFPATH), bytes(P_RF_3_RFPATH));
    let want = calset::relay_timing(&rf2, &rf3).unwrap();
    assert_eq!(relays_with(&[], Some(&rf2), Some(&rf3)).unwrap().timing(), want);
    assert_eq!((want.t_settle_us, want.rf_gone), (6_710, RfGoneBy::Guard { t_rf_off_us: 91_040 }));
}
