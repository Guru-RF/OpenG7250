//! The proposed encodings of Annex P (0095, 0106; encodings.rs). GPL-3.0-or-later, (c) 2026 ON8ST.
use g7250_refmodel::encodings::*;

pub fn sen1_valid() -> Vec<u8> {
    let mut v = vec![1u8, 1, 0b1011]; // PEP without envelope, coupler PA side, forward + reverse + supply
    v.extend_from_slice(&4095u16.to_be_bytes());
    v.extend_from_slice(&3_300_000u32.to_be_bytes()); // supply c
    v.push(1);
    for c in [1_200_000u32, 50_000_000, 1_100_000, 50_000_000, 0, 0] {
        v.extend_from_slice(&c.to_be_bytes());
    }
    v
}

#[test]
fn p_sen_1_valid_and_each_rule() {
    let v = sen1_valid();
    let s = sen1(&v).expect("valid");
    assert_eq!(s.cal_info(), 0b1011 << 1 | 1 << 8 | 4095 << 16);
    assert!(sen1(&v[..v.len() - 1]).is_none(), "wrong length");
    for (i, b) in [(1usize, 3u8), (2, 0b0001), (0, 3)] {
        let mut w = v.clone();
        w[i] = b;
        assert!(sen1(&w).is_none(), "byte {i} = {b} breaks a rule");
    }
    let mut w = v.clone();
    w[10 + 4..10 + 8].copy_from_slice(&0u32.to_be_bytes()); // forward c2 = 0 while filled
    assert!(sen1(&w).is_none());
}

pub fn pwr2_valid() -> Vec<u8> {
    let f: [i64; 15] = [2000, 3000, 1000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000,
                        50_000, 25_000, 90_000];
    f.iter().flat_map(|x| (*x as u32).to_be_bytes()).collect()
}

#[test]
fn p_pwr_2_valid_and_out_of_order() {
    assert!(pwr2_ok(&pwr2_valid()));
    let mut w = pwr2_valid();
    w[4..8].copy_from_slice(&1500u32.to_be_bytes()); // S2 below S1
    assert!(!pwr2_ok(&w));
    assert!(!pwr2_ok(&pwr2_valid()[..56]));
}

pub fn p4_examples() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("P-RF-2", [20_000u32.to_be_bytes().to_vec(), vec![1]].concat()),
        ("P-RF-3", [vec![1], 0u32.to_be_bytes().to_vec(), 30_000u32.to_be_bytes().to_vec()].concat()),
        ("P-PWR-1", [vec![1, 2], vec![0], 0u32.to_be_bytes().to_vec(), vec![255], 150_000u32.to_be_bytes().to_vec()].concat()),
        ("P-PWR-3", vec![0, 50]),
        ("P-PWR-4", vec![0, 0, 0, 0, 0]), // 0106 point 5: always 5 bytes
        ("P-PWR-5", vec![0, 1, 0, 2, 0, 3]),
        ("P-SEN-2", [vec![1, 2, 0], 1_000u32.to_be_bytes().to_vec(), 2_000u32.to_be_bytes().to_vec(),
                     5u32.to_be_bytes().to_vec()].concat()),
        ("P-SEN-3", vec![0; 12]),
        ("P-SEN-4", vec![0, 0, 0x13, 0x88]),
        ("P-SEN-5", [vec![1], 500_000u32.to_be_bytes().to_vec(), 30_000_000u32.to_be_bytes().to_vec(),
                     (-1000i32).to_be_bytes().to_vec()].concat()), // 0106 point 5: receive ranges
        ("P-TIM-1", vec![0, 0, 0, 10]),
        ("P-TIM-2", [9_600u32.to_be_bytes(), 0u32.to_be_bytes()].concat()), // a FIFO capacity above 0
    ]
}

#[test]
fn every_table_p_4_value_decodes_and_a_wrong_length_does_not() {
    for (id, v) in p4_examples() {
        assert_eq!(p4_ok(id, &v), Some(true), "{id} {v:?}");
        let mut w = v.clone();
        w.push(0);
        assert_eq!(p4_ok(id, &w), Some(false), "{id}: one byte too many");
    }
    assert_eq!(p4_ok("P-RX-2", &[1]), None, "not a Table P-4 id");
}

