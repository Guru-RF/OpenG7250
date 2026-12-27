// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
    RxCal::decode(held_value(h.entries, "P-RX-2", values::BUILD_P_RF_3)?).ok()
}

/// The held P-SEN-6 of a stored set (0094 point 6: a unit value; Table P-4, 0102; 0120): the PA
/// temperature and current laws. `None` if there is no set, it holds none, or it is not held:
/// then those registers stay invalid (Table P-1's placeholder; no build value is named).
pub fn p_sen_6_of_set(set: &[u8]) -> Option<crate::telemetry::PSen6> {
    let h = payload::parse_set_calibration(set).ok()?;
    crate::telemetry::decode_p_sen_6(held_value(h.entries, "P-SEN-6", values::BUILD_P_RF_3)?).ok()
}

/// The value of `id` in a stored set's entries when that entry is held at this start (0120:
/// judged as `SET_CALIBRATION` would judge it now, [`entry_held`], the rules joining it to the
/// build's values of 0119 included); `None` when the set has none or it is not held. The M2
/// readers of the stored set take their values only through this (P-RX-2, P-SEN-1, P-SEN-3), so
/// an entry that is not held counts as absent everywhere: SENSOR_VALID, the record's cal_info,
/// RF while not keyed.
pub fn held_value<'a>(entries: &'a [u8], id: &str, build_p_rf_3: Option<&[u8]>) -> Option<&'a [u8]> {
    let v = payload::calibration_value(entries, id)?;
    entry_held(id.as_bytes(), v, values::set_value_encoded, build_p_rf_3).then_some(v)
}

/// The forward-power row of Table A3-2 (A3.4c; Table A3-3): the detector kind of the stored set's
/// held P-SEN-1 (unit value), with this build's P_ssb_mean (P-PWR-2) and PEP margin (P-PWR-3),
/// board values (0094 (b)). `None` while any is missing: in a release every board value is pending,
/// so the row waits; the emulator keying build holds simulated ones.
pub fn fwd_limits_of_set(set: &[u8]) -> Option<g7250_safety::limits::FwdLimits> {
    fwd_limits_with(set, values::BUILD_P_PWR_2, values::BUILD_P_PWR_3)
}

/// [`fwd_limits_of_set`] against given build values (host tests).
pub fn fwd_limits_with(set: &[u8], build_p_pwr_2: Option<&[u8]>, build_p_pwr_3: Option<&[u8]>) -> Option<g7250_safety::limits::FwdLimits> {
    let detector = p_sen_1_of_set(set)?.detector;
    let p2 = PPwr2::decode(build_p_pwr_2?).ok()?;
    let p3 = build_p_pwr_3?;
    p4::p_pwr_3(p3).ok()?;
    Some(g7250_safety::limits::FwdLimits { detector, p_ssb_mean_mw: p2.p_ssb_mean_mw, pep_margin_permille: u16::from_be_bytes([p3[0], p3[1]]) as u32 })
}

/// The rows of Table A3-2 that the stored set and this build give (the board hands them to
/// KeyPath::set_calibrated_rows at start and after every calibration write): SWR, PA temperature
/// and supply from the build's P-PWR-2 (a board value, 0094 (b); 0095's encoding), the
/// forward-power row ([`fwd_limits_of_set`]) and "RF while not keyed" ([`rf_not_keyed_of_set`]);
/// without P-PWR-2 the supply row on its starting values, and the current row's built-in 23 A
/// (Table A3-2). Other rows without their values stay pending. A row acts only on readings, which
/// need the sensor's law from the set (P-SEN-1, P-SEN-6).
pub fn calibrated_rows_of_set(set: &[u8]) -> g7250_safety::limits::Thresholds {
    calibrated_rows_with(set, values::BUILD_P_PWR_2, values::BUILD_P_PWR_3)
}

/// [`calibrated_rows_of_set`] against given build values (host tests).
pub fn calibrated_rows_with(set: &[u8], build_p_pwr_2: Option<&[u8]>, build_p_pwr_3: Option<&[u8]>) -> g7250_safety::limits::Thresholds {
    let from_p2 = build_p_pwr_2.and_then(|v| PPwr2::decode(v).ok()).map(|p| p.thresholds(None)).unwrap_or(g7250_safety::limits::Thresholds::PENDING);
    g7250_safety::limits::Thresholds {
        swr: from_p2.swr,
        pa_temp: from_p2.pa_temp,
        // Without P-PWR-2 the supply row runs on its starting values (Annex P, Table A3-2).
        supply: from_p2.supply.or(Some(g7250_safety::limits::SUPPLY_STARTING)),
        // Built in: no P value carries it (Table A3-2, final HIS-12).
        current_ma: Some(g7250_safety::limits::CURRENT_MAX_MA),
        // The plausibility row from the build's P-SEN-2 (a board value; 0137): pending without it.
        sensors: values::BUILD_P_SEN_2.and_then(|v| p_sen_2(v).ok()).and_then(|t| plausibility_of(&t)),
        fwd: fwd_limits_with(set, build_p_pwr_2, build_p_pwr_3),
        rf_not_keyed: rf_not_keyed_of_set(set),
        // The PA temperature filter's time constant from the build's P-SEN-4 (u32 ms; A3.4a).
        pa_temp_tau_ms: values::BUILD_P_SEN_4.filter(|v| p4::p_sen_4(v).is_ok()).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]])),
    }
}

/// S2 (1000 × SWR) and T3 (m°C) of this build's P-PWR-2 (a board value, 0094 (b)): with them
/// `LIMIT_SWR`, `LIMIT_PA_TEMP` and C-3 tags 9 and 10 work as the other limits (T-A3-03, 0074);
/// `None` while the build holds no valid P-PWR-2 (every release today).
pub fn build_s2_t3() -> Option<(u32, i32)> {
    values::BUILD_P_PWR_2.and_then(|v| PPwr2::decode(v).ok()).map(|p| (p.s2_x1000, p.t_mc[2]))
}

/// P-PWR-1's sets are one per `tx_band` entry, as the key path's transmit ranges are.
const _: () = assert!(crate::record::TX_BANDS.len() == g7250_safety::keypath::TX_RANGES.len());

/// The drive maps of P-PWR-1 in a stored set, one per `tx_band` entry (0085: the cap at the key
/// for the band in use): a value of one set gives every band that map, one of a set per band
/// gives each its own. `None` if there is no set, it does not parse or it holds no valid P-PWR-1
/// (held at this start, 0120). A P-PWR-1 whose power falls with rising drive does not decode
/// (0136 (a): 48 at the write, not held at start), so it gives no maps at all; DriveMap::new's own
/// refusal (a band without a map, cap 0) stays as the defence (0136 item 4).
pub fn drive_maps_of_set(set: &[u8]) -> Option<[Option<g7250_safety::drive::DriveMap>; crate::record::TX_BANDS.len()]> {
    let h = payload::parse_set_calibration(set).ok()?;
    drive_maps(held_value(h.entries, "P-PWR-1", values::BUILD_P_RF_3)?)
}

/// [`drive_maps_of_set`] from P-PWR-1's value (Table P-1: n, then per set k and k points of drive
/// u8 and forward power u32 mW); `None` if it does not decode.
pub fn drive_maps(v: &[u8]) -> Option<[Option<g7250_safety::drive::DriveMap>; crate::record::TX_BANDS.len()]> {
    p4::p_pwr_1(v).ok()?;
    let (&n, mut rest) = v.split_first()?;
    let mut maps = [None; crate::record::TX_BANDS.len()];
    for i in 0..n as usize {
        let (&k, r) = rest.split_first()?;
        let (pts, r) = r.split_at(5 * k as usize);
        rest = r;
        let mut points = [(0u8, 0u32); g7250_safety::drive::MAX_POINTS];
        for (p, c) in points.iter_mut().zip(pts.chunks(5)) {
            *p = (c[0], u32::from_be_bytes([c[1], c[2], c[3], c[4]]));
        }
        let map = g7250_safety::drive::DriveMap::new(&points[..k as usize]).ok();
        if n == 1 {
            maps = [map; crate::record::TX_BANDS.len()];
        } else {
            maps[i] = map;
        }
    }
    Some(maps)
}

/// The record fields of P-SEN-1 in a stored set as `SET_CALIBRATION` gave it (0095:
/// a valid P-SEN-1 fills `cal_info`, `cal_supply_c`, `cal_power` and `coupler`, from the next
/// session, A1.12 item 3); `None` if there is no set, it does not parse, or it holds no valid
/// P-SEN-1. The set need not hold anything else.
pub fn record_cal_of_set(set: &[u8]) -> Option<RecordCal> {
    p_sen_1_of_set(set).map(|p| p.record_fields())
}

/// The valid P-SEN-1 of a stored set as `SET_CALIBRATION` gave it, whatever else the set holds;
/// `None` if there is no set, it does not parse, or it holds no valid P-SEN-1.
pub fn p_sen_1_of_set(set: &[u8]) -> Option<PSen1> {
    let h = payload::parse_set_calibration(set).ok()?;
    PSen1::decode(held_value(h.entries, "P-SEN-1", values::BUILD_P_RF_3)?).ok()
}

/// The sensor laws in force (0095 point 6, spec/draft e690e00) from a valid P-SEN-1, the
/// band in use (`tx_band` entry of the DUC0 frequency in force, `keypath::tx_state_of`) and the
/// reading they convert. One constant set: that set everywhere. One set per band (`cal_info`
/// bit 0): the band's own set, so that the firmware, its safety core included, and a host
/// converting with the record agree (fw review F2). With DUC0 outside every entry (unkeyed only,
/// A3.1a): for each of the forward and reverse words the set that gives the highest power for
/// that word, so that "RF while not keyed" reads conservatively. `SENSOR_VALID` bits 0 and 1 do
/// not depend on the band (Table P-1 (formerly P-2) holds all n sets or none). Without P-SEN-1, no law
/// ([`crate::telemetry::SensorCal::PENDING`]).
pub fn sensor_cal_for(p: Option<&PSen1>, band: Option<usize>, raw: Option<&crate::telemetry::Raw>) -> crate::telemetry::SensorCal {
    let Some(p) = p else { return crate::telemetry::SensorCal::PENDING };
    if p.set_count == 1 {
        return p.sensor_cal(0);
    }
    if let Some(b) = band.filter(|&b| b < p.set_count) {
        return p.sensor_cal(b);
    }
    let base = p.sensor_cal(0);
    let Some(r) = raw else { return base };
    crate::telemetry::SensorCal { fwd: highest_law(p, |c| c.fwd, r.fwd).or(base.fwd), rev: highest_law(p, |c| c.rev, r.rev).or(base.rev), ..base }
}

/// The highest power of word `x` over the sets of `p`, for the law `pick` of each set
/// ([`sensor_cal_for`]). Out of line: it was inlined twice (the flash budget; paired with 0152 (a)
/// and (b1), openg7250's (a) on f3857a77).
#[inline(never)]
fn highest_law(p: &PSen1, pick: fn(&crate::telemetry::SensorCal) -> Option<crate::telemetry::PowerLaw>, x: u16) -> Option<crate::telemetry::PowerLaw> {
    (0..p.set_count).filter_map(|i| pick(&p.sensor_cal(i))).max_by_key(|l| l.mw(x).unwrap_or(0))
}

/// [`sensor_cal_for`] of a stored set.
pub fn sensor_cal_of_set(set: &[u8], band: Option<usize>, raw: Option<&crate::telemetry::Raw>) -> crate::telemetry::SensorCal {
    sensor_cal_for(p_sen_1_of_set(set).as_ref(), band, raw)
}

/// P-SEN-1 as 0095 gives it (Annex P, Table P-1, formerly Table P-2; in force): the
/// detector kind, the coupler and the constants of the record fields of B4.8, which it copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PSen1 {
    pub detector: g7250_safety::limits::Detector,
    /// 1 between PA and ATU, 2 antenna side of the ATU (record `coupler`).
    pub coupler: u8,
    /// Bit 0 forward, 1 reverse, 2 exciter power, 3 supply volts (`cal_info` bits 1-4).
    pub filled: u8,
    /// *N* (`cal_info` [31:16]).
    pub n: u16,
    /// `cal_supply_c`, 10⁻⁶.
    pub supply_c: u32,
    /// The power-constant sets, `cal_power[i]`: forward c1, c2; reverse c1, c2; exciter c1, c2.
    pub sets: [[u32; 6]; 16],
    pub set_count: usize,
}

/// The record fields P-SEN-1 fills (B4.8): `cal_info`, `cal_supply_c`, `cal_power[0..16]`,
/// `coupler`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordCal {
    pub cal_info: u32,
    pub cal_supply_c: u32,
    pub cal_power: [[u32; 6]; 16],
    pub coupler: u32,
}

const fn be32(v: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]])
}

impl PSen1 {
    /// Decode and check a P-SEN-1 value (Table P-1 (formerly P-2)): length 10 + 24 n; every rule of the table.
    pub fn decode(v: &[u8]) -> Result<Self, Bad> {
        use g7250_safety::limits::Detector;
        if v.len() < 10 {
            return Err(Bad);
        }
        let detector = match v[0] {
            0 => Detector::MeanOnly,
            1 => Detector::Pep,
            2 => Detector::PepEnvelope,
            _ => return Err(Bad),
        };
        let (coupler, filled) = (v[1], v[2]);
        let n = u16::from_be_bytes([v[3], v[4]]);
        let supply_c = be32(v, 5);
        let set_count = v[9] as usize;
        let bands = crate::record::TX_BANDS.len();
        let ok = matches!(coupler, 1 | 2)
            && filled & 0xF0 == 0
            && filled & 0b11 == 0b11
            && n != 0
            && (filled & 0b1000 != 0 || supply_c == 0)
            && (set_count == 1 || set_count == bands)
            && v.len() == 10 + 24 * set_count;
        if !ok {
            return Err(Bad);
        }
        let mut sets = [[0u32; 6]; 16];
        for (i, set) in sets.iter_mut().enumerate().take(set_count) {
            for (k, c) in set.iter_mut().enumerate() {
                *c = be32(v, 10 + 24 * i + 4 * k);
            }
            // Per quantity (forward, reverse, exciter): not filled, both constants 0; filled, c2
            // not 0.
            for q in 0..3 {
                let (c1, c2) = (set[2 * q], set[2 * q + 1]);
                let ok = if filled & (1 << q) != 0 { c2 != 0 } else { c1 == 0 && c2 == 0 };
                if !ok {
                    return Err(Bad);
                }
            }
        }
        Ok(PSen1 { detector, coupler, filled, n, supply_c, sets, set_count })
    }

    /// The record fields, unchanged from the value (0095 point 2).
    pub fn record_fields(&self) -> RecordCal {
        let cal_info = (self.n as u32) << 16 | (self.set_count as u32) << 8 | ((self.filled & 0x0F) as u32) << 1 | (self.set_count > 1) as u32;
        RecordCal { cal_info, cal_supply_c: self.supply_c, cal_power: self.sets, coupler: self.coupler as u32 }
    }

    /// Depends on 0097 (a) as well as 0095 (spec review): the safety core uses the record's
    /// constants through the [P2] Appendix A formula only if 0097 (a) is accepted; under another
    /// option of 0097 the core's own laws replace this.
    ///
    /// The laws of the safety core and the telemetry (B9.3 formula, 0097): forward and reverse
    /// power from constant set `set` (the band's set with one per band; [`sensor_cal_for`]), the supply
    /// V = x / N × c. PA temperature and current are not in P-SEN-1 (0106).
    pub fn sensor_cal(&self, set: usize) -> crate::telemetry::SensorCal {
        use crate::telemetry::{Linear, PowerLaw};
        // decode guarantees set_count >= 1.
        let s = self.sets[set.min(self.set_count - 1)];
        let law = |c1, c2| PowerLaw { c1_micro: c1, c2_micro: c2, n: self.n };
        // 0095 point 6 (spec/draft 710bc13): each law only where the record carries its constants
        // ('filled' bits 0, 1, 3: cal_info bits 1, 2, 4), so SENSOR_VALID bits 0, 1 and 3 follow
        // the record. PA temperature and current stay without a law until P-SEN-6 (0102).
        crate::telemetry::SensorCal {
            fwd: (self.filled & 0b0001 != 0).then(|| law(s[0], s[1])),
            rev: (self.filled & 0b0010 != 0).then(|| law(s[2], s[3])),
            supply_mv: (self.filled & 0b1000 != 0).then_some(Linear { num: (self.supply_c / 1000) as i32, den: self.n as i32, offset: 0 }),
            ..crate::telemetry::SensorCal::PENDING
        }
    }
}

/// P-SEN-1 from a set's entries: `Ok(None)` if the set does not hold it, `Err` if its value
/// does not decode (0095; A1.12 item 1).
pub fn p_sen_1(entries: &[u8]) -> Result<Option<PSen1>, Bad> {
    payload::calibration_value(entries, "P-SEN-1").map(PSen1::decode).transpose()
}

/// P-PWR-2 as 0095 gives it (Annex P, Table P-1, formerly P-3; 60 bytes): every limit value of Table A3-2
/// in a fixed order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PPwr2 {
    pub s1_x1000: u32,
    pub s2_x1000: u32,
    pub p_min_mw: u32,
    pub t_mc: [i32; 4],
    pub hyst_mc: u32,
    pub uv_unkey_mv: u32,
    pub uv_reduce_mv: u32,
    pub ov_mv: u32,
    pub p_swr_mw: u32,
    pub p_temp_mw: u32,
    pub p_ssb_mean_mw: u32,
    /// The maximum power at 50 MHz, mW PEP. Decoded and checked only: OPEN (spec review), its
    /// use waits: the 50 MHz `tx_band` entry of the record (B4.8; its AM field as 0087 proposes)
    /// and the C-3 check of that band (A1.6 C-3; 0079) still take 0 W from the built-in value.
    pub max_50mhz_mw: u32,
}

/// The range of a plausible PA temperature threshold, m°C (fw review L5).
pub const T_MIN_MC: i32 = -40_000;
pub const T_MAX_MC: i32 = 200_000;

