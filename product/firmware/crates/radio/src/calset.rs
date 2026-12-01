// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Values of the calibration set (A1.12) that this firmware uses at run time.

use g7250_proto::mgmt::payload;
use g7250_safety::rx_frame::{Bad, RxCal};

/// P-RX-2 from a set's entries (Table M-5): `Ok(None)` if the set does not hold it, `Err` if
/// its value does not decode (Table P-1; 0060).
pub fn rx_cal(entries: &[u8]) -> Result<Option<RxCal>, Bad> {
    payload::calibration_value(entries, "P-RX-2").map(RxCal::decode).transpose()
}

/// P-RX-2 from a stored set as `SET_CALIBRATION` gave it (date, source, entries); `None` if
/// there is no set, it does not parse, or it holds no valid P-RX-2.
pub fn rx_cal_of_set(set: &[u8]) -> Option<RxCal> {
    let h = payload::parse_set_calibration(set).ok()?;
    rx_cal(h.entries).ok().flatten()
}

/// Source of a P-RX-2 candidate set (the T-B6-28 confirmation route of Annex P; 0060): a
/// `SET_CALIBRATION` with this source that holds P-RX-2 and nothing else. Only a test build
/// (app feature `prx2-candidate`) takes it, into RAM, never into the store; any other build
/// refuses it with 48 (`mgmt::Ctx::prx2_candidates`).
pub const CANDIDATE_SOURCE: &[u8] = b"p-rx-2-candidate";

/// Whether a `SET_CALIBRATION` payload carries the candidate source.
pub fn is_candidate(set: &[u8]) -> bool {
    payload::parse_set_calibration(set).is_ok_and(|h| h.source == CANDIDATE_SOURCE)
}

/// The P-RX-2 of a candidate set: `None` unless the source is `CANDIDATE_SOURCE`, the only
/// entry is P-RX-2 and its value decodes (Table P-1).
pub fn candidate(set: &[u8]) -> Option<RxCal> {
    let h = payload::parse_set_calibration(set).ok()?;
    if h.source != CANDIDATE_SOURCE {
        return None;
    }
    let mut e = payload::calibration_entries(h.entries);
    let (id, v) = e.next()?.ok()?;
    if id != b"P-RX-2" || e.next().is_some() {
        return None;
    }
    RxCal::decode(v).ok()
}