#[test]
fn table_p_4_point_5_zero_duplicate_flag_and_range_rules() {
    // 0106 point 5 (2026-12-01, before acceptance): each of these gets 48
    let b = |x: u32| x.to_be_bytes().to_vec();
    let lv = (-1000i32).to_be_bytes().to_vec();
    let sen2 = |s: &[(u8, u8, u32, u32, u32)]| {
        let mut v = vec![s.len() as u8];
        for (k, i, a, r, d) in s {
            v.extend([*k, *i]);
            v.extend([b(*a), b(*r), b(*d)].concat());
        }
        v
    };
    let rng = |s: &[(u32, u32)]| {
        let mut v = vec![s.len() as u8];
        for (a, z) in s {
            v.extend([b(*a), b(*z), lv.clone()].concat());
        }
        v
    };
    for (what, id, v) in [
        ("P-PWR-4 one byte", "P-PWR-4", vec![0]),
        ("P-PWR-4 flag 1, time 0", "P-PWR-4", [vec![1], b(0)].concat()),
        ("P-PWR-4 flag 0, time not 0", "P-PWR-4", [vec![0], b(5)].concat()),
        ("P-PWR-4 flag 2", "P-PWR-4", [vec![2], b(5)].concat()),
        ("P-SEN-5 no range", "P-SEN-5", rng(&[])),
        ("P-SEN-5 overlapping", "P-SEN-5", rng(&[(500_000, 30_000_000), (20_000_000, 54_000_000)])),
        ("P-SEN-5 stop below start", "P-SEN-5", rng(&[(30_000_000, 500_000)])),
        ("P-SEN-2 count 0", "P-SEN-2", vec![0]),
        ("P-SEN-2 a time of 0", "P-SEN-2", sen2(&[(2, 0, 1_000, 0, 5)])),
        ("P-SEN-2 a pair twice", "P-SEN-2", sen2(&[(2, 0, 1_000, 2_000, 5), (2, 0, 1_000, 2_000, 5)])),
        ("P-TIM-2 capacity 0", "P-TIM-2", [b(0), b(75_000)].concat()),
    ] {
        assert_eq!(p4_ok(id, &v), Some(false), "{what}");
    }
    assert_eq!(p4_ok("P-PWR-4", &[vec![1], b(5_000)].concat()), Some(true), "flag 1 with a time");
    assert_eq!(p4_ok("P-SEN-5", &rng(&[(500_000, 30_000_000), (50_000_000, 54_000_000)])), Some(true), "two ranges");
    assert_eq!(p4_ok("P-SEN-2", &sen2(&[(2, 0, 1_000, 2_000, 5), (2, 1, 1_000, 2_000, 5)])), Some(true), "two pairs");
}


#[test]
fn the_simulated_values_decode_and_the_model_s_set_carries_them() {
    // 0095, 0106: one set of simulated values for the model's own set and the bench's simulated_set()
    let s = simulated("P-SEN-1").unwrap();
    assert!(sen1(&s).is_some());
    assert!(pwr2_ok(&simulated("P-PWR-2").unwrap()));
    for id in ["P-RF-2", "P-RF-3", "P-PWR-1", "P-PWR-3", "P-PWR-4", "P-PWR-5", "P-SEN-2", "P-SEN-3", "P-SEN-4",
               "P-SEN-5", "P-TIM-1", "P-TIM-2"] {
        assert_eq!(p4_ok(id, &simulated(id).unwrap()), Some(true), "{id}");
    }
    assert_eq!(simulated("P-RF-1"), None);
    let c = g7250_refmodel::radio::Calibration::simulated();
    for (k, v) in &c.entries {
        if let Some(want) = simulated(k) {
            assert_eq!(v, &want, "{k} in the model's simulated set");
        }
    }
}


#[test]
fn p_sen_1_point_6_the_set_of_the_band_and_outside_every_entry_each_word_its_highest() {
    // 0095 point 6 (per band, 2026-12-01): set i of the tx_band entry holding DUC0; outside every entry each word with
    // its own highest-power set; one set: set 0 everywhere
    use g7250_refmodel::encodings::Sen1;
    let s = Sen1 { detector: 1, coupler: 1, filled: 0b0011, n_div: 4095, supply_c: 0,
                   sets: vec![[1_000_000, 50_000_000, 2_000_000, 50_000_000, 0, 0],   // set 0: forward low, reverse high
                              [2_000_000, 50_000_000, 1_000_000, 50_000_000, 0, 0]] }; // set 1: forward high, reverse low
    let x = 4095; // full scale: x / N = 1
    let p = |w: usize, b: Option<usize>| s.power_mw(w, x, b).unwrap();
    assert!((p(0, Some(0)) - 20.0).abs() < 1e-9, "forward, band 0: (1 x 1.0)^2 / 50 W = 20 mW");
    assert!((p(0, Some(1)) - 80.0).abs() < 1e-9, "forward, band 1: set 1");
    assert_eq!(p(0, None), p(0, Some(1)), "outside: forward takes set 1, its highest");
    assert_eq!(p(1, None), p(1, Some(0)), "outside: reverse takes set 0, its highest (a different set)");
    assert_eq!(s.power_mw(2, x, Some(0)), None, "the exciter word has no constants here (not filled)");
    assert_eq!(s.power_mw(0, x, Some(5)), None, "a band without a set");
    let one = Sen1 { sets: vec![s.sets[0]], ..s.clone() };
    assert_eq!(one.power_mw(0, x, Some(1)), one.power_mw(0, x, None), "one set: set 0 on every band");
}