impl PPwr2 {
    /// Decode and check a P-PWR-2 value (Table P-1 (formerly P-3)): 60 bytes and the order rules.
    /// A const fn, so the record's 50 MHz entry is computed from a decoded value only (fw-m2's
    /// N1 on a7fec969: a 60-byte value that does not decode gives no P50).
    pub const fn decode(v: &[u8]) -> Result<Self, Bad> {
        if v.len() != 60 {
            return Err(Bad);
        }
        let p = PPwr2 {
            s1_x1000: be32(v, 0),
            s2_x1000: be32(v, 4),
            p_min_mw: be32(v, 8),
            t_mc: [be32(v, 12) as i32, be32(v, 16) as i32, be32(v, 20) as i32, be32(v, 24) as i32],
            hyst_mc: be32(v, 28),
            uv_unkey_mv: be32(v, 32),
            uv_reduce_mv: be32(v, 36),
            ov_mv: be32(v, 40),
            p_swr_mw: be32(v, 44),
            p_temp_mw: be32(v, 48),
            p_ssb_mean_mw: be32(v, 52),
            max_50mhz_mw: be32(v, 56),
        };
        let [t1, t2, t3, t4] = p.t_mc;
        // Plausible temperatures, and a hysteresis below the smallest step (T2 - T1), so that no
        // threshold minus the hysteresis can overflow (fw review L5).
        const fn plausible(t: i32) -> bool {
            t >= T_MIN_MC && t <= T_MAX_MC
        }
        let ok = p.s1_x1000 > 1000
            && p.s2_x1000 > p.s1_x1000
            && plausible(t1)
            && plausible(t2)
            && plausible(t3)
            && plausible(t4)
            && t2 > t1
            && t3 > t2
            && t4 > t3
            && p.hyst_mc != 0
            && (p.hyst_mc as i64) < (t2 as i64 - t1 as i64)
            && p.uv_reduce_mv > p.uv_unkey_mv
            && p.ov_mv > p.uv_reduce_mv
            && p.p_swr_mw > p.p_min_mw;
        if ok { Ok(p) } else { Err(Bad) }
    }

    /// The thresholds of the limit evaluator (limits.rs). The forward-power row needs the
    /// detector kind (P-SEN-1); its margin (P-PWR-3) stays 0 until set.
    pub fn thresholds(&self, detector: Option<g7250_safety::limits::Detector>) -> g7250_safety::limits::Thresholds {
        use g7250_safety::limits::{FwdLimits, SupplyLimits, SwrLimits, TempLimits, Thresholds};
        Thresholds {
            swr: Some(SwrLimits { s1_x1000: self.s1_x1000, s2_x1000: self.s2_x1000, p_min_mw: self.p_min_mw, p_swr_mw: self.p_swr_mw }),
            pa_temp: Some(TempLimits { t_mc: self.t_mc, hyst_mc: self.hyst_mc as i32, p_temp_mw: self.p_temp_mw }),
            supply: Some(SupplyLimits { low_mv: self.uv_reduce_mv, high_mv: self.ov_mv, unkey_mv: self.uv_unkey_mv }),
            fwd: detector.map(|d| FwdLimits { detector: d, p_ssb_mean_mw: self.p_ssb_mean_mw, pep_margin_permille: 0 }),
            ..Thresholds::PENDING
        }
    }
}