/// Proposed 0094 (b; not in force before ON8ST decides, and (a) would not need it): where each
/// Annex P value lives. A **unit** value is measured per unit and goes into the calibration set
/// (A1.12); a **board** value is fixed in Table P-1 by a spec change and built into the firmware,
/// never written over the network.
pub mod values {
    /// Where a value of Annex P lives under 0094 (b).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Kind {
        /// In the calibration set (0094 item 2).
        Unit,
        /// In the build only (0094 item 3; Table P-4's kind column for P-RF-3; point 6).
        Board,
        /// Neither ("—", 0094 point 6): a fact, drill result or build value, settled by a spec
        /// change and built where the firmware uses it; never data of a set.
        Neither,
    }

    /// 0094 item 2: P-RX-2, P-SEN-1, P-SEN-5, P-PWR-1, P-PWR-5, P-ATU-1, and P-SEN-3 and P-RF-2
    /// where they differ per unit (so a set may hold them).
    pub const UNIT: [&str; 8] = ["P-RX-2", "P-SEN-1", "P-SEN-3", "P-SEN-5", "P-PWR-1", "P-PWR-5", "P-ATU-1", "P-RF-2"];
    /// 0094 item 3: P-SEN-2, P-SEN-4, P-PWR-2, P-PWR-3, P-PWR-4, P-TIM; P-RF-3 (Table P-4, 0106);
    /// and the board's design facts of point 6 (spec 0aa7b4a): P-RF-1, P-RF-4, P-RF-5, P-ANT-1.
    pub const BOARD: [&str; 12] = ["P-SEN-2", "P-SEN-4", "P-PWR-2", "P-PWR-3", "P-PWR-4", "P-TIM-1", "P-TIM-2", "P-RF-1", "P-RF-3", "P-RF-4", "P-RF-5", "P-ANT-1"];

    /// The kind of an Annex P id (0094 point 6): every other Annex P id is "—" (P-RX-1, P-TX-1,
    /// P-NET-*, P-SYS-*, P-L2-*); `None` for an id outside Annex P.
    pub fn kind(id: &[u8]) -> Option<Kind> {
        if UNIT.iter().any(|u| u.as_bytes() == id) {
            Some(Kind::Unit)
        } else if BOARD.iter().any(|b| b.as_bytes() == id) {
            Some(Kind::Board)
        } else if g7250_proto::mgmt::payload::PARAMETER_IDS.iter().any(|k| k.as_bytes() == id) {
            Some(Kind::Neither)
        } else {
            None
        }
    }

    /// The unit values the freeze rule needs in the stored set (Annex P "Freeze rule", 0035:
    /// groups P-RF, P-PWR, P-SEN and P-TIM, and P-RX-2, P-TX-1, P-ATU-1, P-ANT-1, P-SYS-9).
    pub const FREEZE_UNIT: [&str; 8] = UNIT;

    /// Record `tx` bit 4 under 0094 (b), item 4: the stored set holds every unit value of the
    /// freeze rule, and the build holds every board value and the freeze rule's facts and drill
    /// results, P-TX-1 and P-SYS-9 (point 6).
    /// `build_complete` is the build's side; this build holds none (Annex P pending).
    pub fn tx_bit_4(set_entries: &[u8], build_complete: bool) -> bool {
        build_complete && FREEZE_UNIT.iter().all(|id| g7250_proto::mgmt::payload::calibration_value(set_entries, id).is_some())
    }

    /// The board values of this build: none yet (Annex P pending; the first build with P-PWR-2
    /// follows the measurements, 0094 Cost).
    pub const BUILD_COMPLETE: bool = false;
}

