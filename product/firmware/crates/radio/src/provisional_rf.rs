// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The RF-path values of a measurement build (Annex P "Measurement build", 0123 (a)): provisional
//! P-RF-1, P-RF-2 and P-RF-3 from the unkeyed relay checks done before the first keyed step
//! (analysis/measurement-protocols.md 0.7, step 0 of the order). Built into the measurement build
//! only (feature `measurement`); a release build has none of this and keeps `BUILD_P_RF_*`.
//!
//! Until the checks are done and their values are built in here, every value is `None`, so the
//! measurement build keys nothing: no relays, `rf_path_ready` false, as today.

use crate::record::TX_BANDS;
use g7250_safety::relays::{KEY_BUDGET_US, Relays, RX_UNKNOWN};

/// Check 0.7's P-RF-2 (`t_settle` µs u32, re-command before settled u8) and P-RF-3 (mode u8,
/// `P_rf_off` mW u32, `t_rf_off` µs u32), the bytes of the 0.7 data file's `encoded` object, built
/// in unchanged. The one derivation (the longest settle + 10 %, mode 1, `t_rf_off` = 97.75 ms (0153) −
/// `t_settle`) is ctl's (`measure rfpath`, checked by `measure check`); the firmware only decodes
/// them (Table P-1, `calset::relay_timing`). `None` until check 0.7.
pub const P_RF_2: Option<[u8; 5]> = None;
pub const P_RF_3: Option<[u8; 9]> = None;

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

/// The relays of a measurement build (0123 (a); the board calls `KeyPath::set_relays` with them at
/// start and at every calibration change, `p2.rs`): the timing of a P-RF-2 held by the stored set
/// (0123 point 2; `calset::held_value`), with mode 1's `t_rf_off` recomputed as 97.75 ms (relays::KEY_BUDGET_US; 0153) − its
/// `t_settle`, else of `p_rf_2`, with `p_rf_3` unchanged, from the receive state
/// [`RX_UNKNOWN`]. `None` (no relays, no RF path ready, every key refused) without a P-RF-3, without
/// any P-RF-2, or when a value fails its encoding or the pair is above 97.75 ms
/// (`calset::relay_timing`).
pub fn relays_with(set: &[u8], p_rf_2: Option<&[u8]>, p_rf_3: Option<&[u8]>) -> Option<Relays> {
    let p_rf_3 = p_rf_3?;
    let held = g7250_proto::mgmt::payload::parse_set_calibration(set).ok().and_then(|h| crate::calset::held_value(h.entries, "P-RF-2", Some(p_rf_3)));
    let t = match held {
        // The set's t_settle in force: P-RF-3 in mode 1 takes t_rf_off = 97.75 ms - that t_settle
        // (Annex P "Measurement build"), no key if that is not above 0; mode 0 keeps its measured
        // fall time. 0.7's own pair already holds its guard (ctl's derivation).
        Some(p2) if p_rf_3.first() == Some(&1) && p_rf_3.len() == 9 => {
            let t_settle = u32::from_be_bytes([*p2.first()?, *p2.get(1)?, *p2.get(2)?, *p2.get(3)?]);
            let t_rf_off = mode_1_t_rf_off(t_settle, g7250_safety::keyseq::FACTS.bias_settle_us)?;
            let mut p3 = [0u8; 9];
            p3.copy_from_slice(p_rf_3);
            p3[5..9].copy_from_slice(&t_rf_off.to_be_bytes());
            crate::calset::relay_timing(p2, &p3)?
        }
        Some(p2) => crate::calset::relay_timing(p2, p_rf_3)?,
        None => crate::calset::relay_timing(p_rf_2?, p_rf_3)?,
    };
    Some(Relays::new(t, RX_UNKNOWN))
}

/// P-RF-3 mode 1's guard time under the flag: 97.75 ms (relays::KEY_BUDGET_US; 0153) minus the
/// settle step's length in force,
/// the longer of `t_settle` and the bias settle time (spec ed0cc27; `relays::settle_in_force_us`).
/// `None` (no key) unless it is above 0.
pub fn mode_1_t_rf_off(t_settle_us: u32, bias_us: Option<u32>) -> Option<u32> {
    let settle = g7250_safety::relays::settle_in_force_us(t_settle_us, bias_us);
    u32::try_from(KEY_BUDGET_US.checked_sub(settle)?).ok().filter(|&t| t > 0)
}

/// [`relays_with`] with this build's 0.7 pair while it is built in; until then the release route
/// (`calset::relays_of_set`: the set's P-RF-2 and `BUILD_P_RF_3`), so a measurement build never
/// has relays a release would not have before check 0.7.
pub fn relays_of_set(set: &[u8]) -> Option<Relays> {
    match (P_RF_2, P_RF_3) {
        (Some(a), Some(b)) => relays_with(set, Some(&a), Some(&b)),
        _ => crate::calset::relays_of_set(set),
    }
}

