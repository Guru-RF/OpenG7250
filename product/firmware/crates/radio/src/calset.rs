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
}
