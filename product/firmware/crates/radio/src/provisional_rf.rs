// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The RF-path values of a measurement build (Annex P "Measurement build", 0123 (a)): provisional
//! P-RF-1, P-RF-2 and P-RF-3 from the unkeyed relay checks done before the first keyed step
//! (analysis/measurement-protocols.md 0.7, step 0 of the order). Built into the measurement build
//! only (feature `measurement`); a release build has none of this and keeps `BUILD_P_RF_*`.
//!
//! Until the checks are done and their values are built in here, every value is `None`, so the
//! measurement build keys nothing: no timing, no relays, `rf_path_ready` false, as today.

use crate::record::TX_BANDS;
use g7250_safety::relays::{KEY_LATENCY_BOUND_US, RfGoneBy, Timing};

/// The longest settle time measured on the relay lines, µs (check 0.7). `None` until measured.
pub const MEASURED_SETTLE_US: Option<u32> = None;

/// P-RF-1's placeholder (each `tx_band` entry its own RF-path state) with the chain A TX
/// low-pass bit (0-6, HIS 85) each band was confirmed to use (check 0.7). `None`: not confirmed,
/// so the band is not keyable.
pub const CHAIN_A_BIT: [Option<u8>; TX_BANDS.len()] = [None; TX_BANDS.len()];

/// Whether a `tx_band` entry may key in the measurement build: its chain A bit is confirmed.
pub fn band_keyable(bits: &[Option<u8>; TX_BANDS.len()], band: usize) -> bool {
    bits.get(band).is_some_and(|b| b.is_some_and(|b| b <= 6))
}

/// The `tx_band` entries a measurement build closes (bit *i* for entry *i*): every band without a
/// confirmed chain A bit (`mgmt::write::closed_bands`, so `KeyPath::set_closed_bands`).
pub fn closed_mask(bits: &[Option<u8>; TX_BANDS.len()]) -> u16 {
    (0..TX_BANDS.len()).filter(|&b| !band_keyable(bits, b)).fold(0, |m, b| m | 1 << b)
}

/// The provisional relay timing (0123 (a)):
/// - P-RF-2: `t_settle` is the longest measured settle time + 10 % (rounded up), no re-command
///   before settled; a valid P-RF-2 in the stored set is used in its place;
/// - P-RF-3: mode 1 (guard time), `t_rf_off` = 98.75 ms − the `t_settle` in force.
///
/// `None` (no key) without a measured settle time and no P-RF-2 in the set, or when `t_rf_off`
/// would not be above 0.
pub fn timing(measured_settle_us: Option<u32>, set_p_rf_2: Option<&[u8]>) -> Option<Timing> {
    let from_set = set_p_rf_2.filter(|v| crate::calset::p4::p_rf_2(v).is_ok()).map(|v| (u32::from_be_bytes([v[0], v[1], v[2], v[3]]), v[4] == 1));
    let (t_settle_us, recommand_before_settled) = match from_set {
        Some(s) => s,
        None => (measured_settle_us?.checked_mul(11)?.div_ceil(10), false),
    };
    let t_rf_off_us = KEY_LATENCY_BOUND_US.checked_sub(t_settle_us as u64).filter(|&t| t > 0)?;
    let t = Timing { t_settle_us, recommand_before_settled, rf_gone: RfGoneBy::Guard { t_rf_off_us: t_rf_off_us as u32 } };
    t.within_key_latency().then_some(t)
}