/// The two A1.7 entries a measurement build logs at start (each at most `logring::TEXT` bytes), so
/// that a preflight (ctl) can check the radio runs check 0.7's values: the build's kind with its
/// P-RF-2 and P-RF-3 as hex ("none" if not built in), and the chain A bit of each `tx_band`
/// entry ('-' if not confirmed). The text "measurement build:" is on board
/// check-no-test-text.py's FORBID list: never in a release image.
pub fn start_lines() -> [heapless::String<{ g7250_safety::logring::TEXT }>; 2] {
    start_lines_of(P_RF_2.as_ref().map(|v| &v[..]), P_RF_3.as_ref().map(|v| &v[..]), &CHAIN_A_BIT)
}

fn start_lines_of(p_rf_2: Option<&[u8]>, p_rf_3: Option<&[u8]>, bits: &[Option<u8>; TX_BANDS.len()]) -> [heapless::String<{ g7250_safety::logring::TEXT }>; 2] {
    use core::fmt::Write;
    let hex = |w: &mut heapless::String<{ g7250_safety::logring::TEXT }>, v: Option<&[u8]>| match v {
        Some(v) => v.iter().try_for_each(|b| write!(w, "{b:02x}")),
        None => w.write_str("none"),
    };
    let mut a = heapless::String::new();
    let _ = a.write_str("measurement build: P-RF-2 ").and_then(|_| hex(&mut a, p_rf_2)).and_then(|_| a.write_str(" P-RF-3 ")).and_then(|_| hex(&mut a, p_rf_3));
    let mut b = heapless::String::new();
    let _ = b.write_str("measurement build: chain A bits ");
    for x in bits {
        let _ = match x {
            Some(x) => write!(b, "{x}"),
            None => b.write_char('-'),
        };
    }
    [a, b]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_1_s_guard_time_is_97_75_ms_minus_the_settle_step_s_length_ed0cc27_0153() {
        // t_settle the longer, or the bias settle unknown: 97.75 ms (B10.5 less t_step, 0153) minus
        // t_settle.
        assert_eq!(mode_1_t_rf_off(10_000, None), Some(87_750));
        assert_eq!(mode_1_t_rf_off(10_000, Some(5_000)), Some(87_750));
        // The bias settle the longer: it takes t_settle's place.
        assert_eq!(mode_1_t_rf_off(10_000, Some(30_000)), Some(67_750));
        assert_eq!(mode_1_t_rf_off(10_000, Some(30_001)), Some(67_749));
        // Nothing left: no key.
        assert_eq!(mode_1_t_rf_off(10_000, Some(97_749)), Some(1));
        assert_eq!(mode_1_t_rf_off(10_000, Some(97_750)), None);
        assert_eq!(mode_1_t_rf_off(97_750, None), None);
        assert_eq!(mode_1_t_rf_off(97_751, None), None);
    }

    #[test]
    fn the_measurement_build_s_relays_come_from_0_7_s_encoded_pair_unchanged_and_a_key_waits_their_settle_0123() {
        use g7250_safety::keypath::{KeyPath, Keyer, Requests};
        use g7250_safety::relays::{RfGoneBy, Timing};
        use g7250_safety::tx::{ARM_MAGIC, ArmContext, KeyContext, KeyPermit, Measured, RfActuator, Source, TxCore};
        let rf2 = |t: u32, re: u8| [&t.to_be_bytes()[..], &[re]].concat();
        let rf3 = |mode: u8, p: u32, t: u32| [&[mode][..], &p.to_be_bytes(), &t.to_be_bytes()].concat();
        let stored = |v: &[u8]| { let mut s = std::vec![0u8, 0, 0, 1, 3, b'c', b'a', b'l', 6]; s.extend_from_slice(b"P-RF-2"); s.extend_from_slice(&(v.len() as u16).to_be_bytes()); s.extend_from_slice(v); s };
        // ctl's pair for a longest settle of 10 ms: t_settle 11 000 µs (its + 10 %), mode 1,
        // t_rf_off 86 750 µs (97.75 ms - 11 ms, 0153). Taken unchanged: no second + 10 %.
        let (p2, p3) = (rf2(11_000, 0), rf3(1, 0, 86_750));
        let r = relays_with(&[], Some(&p2), Some(&p3)).unwrap();
        assert_eq!(r.timing(), Timing { t_settle_us: 11_000, recommand_before_settled: false, rf_gone: RfGoneBy::Guard { t_rf_off_us: 86_750 } });
        // A P-RF-2 held by the stored set takes the place of 0.7's (0123 point 2), and mode 1's
        // guard is 97.75 ms - the t_settle in force (Annex P "Measurement build"; 0153): the set's
        // 10 ms gives 87 750, its 20 ms 77 750 (not "no relays"), its re-command flag too.
        let held = |t: u32| relays_with(&stored(&rf2(t, 1)), Some(&p2), Some(&p3)).map(|r| r.timing());
        assert_eq!(held(10_000), Some(Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Guard { t_rf_off_us: 87_750 } }));
        assert_eq!(held(20_000), Some(Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone: RfGoneBy::Guard { t_rf_off_us: 77_750 } }));
        assert_eq!(held(97_749).map(|t| t.t_rf_off_us()), Some(1));
        assert_eq!(held(97_750), None, "t_rf_off would be 0: no key");
        // A broken one is not held, so 0.7's pair stands, unchanged.
        assert_eq!(relays_with(&stored(&rf2(0, 1)), Some(&p2), Some(&p3)).unwrap().timing(), r.timing());
        // P-RF-3 in mode 0 (a threshold) is not recomputed: its t_rf_off is a measured fall time.
        let p3_0 = rf3(0, 500, 80_000);
        assert_eq!(relays_with(&stored(&rf2(10_000, 1)), Some(&p2), Some(&p3_0)).unwrap().timing().t_rf_off_us(), 80_000);
        // No relays: no P-RF-3; no P-RF-2 anywhere; a value that does not decode; a pair above
        // 97.75 ms (11 000 + 86 751 µs; 0153).
        assert!(relays_with(&[], Some(&p2), None).is_none());
        assert!(relays_with(&[], None, Some(&p3)).is_none());
        assert!(relays_with(&[], Some(&rf2(0, 0)), Some(&p3)).is_none());
        assert!(relays_with(&[], Some(&p2), Some(&rf3(1, 0, 86_751))).is_none());
        // This build: 0.7's pair not built in, so the release route, which has none either.
        assert_eq!((P_RF_2, P_RF_3), (None, None));
        assert!(relays_of_set(&stored(&rf2(10_000, 1))).is_none());
        // As p2.rs: before the values are in, a key is refused; with them, the first key waits
        // the provisional t_settle (11 ms), then keys.
        struct Rf;
        impl RfActuator for Rf {
            fn unkey(&mut self) {}
        }
        impl Keyer for Rf {
            fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let m = Measured { bias_words: Some([0; 3]), drive_map: Some(()), power_detector: Some(()), swr_limits: Some(()), temperature: Some(()), supply: Some(()), rf_off: Some(()), tr_timing: Some(()), underrun_ms: Some(50), reset_ram_kept: Some(()), atu: None };
        let ctx = KeyContext { freq_in_range: true, rf_path_ready: false, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let w = ((14_100_000u64 << 32) / 122_880_000) as u32;
        let ptt = Requests { ptt: true, duc0: Some(w), ..Default::default() };
        let armed = |relays: Option<Relays>| {
            let mut tx = TxCore::new(1, &m);
            let v = tx.token() ^ ARM_MAGIC;
            tx.write_tx_arm(v, &ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }, &mut Rf);
            let mut k = KeyPath::new();
            k.set_closed_bands(0);
            k.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
            k.pa_enable(true, &mut tx, &mut Rf);
            k.set_relays(relays);
            (tx, k)
        };
        let (mut tx, mut k) = armed(relays_of_set(&[]));
        k.on_high_priority(ptt, 0, &mut tx, &ctx, &mut Rf);
        assert!(!k.poll_relays(20, &mut tx, &ctx, &mut Rf));
        assert_eq!((k.keyed(), k.relay_wait()), (None, None), "no values: refused, not waiting");
        let (mut tx, mut k) = armed(relays_with(&[], Some(&p2), Some(&p3)));
        k.on_high_priority(ptt, 0, &mut tx, &ctx, &mut Rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)));
        assert!(!k.poll_relays(10, &mut tx, &ctx, &mut Rf));
        assert!(k.poll_relays(11, &mut tx, &ctx, &mut Rf));
        assert_eq!(k.keyed(), Some(Source::Ptt));
    }

    #[test]
    fn a_measurement_build_logs_its_kind_its_0_7_pair_and_its_chain_a_bits_at_start() {
        // For ctl's preflight: the radio runs check 0.7's values. Each entry fits A1.7's 72 bytes.
        let [a, b] = start_lines();
        assert_eq!(a.as_str(), "measurement build: P-RF-2 none P-RF-3 none");
        assert_eq!(b.as_str(), "measurement build: chain A bits ----------");
        let p2 = [0u8, 0, 0x2A, 0xF8, 0];
        let p3 = [1u8, 0, 0, 0, 0, 0, 1, 0x56, 0xC6];
        let mut bits = CHAIN_A_BIT;
        bits[0] = Some(0);
        bits[3] = Some(6);
        let [a, b] = start_lines_of(Some(&p2), Some(&p3), &bits);
        assert_eq!(a.as_str(), "measurement build: P-RF-2 00002af800 P-RF-3 0100000000000156c6");
        assert_eq!(b.as_str(), "measurement build: chain A bits 0--6------");
        assert!(a.len() <= g7250_safety::logring::TEXT && b.len() <= g7250_safety::logring::TEXT);
        // The FORBID text of board/check-no-test-text.py: never in a release image.
        let check = include_str!("../../../board/check-no-test-text.py");
        assert!(check.lines().any(|l| l.starts_with("FORBID = [") && l.contains("b\"measurement build:\"")), "on FORBID");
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
