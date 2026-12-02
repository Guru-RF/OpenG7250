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

/// The encodings of Table P-4 (proposed 0106, amended spec f181048): each value is checked as
/// `SET_CALIBRATION` takes it, MSB first, its length and every rule of its row; a value that breaks
/// one gets 48 (A1.12 item 1; 0095's rules). The table's general rule: a used count, time or
/// capacity of 0, a u8 flag outside its listed values, or a field a flag leaves unused that is not
/// 0. Values not in Table P-4 are not checked here.
pub mod p4 {
    use super::Bad;

    fn u32_at(v: &[u8], at: usize) -> u32 {
        u32::from_be_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]])
    }

    fn len(v: &[u8], n: usize) -> Result<(), Bad> {
        if v.len() == n { Ok(()) } else { Err(Bad) }
    }

    /// A set count `n`: 1, or one set per `tx_band` entry (as P-SEN-1, Table P-2).
    fn set_count(n: u8) -> Result<usize, Bad> {
        let n = n as usize;
        if n == 1 || n == crate::record::TX_BANDS.len() { Ok(n) } else { Err(Bad) }
    }

    /// P-RF-2: `t_settle` (u32, µs, above 0); re-command before settled (u8: 0 no, 1 yes).
    pub fn p_rf_2(v: &[u8]) -> Result<(), Bad> {
        len(v, 5)?;
        if v[4] > 1 || u32_at(v, 0) == 0 { Err(Bad) } else { Ok(()) }
    }

    /// P-RF-3: mode (u8: 0 threshold `P_rf_off`, 1 guard time `t_rf_off`); `P_rf_off` (u32, mW);
    /// `t_rf_off` (u32, µs); the field the mode does not use is 0.
    pub fn p_rf_3(v: &[u8]) -> Result<(), Bad> {
        len(v, 9)?;
        // The guard time is a time: above 0 when mode 1 uses it.
        match (v[0], u32_at(v, 1), u32_at(v, 5)) {
            (0, _, 0) => Ok(()),
            (1, 0, t) if t > 0 => Ok(()),
            _ => Err(Bad),
        }
    }

    /// P-PWR-1: n (u8); per set: point count k (u8, 2-32), then k points of drive (u8, 0-255,
    /// increasing) and forward power (u32, mW, PEP).
    pub fn p_pwr_1(v: &[u8]) -> Result<(), Bad> {
        let (&n, mut rest) = v.split_first().ok_or(Bad)?;
        for _ in 0..set_count(n)? {
            let (&k, r) = rest.split_first().ok_or(Bad)?;
            if !(2..=32).contains(&k) || r.len() < 5 * k as usize {
                return Err(Bad);
            }
            let (pts, r) = r.split_at(5 * k as usize);
            if pts.chunks(5).zip(pts.chunks(5).skip(1)).any(|(a, b)| b[0] <= a[0]) {
                return Err(Bad);
            }
            rest = r;
        }
        if rest.is_empty() { Ok(()) } else { Err(Bad) }
    }

    /// P-PWR-3: the margin on the PEP bound (u16, per mille).
    pub fn p_pwr_3(v: &[u8]) -> Result<(), Bad> {
        len(v, 2)
    }

    /// P-PWR-4: faster protection needed (u8: 0 no, 1 yes); if 1, the reaction time it needs
    /// (u32, µs). Always 5 bytes: with the flag 0 the time is 0, with the flag 1 above 0 (f181048).
    pub fn p_pwr_4(v: &[u8]) -> Result<(), Bad> {
        len(v, 5)?;
        match (v[0], u32_at(v, 1)) {
            (0, 0) => Ok(()),
            (1, t) if t > 0 => Ok(()),
            _ => Err(Bad),
        }
    }

    /// P-PWR-5: the transmit bias, DAC codes of channels 2, 7 and 8 (3 × u16, the DAC's code).
    pub fn p_pwr_5(v: &[u8]) -> Result<[u16; 3], Bad> {
        len(v, 6)?;
        Ok([u16::from_be_bytes([v[0], v[1]]), u16::from_be_bytes([v[2], v[3]]), u16::from_be_bytes([v[4], v[5]])])
    }

    /// P-SEN-2: count (u8); per sensor: kind and index (u8, u8, as 0098), read period (u32, µs),
    /// response time (u32, µs), detection time of missing, stuck or out of range (u32, ms). The
    /// count at least 1; each kind and index pair at most once; the three times above 0
    /// (f181048). The kinds themselves are 0098's (proposed) to check.
    pub fn p_sen_2(v: &[u8]) -> Result<(), Bad> {
        let (&n, rest) = v.split_first().ok_or(Bad)?;
        let n = n as usize;
        if n == 0 {
            return Err(Bad);
        }
        len(rest, 14 * n)?;
        let id = |i: usize| (rest[14 * i], rest[14 * i + 1]);
        for i in 0..n {
            let times = [2, 6, 10].map(|o| u32_at(rest, 14 * i + o));
            if (0..i).any(|j| id(j) == id(i)) || times.contains(&0) {
                return Err(Bad);
            }
        }
        Ok(())
    }

    /// P-SEN-3: threshold (u32, mW); `t_blank` (u32, µs); the shortest CW element gap where the
    /// check runs (u32, µs). The two times above 0 (the general rule, f181048).
    pub fn p_sen_3(v: &[u8]) -> Result<(), Bad> {
        len(v, 12)?;
        if u32_at(v, 4) == 0 || u32_at(v, 8) == 0 { Err(Bad) } else { Ok(()) }
    }

    /// P-SEN-4: the time constant of the PA temperature filter (u32, ms, above 0).
    pub fn p_sen_4(v: &[u8]) -> Result<(), Bad> {
        len(v, 4)?;
        if u32_at(v, 0) == 0 { Err(Bad) } else { Ok(()) }
    }

    /// P-SEN-5 (0106 point 5, f181048): n (u8, 1-16), then per set a receive frequency range:
    /// start (u32, Hz), stop (u32, Hz, above start), level at ADC full scale (i32, 0.01 dBm); the
    /// ranges in rising order, not overlapping. Level 2 and outside the freeze rule (0096): r1.0
    /// decodes and checks it only.
    pub fn p_sen_5(v: &[u8]) -> Result<(), Bad> {
        let (&n, rest) = v.split_first().ok_or(Bad)?;
        let n = n as usize;
        if !(1..=16).contains(&n) {
            return Err(Bad);
        }
        len(rest, 12 * n)?;
        let mut last_stop = None;
        for i in 0..n {
            let (start, stop) = (u32_at(rest, 12 * i), u32_at(rest, 12 * i + 4));
            if stop <= start || last_stop.is_some_and(|l| start <= l) {
                return Err(Bad);
            }
            last_stop = Some(stop);
        }
        Ok(())
    }

    /// P-TIM-1: the delay from the DUC input to the coupler (u32, ns, above 0).
    pub fn p_tim_1(v: &[u8]) -> Result<(), Bad> {
        len(v, 4)?;
        if u32_at(v, 0) == 0 { Err(Bad) } else { Ok(()) }
    }

    /// P-TIM-2: the DUC FIFO capacity while keyed (u32, samples); the underrun time (u32, µs),
    /// within the bounds of B10.5: above 0, at most 500 ms (the firmware's own floor, the key
    /// latency plus a DUC packet period, is the tx core's: tx::Measured::underrun_ms 2-500 ms).
    pub fn p_tim_2(v: &[u8]) -> Result<(), Bad> {
        len(v, 8)?;
        let u = u32_at(v, 4);
        // The FIFO capacity above 0 too (f181048).
        if u32_at(v, 0) == 0 || u == 0 || u > 500_000 { Err(Bad) } else { Ok(()) }
    }

    /// The checker of a Table P-4 id, `None` for an id not in Table P-4.
    pub fn checker(id: &[u8]) -> Option<fn(&[u8]) -> Result<(), Bad>> {
        Some(match id {
            b"P-RF-2" => p_rf_2,
            b"P-RF-3" => p_rf_3,
            b"P-PWR-1" => p_pwr_1,
            b"P-PWR-3" => p_pwr_3,
            b"P-PWR-4" => p_pwr_4,
            b"P-PWR-5" => |v| p_pwr_5(v).map(|_| ()),
            b"P-SEN-2" => p_sen_2,
            b"P-SEN-3" => p_sen_3,
            b"P-SEN-4" => p_sen_4,
            b"P-SEN-5" => p_sen_5,
            b"P-TIM-1" => p_tim_1,
            b"P-TIM-2" => p_tim_2,
            _ => return None,
        })
    }
}