/// P-PWR-2 from a set's entries: `Ok(None)` if absent, `Err` if it does not decode.
///
/// OPEN until 0094 is decided (spec review): reading P-PWR-2 as one 60-byte calibration entry
/// fits neither branch of 0094. Under 0094 (b) it is a board value, built in, not read from the
/// set; under 0094 (a) each field is an entry of its own (`P-PWR-2.S1` and so on). The decoder
/// (Table P-1 (formerly P-3)) stays; where it is read from is decided with 0094.
pub fn p_pwr_2(entries: &[u8]) -> Result<Option<PPwr2>, Bad> {
    payload::calibration_value(entries, "P-PWR-2").map(PPwr2::decode).transpose()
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

/// The encodings of Table P-1 (formerly P-4) (0106, amended spec f181048): each value is checked as
/// `SET_CALIBRATION` takes it, MSB first, its length and every rule of its row; a value that breaks
/// one gets 48 (A1.12 item 1; 0095's rules). The table's general rule: a used count, time or
/// capacity of 0, a u8 flag outside its listed values, or a field a flag leaves unused that is not
/// 0. Values not in Table P-1 (formerly P-4) are not checked here.
pub mod p4 {
    use super::Bad;

    fn u32_at(v: &[u8], at: usize) -> u32 {
        u32::from_be_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]])
    }

    fn len(v: &[u8], n: usize) -> Result<(), Bad> {
        if v.len() == n { Ok(()) } else { Err(Bad) }
    }

    /// A set count `n`: 1, or one set per `tx_band` entry (as P-SEN-1, Table P-1 (formerly P-2)).
    fn set_count(n: u8) -> Result<usize, Bad> {
        let n = n as usize;
        if n == 1 || n == crate::record::TX_BANDS.len() { Ok(n) } else { Err(Bad) }
    }

    /// P-RF-2: `t_settle` (u32, µs, above 0); re-command before settled (u8: 0 no, 1 yes).
    pub fn p_rf_2(v: &[u8]) -> Result<(), Bad> {
        len(v, 5)?;
        if v[4] > 1 || u32_at(v, 0) == 0 { Err(Bad) } else { Ok(()) }
    }

    /// P-RF-3: mode (u8: 0 threshold `P_rf_off`, above 0, 1 guard time `t_rf_off`); `P_rf_off` (u32, mW);
    /// `t_rf_off` (u32, µs): in mode 1 the guard time, in mode 0 the measured decay bound to
    /// `P_rf_off` (0116); `P_rf_off` is 0 in mode 1.
    pub fn p_rf_3(v: &[u8]) -> Result<(), Bad> {
        len(v, 9)?;
        // t_rf_off is a time both modes use (0116): above 0 (the general rule). In mode 0,
        // P_rf_off above 0 too: a threshold of 0 never lets RF count as gone (Table P-4, spec
        // a2be3e2).
        match (v[0], u32_at(v, 1), u32_at(v, 5)) {
            (0, p, t) if p > 0 && t > 0 => Ok(()),
            (1, 0, t) if t > 0 => Ok(()),
            _ => Err(Bad),
        }
    }

    /// P-PWR-1: n (u8); per set: point count k (u8, 2-32), then k points of drive (u8, 0-255,
    /// increasing) and forward power (u32, mW, PEP), the power not falling from one point to the
    /// next within a set (0136 (a): a flat top allowed; a falling one does not decode, so
    /// `SET_CALIBRATION` answers 48 and a stored one is not held at start).
    pub fn p_pwr_1(v: &[u8]) -> Result<(), Bad> {
        let (&n, mut rest) = v.split_first().ok_or(Bad)?;
        for _ in 0..set_count(n)? {
            let (&k, r) = rest.split_first().ok_or(Bad)?;
            if !(2..=32).contains(&k) || r.len() < 5 * k as usize {
                return Err(Bad);
            }
            let (pts, r) = r.split_at(5 * k as usize);
            let mw = |c: &[u8]| u32::from_be_bytes([c[1], c[2], c[3], c[4]]);
            if pts.chunks(5).zip(pts.chunks(5).skip(1)).any(|(a, b)| b[0] <= a[0] || mw(b) < mw(a)) {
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

    /// P-SEN-2's entry per sensor, bytes (Table P-4; 0137).
    pub const P_SEN_2_ENTRY: usize = 18;

    /// P-SEN-2: count (u8); per sensor: kind and index (u8, u8, as 0098), read period (u32, µs),
    /// response time (u32, µs), detection time of missing, stuck or out of range (u32, ms), the
    /// plausible range of raw words low and high (u16, u16; 0137). The count at least 1; each
    /// kind and index pair at most once; the three times above 0 (f181048); low below high (0137:
    /// else 48). The kinds themselves are 0098's to check.
    pub fn p_sen_2(v: &[u8]) -> Result<(), Bad> {
        let (&n, rest) = v.split_first().ok_or(Bad)?;
        let n = n as usize;
        if n == 0 {
            return Err(Bad);
        }
        len(rest, P_SEN_2_ENTRY * n)?;
        let id = |i: usize| (rest[P_SEN_2_ENTRY * i], rest[P_SEN_2_ENTRY * i + 1]);
        let u16_at = |o: usize| u16::from_be_bytes([rest[o], rest[o + 1]]);
        for i in 0..n {
            let e = P_SEN_2_ENTRY * i;
            let times = [2, 6, 10].map(|o| u32_at(rest, e + o));
            if (0..i).any(|j| id(j) == id(i)) || times.contains(&0) || u16_at(e + 14) >= u16_at(e + 16) {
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

    /// A Table P-1 value's checker: `Ok` when the value is valid for its id.
    pub type Checker = fn(&[u8]) -> Result<(), Bad>;

    /// The checker of a Table P-1 (formerly P-4) id, `None` for an id not in Table P-1 (formerly P-4).
    pub fn checker(id: &[u8]) -> Option<Checker> {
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
            // P-SEN-6 (Table P-4, 0102 point 4, spec c8c4387): decoded whole, as the telemetry
            // laws take it.
            b"P-SEN-6" => |v| crate::telemetry::decode_p_sen_6(v).map(|_| ()).map_err(|_| Bad),
            b"P-TIM-1" => p_tim_1,
            b"P-TIM-2" => p_tim_2,
            _ => return None,
        })
    }
}

/// Every Table P-1 (formerly P-4) value of a set's entries decodes (0106); `Err` at the first that does not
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

/// One sensor of P-SEN-2 (Table P-1, formerly P-4): its kind and index (as 0098), read period and
/// response time, µs, and the detection time of missing, stuck or out of range, ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SensorTiming {
    pub kind: u8,
    pub index: u8,
    pub read_period_us: u32,
    pub response_us: u32,
    pub detect_ms: u32,
    /// The plausible range of raw words (0137).
    pub low: u16,
    pub high: u16,
}

/// P-SEN-2 decoded (a board value under 0094 (b), built in): every sensor's timing, at most 16;
/// `Err` for a value that breaks a rule of its row (p4::p_sen_2).
pub fn p_sen_2(v: &[u8]) -> Result<heapless::Vec<SensorTiming, 16>, Bad> {
    p4::p_sen_2(v)?;
    let be = |a: &[u8]| u32::from_be_bytes([a[0], a[1], a[2], a[3]]);
    let mut out = heapless::Vec::new();
    for e in v[1..].as_chunks::<{ p4::P_SEN_2_ENTRY }>().0 {
        let w = |o: usize| u16::from_be_bytes([e[o], e[o + 1]]);
        out.push(SensorTiming { kind: e[0], index: e[1], read_period_us: be(&e[2..]), response_us: be(&e[6..]), detect_ms: be(&e[10..]), low: w(14), high: w(16) }).map_err(|_| Bad)?;
    }
    Ok(out)
}

/// Whether every sensor a P-SEN-2 value lists (Table P-1: count, then p4::P_SEN_2_ENTRY bytes per
/// sensor, kind and index first) is in [`crate::telemetry::SENSORS`], the build's inventory; a value whose
/// length does not fit its count is not. `None` (no value) is. spec e2eef642: a built-in P-SEN-2
/// listing a sensor the board cannot read fails the build (the const check below).
pub const fn p_sen_2_in_inventory(v: Option<&[u8]>) -> bool {
    let Some(v) = v else { return true };
    if v.is_empty() || v.len() != 1 + p4::P_SEN_2_ENTRY * v[0] as usize {
        return false;
    }
    let mut i = 0;
    while i < v[0] as usize {
        let (kind, index) = (v[1 + p4::P_SEN_2_ENTRY * i], v[2 + p4::P_SEN_2_ENTRY * i]);
        let mut j = 0;
        let mut found = false;
        while j < crate::telemetry::SENSORS.len() {
            found |= crate::telemetry::SENSORS[j].0 == kind && crate::telemetry::SENSORS[j].1 == index;
            j += 1;
        }
        if !found {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(p_sen_2_in_inventory(values::BUILD_P_SEN_2), "the build's P-SEN-2 lists a sensor outside the build's inventory (telemetry::SENSORS; spec e2eef642)");

/// The plausibility row of P-SEN-2's sensors (limits::Plausibility, Table A3-2; 0137): forward
/// power, reflected power, PA temperature 0, supply voltage, PA current (0098's kinds 0, 1, 2, 3, 5
/// at index 0), each its detection time and raw range; a sensor P-SEN-2 does not list is `None`
/// (not judged). Any other sensor it lists is never read here, so judged missing: `unread_ms`, the
/// shortest of their detection times (spec 282ebbfa). `None` only for an empty list.
pub fn plausibility_of(timings: &[SensorTiming]) -> Option<g7250_safety::limits::Plausibility> {
    // The slot of a sensor this firmware reads: its place in the inventory (Raw's order).
    let slot = |kind, index| crate::telemetry::SENSORS.iter().position(|&s| s == (kind, index));
    // Every sensor P-SEN-2 lists, of any kind and index, and no other (spec 282ebbfa): the five
    // this firmware reads (ADC1, index 0) each by its range; any other is never read, so judged
    // missing after its detection time (the shortest of them).
    let mut sensors = [None; 5];
    let mut unread_ms: Option<u64> = None;
    for t in timings {
        match slot(t.kind, t.index) {
            Some(i) => sensors[i] = Some(g7250_safety::limits::SensorCheck { detect_ms: t.detect_ms as u64, low: t.low, high: t.high }),
            None => unread_ms = Some(unread_ms.map_or(t.detect_ms as u64, |m| m.min(t.detect_ms as u64))),
        }
    }
    (sensors.iter().any(Option::is_some) || unread_ms.is_some()).then_some(g7250_safety::limits::Plausibility { sensors, unread_ms })
}

/// P-SEN-3 decoded (Table P-1, formerly P-4): the "RF while not keyed" row (Table A3-2, A3.9a
/// item 6). The times in µs are taken up to whole ms: never a shorter blanking than P-SEN-3 gives.
/// The shortest CW gap is stated, not a further condition (spec e9cf198): kept, not used to wait.
/// That the threshold is at or below `P_rf_off` (P-RF-3, mode 0) is [`joins_build`] (0119).
pub fn p_sen_3(v: &[u8]) -> Result<g7250_safety::limits::RfNotKeyed, Bad> {
    p4::p_sen_3(v)?;
    let be = |a: &[u8]| u32::from_be_bytes([a[0], a[1], a[2], a[3]]);
    let ms = |us: u32| (us as u64).div_ceil(1_000);
    Ok(g7250_safety::limits::RfNotKeyed { threshold_mw: be(&v[0..]), t_blank_ms: ms(be(&v[4..])), min_gap_ms: ms(be(&v[8..])) })
}

/// The "RF while not keyed" row of a stored set: its P-SEN-3, when the set also holds a valid
/// P-SEN-1 (the check runs with the forward-power sensor once P-SEN-1 is set; Table P-1). P-SEN-3
/// is a unit value until a spec change marks it board (0094 point 6). `None` otherwise.
pub fn rf_not_keyed_of_set(set: &[u8]) -> Option<g7250_safety::limits::RfNotKeyed> {
    rf_not_keyed_with(set, values::BUILD_P_RF_3)
}

/// [`rf_not_keyed_of_set`] against a given build P-RF-3: a stored P-SEN-3 that breaks 0119's rule
/// is not held (host tests).
pub fn rf_not_keyed_with(set: &[u8], build_p_rf_3: Option<&[u8]>) -> Option<g7250_safety::limits::RfNotKeyed> {
    let h = payload::parse_set_calibration(set).ok()?;
    // Both held at this start (0120), P-SEN-3 against the build's P_rf_off (0119).
    held_value(h.entries, "P-SEN-1", build_p_rf_3)?;
    p_sen_3(held_value(h.entries, "P-SEN-3", build_p_rf_3)?).ok()
}

/// P-PWR-5 of a stored set as `SET_CALIBRATION` gave it, complete or not; `None` if there is no
/// set or it holds none (a measurement build keys with it under the flag, 0112).
pub fn p_pwr_5_of_set(set: &[u8]) -> Option<[u16; 3]> {
    let h = payload::parse_set_calibration(set).ok()?;
    p_pwr_5(h.entries).ok().flatten()
}

/// 0094 (b), accepted: where each
/// Annex P value lives. A **unit** value is measured per unit and goes into the calibration set
/// (A1.12); a **board** value is fixed in Table P-1 by a spec change and built into the firmware,
/// never written over the network.
pub mod values {
    /// Where a value of Annex P lives under 0094 (b).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Kind {
        /// In the calibration set (0094 item 2).
        Unit,
        /// In the build only (0094 item 3; Table P-1 (formerly P-4)'s kind column for P-RF-3; point 6).
        Board,
        /// Neither ("—", 0094 point 6): a fact, drill result or build value, settled by a spec
        /// change and built where the firmware uses it; never data of a set.
        Neither,
    }

    /// 0094 item 2: P-RX-2, P-SEN-1, P-SEN-5, P-PWR-1, P-PWR-5, and P-SEN-3 and P-RF-2 where
    /// they differ per unit (so a set may hold them); point 6: P-SEN-6 (0102) too, "unit or board",
    /// a unit value until a spec change marks it board. P-ATU-1 left for the board values (0122 (b)).
    pub const UNIT: [&str; 8] = ["P-RX-2", "P-SEN-1", "P-SEN-3", "P-SEN-5", "P-SEN-6", "P-PWR-1", "P-PWR-5", "P-RF-2"];
    /// 0094 item 3: P-SEN-2, P-SEN-4, P-PWR-2, P-PWR-3, P-PWR-4, P-TIM; P-RF-3 (Table P-1 (formerly P-4), 0106);
    /// and the board's design facts of point 6 (spec 0aa7b4a): P-RF-1, P-RF-4, P-RF-5, P-ANT-1.
    /// 0122 (b): P-ATU-1 too, the ATU latch meanings and safe values, the tune power and the
    /// tune-time margin; tuned states stay in RAM (0103).
    pub const BOARD: [&str; 13] = ["P-SEN-2", "P-SEN-4", "P-PWR-2", "P-PWR-3", "P-PWR-4", "P-TIM-1", "P-TIM-2", "P-RF-1", "P-RF-3", "P-RF-4", "P-RF-5", "P-ANT-1", "P-ATU-1"];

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

    /// Record `tx` bit 4 (A1.12 item 3; 0094 (b) items 4 and 6): the stored set's entries hold
    /// every unit value of the freeze rule, each held as the write would judge it now
    /// ([`super::entry_held`]; 0120: one failing entry elsewhere does not count against it),
    /// and this build holds the rest of the rule ([`build_holds`]; none yet). The freeze rule and
    /// its two sides are `g7250_safety::freeze`.
    pub fn tx_bit_4(set_entries: &[u8]) -> bool {
        tx_bit_4_by(set_entries, build_holds)
    }

    /// [`tx_bit_4`] with the build's side given as a judgement per id (host tests).
    pub fn tx_bit_4_by(set_entries: &[u8], build_holds: impl Fn(&str) -> bool) -> bool {
        tx_bit_4_judged(set_entries, set_value_encoded, build_holds)
    }

    /// [`tx_bit_4`] with both judgements given: which unit values count as having an encoding,
    /// and which board values the build holds (host tests).
    pub fn tx_bit_4_judged(set_entries: &[u8], encoded: impl Fn(&str) -> bool, build_holds: impl Fn(&str) -> bool) -> bool {
        // 0120: each entry of the rule held on its own (as the write would judge it now); a
        // failing entry elsewhere in the set does not take bit 4 away.
        g7250_safety::freeze::tx_calibrated_by(
            |id| g7250_proto::mgmt::payload::calibration_value(set_entries, id).is_some_and(|v| super::entry_held(id.as_bytes(), v, &encoded, BUILD_P_RF_3)),
            build_holds,
        )
    }

    /// The first parameter of the freeze rule not held, judged as [`tx_bit_4_judged`] judges it:
    /// `None` exactly when that is true.
    pub fn first_missing_judged(set_entries: &[u8], encoded: impl Fn(&str) -> bool, build_holds: impl Fn(&str) -> bool) -> Option<&'static str> {
        g7250_safety::freeze::first_missing_by(
            |id| g7250_proto::mgmt::payload::calibration_value(set_entries, id).is_some_and(|v| super::entry_held(id.as_bytes(), v, &encoded, BUILD_P_RF_3)),
            build_holds,
        )
    }

    /// Host tests of the mechanism: the build's side by name, and every unit value counted as
    /// it will be once each has an encoding.
    pub fn tx_bit_4_with(set_entries: &[u8], build: &[&str]) -> bool {
        tx_bit_4_judged(set_entries, |_| true, |id| build.contains(&id))
    }

    /// Whether a unit value of the freeze rule has an encoding the firmware checks (A1.12 items 1
    /// and 3: "held and accepted"; fw-m2's review of 9bb9003, point 2): P-SEN-1 and P-RX-2 by
    /// their own decoders, the others by Table P-1's (`p4::checker`). A unit value with no
    /// encoding fixed does not decode, so a set holding it gets 48 ([`super::holds_unencoded_value`];
    /// A1.12 item 1, spec 7f0dd4f): none today. Fail closed.
    pub fn set_value_encoded(id: &str) -> bool {
        matches!(id, "P-SEN-1" | "P-RX-2") || super::p4::checker(id.as_bytes()).is_some()
    }

    /// Whether this build's own value of a board id of the freeze rule is there and valid (0094
    /// (b) item 3): `Some(true)` or `Some(false)` for an id whose value the build carries as a
    /// constant (Table P-1's encoding where it has one, or the module's own type); `None` for an id
    /// the build holds by name alone (P-RF-1, P-RF-5, P-TX-1, P-SYS-9: design facts, a fact and a
    /// drill result with nothing the firmware reads).
    pub fn build_value_ok(id: &str) -> Option<bool> {
        let decodes = |v: Option<&[u8]>| v.is_some_and(|v| super::p4::checker(id.as_bytes()).is_some_and(|c| c(v).is_ok()));
        Some(match id {
            "P-PWR-2" => BUILD_P_PWR_2.is_some_and(|v| super::PPwr2::decode(v).is_ok()),
            "P-RF-3" => decodes(BUILD_P_RF_3),
            "P-PWR-3" => decodes(BUILD_P_PWR_3),
            "P-PWR-4" => decodes(BUILD_P_PWR_4),
            "P-SEN-2" => decodes(BUILD_P_SEN_2),
            "P-SEN-4" => decodes(BUILD_P_SEN_4),
            "P-TIM-1" => decodes(BUILD_P_TIM_1),
            "P-TIM-2" => decodes(BUILD_P_TIM_2),
            "P-RF-4" => crate::frontend::P_RF_4.is_some(),
            "P-ANT-1" => crate::regmap::P_ANT_1.is_some(),
            // 0122 (b): no encoding in Table P-4; held once the build carries its value.
            "P-ATU-1" => BUILD_P_ATU_1.is_some(),
            _ => return None,
        })
    }

    /// Whether this build holds a board id of the freeze rule (A1.12 item 3; fw-m2's review of
    /// 9bb9003, point 1): listed in `g7250_safety::freeze::BUILD_HOLDS` and, where the build
    /// carries a value for it, that value there and valid. So a listed id whose value is missing
    /// or does not decode never counts (fail closed), and the main.rs assertion on the list still
    /// holds the rest.
    pub fn build_holds(id: &str) -> bool {
        build_holds_by(g7250_safety::freeze::BUILD_HOLDS, build_value_ok, id)
    }

    /// [`build_holds`] over a given list and value check (host tests).
    pub fn build_holds_by(listed: &[&str], value_ok: impl Fn(&str) -> Option<bool>, id: &str) -> bool {
        listed.contains(&id) && value_ok(id).unwrap_or(true)
    }

    /// P-PWR-2 of this build (0094 (b) item 3, 0095's encoding of Table P-1 (formerly P-3)): the bytes Table P-1
    /// fixes by a spec change, decoded with [`super::PPwr2::decode`] as the reference model does;
    /// `None` until the measurements (LIMIT_SWR and LIMIT_PA_TEMP read 0 until then, item 5).
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_PWR_2: Option<&[u8]> = None;

    /// P-SEN-2 and P-SEN-3 of this build (board values, 0094 (b); Table P-1's encodings, decoded by
    /// super::p_sen_2 and super::p_sen_3): `None` until measured, so the plausibility row and
    /// "RF while not keyed" have no values (Annex P pending; TX stays disabled).
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_SEN_2: Option<&[u8]> = None;

    /// P-TIM-2 of this build (a board value, 0094 (b) item 3; Table P-1's encoding, checked by
    /// `super::p4::p_tim_2`): the DUC FIFO capacity and the underrun time. `None` until measured
    /// (HIS-18), so no calibration has an underrun time and none is complete.
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_TIM_2: Option<&[u8]> = None;
    pub const BUILD_P_SEN_3: Option<&[u8]> = None;

    /// The other board values of the freeze rule with an encoding in Table P-1 (0106), in the
    /// build once a spec change fixes them (0094 (b) item 3): `None` until measured.
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_RF_3: Option<&[u8]> = None;
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_PWR_3: Option<&[u8]> = None;
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_PWR_4: Option<&[u8]> = None;
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_SEN_4: Option<&[u8]> = None;
    /// P-ATU-1 of this build (0122 (b), a board value): `None` until HIS-08's latch meanings are
    /// confirmed and fixed in Table P-1, so the ATU stays bypassed, its latches unwritten,
    /// `ATU_STATE` 5 and TX locked (0032).
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_ATU_1: Option<&[u8]> = None;
    #[cfg(not(feature = "emu-keys"))]
    pub const BUILD_P_TIM_1: Option<&[u8]> = None;

    /// The emulator keying build (0129 (a)): the board values SIMULATED, the reference model's
    /// (tb/v1.1 7e7ea26, product/refmodel/src/encodings.rs `simulated`, byte for byte, so the bench
    /// and this build agree; coordinator, 10 Dec). Placeholders that only decode and stay inside
    /// every rule; none is a unit's value and none comes from the HIS. Never a release or a
    /// measurement build (crates/safety/src/lib.rs).
    #[cfg(feature = "emu-keys")]
    mod simulated {
        const fn be(x: u32) -> [u8; 4] {
            x.to_be_bytes()
        }
        const fn p_pwr_2() -> [u8; 60] {
            // S1 2.0, S2 3.0, P_min 1 W; T1-T4 50, 60, 70, 80 degC, hysteresis 5 degC; supply UNKEY
            // 10.5 V, REDUCE 11.73 V, over-voltage 15.87 V; P_swr = P_temp 50 W; P_ssb_mean 25 W;
            // 50 MHz 90 W (encodings.rs, "P-PWR-2").
            let v = [2000u32, 3000, 1000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000, 50_000, 25_000, 90_000];
            let mut out = [0u8; 60];
            let mut i = 0;
            while i < 15 {
                let b = be(v[i]);
                out[4 * i] = b[0];
                out[4 * i + 1] = b[1];
                out[4 * i + 2] = b[2];
                out[4 * i + 3] = b[3];
                i += 1;
            }
            out
        }
        pub const P_PWR_2: [u8; 60] = p_pwr_2();
        /// Guard time (mode 1), t_rf_off 30 ms.
        #[cfg(not(feature = "prf3-mode0"))]
        pub const P_RF_3: [u8; 9] = [1, 0, 0, 0, 0, 0, 0, 0x75, 0x30];
        /// The threshold-mode keying build (0150 (a); spec a2001de1, Annex P "Emulator threshold-mode
        /// keying build"; tb ab3a304b's P_RF_3_MODE0, byte for byte): mode 0, P_rf_off 1000 mW,
        /// t_rf_off 30 ms as the simulated decay bound (Table P-4 encoding 00 000003E8 00007530).
        #[cfg(feature = "prf3-mode0")]
        pub const P_RF_3: [u8; 9] = [0, 0, 0, 0x03, 0xE8, 0, 0, 0x75, 0x30];
        /// 5.0 % margin.
        pub const P_PWR_3: [u8; 2] = [0, 50];
        /// Flag 0, time 0.
        pub const P_PWR_4: [u8; 5] = [0, 0, 0, 0, 0];
        /// One sensor (kind 2 PA temperature, index 0): 1000 us, 2000 us, 5 ms.
        // tb's simulated P-SEN-2 (coordinator, 12 Dec; Table P-4 per 7182a8db), byte for byte:
        // PA temperature 0, read 1 ms, response 2 ms, detection 600 s, raw range 0 to 4000 (4000
        // is 150 degC in tb's model, so 4001 to 4095 is out of range). The 600 s keeps the
        // emulator's steady temperature from being judged stuck within a row.
        pub const P_SEN_2: [u8; 19] = [0x01, 0x02, 0x00, 0x00, 0x00, 0x03, 0xe8, 0x00, 0x00, 0x07, 0xd0, 0x00, 0x09, 0x27, 0xc0, 0x00, 0x00, 0x0f, 0xa0];
        /// Temperature filter 5 s.
        pub const P_SEN_4: [u8; 4] = [0, 0, 0x13, 0x88];
        /// DUC-to-coupler delay 10 ns.
        pub const P_TIM_1: [u8; 4] = [0, 0, 0, 10];
        /// FIFO 9600 samples; underrun 75 ms.
        pub const P_TIM_2: [u8; 8] = [0, 0, 0x25, 0x80, 0, 0x01, 0x24, 0xF8];
        /// P-ATU-1 has no encoding (0122 (b)); the model's tune power 10 W and tune time 11 s, as
        /// two u32, held so the build carries a value (the ATU's latches stay unwritten:
        /// BoardRf::atu_step fails every cycle).
        pub const P_ATU_1: [u8; 8] = [0, 0, 0x27, 0x10, 0, 0, 0, 11];
    }
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_PWR_2: Option<&[u8]> = Some(&simulated::P_PWR_2);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_SEN_2: Option<&[u8]> = Some(&simulated::P_SEN_2);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_TIM_2: Option<&[u8]> = Some(&simulated::P_TIM_2);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_RF_3: Option<&[u8]> = Some(&simulated::P_RF_3);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_PWR_3: Option<&[u8]> = Some(&simulated::P_PWR_3);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_PWR_4: Option<&[u8]> = Some(&simulated::P_PWR_4);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_SEN_4: Option<&[u8]> = Some(&simulated::P_SEN_4);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_ATU_1: Option<&[u8]> = Some(&simulated::P_ATU_1);
    #[cfg(feature = "emu-keys")]
    pub const BUILD_P_TIM_1: Option<&[u8]> = Some(&simulated::P_TIM_1);
}

/// The safety core's [`g7250_safety::tx::Measured`] from a stored set as `SET_CALIBRATION` gave
/// it and this build's part of the freeze rule (M4 step 1; A1.12 item 3, 0094 (b), 0115 (a)).
/// Complete exactly when record `tx` bit 4 is 1 ([`values::tx_bit_4`]) and the build's P-TIM-2
/// gives an underrun time; otherwise [`g7250_safety::tx::Measured::NONE`]. This build holds no
/// part of the rule, so it is `NONE` whatever the set holds.
pub fn measured_of_set(set: &[u8]) -> g7250_safety::tx::Measured {
    measured_by(set, values::build_holds, values::BUILD_P_TIM_2)
}

/// The first parameter of the freeze rule that the stored set `set` (as [`measured_of_set`] takes
/// it) and this build leave unheld, `None` when record `tx` bit 4 is 1: for the emulator keying
/// build's log line (0129 (a): the build holds the board values, the unit values come only from a
/// stored set, which the bench writes with `SET_CALIBRATION`). An empty or unparsable set holds
/// no unit value.
pub fn tx_first_missing(set: &[u8]) -> Option<&'static str> {
    let entries = payload::parse_set_calibration(set).map(|h| h.entries).unwrap_or(&[]);
    values::first_missing_judged(entries, values::set_value_encoded, values::build_holds)
}

/// Host tests of the mechanism: [`measured_of_set`] with the build's part by name, its P-TIM-2
/// given, and every unit value counted as having an encoding ([`values::tx_bit_4_with`]).
pub fn measured_with(set: &[u8], build: &[&str], p_tim_2: Option<&[u8]>) -> g7250_safety::tx::Measured {
    measured_judged(set, |_| true, |id| build.contains(&id), p_tim_2)
}

/// [`measured_of_set`] with the build's side as a judgement per id (host tests).
pub fn measured_by(set: &[u8], build_holds: impl Fn(&str) -> bool, p_tim_2: Option<&[u8]>) -> g7250_safety::tx::Measured {
    measured_judged(set, values::set_value_encoded, build_holds, p_tim_2)
}

/// [`measured_of_set`] with both judgements of [`values::tx_bit_4_judged`] given (host tests).
pub fn measured_judged(set: &[u8], encoded: impl Fn(&str) -> bool, build_holds: impl Fn(&str) -> bool, p_tim_2: Option<&[u8]>) -> g7250_safety::tx::Measured {
    use g7250_safety::tx::Measured;
    let Ok(h) = payload::parse_set_calibration(set) else { return Measured::NONE };
    if !values::tx_bit_4_judged(h.entries, encoded, build_holds) {
        return Measured::NONE;
    }
    // The underrun time of P-TIM-2, µs, to whole ms upward (B10.5: at most 500 ms).
    let underrun_ms = p_tim_2.filter(|v| p4::p_tim_2(v).is_ok()).map(|v| u32::from_be_bytes([v[4], v[5], v[6], v[7]]).div_ceil(1000));
    // Every parameter of the rule is held (tx_bit_4_with), so each item the core names is.
    Measured {
        bias_words: p_pwr_5(h.entries).ok().flatten(),
        drive_map: Some(()),      // P-PWR-1 (set)
        power_detector: Some(()), // P-SEN-1 (set)
        swr_limits: Some(()),     // P-PWR-2 (build)
        temperature: Some(()),    // P-PWR-2 (build), P-SEN-4 (build), P-SEN-6 (set)
        supply: Some(()),         // P-SEN-6 (set), P-PWR-2 (build)
        rf_off: Some(()),         // P-SEN-3 (set), P-RF-3 (build)
        tr_timing: Some(()),      // P-RF-2 (set), P-TIM-1 (build)
        underrun_ms,
        reset_ram_kept: Some(()), // P-SYS-9 (build)
        // P-ATU-1, a board value (0122 (b)), is not in this build (HIS-08): ATU_TUNE stays
        // NOT_CALIBRATED.
        atu: None,
    }
}

/// The relays' timing (`g7250_safety::relays::Timing`; A3.1b, A3.9a items 1-3a) from P-RF-2 of a
/// stored set (a unit value, 0094 item 2) and P-RF-3 of this build (a board value, Table P-1), M4
/// step 3. `None` (no relays, so no RF path is ready and every key is refused) when either is
/// missing or fails its Table P-1 encoding, or when `t_rf_off` + `t_settle` is above 97.75 ms
/// (P-RF-3's row; B10.5; 0116: both modes). This build has no P-RF-3, so it is `None` whatever
/// the set holds.
pub fn relay_timing_of_set(set: &[u8]) -> Option<g7250_safety::relays::Timing> {
    let h = payload::parse_set_calibration(set).ok()?;
    // The stored P-RF-2 only if held, as every reader of the set takes it (0120; held_value).
    relay_timing(held_value(h.entries, "P-RF-2", values::BUILD_P_RF_3)?, values::BUILD_P_RF_3?)
}

/// The relays of the RF path at start and at every calibration change (M4 step 3, point 1):
/// [`relay_timing_of_set`] from the receive state [`g7250_safety::relays::RX_UNKNOWN`] until
/// P-RF-1 gives the receive state of the DDC0 frequency. `None` (no relays: no RF path is ready,
/// every key refused) while the set holds no valid P-RF-2 or the build no P-RF-3, so in this
/// build always.
pub fn relays_of_set(set: &[u8]) -> Option<g7250_safety::relays::Relays> {
    relays_with(set, values::BUILD_P_RF_3)
}

/// [`relays_of_set`] against a given build P-RF-3 (host tests with simulated values).
pub fn relays_with(set: &[u8], build_p_rf_3: Option<&[u8]>) -> Option<g7250_safety::relays::Relays> {
    let h = payload::parse_set_calibration(set).ok()?;
    let t = relay_timing(held_value(h.entries, "P-RF-2", build_p_rf_3)?, build_p_rf_3?)?;
    Some(g7250_safety::relays::Relays::new(t, g7250_safety::relays::RX_UNKNOWN))
}

/// [`relay_timing_of_set`] from the two values as Table P-1 encodes them (host tests).
pub fn relay_timing(p_rf_2: &[u8], p_rf_3: &[u8]) -> Option<g7250_safety::relays::Timing> {
    use g7250_safety::relays::{RfGoneBy, Timing};
    p4::p_rf_2(p_rf_2).ok()?;
    p4::p_rf_3(p_rf_3).ok()?;
    let u32_at = |v: &[u8], at: usize| u32::from_be_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
    let t_rf_off_us = u32_at(p_rf_3, 5);
    let rf_gone = match p_rf_3[0] {
        0 => RfGoneBy::Threshold { p_rf_off_mw: u32_at(p_rf_3, 1), t_rf_off_us },
        _ => RfGoneBy::Guard { t_rf_off_us },
    };
    let t = Timing { t_settle_us: u32_at(p_rf_2, 0), recommand_before_settled: p_rf_2[4] == 1, rf_gone };
    t.within_key_latency().then_some(t)
}

/// One stored entry judged on its own, as `SET_CALIBRATION` would judge it now (0120; A1.12
/// items 1 and 2): a unit id with an encoding (`encoded`), its value decoding (P-RX-2, P-SEN-1 by
/// their decoders, the others by Table P-4), and the rules joining it to the build's values
/// ([`joins_build`], 0119). An entry that fails counts as not held; the others are used.
pub fn entry_held(id: &[u8], v: &[u8], encoded: impl Fn(&str) -> bool, build_p_rf_3: Option<&[u8]>) -> bool {
    let Ok(name) = core::str::from_utf8(id) else { return false };
    if !matches!(values::kind(id), Some(values::Kind::Unit)) || !encoded(name) {
        return false;
    }
    let decodes = match id {
        b"P-RX-2" => RxCal::decode(v).is_ok(),
        b"P-SEN-1" => PSen1::decode(v).is_ok(),
        // A unit id counted as encoded by a host test with no decoder yet: any bytes.
        _ => p4::checker(id).is_none_or(|c| c(v).is_ok()),
    };
    decodes && joins_build(id, v, build_p_rf_3)
}

/// The ids of a stored set's entries that are not held at this start (0120): each logged once
/// per start (A1.7). The stored set itself is kept as it is.
pub fn failing_entries(entries: &[u8]) -> impl Iterator<Item = &[u8]> {
    payload::calibration_entries(entries).flatten().filter(|(id, v)| !entry_held(id, v, values::set_value_encoded, values::BUILD_P_RF_3)).map(|(id, _)| id)
}

/// Whether the firmware accepts a set's entries as `SET_CALIBRATION` judges them (A1.12 item 1):
/// P-RX-2 and P-SEN-1 decode, no board or "—" id (0094 (b) point 6), and every value with an
/// encoding in Table P-1 decodes (0106; P-SEN-6 by Table P-4, 0102). One rule for the write and for record
/// `tx` bit 4 ("the firmware accepts them", A1.12 item 3), so a set stored by an earlier firmware
/// that this one would refuse never counts. Unknown ids and the structure are the write's own
/// checks before this.
pub fn accepted(entries: &[u8]) -> bool {
    accepted_judged(entries, values::set_value_encoded)
}

/// [`accepted`] with the judgement of which unit values have an encoding given (host tests of the
/// mechanism, as [`values::tx_bit_4_judged`]).
pub fn accepted_judged(entries: &[u8], encoded: impl Fn(&str) -> bool) -> bool {
    accepted_with(entries, encoded, values::BUILD_P_RF_3)
}

/// [`accepted_judged`] against a given build P-RF-3 (host tests of 0119).
pub fn accepted_with(entries: &[u8], encoded: impl Fn(&str) -> bool, build_p_rf_3: Option<&[u8]>) -> bool {
    rx_cal(entries).is_ok()
        && !holds_board_value(entries)
        && !holds_unencoded_by(entries, encoded)
        && p_sen_1(entries).is_ok()
        && check_table_p4(entries).is_ok()
        && payload::calibration_entries(entries).flatten().all(|(id, v)| joins_build(id, v, build_p_rf_3))
}

/// The rules joining a set value to a board value this build holds (0119; A1.12 items 1 and 3).
/// Two: P-SEN-3's threshold at or below the build's `P_rf_off` while the build's P-RF-3 is in mode
/// 0 (threshold), in mode 1 no such bound; and P-RF-2's `t_settle` within the build's underrun time
/// ([`keeps_underrun_bound`]). A rule whose board value the build does not hold (valid) is not
/// checked. A value that breaks one gets 48 at the write and is not held at start.
pub fn joins_build(id: &[u8], v: &[u8], build_p_rf_3: Option<&[u8]>) -> bool {
    if id == b"P-RF-2" {
        return keeps_underrun_bound(v, build_p_rf_3, values::BUILD_P_TIM_2);
    }
    if id != b"P-SEN-3" || v.len() < 4 {
        return true;
    }
    let Some(rf3) = build_p_rf_3.filter(|r| p4::p_rf_3(r).is_ok()) else { return true };
    let be = |a: &[u8]| u32::from_be_bytes([a[0], a[1], a[2], a[3]]);
    rf3[0] != 0 || be(&v[0..4]) <= be(&rf3[1..5])
}

/// Table P-4's P-TIM-2 ("underrun time within the bounds of B10.5") joins the set's P-RF-2 to the
/// build's P-RF-3 and P-TIM-2 (0119 item 1): B10.5's lower bound, the key latency `t_rf_off` +
/// `t_step` (1 ms, 0153) + `t_settle` (A3.9a item 3) plus one DUC packet period (1.25 ms), at most the underrun time, so
/// that a host that starts its I&Q with the PTT edge is not cut (T-B10-32). The upper bound
/// (`KEYED_TIMEOUT` in force, at most 500 ms) is P-TIM-2's own encoding and the key path's
/// `min` (KeyPath::underrun). True for a P-RF-2 that keeps it, and while the build holds no valid
/// P-RF-3 or P-TIM-2 (not checked then, 0119 item 2); a P-RF-2 that does not decode is judged by
/// its own encoding, not here.
pub fn keeps_underrun_bound(p_rf_2: &[u8], build_p_rf_3: Option<&[u8]>, build_p_tim_2: Option<&[u8]>) -> bool {
    let (Some(rf3), Some(tim2)) = (build_p_rf_3.filter(|r| p4::p_rf_3(r).is_ok()), build_p_tim_2.filter(|t| p4::p_tim_2(t).is_ok())) else { return true };
    if p4::p_rf_2(p_rf_2).is_err() {
        return true;
    }
    let u32_at = |v: &[u8], at: usize| u32::from_be_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]) as u64;
    // 0153 (a): the key latency is t_rf_off + t_step + t_settle (T-B10-32).
    u32_at(rf3, 5) + u32_at(p_rf_2, 0) + g7250_safety::relays::T_STEP_US + 1_250 <= u32_at(tim2, 4)
}