/// A set entry that is not a unit value under 0094 (b) point 6: a board id or a "—" id, never data
/// of a set (48, as an unknown id).
pub fn holds_board_value(entries: &[u8]) -> bool {
    payload::calibration_entries(entries).flatten().any(|(id, _)| matches!(values::kind(id), Some(values::Kind::Board | values::Kind::Neither)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(entries: &[(&str, &[u8])]) -> std::vec::Vec<u8> {
        let mut v = std::vec![0, 0, 0, 1, 3, b'c', b'a', b'p'];
        for (id, val) in entries {
            v.push(id.len() as u8);
            v.extend_from_slice(id.as_bytes());
            v.extend_from_slice(&(val.len() as u16).to_be_bytes());
            v.extend_from_slice(val);
        }
        v
    }

    #[test]
    fn p_rx_2_from_the_set() {
        let mut good = std::vec![0u8, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
        good.extend_from_slice(&[0; 10]);
        let s = set(&[("P-RF-2", &[1, 2]), ("P-RX-2", &good)]);
        let c = rx_cal_of_set(&s).unwrap();
        assert_eq!((c.ddc0_offset, c.rate_mask()), (5, 0b0001));
        assert_eq!(rx_cal_of_set(&set(&[("P-RF-2", &[1, 2])])), None);
        assert_eq!(rx_cal(&set(&[("P-RX-2", &[0, 3])])[8..]), Err(Bad));
        assert_eq!(rx_cal_of_set(&[0u8; 37][32..]), None, "no set stored (37 zero bytes)");
    }

    fn with_source(src: &[u8], entries: &[(&str, &[u8])]) -> std::vec::Vec<u8> {
        let s = set(entries);
        let mut v = std::vec![0, 0, 0, 1, src.len() as u8];
        v.extend_from_slice(src);
        v.extend_from_slice(&s[8..]);
        v
    }

    #[test]
    fn candidate_sets() {
        let mut good = std::vec![0u8, 1, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
        good.extend_from_slice(&[0; 10]);
        let c = with_source(CANDIDATE_SOURCE, &[("P-RX-2", &good)]);
        assert!(is_candidate(&c));
        assert_eq!(candidate(&c).map(|r| (r.ddc0_offset, r.rate_mask())), Some((1, 0b0001)));
        // The same entry under another source is an ordinary set, not a candidate.
        let plain = with_source(b"cap", &[("P-RX-2", &good)]);
        assert!(!is_candidate(&plain));
        assert_eq!(candidate(&plain), None);
        // Only P-RX-2, and only a value that decodes.
        assert!(is_candidate(&with_source(CANDIDATE_SOURCE, &[("P-RF-2", &[1, 2]), ("P-RX-2", &good)])));
        assert_eq!(candidate(&with_source(CANDIDATE_SOURCE, &[("P-RF-2", &[1, 2]), ("P-RX-2", &good)])), None);
        assert_eq!(candidate(&with_source(CANDIDATE_SOURCE, &[("P-RX-2", &good), ("P-RF-2", &[1, 2])])), None);
        assert_eq!(candidate(&with_source(CANDIDATE_SOURCE, &[("P-RX-2", &[0, 3])])), None);
        assert_eq!(candidate(&with_source(CANDIDATE_SOURCE, &[])), None);
        assert!(!is_candidate(&[0, 0]));
    }

    #[test]
    fn unit_values_go_into_the_set_board_values_never_and_tx_bit_4_needs_both_0094_b() {
        use super::values::*;
        assert_eq!(kind(b"P-PWR-1"), Some(Kind::Unit));
        assert_eq!(kind(b"P-PWR-2"), Some(Kind::Board));
        assert_eq!(kind(b"P-RF-3"), Some(Kind::Board), "Table P-4 kind column");
        assert_eq!(kind(b"P-SYS-9"), Some(Kind::Neither), "a drill result (point 6)");
        assert_eq!(kind(b"P-ANT-1"), Some(Kind::Board), "a design fact of the board (point 6)");
        assert_eq!(kind(b"P-XX-9"), None, "not an Annex P id");
        // Every Annex P id has a kind (point 6).
        for id in g7250_proto::mgmt::payload::PARAMETER_IDS {
            assert!(kind(id.as_bytes()).is_some(), "{id}");
        }
        // No id is both, and every placed id is an Annex P id.
        for u in UNIT {
            assert!(!BOARD.contains(&u), "{u}");
            assert!(g7250_proto::mgmt::payload::PARAMETER_IDS.contains(&u));
        }
        for b in BOARD {
            assert!(g7250_proto::mgmt::payload::PARAMETER_IDS.contains(&b));
        }
        // A set with a board value: refused (48 in SET_CALIBRATION).
        assert!(holds_board_value(&set(&[("P-PWR-1", &[1]), ("P-TIM-2", &[0; 8])])[8..]));
        assert!(!holds_board_value(&set(&[("P-PWR-1", &[1]), ("P-RF-2", &[0; 5])])[8..]));
        assert!(holds_board_value(&set(&[("P-PWR-1", &[1]), ("P-TX-1", &[1])])[8..]), "a \"—\" id: never in a set");
        assert!(holds_board_value(&set(&[("P-RF-1", &[1])])[8..]), "a board design fact");
        // tx bit 4: every unit value of the freeze rule in the set and the build's board values.
        let all: std::vec::Vec<(&str, &[u8])> = FREEZE_UNIT.iter().map(|id| (*id, &[0u8][..])).collect();
        let full = set(&all);
        assert!(tx_bit_4(&full[8..], true));
        assert!(!tx_bit_4(&full[8..], false), "the build lacks its board values");
        assert!(!tx_bit_4(&set(&all[1..])[8..], true), "one unit value missing");
        assert!(!BUILD_COMPLETE, "this build holds no board value yet");
    }
}