/// Every Table P-4 value of a set's entries decodes (0106); `Err` at the first that does not
/// (48). Entries that do not parse are the caller's 17 or 48 already.
pub fn check_table_p4(entries: &[u8]) -> Result<(), Bad> {
    for (id, v) in payload::calibration_entries(entries).flatten() {
        if let Some(check) = p4::checker(id) {
            check(v)?;
        }
    }
    Ok(())
}

/// P-PWR-5 of a set's entries: `Ok(None)` if it holds none, `Err` if it does not decode.
pub fn p_pwr_5(entries: &[u8]) -> Result<Option<[u16; 3]>, Bad> {
    payload::calibration_value(entries, "P-PWR-5").map(p4::p_pwr_5).transpose()
}

/// P-PWR-5 of a stored set as `SET_CALIBRATION` gave it, complete or not; `None` if there is no
/// set or it holds none (a measurement build keys with it under the flag, proposed 0112).
pub fn p_pwr_5_of_set(set: &[u8]) -> Option<[u16; 3]> {
    let h = payload::parse_set_calibration(set).ok()?;
    p_pwr_5(h.entries).ok().flatten()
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
    fn table_p4_encodings_decode_and_every_broken_rule_is_refused_0106() {
        use super::p4::*;
        let b = crate::record::TX_BANDS.len() as u8;
        let be = |x: u32| x.to_be_bytes();
        // P-RF-2: 5 bytes, the flag 0 or 1.
        let mut v = be(1500).to_vec();
        v.push(1);
        assert_eq!(p_rf_2(&v), Ok(()));
        v[4] = 2;
        assert_eq!(p_rf_2(&v), Err(Bad));
        assert_eq!(p_rf_2(&v[..4]), Err(Bad));
        assert_eq!(p_rf_2(&[0, 0, 0, 0, 1]), Err(Bad), "t_settle 0 (the general rule, f181048)");
        // P-RF-3: the field the mode does not use is 0.
        let rf3 = |mode: u8, p: u32, t: u32| [&[mode][..], &be(p), &be(t)].concat();
        assert_eq!((p_rf_3(&rf3(0, 50, 0)), p_rf_3(&rf3(1, 0, 3000))), (Ok(()), Ok(())));
        assert_eq!((p_rf_3(&rf3(0, 50, 1)), p_rf_3(&rf3(1, 1, 3000)), p_rf_3(&rf3(2, 0, 0))), (Err(Bad), Err(Bad), Err(Bad)));
        assert_eq!(p_rf_3(&rf3(1, 0, 0)), Err(Bad), "a guard time of 0");
        // P-PWR-1: n 1 or one per band; k 2-32; the drive strictly increasing; nothing after.
        let set = |pts: &[(u8, u32)]| {
            let mut v = std::vec![pts.len() as u8];
            for (d, mw) in pts {
                v.push(*d);
                v.extend_from_slice(&be(*mw));
            }
            v
        };
        let one = set(&[(0, 0), (128, 40_000), (255, 100_000)]);
        assert_eq!(p_pwr_1(&[&[1][..], &one].concat()), Ok(()));
        let all: std::vec::Vec<u8> = core::iter::once(b).chain((0..b).flat_map(|_| one.clone())).collect();
        assert_eq!(p_pwr_1(&all), Ok(()), "one set per band");
        assert_eq!(p_pwr_1(&[&[2][..], &one, &one].concat()), Err(Bad), "n neither 1 nor the band count");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(0, 0)])].concat()), Err(Bad), "k below 2");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(10, 0), (10, 5)])].concat()), Err(Bad), "drive not increasing");
        assert_eq!(p_pwr_1(&[&[1][..], &one, &[0]].concat()), Err(Bad), "a byte after the last set");
        assert_eq!(p_pwr_1(&[&[1][..], &one[..one.len() - 1]].concat()), Err(Bad), "cut");
        // P-PWR-3, P-SEN-4, P-TIM-1: their lengths.
        assert_eq!((p_pwr_3(&[0, 50]), p_pwr_3(&[0, 50, 0])), (Ok(()), Err(Bad)));
        assert_eq!((p_sen_4(&be(30_000)), p_sen_4(&[0; 3]), p_sen_4(&be(0))), (Ok(()), Err(Bad), Err(Bad)));
        assert_eq!((p_tim_1(&be(800)), p_tim_1(&[0; 5]), p_tim_1(&be(0))), (Ok(()), Err(Bad), Err(Bad)));
        // P-PWR-4: 5 bytes; the flag 0 (time 0) or 1.
        assert_eq!((p_pwr_4(&[0, 0, 0, 0, 0]), p_pwr_4(&[&[1][..], &be(200)].concat())), (Ok(()), Ok(())));
        assert_eq!((p_pwr_4(&[0, 0, 0, 0, 1]), p_pwr_4(&[2, 0, 0, 0, 0]), p_pwr_4(&[0])), (Err(Bad), Err(Bad), Err(Bad)));
        assert_eq!(p_pwr_4(&[1, 0, 0, 0, 0]), Err(Bad), "flag 1 with a time of 0 (f181048)");
        // P-PWR-5: three DAC codes, MSB first.
        assert_eq!(p_pwr_5(&[0x01, 0x00, 0x02, 0x00, 0x0F, 0xFF]), Ok([0x0100, 0x0200, 0x0FFF]));
        assert_eq!((p_pwr_5(&[0; 5]), p_pwr_5(&[0; 7])), (Err(Bad), Err(Bad)));
        // P-SEN-2: 1 + 14 per sensor; at least one; a sensor once; the three times above 0.
        let sensor = |kind: u8, index: u8, t: [u32; 3]| [&[kind, index][..], &be(t[0]), &be(t[1]), &be(t[2])].concat();
        let two = [&[2][..], &sensor(0, 0, [1000, 2000, 50]), &sensor(2, 0, [1000, 2000, 50])].concat();
        assert_eq!(p_sen_2(&two), Ok(()));
        assert_eq!(p_sen_2(&[0]), Err(Bad), "a count of 0");
        assert_eq!(p_sen_2(&[&[2][..], &sensor(0, 0, [1, 1, 1]), &sensor(0, 0, [1, 1, 1])].concat()), Err(Bad), "the same sensor twice");
        for t in [[0, 1, 1], [1, 0, 1], [1, 1, 0]] {
            assert_eq!(p_sen_2(&[&[1][..], &sensor(0, 0, t)].concat()), Err(Bad), "{t:?}");
        }
        assert_eq!(p_sen_2(&two[..two.len() - 1]), Err(Bad), "cut");
        // P-SEN-3: 12 bytes, the two times above 0.
        assert_eq!(p_sen_3(&[&be(10)[..], &be(500), &be(2000)].concat()), Ok(()));
        assert_eq!((p_sen_3(&[0; 12]), p_sen_3(&[0; 11])), (Err(Bad), Err(Bad)));
        // P-SEN-5: 1-16 receive frequency ranges, rising and apart (0106 point 5).
        let range = |a: u32, z: u32, l: i32| [&be(a)[..], &be(z), &l.to_be_bytes()].concat();
        let ok = [&[2][..], &range(100_000, 30_000_000, -1000), &range(30_000_001, 55_000_000, -1200)].concat();
        assert_eq!(p_sen_5(&ok), Ok(()));
        assert_eq!(p_sen_5(&[0]), Err(Bad), "n of 0");
        assert_eq!(p_sen_5(&[&[17][..], &std::vec![0; 12 * 17]].concat()), Err(Bad), "n above 16");
        assert_eq!(p_sen_5(&[&[1][..], &range(5, 5, 0)].concat()), Err(Bad), "stop not above start");
        assert_eq!(p_sen_5(&[&[2][..], &range(10, 20, 0), &range(20, 30, 0)].concat()), Err(Bad), "overlapping");
        assert_eq!(p_sen_5(&[&[2][..], &range(30, 40, 0), &range(10, 20, 0)].concat()), Err(Bad), "not rising");
        assert_eq!(p_sen_5(&ok[..ok.len() - 1]), Err(Bad), "cut");
        let _ = b;
        // P-TIM-2: the underrun time above 0 and at most 500 ms (B10.5).
        assert_eq!(p_tim_2(&[&be(4096)[..], &be(500_000)].concat()), Ok(()));
        assert_eq!((p_tim_2(&[&be(4096)[..], &be(500_001)].concat()), p_tim_2(&[&be(4096)[..], &be(0)].concat()), p_tim_2(&[0; 7])), (Err(Bad), Err(Bad), Err(Bad)));
        assert_eq!(p_tim_2(&[&be(0)[..], &be(1000)].concat()), Err(Bad), "a FIFO capacity of 0 (f181048)");
        // Not in Table P-4: no checker (P-RX-2 has Table P-1's; P-RF-1 waits for HIS-07).
        for id in [&b"P-RX-2"[..], b"P-RF-1", b"P-ATU-1", b"P-SYS-1"] {
            assert!(checker(id).is_none());
        }
        // A set: every Table P-4 value checked, the first bad one refuses it.
        let good = set_of(&[("P-PWR-3", &[0, 50]), ("P-TIM-1", &be(800))]);
        assert_eq!(check_table_p4(&good[8..]), Ok(()));
        let bad = set_of(&[("P-PWR-3", &[0, 50]), ("P-TIM-1", &[0; 3])]);
        assert_eq!(check_table_p4(&bad[8..]), Err(Bad));
        assert_eq!(p_pwr_5_of_set(&set_of(&[("P-PWR-5", &[0, 1, 0, 2, 0, 3])])), Some([1, 2, 3]));
    }

    fn set_of(entries: &[(&str, &[u8])]) -> std::vec::Vec<u8> {
        set(entries)
    }
}