/// A set entry for a unit value whose encoding Annex P does not fix yet (none today; P-ATU-1 was
/// one until 0122 made it a board value):
/// it does not decode, whatever its bytes, so the set gets 48 and is not stored (A1.12 items 1
/// and 5, spec 7f0dd4f; Table M-5). Never opaque data.
pub fn holds_unencoded_value(entries: &[u8]) -> bool {
    holds_unencoded_by(entries, values::set_value_encoded)
}

fn holds_unencoded_by(entries: &[u8], encoded: impl Fn(&str) -> bool) -> bool {
    payload::calibration_entries(entries).flatten().any(|(id, _)| {
        matches!(values::kind(id), Some(values::Kind::Unit)) && core::str::from_utf8(id).map_or(true, |id| !encoded(id))
    })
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
        // Bytes 9-18; byte 18 bits 7:6 = 3, 48 kS/s (0060's correction: the entry's first byte is byte 23).
        good.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0xC0]);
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
        // Bytes 9-18; byte 18 bits 7:6 = 3, 48 kS/s (0060's correction: the entry's first byte is byte 23).
        good.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0xC0]);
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

    /// A P-SEN-1 value (Table P-1 (formerly P-2)) with test constants: mean only, coupler 1, forward, reverse
    /// and supply filled, N = 4095, one set.
    fn p_sen_1_value() -> std::vec::Vec<u8> {
        let mut v = std::vec![0u8, 1, 0b1011];
        v.extend_from_slice(&4095u16.to_be_bytes());
        v.extend_from_slice(&20_000_000u32.to_be_bytes()); // supply c: 20 V at full scale
        v.push(1);
        for c in [10_000_000u32, 1_000_000, 10_000_000, 1_000_000, 0, 0] {
            v.extend_from_slice(&c.to_be_bytes());
        }
        v
    }

    /// Item D: limits_input as the board now runs it (the laws in force, kept between readings
    /// unless they follow the reading, then each reading converted once) gives what the old path
    /// gave (the laws for each reading, the registers converted again): random readings, one and
    /// several sets, every band and none, with and without P-SEN-6's laws.
    #[test]
    fn the_laws_kept_between_readings_and_one_conversion_give_the_old_limits_input_item_d() {
        use crate::telemetry::{Raw, Registers, limits_input_cal, sensor_cal_follows_reading, sensor_cal_in_force};
        let one = PSen1::decode(&p_sen_1_value()).unwrap();
        let mut several = one;
        several.set_count = 4;
        for (k, set) in several.sets.iter_mut().enumerate().take(4) {
            for (j, c) in set.iter_mut().enumerate() {
                *c = c.wrapping_mul(k as u32 + 1).wrapping_add(j as u32 * 1000);
            }
        }
        // The old path, as limits_input was before item D.
        let old = |raw: Option<&Raw>, p: Option<&PSen1>, band: Option<usize>, now: u64| {
            let cal = sensor_cal_for(p, band, raw).with_p_sen_6(None.or(crate::telemetry::P_SEN_6.as_ref()));
            let v = raw.map(|r| cal.values(r)).unwrap_or_default();
            let regs = Registers::from_reading(raw, Some(&cal));
            (v, regs, now)
        };
        let mut x: u32 = 0x1234_5678;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for p in [None, Some(&one), Some(&several)] {
            for band in [None, Some(0), Some(2), Some(3), Some(9)] {
                let follows = sensor_cal_follows_reading(p, band);
                let kept = sensor_cal_in_force(p, None, band, None);
                for i in 0..200u64 {
                    let mut w = || (rnd() % 4096) as u16;
                    let raw = (i % 9 != 0).then(|| Raw { fwd: w(), rev: w(), pa_current: w(), pa_temp: w(), supply: w() });
                    let cal = if follows { sensor_cal_in_force(p, None, band, raw.as_ref()) } else { kept };
                    if !follows {
                        assert_eq!(cal, sensor_cal_in_force(p, None, band, raw.as_ref()), "the laws do not follow the reading here");
                    }
                    let (s, regs) = limits_input_cal(raw.as_ref(), &cal, i, true);
                    let (v, want, _) = old(raw.as_ref(), p, band, i);
                    assert_eq!(regs, want, "registers, band {band:?}");
                    assert_eq!((s.fwd_mw, s.rev_mw, s.pa_temp_mc, s.supply_mv, s.current_ma), (v.fwd_mw, v.rev_mw, v.pa_temp_mc, v.supply_mv, v.pa_current_ma));
                    assert_eq!(s.now_ms, i);
                }
            }
        }
        assert!(!sensor_cal_follows_reading(Some(&one), None) && sensor_cal_follows_reading(Some(&several), None) && !sensor_cal_follows_reading(Some(&several), Some(3)) && sensor_cal_follows_reading(Some(&several), Some(4)));
    }

    /// Item 2 E: the board caches the published reading's registers between new readings, keyed
    /// on the reading, the band and the calibration in force (telemetry.rs limits_step); so
    /// limits_input's registers depend on nothing else, not on the time. With a decoded P-SEN-1,
    /// with and without a band, and with no calibration.
    #[test]
    fn limits_input_s_registers_depend_on_the_reading_the_calibration_and_the_band_only_item_2_e() {
        use crate::telemetry::{Raw, limits_input};
        let p = PSen1::decode(&p_sen_1_value()).unwrap();
        let raws = [None, Some(Raw { fwd: 0x0123, rev: 0x0456, pa_current: 0x0789, pa_temp: 0x0abc, supply: 0x0def }), Some(Raw { fwd: 0, rev: 0x0FFF, pa_current: 1, pa_temp: 0x0800, supply: 0x0FFF })];
        for cal in [None, Some(&p)] {
            for band in [None, Some(0), Some(3)] {
                for raw in raws {
                    let a = limits_input(raw.as_ref(), cal, None, band, 7).1;
                    for now in [0u64, 8, 10_000, u64::MAX] {
                        assert_eq!(limits_input(raw.as_ref(), cal, None, band, now).1, a, "band {band:?} raw {raw:?} now {now}");
                    }
                }
            }
        }
        // The calibration does count: a decoded P-SEN-1 gives the supply register the empty set does not.
        let r = Some(Raw { fwd: 0, rev: 0, pa_current: 0, pa_temp: 0, supply: 0x0800 });
        assert_ne!(limits_input(r.as_ref(), Some(&p), None, None, 0).1, limits_input(r.as_ref(), None, None, None, 0).1);
    }

    #[test]
    fn p_sen_1_decodes_fills_the_record_fields_and_gives_the_laws_0095() {
        let p = PSen1::decode(&p_sen_1_value()).unwrap();
        assert_eq!((p.detector, p.coupler, p.n, p.set_count), (g7250_safety::limits::Detector::MeanOnly, 1, 4095, 1));
        let r = p.record_fields();
        assert_eq!(r.cal_info, 4095 << 16 | 1 << 8 | 0b1011 << 1, "N, one set, filled bits 1-4, bit 0 clear");
        assert_eq!((r.cal_supply_c, r.coupler, r.cal_power[0][0]), (20_000_000, 1, 10_000_000));
        let cal = p.sensor_cal(0);
        assert_eq!(cal.fwd.unwrap().mw(4095), Some(100_000), "the B9.3 formula with the record's constants");
        assert_eq!(cal.supply_mv.unwrap().eval(4095), Some(20_000));
        assert!(cal.pa_temp.is_none() && cal.pa_current_ma.is_none(), "not in P-SEN-1 (0106)");
        // Found in a set's entries.
        let s = set(&[("P-SEN-1", &p_sen_1_value())]);
        assert_eq!(p_sen_1(&s[8..]), Ok(Some(p)));
    }

    #[test]
    fn p_sen_1_rules_of_table_p_2() {
        let good = p_sen_1_value();
        let bad = |f: &dyn Fn(&mut std::vec::Vec<u8>)| {
            let mut v = good.clone();
            f(&mut v);
            PSen1::decode(&v)
        };
        assert_eq!(bad(&|v| v.truncate(33)), Err(Bad), "length 10 + 24 n");
        assert_eq!(bad(&|v| v.push(0)), Err(Bad));
        assert_eq!(bad(&|v| v[0] = 3), Err(Bad), "detector kind 0-2");
        assert_eq!(bad(&|v| v[1] = 0), Err(Bad), "coupler 1 or 2");
        assert_eq!(bad(&|v| v[2] = 0b1_0011), Err(Bad), "filled bits 4-7 are 0");
        assert_eq!(bad(&|v| v[2] = 0b1001), Err(Bad), "forward and reverse must be filled");
        assert_eq!(bad(&|v| v[3..5].copy_from_slice(&[0, 0])), Err(Bad), "N not 0");
        assert_eq!(bad(&|v| v[2] = 0b0011), Err(Bad), "supply c must be 0 when not filled");
        assert_eq!(bad(&|v| v[9] = 2), Err(Bad), "n is 1 or tx_band_count");
        assert_eq!(bad(&|v| v[10 + 4..10 + 8].copy_from_slice(&[0; 4])), Err(Bad), "c2 of a filled quantity not 0");
        assert_eq!(bad(&|v| v[10 + 16..10 + 20].copy_from_slice(&[0, 0, 0, 1])), Err(Bad), "constants of a quantity not filled are 0");
        // tx_band_count sets: accepted, cal_info bit 0 set.
        let mut v = good.clone();
        v[9] = crate::record::TX_BANDS.len() as u8;
        for _ in 1..crate::record::TX_BANDS.len() {
            let s: std::vec::Vec<u8> = good[10..34].to_vec();
            v.extend_from_slice(&s);
        }
        assert_eq!(PSen1::decode(&v).map(|p| p.record_fields().cal_info & 1), Ok(1));
    }

    fn p_pwr_2_value() -> std::vec::Vec<u8> {
        let f: [u32; 15] = [2000, 3000, 1_000, 60_000, 70_000, 80_000, 90_000, 5_000, 10_500, 11_730, 15_870, 20_000, 30_000, 25_000, 0];
        f.iter().flat_map(|x| x.to_be_bytes()).collect()
    }

    #[test]
    fn p_pwr_2_decodes_to_the_thresholds_and_checks_the_order_rules_0095() {
        let p = PPwr2::decode(&p_pwr_2_value()).unwrap();
        let th = p.thresholds(Some(g7250_safety::limits::Detector::MeanOnly));
        assert_eq!(th.swr.unwrap().s2_x1000, 3000);
        assert_eq!(th.pa_temp.unwrap().t_mc, [60_000, 70_000, 80_000, 90_000]);
        let sup = th.supply.unwrap();
        assert_eq!((sup.low_mv, sup.high_mv, sup.unkey_mv), (11_730, 15_870, 10_500), "REDUCE value = lower edge, over-voltage = upper edge");
        assert_eq!(th.fwd.unwrap().p_ssb_mean_mw, 25_000);
        assert!(p.thresholds(None).fwd.is_none(), "the forward row needs the detector kind of P-SEN-1");
        let bad = |i: usize, x: u32| {
            let mut v = p_pwr_2_value();
            v[i..i + 4].copy_from_slice(&x.to_be_bytes());
            PPwr2::decode(&v)
        };
        assert_eq!(PPwr2::decode(&p_pwr_2_value()[..56]), Err(Bad), "60 bytes");
        assert_eq!(bad(0, 1000), Err(Bad), "S1 above 1000");
        assert_eq!(bad(4, 2000), Err(Bad), "S2 above S1");
        assert_eq!(bad(16, 60_000), Err(Bad), "T2 above T1");
        assert_eq!(bad(24, 80_000), Err(Bad), "T4 above T3");
        assert_eq!(bad(20, 70_000), Err(Bad), "T3 above T2 (boundary mutation, m4-plan H1)");
        assert_eq!(bad(28, 0), Err(Bad), "hysteresis not 0");
        assert_eq!(bad(36, 10_500), Err(Bad), "REDUCE above UNKEY");
        assert_eq!(bad(40, 11_730), Err(Bad), "over-voltage above REDUCE");
        assert_eq!(bad(44, 1_000), Err(Bad), "P_swr above P_min");
        // Negative temperatures are i32.
        assert!(bad(12, (-10_000i32) as u32).is_ok());
        // fw review L5: implausible temperatures, and a hysteresis of at least T2 - T1 (one that
        // could overflow T3 - hyst included), are refused.
        assert_eq!(bad(12, (-50_000i32) as u32), Err(Bad), "T1 below -40 C");
        assert_eq!(bad(24, 250_000), Err(Bad), "T4 above 200 C");
        // The plausible range at its edges (boundary mutation, m4-plan H1): -40 C and 200 C are
        // taken, one millidegree beyond is not.
        assert!(bad(12, (-40_000i32) as u32).is_ok() && bad(24, 200_000).is_ok());
        assert_eq!(bad(12, (-40_001i32) as u32), Err(Bad));
        assert_eq!(bad(24, 200_001), Err(Bad));
        assert_eq!(bad(12, i32::MIN as u32), Err(Bad));
        let p = PPwr2::decode(&p_pwr_2_value()).unwrap();
        let step = (p.t_mc[1] - p.t_mc[0]) as u32;
        assert_eq!(bad(28, step), Err(Bad), "hysteresis below T2 - T1");
        assert_eq!(bad(28, u32::MAX), Err(Bad));
        assert!(bad(28, step - 1).is_ok());
    }

    #[test]
    fn a_set_with_p_sen_1_alone_fills_the_record_t_a1_102() {
        // T-A1-102 (emu's trial of prep/all2): a SET_CALIBRATION holding only P-SEN-1 (82 bytes,
        // valid by Table P-1 (formerly P-2)) left the record empty: the fields were decoded but never written.
        // The bench's values: one set, filled bits 1-4 = 0b1011, N 4095, supply 3.3, coupler 1.
        let mut v = std::vec![0u8, 1, 0b1011];
        v.extend_from_slice(&4095u16.to_be_bytes());
        v.extend_from_slice(&3_300_000u32.to_be_bytes());
        v.push(1);
        for k in [1_200_000u32, 50_000_000, 1_100_000, 50_000_000, 0, 0] {
            v.extend_from_slice(&k.to_be_bytes());
        }
        let mut set = std::vec![0u8, 0, 0, 1, 0, 7];
        set.extend_from_slice(b"P-SEN-1");
        set.extend_from_slice(&(v.len() as u16).to_be_bytes());
        set.extend_from_slice(&v);
        let r = record_cal_of_set(&set).expect("a set with P-SEN-1 alone");
        let mut rec = [0u32; crate::record::LEN];
        crate::record::apply_sen(&mut rec, Some(&r));
        assert_eq!((rec[87], rec[88], &rec[89..93], rec[187]), (268_370_198, 3_300_000, &[1_200_000, 50_000_000, 1_100_000, 50_000_000][..], 1));
        // No set, or none with P-SEN-1: the built-in values again (N, one set, no constants).
        crate::record::apply_sen(&mut rec, record_cal_of_set(&[]).as_ref());
        assert_eq!((rec[87], rec[88], rec[89], rec[187]), (4095 << 16 | 1 << 8, 0, 0, 0));
    }

    #[test]
    fn sensor_valid_follows_the_record_on_p_sen_1_alone_0095_point_6_t_a1_102() {
        // 0095 point 6 (spec/draft 710bc13): SENSOR_VALID bits 0 and 1 (forward, reverse), and
        // bit 3 (supply) when 'filled' bit 3 is set, are valid on a valid P-SEN-1 alone, as the
        // record carries their constants; bits 2, 5, 7 (PA temperature, PA current) stay invalid
        // until P-SEN-6.
        use crate::telemetry::{Raw, Registers, valid};
        let set_of = |filled: u8| {
            let mut v = std::vec![0u8, 1, filled];
            v.extend_from_slice(&4095u16.to_be_bytes());
            // The constants of a bit that is not filled are 0 (Table P-1 (formerly P-2)).
            let on = |bit: u8, k: u32| if filled & bit != 0 { k } else { 0 };
            v.extend_from_slice(&on(0b1000, 3_300_000).to_be_bytes());
            v.push(1);
            for k in [on(1, 1_200_000), on(1, 50_000_000), on(2, 1_100_000), on(2, 50_000_000), 0, 0] {
                v.extend_from_slice(&k.to_be_bytes());
            }
            let mut set = std::vec![0u8, 0, 0, 1, 0, 7];
            set.extend_from_slice(b"P-SEN-1");
            set.extend_from_slice(&(v.len() as u16).to_be_bytes());
            set.extend_from_slice(&v);
            set
        };
        let raw = Raw { fwd: 2000, rev: 100, pa_current: 500, pa_temp: 2000, supply: 3000 };
        let regs = |set: &[u8]| Registers::from_reading(Some(&raw), Some(&sensor_cal_of_set(set, Some(4), Some(&raw))));
        assert_eq!(regs(&set_of(0b1011)).sensor_valid, valid::FWD_POWER | valid::REV_POWER | valid::SUPPLY_V);
        assert_eq!(regs(&set_of(0b0011)).sensor_valid, valid::FWD_POWER | valid::REV_POWER, "no supply constant: bit 3 invalid");
        // T-A1-102: with 'filled' bit 3 clear the record's cal_info keeps it clear and cal_supply_c is 0.
        let mut rec = [0u32; crate::record::LEN];
        crate::record::apply_sen(&mut rec, record_cal_of_set(&set_of(0b0011)).as_ref());
        assert_eq!((rec[87], rec[88]), (4095 << 16 | 1 << 8 | 0b0011 << 1, 0));
        // Table P-1 (formerly P-2) needs the forward and reverse constants: a P-SEN-1 without them is no valid
        // P-SEN-1, so nothing is valid.
        assert_eq!(regs(&set_of(0b1001)).sensor_valid, 0, "no reverse constants: not a valid P-SEN-1");
        assert_eq!(regs(&[]).sensor_valid, 0, "no set: nothing valid");
        let r = regs(&set_of(0b1011));
        assert_eq!(r.sensor_valid & (valid::PA_TEMP | valid::PA_CURRENT | valid::PA_TEMP_1_3), 0, "P-SEN-6 pending");
    }

    #[test]
    fn per_band_sets_convert_each_band_with_its_own_constants_0095_point_6() {
        // fw review F2: with one constant set per tx_band entry (cal_info bit 0), the band in use
        // takes its own set, as a host converting with the record does; set 0 is 160 m only.
        let bands = crate::record::TX_BANDS.len();
        let mut v = p_sen_1_value();
        v[9] = bands as u8;
        for b in 1..bands {
            // Band b's forward c1 differs from set 0's; the other constants as set 0.
            let mut s: std::vec::Vec<u8> = v[10..34].to_vec();
            s[0..4].copy_from_slice(&(10_000_000u32 + 1_000_000 * b as u32).to_be_bytes());
            v.extend_from_slice(&s);
        }
        let p = PSen1::decode(&v).unwrap();
        assert_eq!(p.set_count, bands);
        let raw = crate::telemetry::Raw { fwd: 2000, rev: 100, pa_current: 0, pa_temp: 0, supply: 3000 };
        let cal = |band| sensor_cal_for(Some(&p), band, Some(&raw));
        let fwd_c1 = |band| cal(band).fwd.map(|l| l.c1_micro);
        assert_eq!(fwd_c1(Some(0)), Some(10_000_000), "160 m: set 0");
        assert_eq!(fwd_c1(Some(4)), Some(14_000_000), "20 m: its own set, not set 0");
        assert_eq!(fwd_c1(Some(bands - 1)), Some(10_000_000 + 1_000_000 * (bands as u32 - 1)));
        let mw = |band| cal(band).values(&raw).fwd_mw;
        assert_ne!(mw(Some(0)), mw(Some(4)), "the two bands read the same word differently");
        // Outside every entry (unkeyed): the set that gives the highest power for the word, here
        // the last band's (the largest c1), so RF while not keyed reads conservatively.
        let highest = (0..bands).map(|b| mw(Some(b))).max().unwrap();
        assert_eq!(mw(None), highest);
        assert_eq!(fwd_c1(None), fwd_c1(Some(bands - 1)));
        // A band index past the sets (not one of tx_band's): read as outside every entry, not as
        // the last set (boundary mutation, m4-plan H1). Set 0 made the highest here, so the two
        // differ.
        let mut w = v.clone();
        w[10..14].copy_from_slice(&50_000_000u32.to_be_bytes());
        let q = PSen1::decode(&w).unwrap();
        let outside = sensor_cal_for(Some(&q), None, Some(&raw));
        assert_eq!(outside.fwd.map(|l| l.c1_micro), Some(50_000_000), "the highest: set 0");
        assert_eq!(sensor_cal_for(Some(&q), Some(bands), Some(&raw)), outside);
        // SENSOR_VALID bits 0 and 1 do not depend on the band (spec/draft e690e00).
        let fr = crate::telemetry::valid::FWD_POWER | crate::telemetry::valid::REV_POWER;
        for band in [None, Some(0), Some(4)] {
            assert_eq!(crate::telemetry::Registers::from_reading(Some(&raw), Some(&cal(band))).sensor_valid & fr, fr, "{band:?}");
        }
        // One set: that set on every band and outside them.
        let one = PSen1::decode(&p_sen_1_value()).unwrap();
        for band in [None, Some(0), Some(4)] {
            assert_eq!(sensor_cal_for(Some(&one), band, Some(&raw)), one.sensor_cal(0));
        }
        assert_eq!(sensor_cal_for(None, Some(4), Some(&raw)), crate::telemetry::SensorCal::PENDING);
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
        // P-RF-3 (0116): t_rf_off in both modes, above 0; P_rf_off 0 in mode 1.
        let rf3 = |mode: u8, p: u32, t: u32| [&[mode][..], &be(p), &be(t)].concat();
        assert_eq!((p_rf_3(&rf3(0, 50, 1)), p_rf_3(&rf3(0, 50, 20_000)), p_rf_3(&rf3(1, 0, 3000))), (Ok(()), Ok(()), Ok(())));
        assert_eq!(p_rf_3(&rf3(0, 50, 0)), Err(Bad), "threshold mode without its decay bound (0116)");
        assert_eq!((p_rf_3(&rf3(1, 1, 3000)), p_rf_3(&rf3(2, 0, 1))), (Err(Bad), Err(Bad)));
        assert_eq!(p_rf_3(&rf3(1, 0, 0)), Err(Bad), "a guard time of 0");
        // Table P-4 (spec, fw-m2's LOW 1 on d1b748c): in mode 0 P_rf_off is above 0; a threshold
        // of 0 mW is never reached, so RF would never count as gone and TX would be unusable.
        assert_eq!(p_rf_3(&rf3(0, 0, 20_000)), Err(Bad), "threshold mode with P_rf_off 0");
        assert_eq!(p_rf_3(&rf3(0, 1, 20_000)), Ok(()), "P_rf_off 1 mW");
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
        // k at its upper bound (boundary mutation, m4-plan H1): 32 points taken, 33 not.
        let pts = |k: u8| (0..k).map(|i| (i * 7, i as u32 * 1_000)).collect::<std::vec::Vec<_>>();
        assert_eq!(p_pwr_1(&[&[1][..], &set(&pts(32))].concat()), Ok(()), "k = 32");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&pts(33))].concat()), Err(Bad), "k = 33");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(10, 0), (10, 5)])].concat()), Err(Bad), "drive not increasing");
        // 0136 (a): power falling from one point to the next within a set: refused (48); equal
        // powers (a flat top) taken; in a set per band, one band's fall refuses the value.
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(0, 0), (200, 90_000), (255, 89_999)])].concat()), Err(Bad), "falling");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(0, 5_000), (255, 1_000)])].concat()), Err(Bad), "falling from the first point");
        assert_eq!(p_pwr_1(&[&[1][..], &set(&[(0, 0), (200, 90_000), (255, 90_000)])].concat()), Ok(()), "a flat top");
        let falling = set(&[(0, 0), (100, 50_000), (101, 49_999)]);
        let mut per: std::vec::Vec<u8> = core::iter::once(b).chain((0..b - 1).flat_map(|_| one.clone())).collect();
        per.extend_from_slice(&falling);
        assert_eq!(p_pwr_1(&per), Err(Bad), "the last band's set falls");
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
        // P-SEN-2: 1 + 18 per sensor; at least one; a sensor once; the three times above 0; the
        // raw range low below high (0137).
        let sensor = |kind: u8, index: u8, t: [u32; 3]| [&[kind, index][..], &be(t[0]), &be(t[1]), &be(t[2]), &[0, 1, 0x0F, 0xFE]].concat();
        let two = [&[2][..], &sensor(0, 0, [1000, 2000, 50]), &sensor(2, 0, [1000, 2000, 50])].concat();
        assert_eq!(p_sen_2(&two), Ok(()));
        assert_eq!(p_sen_2(&[0]), Err(Bad), "a count of 0");
        assert_eq!(p_sen_2(&[&[2][..], &sensor(0, 0, [1, 1, 1]), &sensor(0, 0, [1, 1, 1])].concat()), Err(Bad), "the same sensor twice");
        for t in [[0, 1, 1], [1, 0, 1], [1, 1, 0]] {
            assert_eq!(p_sen_2(&[&[1][..], &sensor(0, 0, t)].concat()), Err(Bad), "{t:?}");
        }
        assert_eq!(p_sen_2(&two[..two.len() - 1]), Err(Bad), "cut");
        // 0137 (T-A1-105's case): low at or above high does not decode.
        let ranged = |lo: u16, hi: u16| [&[1u8, 0, 0][..], &be(1000), &be(2000), &be(50), &lo.to_be_bytes(), &hi.to_be_bytes()].concat();
        assert_eq!(p_sen_2(&ranged(0, 4095)), Ok(()));
        assert_eq!(p_sen_2(&ranged(4094, 4095)), Ok(()), "low just below high");
        assert_eq!(p_sen_2(&ranged(100, 100)), Err(Bad), "low equal to high");
        assert_eq!(p_sen_2(&ranged(200, 100)), Err(Bad), "low above high");
        assert_eq!(p_sen_2(&ranged(0, 4095)[..15]), Err(Bad), "the old 14-byte entry");
        // P-SEN-3: 12 bytes, the two times above 0.
        assert_eq!(p_sen_3(&[&be(10)[..], &be(500), &be(2000)].concat()), Ok(()));
        assert_eq!((p_sen_3(&[0; 12]), p_sen_3(&[0; 11])), (Err(Bad), Err(Bad)));
        // P-SEN-5: 1-16 receive frequency ranges, rising and apart (0106 point 5).
        let range = |a: u32, z: u32, l: i32| [&be(a)[..], &be(z), &l.to_be_bytes()].concat();
        let ok = [&[2][..], &range(100_000, 30_000_000, -1000), &range(30_000_001, 55_000_000, -1200)].concat();
        assert_eq!(p_sen_5(&ok), Ok(()));
        assert_eq!(p_sen_5(&[0]), Err(Bad), "n of 0");
        // n at its bounds (boundary mutation, m4-plan H1): 1 and 16 ranges taken.
        assert_eq!(p_sen_5(&[&[1][..], &range(100_000, 30_000_000, -1000)].concat()), Ok(()), "n = 1");
        let sixteen: std::vec::Vec<u8> = core::iter::once(16u8).chain((0..16u32).flat_map(|i| range(1_000_000 * (i + 1), 1_000_000 * (i + 1) + 500_000, 0))).collect();
        assert_eq!(p_sen_5(&sixteen), Ok(()), "n = 16");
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
        // Not in Table P-1 (formerly P-4): no checker (P-RX-2 has Table P-1's; P-RF-1 waits for HIS-07).
        for id in [&b"P-RX-2"[..], b"P-RF-1", b"P-ATU-1", b"P-SYS-1"] {
            assert!(checker(id).is_none());
        }
        // A set: every Table P-1 (formerly P-4) value checked, the first bad one refuses it.
        let good = set_of(&[("P-PWR-3", &[0, 50]), ("P-TIM-1", &be(800))]);
        assert_eq!(check_table_p4(&good[8..]), Ok(()));
        let bad = set_of(&[("P-PWR-3", &[0, 50]), ("P-TIM-1", &[0; 3])]);
        assert_eq!(check_table_p4(&bad[8..]), Err(Bad));
        assert_eq!(p_pwr_5_of_set(&set_of(&[("P-PWR-5", &[0, 1, 0, 2, 0, 3])])), Some([1, 2, 3]));
    }

    fn set_of(entries: &[(&str, &[u8])]) -> std::vec::Vec<u8> {
        set(entries)
    }

    #[test]
    fn unit_values_go_into_the_set_board_values_never_and_tx_bit_4_needs_both_0094_b() {
        use super::values::*;
        assert_eq!(kind(b"P-PWR-1"), Some(Kind::Unit));
        assert_eq!(kind(b"P-PWR-2"), Some(Kind::Board));
        assert_eq!(kind(b"P-RF-3"), Some(Kind::Board), "Table P-1 (formerly P-4) kind column");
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
    }

    #[test]
    fn p_rf_2_must_keep_the_build_s_underrun_time_above_the_key_latency_plus_1_25_ms_t_b10_32() {
        // fw's B7-B11 re-audit (T-B10-32, B10.5 "Bounds"; 0119 item 1): t_rf_off + t_step +
        // t_settle + 1.25 ms at most the underrun time (t_step 1 ms, 0153); checked only while the
        // build holds P-RF-3 and P-TIM-2.
        let rf3_guard = [1u8, 0, 0, 0, 0, 0, 0, 0x75, 0x30]; // guard time, t_rf_off 30 ms
        let rf3_threshold = [0u8, 0, 0, 0x03, 0xE8, 0, 0, 0x75, 0x30]; // 1 W, t_rf_off 30 ms
        let mut tim2 = [0u8, 0, 0x25, 0x80, 0, 0, 0, 0];
        tim2[4..].copy_from_slice(&75_000u32.to_be_bytes());
        let rf2 = |settle_us: u32| {
            let mut v = std::vec![0u8; 5];
            v[..4].copy_from_slice(&settle_us.to_be_bytes());
            v
        };
        for rf3 in [&rf3_guard, &rf3_threshold] {
            assert!(keeps_underrun_bound(&rf2(42_750), Some(rf3), Some(&tim2)), "30 + 1 + 42.75 + 1.25 = 75 ms: at the bound");
            assert!(!keeps_underrun_bound(&rf2(42_751), Some(rf3), Some(&tim2)), "1 us over");
            assert!(keeps_underrun_bound(&rf2(20_000), Some(rf3), Some(&tim2)), "tb's simulated 20 ms");
        }
        assert!(keeps_underrun_bound(&rf2(90_000), None, Some(&tim2)), "no build P-RF-3: not checked");
        assert!(keeps_underrun_bound(&rf2(90_000), Some(&rf3_guard), None), "no build P-TIM-2: not checked");
        assert!(keeps_underrun_bound(&rf2(90_000), Some(&rf3_guard), Some(&[0; 8])), "an invalid build P-TIM-2: not checked");
        assert!(keeps_underrun_bound(&[0, 0, 0, 0, 0], Some(&rf3_guard), Some(&tim2)), "a P-RF-2 that does not decode: its own encoding refuses it");
        // At the write and at start (A1.12 items 1 and 3), through joins_build: in a build that
        // holds both board values (emu-keys) a slow P-RF-2 gets 48 and is not held; elsewhere the
        // rule is not checked.
        let mut units = freeze_unit_values();
        units[0] = ("P-RF-2", rf2(50_000));
        let slow = set_owned(&units);
        let both = values::BUILD_P_RF_3.is_some() && values::BUILD_P_TIM_2.is_some();
        assert_eq!(accepted(&slow[8..]), !both, "SET_CALIBRATION: 48 only where the build holds both");
        assert_eq!(failing_entries(&slow[8..]).any(|id| id == b"P-RF-2"), both, "a stored one not held at start");
        units[0] = ("P-RF-2", rf2(20_000));
        assert!(accepted(&set_owned(&units)[8..]), "tb's 20 ms is accepted in every build");
    }

    #[test]
    #[cfg(feature = "emu-keys")]
    fn the_emulator_keying_builds_simulated_board_values_decode_and_its_set_calibrates_it_0129() {
        // 0129 (a): every board id of the freeze rule held, each value the build carries valid
        // (Table P-1's encodings, decoded as the reference model's), so a stored set holding every
        // unit value calibrates this build (record tx bit 4, Measured complete) and gives relays.
        use g7250_safety::freeze::{FREEZE_RULE, Held, BUILD_HOLDS};
        for (id, held) in FREEZE_RULE {
            if held == Held::Build {
                assert!(BUILD_HOLDS.contains(&id), "{id}");
                assert_ne!(values::build_value_ok(id), Some(false), "{id}: its simulated value decodes");
                assert!(values::build_holds(id), "{id}");
            }
        }
        let full = set_owned(&freeze_unit_values());
        assert!(values::tx_bit_4(&full[8..]));
        let m = measured_of_set(&full);
        assert!(m.complete_for_tx());
        assert_eq!(m.underrun_ms, Some(75), "P-TIM-2's 75 ms");
        assert!(relays_of_set(&full).is_some(), "P-RF-2 of the set and the build's P-RF-3");
        assert!(!measured_of_set(&set_owned(&freeze_unit_values()[1..])).complete_for_tx(), "a unit value missing: not calibrated");
    }

    #[test]
    fn p_pwr_1_gives_every_band_its_drive_map_one_set_for_all_or_one_each_and_none_where_power_falls_0085() {
        // One set: 0 W at drive 0, 150 W at 255 (tb's simulated value): every band that map.
        let one = [1u8, 2, 0, 0, 0, 0, 0, 255, 0, 2, 0x49, 0xF0];
        let maps = drive_maps_of_set(&set(&[("P-PWR-1", &one[..])])).expect("held");
        for m in maps {
            let m = m.expect("every band");
            assert_eq!((m.power_mw(255), m.max_drive_for(100_000)), (150_000, 170));
        }
        // One set per tx_band entry: band b reaches (b + 1) * 10 W at 255, each its own map.
        let n = crate::record::TX_BANDS.len();
        let per_band = |falls: Option<usize>| {
            let mut per = std::vec![n as u8];
            for b in 0..n {
                let (w0, w1) = if Some(b) == falls { (5_000u32, 1_000u32) } else { (0, (b as u32 + 1) * 10_000) };
                per.push(2);
                per.push(0);
                per.extend_from_slice(&w0.to_be_bytes());
                per.push(255);
                per.extend_from_slice(&w1.to_be_bytes());
            }
            per
        };
        let maps = drive_maps_of_set(&set(&[("P-PWR-1", &per_band(None)[..])])).expect("held");
        for (b, m) in maps.iter().enumerate() {
            assert_eq!(m.expect("its own map").power_mw(255), (b as u32 + 1) * 10_000, "band {b}");
        }
        // 0136 (a): band 3's power falls: the value does not decode, so no band gets a map, it is
        // not held (0120) and the set does not calibrate (NOT_CALIBRATED; record tx bit 4 0).
        let falling = set(&[("P-PWR-1", &per_band(Some(3))[..])]);
        assert_eq!(drive_maps_of_set(&falling), None);
        assert!(failing_entries(&falling[8..]).any(|id| id == b"P-PWR-1"), "48 at the write");
        // A stored set of every unit value but with such a P-PWR-1: not held, so not calibrated.
        let mut units = freeze_unit_values();
        let i = units.iter().position(|(id, _)| *id == "P-PWR-1").unwrap();
        units[i].1 = per_band(Some(3));
        let stored = set_owned(&units);
        assert!(!measured_of_set(&stored).complete_for_tx(), "NOT_CALIBRATED (0136, 0120)");
        if cfg!(feature = "emu-keys") {
            assert_eq!(tx_first_missing(&stored), Some("P-PWR-1"));
        }
        // A flat top (saturation) is taken.
        let flat = [1u8, 3, 0, 0, 0, 0, 0, 200, 0, 1, 0x5F, 0x90, 255, 0, 1, 0x5F, 0x90];
        let m = drive_maps_of_set(&set(&[("P-PWR-1", &flat[..])])).expect("a flat top is held")[0].expect("its map");
        assert_eq!((m.power_mw(200), m.power_mw(255)), (90_000, 90_000));
        // 32 points, the most Table P-1 allows: taken whole.
        let mut big = std::vec![1u8, 32];
        for i in 0..32u32 {
            big.push((i * 8) as u8);
            big.extend_from_slice(&(i * 4_000).to_be_bytes());
        }
        let m = drive_maps_of_set(&set(&[("P-PWR-1", &big[..])])).expect("held")[0].expect("32 points");
        assert_eq!((m.power_mw(248), m.power_mw(255)), (124_000, 124_000));
        // No P-PWR-1, a set count that is neither 1 nor one per band, no set: no maps.
        assert_eq!(drive_maps_of_set(&set(&[("P-PWR-5", &[0u8, 1, 0, 2, 0, 3][..])])), None);
        let mut two = one;
        two[0] = 2;
        assert_eq!(drive_maps_of_set(&set(&[("P-PWR-1", &two[..])])), None);
        assert_eq!(drive_maps_of_set(&[]), None);
    }

    #[test]
    fn the_forward_power_row_takes_p_sen_1s_detector_kind_with_the_builds_p_pwr_2_and_p_pwr_3_a3_4c() {
        use g7250_safety::limits::{Detector, FwdLimits};
        // A valid P-PWR-2 (60 bytes, 0095's order): P_ssb_mean 25 W at bytes 52-55.
        let mut p2 = std::vec::Vec::new();
        for x in [2_000u32, 3_000, 1_000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000, 50_000, 25_000, 90_000] {
            p2.extend_from_slice(&x.to_be_bytes());
        }
        assert!(PPwr2::decode(&p2).is_ok());
        let p3 = [0u8, 50];
        for (byte, kind) in [(0u8, Detector::MeanOnly), (1, Detector::Pep), (2, Detector::PepEnvelope)] {
            let mut sen1 = p_sen_1_value();
            sen1[0] = byte;
            let stored = set(&[("P-SEN-1", &sen1[..])]);
            assert_eq!(fwd_limits_with(&stored, Some(&p2), Some(&p3)), Some(FwdLimits { detector: kind, p_ssb_mean_mw: 25_000, pep_margin_permille: 50 }), "detector byte {byte}");
        }
        let stored = set(&[("P-SEN-1", &p_sen_1_value()[..])]);
        // Any of the three missing or bad: no row (it waits, A3.4c).
        assert_eq!(fwd_limits_with(&[], Some(&p2), Some(&p3)), None, "no P-SEN-1");
        assert_eq!(fwd_limits_with(&stored, None, Some(&p3)), None, "no P-PWR-2");
        assert_eq!(fwd_limits_with(&stored, Some(&p2[..59]), Some(&p3)), None, "P-PWR-2 bad");
        assert_eq!(fwd_limits_with(&stored, Some(&p2), None), None, "no P-PWR-3");
        assert_eq!(fwd_limits_with(&stored, Some(&p2), Some(&[50])), None, "P-PWR-3 bad");
        // This build: a release holds no board value, so no row; the emulator keying build holds
        // the simulated P-PWR-2 (P_ssb_mean 25 W) and P-PWR-3 (5.0 %).
        if cfg!(feature = "emu-keys") {
            assert_eq!(fwd_limits_of_set(&stored).map(|f| (f.p_ssb_mean_mw, f.pep_margin_permille)), Some((25_000, 50)));
        } else {
            assert_eq!(fwd_limits_of_set(&stored), None);
        }
    }

    #[test]
    fn the_calibrated_rows_take_swr_temperature_and_supply_from_the_builds_p_pwr_2_and_the_rest_from_the_set() {
        use g7250_safety::limits::{SupplyLimits, SwrLimits, TempLimits, Thresholds};
        let mut p2 = std::vec::Vec::new();
        for x in [2_000u32, 3_000, 1_000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000, 40_000, 25_000, 90_000] {
            p2.extend_from_slice(&x.to_be_bytes());
        }
        let p3 = [0u8, 50];
        let sen3 = [0u8, 0, 0, 100, 0, 0, 0, 10, 0, 0, 0, 10];
        let stored = set(&[("P-SEN-1", &p_sen_1_value()[..]), ("P-SEN-3", &sen3[..])]);
        let r = calibrated_rows_with(&stored, Some(&p2), Some(&p3));
        assert_eq!(r.swr, Some(SwrLimits { s1_x1000: 2_000, s2_x1000: 3_000, p_min_mw: 1_000, p_swr_mw: 50_000 }));
        assert_eq!(r.pa_temp, Some(TempLimits { t_mc: [50_000, 60_000, 70_000, 80_000], hyst_mc: 5_000, p_temp_mw: 40_000 }));
        assert_eq!(r.supply, Some(SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 }));
        assert_eq!(r.fwd, fwd_limits_with(&stored, Some(&p2), Some(&p3)));
        assert!(r.fwd.is_some());
        assert_eq!(r.rf_not_keyed, rf_not_keyed_of_set(&stored));
        assert!(r.rf_not_keyed.is_some());
        assert_eq!(r.current_ma, Some(23_000), "the built-in current limit");
        // P-SEN-4's time constant from the build: the emulator keying build's simulated 5 s.
        assert_eq!(r.pa_temp_tau_ms, if cfg!(feature = "emu-keys") { Some(5_000) } else { None });
        // The plausibility row from the build's P-SEN-2 (0137): only the emulator keying build holds one.
        assert_eq!(r.sensors.is_some(), cfg!(feature = "emu-keys"));
        // No P-PWR-2 in the build (a release): SWR, temperature and forward pending; the supply on
        // its starting values (Annex P); the set's own rows as before.
        let r = calibrated_rows_with(&stored, None, None);
        assert_eq!((r.swr, r.pa_temp, r.fwd), (None, None, None));
        assert_eq!(r.supply, Some(SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 0 }), "13.8 V ±15 %, no under-voltage UNKEY value yet");
        assert_eq!(r.current_ma, Some(23_000));
        assert!(r.rf_not_keyed.is_some(), "RF while not keyed needs no board value");
        // A bad P-PWR-2 counts as none.
        let bad = calibrated_rows_with(&stored, Some(&p2[..59]), Some(&p3));
        assert_eq!((bad.swr, bad.supply), (None, Some(g7250_safety::limits::SUPPLY_STARTING)));
        // No set: only the build's rows.
        let r = calibrated_rows_with(&[], Some(&p2), Some(&p3));
        assert_eq!((r.swr.is_some(), r.fwd, r.rf_not_keyed), (true, None, None));
        // This build.
        let r = calibrated_rows_of_set(&stored);
        if cfg!(feature = "emu-keys") {
            assert!(r.swr.is_some() && r.pa_temp.is_some() && r.supply.is_some() && r.fwd.is_some());
        } else {
            assert_eq!(r, Thresholds { rf_not_keyed: rf_not_keyed_of_set(&stored), supply: Some(g7250_safety::limits::SUPPLY_STARTING), current_ma: Some(23_000), ..Thresholds::PENDING });
        }
    }

    #[test]
    fn tx_first_missing_names_what_keeps_record_tx_bit_4_at_0_in_every_build_0129() {
        // An empty or unparsable store holds no unit value: something is always missing.
        let first_set = g7250_safety::freeze::FREEZE_RULE.iter().find(|e| e.1 == g7250_safety::freeze::Held::Set).unwrap().0;
        let full = set_owned(&freeze_unit_values());
        if cfg!(feature = "emu-keys") {
            // 0129 (a): the board values are the build's, so only the stored set's unit values
            // can be missing; the set holding all of them calibrates (the emulator bench writes it).
            assert_eq!(tx_first_missing(&[]), Some(first_set), "an empty emulator store");
            assert_eq!(tx_first_missing(&[1, 2, 3]), Some(first_set), "unparsable");
            assert_eq!(tx_first_missing(&full), None);
            let units = freeze_unit_values();
            for i in 0..units.len() {
                let mut less = units.clone();
                let (id, _) = less.remove(i);
                assert_eq!(tx_first_missing(&set_owned(&less)), Some(id), "{id} left out");
                assert!(!measured_of_set(&set_owned(&less)).complete_for_tx());
            }
        } else {
            // No board value in the build: the rule's first board id, whatever the set holds.
            assert_eq!(tx_first_missing(&[]), Some(g7250_safety::freeze::FREEZE_RULE[0].0));
            assert_eq!(tx_first_missing(&full), Some("P-RF-1"));
        }
        assert_eq!(tx_first_missing(&full).is_none(), measured_of_set(&full).complete_for_tx());
    }

    /// A valid value of each unit value of the freeze rule (Table P-1's encodings). P-ATU-1 is a
    /// board value since 0122 (b).
    fn freeze_unit_values() -> std::vec::Vec<(&'static str, std::vec::Vec<u8>)> {
        let mut rx2 = std::vec![0u8, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
        rx2.extend_from_slice(&[0; 10]);
        let mut sen6 = std::vec![1u8, 5, 0, 0];
        sen6.extend_from_slice(&(-100i32).to_be_bytes());
        sen6.extend_from_slice(&7_326_008i32.to_be_bytes());
        std::vec![
            ("P-RF-2", std::vec![0, 0, 0, 10, 0]),
            ("P-PWR-1", std::vec![1, 2, 0, 0, 0, 0, 0, 255, 0, 1, 134, 160]),
            ("P-PWR-5", std::vec![0, 1, 0, 2, 0, 3]),
            ("P-SEN-1", p_sen_1_value()),
            ("P-SEN-3", std::vec![0, 0, 0, 100, 0, 0, 0, 10, 0, 0, 0, 10]),
            ("P-SEN-6", sen6),
            ("P-RX-2", rx2),
        ]
    }

    fn set_owned(entries: &[(&'static str, std::vec::Vec<u8>)]) -> std::vec::Vec<u8> {
        let refs: std::vec::Vec<(&str, &[u8])> = entries.iter().map(|(id, v)| (*id, &v[..])).collect();
        set(&refs)
    }

    #[test]
    fn tx_bit_4_needs_every_unit_value_accepted_in_the_set_and_the_builds_part_m4_step_1() {
        use g7250_safety::freeze::{FREEZE_RULE, Held, BUILD_HOLDS};
        use super::values::*;
        // The freeze rule's two sides are this crate's kinds: its set ids are unit ids, its build
        // ids board or "—" ids (0094 point 6).
        for (id, held) in FREEZE_RULE {
            match held {
                Held::Set => assert_eq!(kind(id.as_bytes()), Some(Kind::Unit), "{id}"),
                Held::Build => assert!(matches!(kind(id.as_bytes()), Some(Kind::Board | Kind::Neither)), "{id}"),
            }
        }
        let build: std::vec::Vec<&str> = FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect();
        let vals = freeze_unit_values();
        let full = set_owned(&vals);
        assert!(accepted(&full[8..]), "every value decodes (P-ATU-1 is a board value since 0122)");
        assert!(tx_bit_4_with(&full[8..], &build), "the set's part and the build's part");
        // This build holds no part: no set sets bit 4 (the emulator keying build holds it all).
        if !cfg!(feature = "emu-keys") {
            assert!(BUILD_HOLDS.is_empty());
            assert!(!tx_bit_4(&full[8..]));
        }
        // Each unit value missing in turn.
        for i in 0..vals.len() {
            let mut less = vals.clone();
            let (gone, _) = less.remove(i);
            assert!(!tx_bit_4_with(&set_owned(&less)[8..], &build), "without {gone}");
        }
        // P-SEN-5 is not in the rule (0096): the full set above holds none.
        assert!(!vals.iter().any(|e| e.0 == "P-SEN-5"));
        // A value the firmware does not accept: no bit 4, even with the id present (a set stored
        // by an earlier firmware that this one refuses).
        let mut bad = vals.clone();
        bad[0].1 = std::vec![0, 0, 0, 0, 0]; // P-RF-2 t_settle 0
        assert!(!accepted_judged(&set_owned(&bad)[8..], |_| true));
        assert!(!tx_bit_4_with(&set_owned(&bad)[8..], &build));
    }

    #[test]
    fn the_cores_measured_values_come_from_the_set_and_the_builds_part_m4_step_1() {
        use g7250_safety::freeze::{FREEZE_RULE, Held};
        use g7250_safety::tx::Measured;
        let build: std::vec::Vec<&str> = FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect();
        let full = set_owned(&freeze_unit_values());
        let tim2 = |fifo: u32, us: u32| [fifo.to_be_bytes(), us.to_be_bytes()].concat();
        // Everything held: complete, with the set's P-PWR-5 and the build's underrun time.
        let m = measured_with(&full, &build, Some(&tim2(4096, 20_000)));
        assert!(m.complete_for_tx());
        assert_eq!((m.bias_words, m.underrun_ms, m.atu), (Some([1, 2, 3]), Some(20), None));
        assert_eq!(measured_with(&full, &build, Some(&tim2(4096, 20_001))).underrun_ms, Some(21), "upward to whole ms");
        assert_eq!(measured_with(&full, &build, Some(&tim2(4096, 500_000))).underrun_ms, Some(500));
        // The build's P-TIM-2 missing or not decoding: not complete (fail closed).
        assert!(!measured_with(&full, &build, None).complete_for_tx());
        assert!(!measured_with(&full, &build, Some(&tim2(0, 20_000))).complete_for_tx());
        assert!(!measured_with(&full, &build, Some(&tim2(4096, 500_001))).complete_for_tx());
        // The build without its part, one unit value missing, no set, a set that does not parse:
        // nothing at all.
        let less: std::vec::Vec<&str> = build[1..].to_vec();
        assert_eq!(measured_with(&full, &less, Some(&tim2(4096, 20_000))), Measured::NONE);
        let vals = freeze_unit_values();
        assert_eq!(measured_with(&set_owned(&vals[1..]), &build, Some(&tim2(4096, 20_000))), Measured::NONE);
        assert_eq!(measured_with(&[], &build, Some(&tim2(4096, 20_000))), Measured::NONE);
        assert_eq!(measured_with(&[0u8; 5], &build, Some(&tim2(4096, 20_000))), Measured::NONE);
        // This build: NONE whatever the set holds (BUILD_HOLDS empty, BUILD_P_TIM_2 None).
        if !cfg!(feature = "emu-keys") {
            assert_eq!(measured_of_set(&full), Measured::NONE);
            assert!(values::BUILD_P_TIM_2.is_none());
        }
    }

    #[test]
    fn the_firmwares_annex_p_ids_are_table_p_1s_rows() {
        // The spec copy in this tree (as tests/register_table.rs): every id with a row in Table
        // P-1 is known to SET_CALIBRATION (else an Annex P id would get 48 as unknown, as P-SEN-6
        // and P-SYS-10 did), and the firmware knows no id the table lacks.
        const SPEC: &str = include_str!("../../../../spec/spec/network-interface.md");
        let mut rows: std::vec::Vec<&str> = std::vec::Vec::new();
        for line in SPEC.lines() {
            let cells: std::vec::Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.len() > 3 && cells[1].starts_with("P-") && !cells[1].contains(' ') && ["unit", "board", "unit or board", "\u{2014}"].contains(&cells[2]) && !rows.contains(&cells[1]) {
                rows.push(cells[1]);
            }
        }
        let ids = g7250_proto::mgmt::payload::PARAMETER_IDS;
        for r in &rows {
            assert!(ids.contains(r), "{r}: a row of Table P-1, unknown to the firmware");
        }
        for id in ids {
            assert!(rows.contains(&id), "{id}: known to the firmware, no row in Table P-1");
        }
        assert_eq!(rows.len(), ids.len());
        assert_eq!(super::values::kind(b"P-SYS-10"), Some(super::values::Kind::Neither), "a drill result: never in a set");
    }

    #[test]
    fn a_board_value_counts_only_when_the_build_carries_it_valid_and_every_output_agrees_review_point_1() {
        use g7250_safety::freeze::{FREEZE_RULE, Held, BUILD_HOLDS};
        let build_ids: std::vec::Vec<&str> = FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect();
        // Held by name alone: exactly the ids the firmware reads nothing of.
        let by_name: std::vec::Vec<&str> = build_ids.iter().copied().filter(|id| values::build_value_ok(id).is_none()).collect();
        assert_eq!(by_name, ["P-RF-1", "P-RF-5", "P-TX-1", "P-SYS-9"]);
        // Pinned together (option (a)): a listed id with a value is listed exactly when the value
        // is there and valid. This build: nothing listed, no value there.
        for id in &build_ids {
            if let Some(ok) = values::build_value_ok(id) {
                assert_eq!(BUILD_HOLDS.contains(id), ok, "{id}: BUILD_HOLDS and its BUILD_P_* constant");
                assert_eq!(ok, cfg!(feature = "emu-keys"), "{id}: no board value in this build yet (the emulator keying build: each, simulated)");
            }
            assert_eq!(values::build_holds(id), cfg!(feature = "emu-keys"), "{id}");
        }
        // The judgement: listed and, where the build carries a value, that value valid.
        let all = &build_ids[..];
        assert!(values::build_holds_by(all, |_| Some(true), "P-PWR-2"));
        assert!(!values::build_holds_by(all, |_| Some(false), "P-PWR-2"), "listed, value missing or bad");
        assert!(values::build_holds_by(all, |_| None, "P-SYS-9"), "by name");
        assert!(!values::build_holds_by(&[], |_| Some(true), "P-PWR-2"), "a value but not listed");
        // The split fw-m2 found: a build listing P-TIM-2 without its value. Bit 4 (and so the
        // reply's byte 32) and the core's Measured now agree: neither.
        let full = set_owned(&freeze_unit_values());
        let tim2 = [0u8, 0, 16, 0, 0, 0, 78, 32];
        let no_tim2 = |id: &str| values::build_holds_by(all, |i| Some(i != "P-TIM-2"), id);
        assert!(!values::tx_bit_4_by(&full[8..], no_tim2));
        assert!(!measured_by(&full, no_tim2, None).complete_for_tx());
        // With every value valid both say yes, and the reply's byte (measured_of_set's
        // complete_for_tx, mgmt/write.rs) is the core's.
        let every = |id: &str| values::build_holds_by(all, |_| Some(true), id);
        assert!(values::tx_bit_4_judged(&full[8..], |_| true, every));
        let m = measured_judged(&full, |_| true, every, Some(&tim2));
        assert!(m.complete_for_tx());
        assert_eq!(m.underrun_ms, Some(20));
        // This build: the reply's source is NONE (the emulator keying build: complete).
        assert_eq!(measured_of_set(&full).complete_for_tx(), cfg!(feature = "emu-keys"));
    }

    #[test]
    fn p_atu_1_is_a_board_value_a_set_entry_gets_48_as_a_board_id_and_the_build_holds_it_0122() {
        // 0122 (b): P-ATU-1 is a board value (Table P-1), built in, never data of a set: an entry
        // gets 48 as a board id, like P-ANT-1, whatever its bytes; the build holds it once
        // BUILD_P_ATU_1 carries its value (HIS-08). Every unit value of the rule has an encoding
        // now, so no unit value is refused for want of one (spec 7f0dd4f still holds for later ones).
        use g7250_safety::freeze::{FREEZE_RULE, Held};
        assert_eq!(values::kind(b"P-ATU-1"), Some(values::Kind::Board));
        assert!(FREEZE_RULE.contains(&("P-ATU-1", Held::Build)));
        let unit_unencoded: std::vec::Vec<&str> = values::UNIT.iter().copied().filter(|id| !values::set_value_encoded(id)).collect();
        assert!(unit_unencoded.is_empty(), "{unit_unencoded:?}");
        for atu in [&[1u8][..], &[0; 16], &[0xFF; 3], &[]] {
            let mut vals = freeze_unit_values();
            vals.push(("P-ATU-1", atu.to_vec()));
            let s = set_owned(&vals);
            assert!(!accepted(&s[8..]), "48: {atu:?}");
            assert!(holds_board_value(&s[8..]) && !holds_unencoded_value(&s[8..]), "48 as a board id");
            assert!(!accepted(&set(&[("P-ATU-1", atu)])[8..]));
        }
        // The build's side: listed and carrying a value; this build carries none (HIS-08).
        if !cfg!(feature = "emu-keys") {
            assert_eq!(values::BUILD_P_ATU_1, None);
            assert_eq!(values::build_value_ok("P-ATU-1"), Some(false));
            assert!(!values::build_holds("P-ATU-1"));
        }
        // The full set of unit values and a build holding its whole part, P-ATU-1 included: bit 4.
        let all_build: std::vec::Vec<&str> = FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect();
        let full = set_owned(&freeze_unit_values());
        assert!(accepted(&full[8..]));
        assert!(values::tx_bit_4_by(&full[8..], |id| values::build_holds_by(&all_build, |_| Some(true), id)));
        let without_atu: std::vec::Vec<&str> = all_build.iter().copied().filter(|id| *id != "P-ATU-1").collect();
        assert!(!values::tx_bit_4_by(&full[8..], |id| values::build_holds_by(&without_atu, |_| Some(true), id)), "the build without P-ATU-1: 0");
    }

    #[test]
    fn p_sen_6_is_a_unit_value_decoded_by_table_p4_and_held_for_bit_4_spec_c8c4387() {
        // Spec c8c4387 (answer 1 to the M1 gap points): P-SEN-6's encoding is in Table P-4 (0102
        // point 4); a value that breaks it gets 48, a held one counts for record tx bit 4. This
        // takes back 1b4b690: the bench's 0x01 (T-A1-96) is a count with no sensor, so 48.
        use super::values::*;
        assert_eq!(kind(b"P-SEN-6"), Some(Kind::Unit), "unit or board: unit until a spec change (0094 point 6)");
        assert!(g7250_proto::mgmt::payload::PARAMETER_IDS.contains(&"P-SEN-6"), "an Annex P id, not unknown");
        assert!(set_value_encoded("P-SEN-6"), "held for bit 4 once in the set");
        let good = freeze_unit_values().into_iter().find(|e| e.0 == "P-SEN-6").unwrap().1;
        let rx2 = freeze_unit_values().into_iter().find(|e| e.0 == "P-RX-2").unwrap().1;
        assert!(accepted(&set(&[("P-SEN-6", &good)])[8..]));
        assert!(accepted(&set(&[("P-RX-2", &rx2), ("P-SEN-6", &good)])[8..]));
        for v in [&b"\x01"[..], &[], &good[..good.len() - 1], &good[1..], &[1, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]] {
            assert!(!accepted(&set(&[("P-SEN-6", v)])[8..]), "{v:?}");
            assert!(!accepted(&set(&[("P-RX-2", &rx2), ("P-SEN-6", v)])[8..]), "with P-RX-2, as the bench sends it: {v:?}");
        }
    }

    #[test]
    fn p_sen_2_and_p_sen_3_decode_into_the_limits_rows() {
        // P-SEN-2: fwd, PA temperature 0 and the exciter: listed, so judged (spec 282ebbfa); this
        // firmware reads no exciter word, so it is missing after its detection time.
        let sensor = |kind: u8, index: u8, read: u32, resp: u32, det: u32, lo: u16, hi: u16| [&[kind, index][..], &read.to_be_bytes(), &resp.to_be_bytes(), &det.to_be_bytes(), &lo.to_be_bytes(), &hi.to_be_bytes()].concat();
        let v = [&[3u8][..], &sensor(0, 0, 500, 2_000, 20, 0, 4_000), &sensor(2, 0, 10_000, 500_000, 3_000, 10, 4_085), &sensor(6, 0, 500, 2_000, 20, 0, 1)].concat();
        let t = p_sen_2(&v).unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!(t[1], SensorTiming { kind: 2, index: 0, read_period_us: 10_000, response_us: 500_000, detect_ms: 3_000, low: 10, high: 4_085 });
        use g7250_safety::limits::{Plausibility, SensorCheck};
        assert_eq!(plausibility_of(&t), Some(Plausibility { sensors: [Some(SensorCheck { detect_ms: 20, low: 0, high: 4_000 }), None, Some(SensorCheck { detect_ms: 3_000, low: 10, high: 4_085 }), None, None], unread_ms: Some(20) }));
        // A second PA temperature sensor (index 1) alone: listed, so judged (spec 282ebbfa); this
        // firmware reads no index 1 word, so missing after its 7 ms.
        let v1 = [&[1u8][..], &sensor(2, 1, 1, 1, 7, 0, 1)].concat();
        assert_eq!(plausibility_of(&p_sen_2(&v1).unwrap()), Some(Plausibility { sensors: [None; 5], unread_ms: Some(7) }));
        assert!(p_sen_2(&[0]).is_err(), "Table P-1's rules hold (count at least 1)");
        // P-SEN-3: µs up to whole ms.
        let r = p_sen_3(&[&50u32.to_be_bytes()[..], &1_500u32.to_be_bytes(), &20_000u32.to_be_bytes()].concat()).unwrap();
        assert_eq!(r, g7250_safety::limits::RfNotKeyed { threshold_mw: 50, t_blank_ms: 2, min_gap_ms: 20 });
        assert!(p_sen_3(&[0u8; 12]).is_err(), "times of 0");
        // This build holds neither yet (the emulator keying build: P-SEN-2 simulated; P-SEN-3 is
        // a unit value, from the set).
        assert_eq!(values::BUILD_P_SEN_2.is_some(), cfg!(feature = "emu-keys"));
        assert!(values::BUILD_P_SEN_3.is_none());
        // The emulator keying build's simulated P-SEN-2 is tb's, byte for byte.
        if let Some(v) = values::BUILD_P_SEN_2 {
            let hex: std::string::String = v.iter().map(|b| std::format!("{b:02x}")).collect();
            assert_eq!(hex, "010200000003e8000007d0000927c000000fa0");
            let p = plausibility_of(&p_sen_2(v).unwrap()).unwrap();
            assert_eq!(p.sensors[2], Some(g7250_safety::limits::SensorCheck { detect_ms: 600_000, low: 0, high: 4_000 }));
        }
    }

    #[test]
    fn rf_while_not_keyed_is_live_once_the_set_holds_p_sen_1_and_p_sen_3() {
        // A3.9a item 6; Table P-1's P-SEN-3 row: the check runs with the forward-power sensor once
        // P-SEN-1 is set, and needs P-SEN-3's threshold and t_blank; tx bit 4 is not waited for.
        let p3 = [&50u32.to_be_bytes()[..], &1_500u32.to_be_bytes(), &20_000u32.to_be_bytes()].concat();
        let both = set(&[("P-SEN-1", &p_sen_1_value()), ("P-SEN-3", &p3)]);
        assert_eq!(rf_not_keyed_of_set(&both), Some(g7250_safety::limits::RfNotKeyed { threshold_mw: 50, t_blank_ms: 2, min_gap_ms: 20 }));
        assert_eq!(rf_not_keyed_of_set(&set(&[("P-SEN-3", &p3)])), None, "no P-SEN-1: no forward law, no check");
        assert_eq!(rf_not_keyed_of_set(&set(&[("P-SEN-1", &p_sen_1_value())])), None, "no P-SEN-3: no threshold");
        assert_eq!(rf_not_keyed_of_set(&[]), None);
        // When the sensors are read every read period (spec's answer on protocol 3 and 0090).
        use crate::telemetry::regular_reads;
        assert!(!regular_reads(false, false, false), "TX disabled, no flag, no live check: on demand");
        assert!(regular_reads(true, false, false) && regular_reads(false, true, false) && regular_reads(false, false, true));
    }

    #[test]
    fn at_start_each_stored_entry_is_judged_on_its_own_failures_not_held_and_named_the_rest_used_0120_t_a1_108() {
        use g7250_safety::freeze::{FREEZE_RULE, Held};
        let build: std::vec::Vec<&str> = FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect();
        let enc = values::set_value_encoded;
        let holds = |id: &str| build.contains(&id);
        let good = freeze_unit_values();
        // A set stored by an earlier firmware: a broken P-SEN-5 (outside the rule, 0096), a board id
        // and P-ATU-1, a unit value before 0122 and a board value now. Today's write would refuse it
        // whole; at start only those three entries are not held.
        let mut stored = good.clone();
        stored.push(("P-SEN-5", std::vec![0]));
        stored.push(("P-TIM-2", std::vec![0, 0, 16, 0, 0, 0, 78, 32]));
        stored.push(("P-ATU-1", std::vec![1]));
        let s = set_owned(&stored);
        assert!(!accepted_judged(&s[8..], enc), "the write refuses it whole");
        assert!(values::tx_bit_4_judged(&s[8..], enc, holds), "the rest is held: bit 4 from the rule's entries");
        let failing: std::vec::Vec<&[u8]> = failing_entries(&s[8..]).collect();
        assert_eq!(failing, [&b"P-SEN-5"[..], b"P-TIM-2", b"P-ATU-1"], "named once each, in the set's order");
        // P-RX-2 and P-SEN-1 still used.
        assert!(rx_cal_of_set(&s).is_some() && p_sen_1_of_set(&s).is_some());
        // A broken entry of the rule: not held, so bit 4 is 0; the others still used.
        let mut bad = good.clone();
        bad.iter_mut().find(|e| e.0 == "P-RF-2").unwrap().1 = std::vec![0, 0, 0, 0, 0];
        let s = set_owned(&bad);
        assert!(!values::tx_bit_4_judged(&s[8..], enc, holds));
        assert!(failing_entries(&s[8..]).any(|id| id == b"P-RF-2"));
        assert!(rx_cal_of_set(&s).is_some() && p_sen_1_of_set(&s).is_some());
        // A clean set: nothing failing.
        assert_eq!(failing_entries(&set_owned(&good)[8..]).count(), 0);
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn p_sen_3s_threshold_at_or_below_the_builds_p_rf_off_in_mode_0_only_0119_t_a1_107() {
        let p3 = |mw: u32| [&mw.to_be_bytes()[..], &1_500u32.to_be_bytes(), &20_000u32.to_be_bytes()].concat();
        let rf3 = |mode: u8, p: u32| { let mut v = std::vec![mode]; v.extend_from_slice(&p.to_be_bytes()); v.extend_from_slice(&20_000u32.to_be_bytes()); v };
        let ok = |mw: u32, b: Option<&[u8]>| accepted_with(&set(&[("P-SEN-3", &p3(mw))])[8..], values::set_value_encoded, b);
        // Mode 0, P_rf_off 100 mW: at the bound, one above.
        let b = rf3(0, 100);
        assert!(ok(100, Some(&b)) && ok(1, Some(&b)));
        assert!(!ok(101, Some(&b)), "above the build's P_rf_off: 48");
        // Mode 1: no bound. No P-RF-3 in the build, or one that does not decode: not checked.
        assert!(ok(1_000_000, Some(&rf3(1, 0))));
        assert!(ok(1_000_000, None) && ok(1_000_000, Some(&rf3(0, 0))));
        // This build holds no P-RF-3, so the write is not checked.
        assert_eq!(values::BUILD_P_RF_3, None);
        assert!(accepted(&set(&[("P-SEN-3", &p3(1_000_000))])[8..]));
        // At start a stored P-SEN-3 that breaks it is not held: no "RF while not keyed" row.
        let s = set(&[("P-SEN-1", &p_sen_1_value()), ("P-SEN-3", &p3(101))]);
        assert_eq!(rf_not_keyed_with(&s, Some(&b)), None);
        assert!(rf_not_keyed_with(&s, Some(&rf3(0, 101))).is_some());
        assert!(rf_not_keyed_with(&s, Some(&rf3(1, 0))).is_some());
        assert!(rf_not_keyed_of_set(&s).is_some(), "this build: not checked");
        // T-A1-107: a stored P-SEN-3 of 600 mW under a mode-0 P-RF-3 of 500 mW is not held after
        // the start (so it counts for no tx bit 4); 400 mW is held; mode 1 has no bound. The bit
        // itself is composed by tx_bit_4_judged from entry_held, with this build's P-RF-3 (none).
        let b500 = rf3(0, 500);
        assert!(!entry_held(b"P-SEN-3", &p3(600), values::set_value_encoded, Some(&b500)), "600 mW: not held");
        assert!(entry_held(b"P-SEN-3", &p3(400), values::set_value_encoded, Some(&b500)), "400 mW: held");
        assert!(entry_held(b"P-SEN-3", &p3(600), values::set_value_encoded, Some(&rf3(1, 500))), "mode 1: no bound");
        // ... and the 48 for 600 mW at the write, with 400 mW accepted.
        assert!(!ok(600, Some(&b500)) && ok(400, Some(&b500)));
        // Other ids are not joined to anything.
        assert!(joins_build(b"P-RF-2", &[0, 0, 0, 10, 0], Some(&b)));
        // The threshold is the value's first 4 bytes: 4 are enough to judge it (boundary
        // mutation, m4-plan H1); fewer are not judged here (the value does not decode).
        assert!(!joins_build(b"P-SEN-3", &101u32.to_be_bytes(), Some(&b)));
        assert!(joins_build(b"P-SEN-3", &[0, 0, 1], Some(&b)));
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn the_board_gets_its_relays_from_the_set_and_the_build_and_the_first_key_waits_t_settle_m4_step_3_point_1() {
        use g7250_safety::keypath::{KeyPath, Keyer, Requests};
        use g7250_safety::relays::{PathState, RX_UNKNOWN};
        use g7250_safety::tx::{ARM_MAGIC, ArmContext, KeyContext, KeyPermit, Measured, RfActuator, Source, TxCore};
        let rf2 = [0u8, 0, 0x27, 0x10, 1]; // t_settle 10 ms, re-command allowed
        let rf3 = [1u8, 0, 0, 0, 0, 0, 0, 0x13, 0x88]; // guard 5 ms
        let s = set(&[("P-RF-2", &rf2)]);
        // This build: no P-RF-3, so no relays whatever the set holds.
        assert!(relays_of_set(&s).is_none());
        assert!(relays_with(&set(&[]), Some(&rf3)).is_none(), "no P-RF-2 in the set");
        assert!(relays_with(&s, Some(&[1, 0, 0, 0, 0, 0, 0, 0, 0])).is_none(), "a P-RF-3 that does not decode");
        let r = relays_with(&s, Some(&rf3)).unwrap();
        assert_eq!(r.state(), RX_UNKNOWN);
        assert!(!matches!(RX_UNKNOWN, PathState::Tx(_)));
        // With them, as p2.rs: the board's key context says the RF path is not ready (no relays
        // driven by itself), and the first key waits t_settle, then keys.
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
        let mut tx = TxCore::new(1, &m);
        let v = tx.token() ^ ARM_MAGIC;
        tx.write_tx_arm(v, &ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }, &mut Rf);
        let mut k = KeyPath::new();
        k.set_closed_bands(0);
        k.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
        k.pa_enable(true, &mut tx, &mut Rf);
        k.set_relays(Some(r));
        let ctx = KeyContext { freq_in_range: true, rf_path_ready: false, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let w = ((14_100_000u64 << 32) / 122_880_000) as u32;
        k.on_high_priority(Requests { ptt: true, duc0: Some(w), ..Default::default() }, 0, &mut tx, &ctx, &mut Rf);
        assert_eq!((k.keyed(), k.relay_wait()), (None, Some(Source::Ptt)));
        assert!(!k.poll_relays(9, &mut tx, &ctx, &mut Rf));
        assert!(k.poll_relays(10, &mut tx, &ctx, &mut Rf));
        assert_eq!(k.keyed(), Some(Source::Ptt), "keyed once settled, the board's rf_path_ready false notwithstanding");
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn the_relay_timing_from_p_rf_2_of_the_set_and_p_rf_3_of_the_build_m4_step_3() {
        use g7250_safety::relays::{RfGoneBy, Timing};
        let rf2 = |t: u32, re: u8| { let mut v = t.to_be_bytes().to_vec(); v.push(re); v };
        let rf3 = |mode: u8, p: u32, t: u32| { let mut v = std::vec![mode]; v.extend_from_slice(&p.to_be_bytes()); v.extend_from_slice(&t.to_be_bytes()); v };
        assert_eq!(
            relay_timing(&rf2(10_000, 1), &rf3(1, 0, 5_000)),
            Some(Timing { t_settle_us: 10_000, recommand_before_settled: true, rf_gone: RfGoneBy::Guard { t_rf_off_us: 5_000 } })
        );
        assert_eq!(
            relay_timing(&rf2(10_000, 0), &rf3(0, 100, 20_000)),
            Some(Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: RfGoneBy::Threshold { p_rf_off_mw: 100, t_rf_off_us: 20_000 } })
        );
        // t_rf_off + t_settle at most 97.75 ms in both modes (0116; 0153): at, and one µs above.
        for mode in [0u8, 1] {
            let p = if mode == 0 { 100 } else { 0 };
            assert!(relay_timing(&rf2(47_750, 1), &rf3(mode, p, 50_000)).is_some(), "mode {mode} at the bound");
            assert_eq!(relay_timing(&rf2(47_751, 1), &rf3(mode, p, 50_000)), None, "mode {mode} above the bound");
        }
        // Either value failing its encoding: no timing (fail closed).
        assert_eq!(relay_timing(&rf2(0, 1), &rf3(1, 0, 5_000)), None, "t_settle 0");
        assert_eq!(relay_timing(&rf2(10_000, 2), &rf3(1, 0, 5_000)), None, "flag 2");
        assert_eq!(relay_timing(&rf2(10_000, 1)[..4], &rf3(1, 0, 5_000)), None, "short P-RF-2");
        assert_eq!(relay_timing(&rf2(10_000, 1), &rf3(0, 100, 0)), None, "t_rf_off 0 in mode 0");
        assert_eq!(relay_timing(&rf2(10_000, 1), &rf3(1, 7, 5_000)), None, "P_rf_off in mode 1");
        assert_eq!(relay_timing(&rf2(10_000, 1), &rf3(2, 0, 5_000)), None, "mode 2");
        // This build has no P-RF-3: none from any set, and none from a set without P-RF-2.
        assert_eq!(values::BUILD_P_RF_3, None);
        assert_eq!(relay_timing_of_set(&set(&[("P-RF-2", &rf2(10_000, 1))])), None);
        assert_eq!(relay_timing_of_set(&set(&[])), None);
        assert_eq!(relay_timing_of_set(&[0u8; 37][32..]), None, "no set stored");
    }

    #[test]
    fn the_m2_readers_take_only_held_entries_and_use_the_rest_of_the_set_0120_t_a1_108() {
        // 0120 (T-A1-108): at start each stored entry is judged as a write would be now; a failing
        // one counts as not held, the rest are used. The M2 readers (P-RX-2, P-SEN-1 with the
        // record's cal_info, RF while not keyed) go through held_value.
        let sen1 = p_sen_1_value();
        let sen3 = [&100u32.to_be_bytes()[..], &10_000u32.to_be_bytes(), &10_000u32.to_be_bytes()].concat();
        // A set an earlier build stored with P-ATU-1 as opaque bytes (refused now, c273ffe): it is
        // not held, and P-SEN-1 and P-SEN-3 beside it are still used.
        let stored = set(&[("P-SEN-1", &sen1), ("P-SEN-3", &sen3), ("P-ATU-1", &[1])]);
        assert!(!accepted(&stored[8..]), "the whole set would be refused as a write now");
        assert_eq!(failing_entries(&stored[8..]).collect::<std::vec::Vec<_>>(), [&b"P-ATU-1"[..]]);
        assert!(p_sen_1_of_set(&stored).is_some(), "P-SEN-1 held");
        assert!(record_cal_of_set(&stored).is_some(), "cal_info from it");
        assert_eq!(rf_not_keyed_of_set(&stored).map(|r| r.threshold_mw), Some(100));
        // A broken P-SEN-1: not held, so neither it nor the RF row that needs it.
        let broken = set(&[("P-SEN-1", &sen1[..sen1.len() - 1]), ("P-SEN-3", &sen3)]);
        assert_eq!((p_sen_1_of_set(&broken), record_cal_of_set(&broken)), (None, None));
        assert_eq!(rf_not_keyed_of_set(&broken), None);
        assert_eq!(held_value(&broken[8..], "P-SEN-3", None), Some(&sen3[..]), "P-SEN-3 itself is held");
        // held_value: absent and not held are the same to a reader.
        assert_eq!(held_value(&stored[8..], "P-ATU-1", None), None);
        assert_eq!(held_value(&stored[8..], "P-RX-2", None), None);
        assert_eq!(rx_cal_of_set(&stored), None);
    }
}

/// Survivors of the mutation sweep on a7fec969 (fw-m3, 12 Dec; .work/reports/sweep-a7fec969.txt).
#[cfg(test)]
mod sweep_a7fec969 {
    use super::*;

    #[test]
    fn p_sen_3_refuses_t_blank_or_the_gap_at_0_each_alone() {
        // calset.rs:529 (`||`): either time at 0 is refused, not only both.
        let v = |a: u32, b: u32, c: u32| [a.to_be_bytes(), b.to_be_bytes(), c.to_be_bytes()].concat();
        assert_eq!(p4::p_sen_3(&v(100, 10_000, 5_000)), Ok(()));
        assert_eq!(p4::p_sen_3(&v(100, 0, 5_000)), Err(Bad), "t_blank 0");
        assert_eq!(p4::p_sen_3(&v(100, 10_000, 0)), Err(Bad), "the gap 0");
    }

    #[test]
    fn a_p_sen_3_threshold_equal_to_the_builds_p_rf_off_is_held_0119() {
        // calset.rs:1102 (`<=`): 0119, the threshold at or below P_rf_off (P-RF-3, mode 0).
        let rf3 = [&[0u8][..], &50u32.to_be_bytes(), &20_000u32.to_be_bytes()].concat();
        assert!(p4::p_rf_3(&rf3).is_ok());
        let sen3 = |th: u32| [th.to_be_bytes(), 10_000u32.to_be_bytes(), 10_000u32.to_be_bytes()].concat();
        assert!(joins_build(b"P-SEN-3", &sen3(49), Some(&rf3)));
        assert!(joins_build(b"P-SEN-3", &sen3(50), Some(&rf3)), "equal: at or below");
        assert!(!joins_build(b"P-SEN-3", &sen3(51), Some(&rf3)));
    }
}

/// spec 282ebbfa (0137's scope): the plausibility row judges every sensor P-SEN-2 lists, of any
/// kind and index, and no other (fw-m3, 13 Dec).
#[cfg(test)]
mod plausibility_scope_282ebbfa {
    use super::*;
    use g7250_safety::limits::{Limits, Plausibility, Sample, SensorCheck, Thresholds};

    fn timing(kind: u8, index: u8, detect_ms: u32) -> SensorTiming {
        SensorTiming { kind, index, read_period_us: 500, response_us: 2_000, detect_ms, low: 0, high: 4_095 }
    }

    #[test]
    fn a_listed_sensor_outside_the_five_read_ones_is_judged_and_one_not_listed_is_not() {
        let read = SensorCheck { detect_ms: 1_000, low: 0, high: 4_095 };
        // Listed: the supply (read) and, outside today's kinds, supply current (kind 4), the
        // exciter (kind 6) and a second PA temperature (kind 2, index 1).
        let t = [timing(3, 0, 1_000), timing(4, 0, 300), timing(6, 0, 50), timing(2, 1, 200)];
        let p = plausibility_of(&t).unwrap();
        assert_eq!(p, Plausibility { sensors: [None, None, None, Some(read), None], unread_ms: Some(50) });
        // Only sensors this firmware does not read: still a row.
        assert_eq!(plausibility_of(&[timing(6, 0, 50)]), Some(Plausibility { sensors: [None; 5], unread_ms: Some(50) }));
        // Nothing listed: no row.
        assert_eq!(plausibility_of(&[]), None);

        // Judged: with every read sensor in range, the exciter is missing after 50 ms: FAULT
        // SENSOR_IMPLAUSIBLE; not before; and never with tx bit 4 = 0.
        // The supply's word changes at every read (it is judged stuck otherwise).
        let sample = |now_ms: u64, tx_calibrated| Sample { now_ms, tx_calibrated, raw: Some([100, 100, 100, 2_000 + (now_ms % 97) as u16, 100]), ..Default::default() };
        let mut l = Limits::new(Thresholds { sensors: Some(p), ..Thresholds::PENDING });
        assert_eq!(l.step(&sample(0, true)).fault, None);
        assert_eq!(l.step(&sample(49, true)).fault, None);
        assert_eq!(l.step(&sample(50, true)).fault, Some(g7250_safety::fault::code::SENSOR_IMPLAUSIBLE));
        let mut l = Limits::new(Thresholds { sensors: Some(p), ..Thresholds::PENDING });
        assert_eq!(l.step(&sample(0, false)).fault, None);
        assert_eq!(l.step(&sample(5_000, false)).fault, None, "tx bit 4 = 0: read, not judged");

        // Not listed: the same supply alone, the other kinds unlisted, never judged missing.
        let p = plausibility_of(&[timing(3, 0, 1_000)]).unwrap();
        assert_eq!(p.unread_ms, None);
        let mut l = Limits::new(Thresholds { sensors: Some(p), ..Thresholds::PENDING });
        for now in [0, 50, 500, 900, 1_300, 1_800] {
            assert_eq!(l.step(&sample(now, true)).fault, None, "{now}");
        }
    }
}

/// spec e2eef642: a built-in P-SEN-2 lists only sensors of the build's inventory (fw-m3, 13 Dec).
#[cfg(test)]
mod p_sen_2_inventory_e2eef642 {
    use super::*;

    #[test]
    fn a_p_sen_2_listing_a_sensor_outside_the_inventory_fails_the_build_check() {
        let sensor = |kind: u8, index: u8| [&[kind, index][..], &500u32.to_be_bytes(), &2_000u32.to_be_bytes(), &20u32.to_be_bytes(), &0u16.to_be_bytes(), &4_000u16.to_be_bytes()].concat();
        let all: std::vec::Vec<u8> = [&[5u8][..], &sensor(0, 0), &sensor(1, 0), &sensor(2, 0), &sensor(3, 0), &sensor(5, 0)].concat();
        assert!(p_sen_2(&all).is_ok());
        assert!(p_sen_2_in_inventory(Some(&all)), "the five read sensors");
        assert!(p_sen_2_in_inventory(None), "no built-in value");
        assert!(p_sen_2_in_inventory(values::BUILD_P_SEN_2), "this build's own");
        for (kind, index) in [(4u8, 0u8), (6, 0), (2, 1), (0, 1)] {
            let v = [&[2u8][..], &sensor(3, 0), &sensor(kind, index)].concat();
            assert!(p_sen_2(&v).is_ok(), "a valid value by Table P-1");
            assert!(!p_sen_2_in_inventory(Some(&v)), "kind {kind} index {index}: outside the inventory");
        }
        assert!(!p_sen_2_in_inventory(Some(&all[..all.len() - 1])), "length not fitting the count");
        assert!(!p_sen_2_in_inventory(Some(&[])));
    }
}

/// BUILD.txt's `build_pwr2` line (tb B6): each image folder says whether its build holds a board
/// P-PWR-2, and build.sh writes what this build holds.
#[cfg(test)]
mod build_pwr2_line {
    use super::*;

    #[test]
    fn build_sh_says_whether_each_build_holds_p_pwr_2() {
        let sh = include_str!("../../../build.sh");
        let count = |l: &str| sh.lines().filter(|x| x.trim() == l).count();
        // emu-keys, emu-keys-ddc0 and the threshold-mode keying folders: true; release, emu-ddc0
        // and measurement folders: false.
        assert_eq!(count("echo \"build_pwr2: true\""), 3);
        assert_eq!(count("echo \"build_pwr2: false\""), 3);
        assert_eq!(count("for mk in \"emu_keys_build: true\" \"emu_ddc0_build: true\" \"build_prf3: mode1\" \"build_pwr2: true\"; do"), 1);
        for (folder, v) in [("eout", "true"), ("tmout", "true"), ("dout", "false"), ("mout", "false"), ("out", "false")] {
            let check = format!("if ! grep -qx \"build_pwr2: {v}\" \"${folder}/BUILD.txt\"; then");
            assert_eq!(count(&check), 1, "{folder}: {check}");
        }
        // The line follows the build: only the emulator keying builds hold one, and it decodes.
        assert_eq!(values::BUILD_P_PWR_2.is_some(), cfg!(feature = "emu-keys"));
        if let Some(v) = values::BUILD_P_PWR_2 {
            assert!(PPwr2::decode(v).is_ok(), "the held P-PWR-2 decodes (0095)");
        }
    }
}

/// BUILD.txt's `build_prf3` line (emu, 13 Dec): each image folder names its build's board P-RF-3
/// mode (A1.9), and build.sh writes what this build holds.
#[cfg(test)]
mod build_prf3_line {
    use super::*;

    #[test]
    fn build_sh_names_the_p_rf_3_mode_each_build_holds() {
        let sh = include_str!("../../../build.sh");
        let count = |l: &str| sh.lines().filter(|x| x.trim() == l).count();
        // emu-keys and emu-keys-ddc0 folders: mode 1 (the keying build's simulated P-RF-3; 0142
        // Annex P); release, emu-ddc0 and measurement folders: none.
        assert_eq!(count("echo \"build_prf3: mode1\""), 2);
        // The threshold-mode keying folder: mode 0 with its P_rf_off, mW (0150 (a)).
        assert_eq!(count("echo \"build_prf3: mode0:1000\""), 1);
        // The emulator keying and DDC0 folder checks its line with its two markers.
        assert_eq!(count("for mk in \"emu_keys_build: true\" \"emu_ddc0_build: true\" \"build_prf3: mode1\" \"build_pwr2: true\"; do"), 1);
        assert_eq!(count("echo \"build_prf3: none\""), 3);
        // Each folder checks its own line as it is built, so the two cannot swap folders (fw-m2's
        // T2 on f5c1b683): emu-keys mode1; emu-ddc0, measurement and the release none.
        for (folder, mode) in [("eout", "mode1"), ("tmout", "mode0:1000"), ("dout", "none"), ("mout", "none"), ("out", "none")] {
            let check = format!("if ! grep -qx \"build_prf3: {mode}\" \"${folder}/BUILD.txt\"; then");
            assert_eq!(count(&check), 1, "{folder}: {check}");
        }
        // Only the emulator keying builds hold a P-RF-3: mode 1 as the keying build's line says,
        // mode 0 with P_rf_off 1000 mW as the threshold-mode build's says.
        #[cfg(feature = "prf3-mode0")]
        {
            let v = values::BUILD_P_RF_3.expect("the threshold-mode keying build holds one");
            assert!(p4::p_rf_3(v).is_ok());
            assert_eq!(v, &[0, 0, 0, 0x03, 0xE8, 0, 0, 0x75, 0x30], "Table P-4 00 000003E8 00007530 (spec a2001de1)");
            assert_eq!(v[0], 0, "mode 0, threshold: the line says mode0");
            assert_eq!(u32::from_be_bytes([v[1], v[2], v[3], v[4]]), 1000, "P_rf_off 1000 mW: the line says mode0:1000");
            assert_eq!(u32::from_be_bytes([v[5], v[6], v[7], v[8]]), 30_000, "t_rf_off 30 ms");
        }
        #[cfg(all(feature = "emu-keys", not(feature = "prf3-mode0")))]
        {
            let v = values::BUILD_P_RF_3.expect("the emulator keying build holds one");
            assert!(p4::p_rf_3(v).is_ok());
            assert_eq!(v[0], 1, "mode 1, guard time: the line says mode1");
            assert_eq!(u32::from_be_bytes([v[1], v[2], v[3], v[4]]), 0, "P_rf_off 0 in mode 1");
            assert_eq!(u32::from_be_bytes([v[5], v[6], v[7], v[8]]), 30_000, "t_rf_off 30 ms");
        }
        #[cfg(not(feature = "emu-keys"))]
        assert_eq!(values::BUILD_P_RF_3, None, "no P-RF-3 outside the emulator keying build");
    }
}