/// [`timing`] with this build's measured value and a stored set's P-RF-2.
pub fn timing_of_set(set: &[u8]) -> Option<Timing> {
    // The stored P-RF-2 only if held, as every reader of the set takes it (0120; calset::held_value).
    let p_rf_2 = g7250_proto::mgmt::payload::parse_set_calibration(set).ok().and_then(|h| crate::calset::held_value(h.entries, "P-RF-2", crate::calset::values::BUILD_P_RF_3));
    timing(MEASURED_SETTLE_US, p_rf_2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_provisional_timing_is_the_measured_settle_plus_10_percent_and_the_rest_of_98_75_ms_as_guard_0123() {
        let t = timing(Some(10_000), None).unwrap();
        assert_eq!(t, Timing { t_settle_us: 11_000, recommand_before_settled: false, rf_gone: RfGoneBy::Guard { t_rf_off_us: 87_750 } });
        assert_eq!(t.wait_bound_us(), 98_750, "the whole key latency");
        // + 10 % rounded up: never shorter than measured + 10 %.
        assert_eq!(timing(Some(1), None).unwrap().t_settle_us, 2);
        assert_eq!(timing(Some(9_999), None).unwrap().t_settle_us, 10_999);
        // t_rf_off must be above 0: t_settle 98 749 µs keys, 98 750 µs does not.
        assert_eq!(timing(Some(89_771), None).map(|t| t.t_settle_us), Some(98_749));
        // Exactly 98 750 µs (89 772 µs + 10 %, rounded up): t_rf_off would be 0, so no timing
        // (boundary mutation, m4-plan H1; 89 773 µs gives 98 751 µs, past the bound).
        assert_eq!(timing(Some(89_772), None), None);
        assert_eq!(timing(Some(89_773), None), None);
        assert_eq!(timing(Some(u32::MAX), None), None, "no overflow");
        // No measurement and no set: no timing, no key.
        assert_eq!(timing(None, None), None);
        // A P-RF-2 in the stored set is used in place of the measured value, its flag too.
        let rf2 = |t: u32, re: u8| [&t.to_be_bytes()[..], &[re]].concat();
        let t = timing(Some(10_000), Some(&rf2(20_000, 1))).unwrap();
        assert_eq!((t.t_settle_us, t.recommand_before_settled, t.t_rf_off_us()), (20_000, true, 78_750));
        assert!(timing(None, Some(&rf2(20_000, 0))).is_some());
        // A P-RF-2 that does not decode is not used: the measured value, or nothing.
        assert_eq!(timing(Some(10_000), Some(&rf2(0, 0))).unwrap().t_settle_us, 11_000);
        assert_eq!(timing(None, Some(&rf2(0, 0))), None);
        // This measurement build: nothing measured yet, so no timing whatever the set holds.
        assert_eq!(MEASURED_SETTLE_US, None);
        assert_eq!(timing_of_set(&[]), None);
        // timing_of_set reads the stored P-RF-2 through calset::held_value: a broken one is not
        // held, so the measured value (here none) stands.
        let stored = |v: &[u8]| { let mut s = std::vec![0u8, 0, 0, 1, 3, b'c', b'a', b'l', 6]; s.extend_from_slice(b"P-RF-2"); s.extend_from_slice(&(v.len() as u16).to_be_bytes()); s.extend_from_slice(v); s };
        assert!(timing_of_set(&stored(&rf2(20_000, 1))).is_some_and(|t| t.t_settle_us == 20_000));
        assert_eq!(timing_of_set(&stored(&rf2(0, 1))), None, "not held: no measured value either");
    }

    #[test]
    fn a_band_keys_only_with_its_confirmed_chain_a_bit_0123() {
        assert!(CHAIN_A_BIT.iter().all(Option::is_none), "nothing confirmed yet");
        assert!((0..TX_BANDS.len()).all(|b| !band_keyable(&CHAIN_A_BIT, b)));
        let mut bits = CHAIN_A_BIT;
        bits[2] = Some(3);
        bits[3] = Some(7);
        assert!(band_keyable(&bits, 2));
        assert!(!band_keyable(&bits, 3), "bit 7 is the T/R bit, never a filter");
        let mut six = CHAIN_A_BIT;
        six[4] = Some(6);
        assert!(band_keyable(&six, 4), "bit 6, the last filter bit (boundary mutation, m4-plan H1)");
        assert!(!band_keyable(&bits, 1) && !band_keyable(&bits, TX_BANDS.len()));
        // The mask the key path gets: every band but the confirmed one closed; with nothing
        // confirmed (this build), every band.
        let all = (1u16 << TX_BANDS.len()) - 1;
        assert_eq!(closed_mask(&bits), all & !(1 << 2));
        assert_eq!(closed_mask(&CHAIN_A_BIT), all);
        let open = crate::mgmt::write::closed_bands(&{
            let mut b = [0u8; 256];
            let n = g7250_proto::mgmt::payload::Config::factory().encode(&mut b).unwrap();
            b[..n].to_vec()
        }, None);
        assert_eq!(open, all, "a measurement build closes every band until check 0.7");
    }
}
