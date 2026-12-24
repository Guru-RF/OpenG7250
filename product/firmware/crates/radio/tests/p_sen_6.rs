// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-SEN-6 from the stored set (0094 point 6, 0102, Table P-4; 0120): the PA temperature and
//! current laws come from the set's held P-SEN-6, as the board reads it at start and after each
//! calibration write. Without a held one the registers stay invalid (Table P-1's placeholder: no
//! build value).

use g7250_radio::calset;
use g7250_radio::telemetry::{self, valid, Raw};

/// A `SET_CALIBRATION` payload with the given entries.
fn set(entries: &[(&str, &[u8])]) -> std::vec::Vec<u8> {
    let mut s = std::vec![0, 0, 0, 1, 3, b'l', b'a', b'b'];
    for (id, v) in entries {
        s.push(id.len() as u8);
        s.extend_from_slice(id.as_bytes());
        s.extend_from_slice(&(v.len() as u16).to_be_bytes());
        s.extend_from_slice(v);
    }
    s
}

/// P-SEN-6 as Table P-4 encodes it: PA temperature 0 a table through (500, 120 °C), (2000,
/// 60 °C), (3500, 0 °C); PA current linear, -100 mA + 7.326008 mA per count.
fn p_sen_6() -> std::vec::Vec<u8> {
    let mut v = std::vec![2u8, 2, 0, 1, 3];
    for (raw, val) in [(500u16, 120_000i32), (2000, 60_000), (3500, 0)] {
        v.extend_from_slice(&raw.to_be_bytes());
        v.extend_from_slice(&val.to_be_bytes());
    }
    v.extend_from_slice(&[5, 0, 0]);
    v.extend_from_slice(&(-100i32).to_be_bytes());
    v.extend_from_slice(&7_326_008i32.to_be_bytes());
    v
}

#[test]
fn the_pa_temperature_and_current_laws_come_from_the_held_p_sen_6_of_the_stored_set() {
    let stored = set(&[("P-SEN-6", &p_sen_6())]);
    let p6 = calset::p_sen_6_of_set(&stored).expect("held");
    let raw = Raw { pa_temp: 2000, pa_current: 1000, ..Default::default() };
    let (s, regs) = telemetry::limits_input(Some(&raw), None, Some(&p6), None, 0);
    assert_eq!(s.pa_temp_mc, Some(60_000), "the table's point");
    assert_eq!(s.current_ma, Some(7_226), "linear: -100 mA + 1000 x 7.326008 mA");
    assert_eq!((regs.pa_temp, regs.pa_current), (60_000, 7_226));
    assert_eq!(regs.sensor_valid & (valid::PA_TEMP | valid::PA_CURRENT), valid::PA_TEMP | valid::PA_CURRENT);
}

#[test]
fn without_a_held_p_sen_6_the_pa_temperature_and_current_stay_invalid() {
    let raw = Raw { pa_temp: 2000, pa_current: 1000, ..Default::default() };
    // No P-SEN-6 in the set; a broken one (not held, 0120); no set at all.
    let broken = p_sen_6();
    for stored in [set(&[]), set(&[("P-SEN-6", &broken[..broken.len() - 1])]), std::vec::Vec::new()] {
        let p6 = calset::p_sen_6_of_set(&stored);
        assert!(p6.is_none());
        let (s, regs) = telemetry::limits_input(Some(&raw), None, p6.as_ref(), None, 0);
        assert_eq!((s.pa_temp_mc, s.current_ma), (None, None));
        assert_eq!(regs.sensor_valid & (valid::PA_TEMP | valid::PA_CURRENT), 0);
    }
}

#[test]
fn a_stored_p_sen_6_with_a_linear_scale_of_0_is_not_held_named_and_its_registers_stay_invalid_t_a1_108() {
    // T-A1-108 (A1.12 item 2; 0120): a P-SEN-6 this build refuses (PA current linear, scale 0),
    // written under an earlier build: not held after the start, named among the failing entries,
    // the PA temperature and current registers invalid in SENSOR_VALID.
    let mut zero = p_sen_6();
    let n = zero.len();
    zero[n - 4..].copy_from_slice(&0i32.to_be_bytes());
    let stored = set(&[("P-SEN-6", &zero)]);
    assert!(calset::p_sen_6_of_set(&stored).is_none(), "not held");
    assert!(calset::failing_entries(&stored[8..]).any(|id| id == b"P-SEN-6"), "named");
    let raw = Raw { pa_temp: 2000, pa_current: 1000, ..Default::default() };
    let p6 = calset::p_sen_6_of_set(&stored);
    let (_, regs) = telemetry::limits_input(Some(&raw), None, p6.as_ref(), None, 0);
    assert_eq!(regs.sensor_valid & (valid::PA_TEMP | valid::PA_CURRENT), 0);
    // The same with a scale that is not 0: held (the scale is what this build refuses).
    assert!(calset::p_sen_6_of_set(&set(&[("P-SEN-6", &p_sen_6())])).is_some());
}
