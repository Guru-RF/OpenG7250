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
        ("P-PWR-4", vec![0]),
        ("P-PWR-5", vec![0, 1, 0, 2, 0, 3]),
        ("P-SEN-2", [vec![1, 2, 0], 1_000u32.to_be_bytes().to_vec(), 2_000u32.to_be_bytes().to_vec(),
                     5u32.to_be_bytes().to_vec()].concat()),
        ("P-SEN-3", vec![0; 12]),
        ("P-SEN-4", vec![0, 0, 0x13, 0x88]),
        ("P-SEN-5", [vec![1], (-1000i32).to_be_bytes().to_vec()].concat()),
        ("P-TIM-1", vec![0, 0, 0, 10]),
        ("P-TIM-2", vec![0; 8]),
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
