//! Proposed encodings of Annex P values (spec dry run applied/all 1433d2e): P-SEN-1 (Table P-2) and P-PWR-2
//! (Table P-3) of 0095, and the values of Table P-4 of 0106. Only with --proposed 0095 / 0106: a value whose length
//! differs, or that breaks a rule of its table, makes SET_CALIBRATION answer 48 and change nothing (A1.12 item 1).
//! Fields MSB first (B2.5).
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use crate::cap::TX_BANDS;

fn u16_at(v: &[u8], i: usize) -> u32 {
    u16::from_be_bytes([v[i], v[i + 1]]) as u32
}
fn u32_at(v: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]])
}
fn i32_at(v: &[u8], i: usize) -> i32 {
    u32_at(v, i) as i32
}

/// P-SEN-1 decoded (Table P-2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sen1 {
    pub detector: u8,
    pub coupler: u8,
    pub filled: u8,
    pub n_div: u32,
    pub supply_c: u32,
    /// per set: forward c1, c2; reverse c1, c2; exciter c1, c2 (10^-6)
    pub sets: Vec<[u32; 6]>,
}

impl Sen1 {
    /// record `cal_info` (B4.8): bit 0 per band, bits 1-4 filled, [15:8] set count, [31:16] N
    pub fn cal_info(&self) -> u32 {
        (self.sets.len() > 1) as u32 | (self.filled as u32 & 0xF) << 1 | (self.sets.len() as u32) << 8 | self.n_div << 16
    }
}

impl Sen1 {
    /// A power word converted as 0095 point 6 has the firmware and the safety core do it (and B9.3 the host):
    /// W = (x / N x c1)^2 / c2, c1 and c2 x 10^-6, in mW. `word` 0 forward, 1 reverse, 2 exciter. With one set, set 0;
    /// with n > 1 (cal_info bit 0) set i of the tx_band entry `band` that holds DUC0; outside every entry (band None,
    /// only unkeyed, A3.1a) each word on its own with the set that gives it the highest power (forward and reverse may
    /// take different sets), so that "RF while not keyed" (P-SEN-3) reads conservatively. None: a word whose set has
    /// no constants (not filled) or a band without a set.
    pub fn power_mw(&self, word: usize, x: u16, band: Option<usize>) -> Option<f64> {
        let of = |set: &[u32; 6]| -> Option<f64> {
            let (c1, c2) = (set[2 * word] as f64 * 1e-6, set[2 * word + 1] as f64 * 1e-6);
            if c2 == 0.0 || self.n_div == 0 {
                return None;
            }
            Some((x as f64 / self.n_div as f64 * c1).powi(2) / c2 * 1000.0)
        };
        match (self.sets.len(), band) {
            (1, _) => of(&self.sets[0]),
            (_, Some(i)) => self.sets.get(i).and_then(|s| of(s)),
            (_, None) => self.sets.iter().filter_map(|s| of(s)).fold(None, |m, p| Some(m.map_or(p, |q: f64| q.max(p)))),
        }
    }
}

pub fn sen1(v: &[u8]) -> Option<Sen1> {
    if v.len() < 10 {
        return None;
    }
    let n = v[9] as usize;
    if !(n == 1 || n == TX_BANDS.len()) || v.len() != 10 + 24 * n {
        return None;
    }
    let (detector, coupler, filled) = (v[0], v[1], v[2]);
    let n_div = u16_at(v, 3);
    let supply_c = u32_at(v, 5);
    if detector > 2 || !(1..=2).contains(&coupler) || filled & 0xF0 != 0 || filled & 0b11 != 0b11 || n_div == 0
        || (filled & 0b1000 == 0 && supply_c != 0)
    {
        return None;
    }
    let mut sets = Vec::new();
    for i in 0..n {
        let b = 10 + 24 * i;
        let c: [u32; 6] = std::array::from_fn(|k| u32_at(v, b + 4 * k));
        for q in 0..3 {
            let filled_q = filled >> q & 1 != 0;
            let (c1, c2) = (c[2 * q], c[2 * q + 1]);
            if (!filled_q && (c1 != 0 || c2 != 0)) || (filled_q && c2 == 0) {
                return None;
            }
        }
        sets.push(c);
    }
    Some(Sen1 { detector, coupler, filled, n_div, supply_c, sets })
}

/// P-PWR-2 (Table P-3): 60 bytes and its order rules.
pub fn pwr2_ok(v: &[u8]) -> bool {
    if v.len() != 60 {
        return false;
    }
    let (s1, s2, p_min) = (u32_at(v, 0), u32_at(v, 4), u32_at(v, 8));
    let (t1, t2, t3, t4) = (i32_at(v, 12), i32_at(v, 16), i32_at(v, 20), i32_at(v, 24));
    let (hyst, unkey, reduce, over) = (u32_at(v, 28), u32_at(v, 32), u32_at(v, 36), u32_at(v, 40));
    let p_swr = u32_at(v, 44);
    s1 > 1000 && s2 > s1 && t2 > t1 && t3 > t2 && t4 > t3 && hyst != 0 && reduce > unkey && over > reduce && p_swr > p_min
}

/// A value of Table P-4 (0106): its length and rules. None: not a Table P-4 id.
pub fn p4_ok(id: &str, v: &[u8]) -> Option<bool> {
    let sets_ok = |n: u8| n == 1 || n as usize == TX_BANDS.len();
    Some(match id {
        "P-RF-2" => v.len() == 5 && v[4] <= 1,
        // mode 0 threshold: P_rf_off above 0 (8e6effc), t_rf_off the measured decay bound (0116); mode 1 guard
        // time: P_rf_off 0
        "P-RF-3" => v.len() == 9 && match v[0] {
            0 => u32_at(v, 1) > 0,
            1 => u32_at(v, 1) == 0,
            _ => false,
        },
        "P-PWR-1" => {
            if v.is_empty() || !sets_ok(v[0]) {
                return Some(false);
            }
            let mut i = 1;
            for _ in 0..v[0] {
                let Some(&k) = v.get(i) else { return Some(false) };
                if !(2..=32).contains(&k) || v.len() < i + 1 + 5 * k as usize {
                    return Some(false);
                }
                let drives: Vec<u8> = (0..k as usize).map(|p| v[i + 1 + 5 * p]).collect();
                if drives.windows(2).any(|w| w[1] <= w[0]) {
                    return Some(false);
                }
                i += 1 + 5 * k as usize;
            }
            i == v.len()
        }
        "P-PWR-3" => v.len() == 2,
        // 0106 point 5: always 5 bytes, flag then reaction time: flag 0 with time 0, flag 1 with a time above 0
        "P-PWR-4" => v.len() == 5 && match v[0] {
            0 => u32_at(v, 1) == 0,
            1 => u32_at(v, 1) > 0,
            _ => false,
        },
        "P-PWR-5" => v.len() == 6,
        // count, then per sensor kind and index (u8, u8), read period, response time, detection time (3 x u32), the
        // plausible range of raw words low and high (u16, u16; 0137): 18; 0106 point 5: a count of 0, a time of 0 or
        // a kind and index pair given twice gets 48; 0137: low at or above high gets 48
        "P-SEN-2" => {
            if v.is_empty() || v[0] == 0 || v.len() != 1 + SEN2_ENTRY * v[0] as usize {
                return Some(false);
            }
            let mut seen = Vec::new();
            for s in 0..v[0] as usize {
                let o = 1 + SEN2_ENTRY * s;
                let pair = (v[o], v[o + 1]);
                if seen.contains(&pair) || (0..3).any(|k| u32_at(v, o + 2 + 4 * k) == 0)
                    || u16_at(v, o + 14) >= u16_at(v, o + 16)
                {
                    return Some(false);
                }
                seen.push(pair);
            }
            true
        }
        "P-SEN-3" => v.len() == 12,
        "P-SEN-4" => v.len() == 4,
        // 0106 point 5: receive frequency ranges, n 1-16, per set start and stop (u32, Hz) and the level at ADC full
        // scale (i32, 0.01 dBm), each start below its stop, in rising order and not overlapping
        "P-SEN-5" => {
            if v.is_empty() || !(1..=16).contains(&v[0]) || v.len() != 1 + 12 * v[0] as usize {
                return Some(false);
            }
            let mut last_stop: Option<u32> = None;
            for s in 0..v[0] as usize {
                let (start, stop) = (u32_at(v, 1 + 12 * s), u32_at(v, 5 + 12 * s));
                if start >= stop || last_stop.map_or(false, |l| start <= l) {
                    return Some(false);
                }
                last_stop = Some(stop);
            }
            true
        }
        "P-TIM-1" => v.len() == 4,
        "P-TIM-2" => v.len() == 8 && u32_at(v, 0) > 0, // 0106 point 5: a FIFO capacity of 0 gets 48
        _ => return None,
    })
}

/// Bytes per sensor in P-SEN-2 (Table P-4; 0137).
pub const SEN2_ENTRY: usize = 18;

/// One sensor of P-SEN-2 (Table P-4): read period and response time (us), detection time (ms), raw range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sen2 {
    pub kind: u8,
    pub index: u8,
    pub read_us: u32,
    pub response_us: u32,
    pub detect_ms: u32,
    pub low: u16,
    pub high: u16,
}

/// The sensors of a P-SEN-2 value that decodes (empty otherwise).
pub fn sen2(v: &[u8]) -> Vec<Sen2> {
    if p4_ok("P-SEN-2", v) != Some(true) {
        return Vec::new();
    }
    (0..v[0] as usize).map(|k| 1 + SEN2_ENTRY * k).map(|o| Sen2 {
        kind: v[o], index: v[o + 1], read_us: u32_at(v, o + 2), response_us: u32_at(v, o + 6),
        detect_ms: u32_at(v, o + 10), low: u16_at(v, o + 14) as u16, high: u16_at(v, o + 16) as u16,
    }).collect()
}

fn be32(x: u32) -> [u8; 4] {
    x.to_be_bytes()
}

/// Simulated values of Tables P-2, P-3 and P-4 that decode (0095, 0106): the model's own simulated set and the bench's
/// simulated_set() use the same ones. Not a unit's values: they only decode, and stay inside every rule a decoder of
/// the tables applies (orders, bounds of B10.5 and A3.9a). None: an id with no proposed encoding (P-RF-1, P-RF-4,
/// P-RF-5, P-ANT-1, P-ATU-1, P-TX-1, P-SYS-9; P-RX-2 is prx2::simulated()).
pub fn simulated(id: &str) -> Option<Vec<u8>> {
    let cat = |parts: &[&[u8]]| parts.concat();
    Some(match id {
        // Table P-2: PEP without envelope, coupler PA side, forward + reverse + supply, N 4095, supply c 20.475 (5 mV
        // per count, SIM_CONV's supply: 13.8 V is raw 2760; 3.3 read at most 3.3 V), one set
        "P-SEN-1" => {
            let mut v = vec![1u8, 1, 0b1011];
            v.extend_from_slice(&4095u16.to_be_bytes());
            v.extend_from_slice(&be32(20_475_000));
            v.push(1);
            // forward and reverse c1 100, c2 50: up to 200 W at x = 4095 (the bench's POWER_C; was 1.2, 1.1: 28.8 mW)
            for c in [100_000_000u32, 50_000_000, 100_000_000, 50_000_000, 0, 0] {
                v.extend_from_slice(&be32(c));
            }
            v
        }
        // Table P-3: S1 2.0, S2 3.0, P_min 1 W; T1-T4 50, 60, 70, 80 degC, hysteresis 5 degC (below T2 - T1); supply
        // UNKEY 10.5 V, REDUCE 11.73 V, over-voltage 15.87 V; P_swr = P_temp 50 W; P_ssb_mean 25 W; 50 MHz 90 W
        "P-PWR-2" => [2000u32, 3000, 1000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000,
                      50_000, 25_000, 90_000].iter().flat_map(|x| be32(*x)).collect(),
        // Table P-4
        "P-RF-2" => cat(&[&be32(20_000), &[1]]),                   // t_settle 20 ms; re-command allowed
        "P-RF-3" => cat(&[&[1], &be32(0), &be32(30_000)]),         // guard time t_rf_off 30 ms
        "P-PWR-1" => cat(&[&[1, 2, 0], &be32(0), &[255], &be32(150_000)]), // one set: drive 0 -> 0, 255 -> 150 W
        "P-PWR-3" => vec![0, 50],                                  // 5 % margin
        "P-PWR-4" => cat(&[&[0], &be32(0)]),                       // flag 0 (Table A3-2's times suffice), time 0
        "P-PWR-5" => vec![0, 1, 0, 2, 0, 3],                       // bias codes
        // one sensor, PA temperature 0: read 1 ms, response 2 ms, detection 600 s, raw words 0 to 4000 (0137; agreed
        // with fw-m3 12 Dec: the emulator's steady channel stays inside, 4001-4095 out of range; 4000 = 150 degC by
        // P-SEN-6 below)
        "P-SEN-2" => cat(&[&[1, 2, 0], &be32(1_000), &be32(2_000), &be32(600_000), &0u16.to_be_bytes(),
                           &4000u16.to_be_bytes()]),
        "P-SEN-3" => cat(&[&be32(500), &be32(10_000), &be32(5_000)]), // 500 mW, t_blank 10 ms, gap 5 ms
        "P-SEN-4" => be32(5_000).to_vec(),                         // 5 s
        // two receive ranges (0.5-30 MHz, 50-54 MHz), full scale -10 dBm in each (0106 point 5)
        "P-SEN-5" => cat(&[&[2], &be32(500_000), &be32(30_000_000), &(-1000i32).to_be_bytes(),
                           &be32(50_000_000), &be32(54_000_000), &(-1000i32).to_be_bytes()]),
        "P-TIM-1" => be32(10).to_vec(),                            // 10 ns
        "P-TIM-2" => cat(&[&be32(9_600), &be32(75_000)]),          // FIFO 9600 samples; underrun 75 ms
        // Table P-4 (0102 point 4, spec c8c4387): one sensor, PA temperature 0, linear: offset -50 degC, 50 m degC per
        // count (in 10^-6 m degC), the model's SIM_CONV for pa_temp_mc
        "P-SEN-6" => cat(&[&[1, 2, 0, 0], &(-50_000i32).to_be_bytes(), &50_000_000i32.to_be_bytes()]),
        _ => return None,
    })
}

/// One sensor's law of P-SEN-6 (Table P-4; 0102 point 4).
#[derive(Debug, Clone, PartialEq)]
pub enum Law {
    /// offset (m degC or mA) and scale (10^-6 m degC or mA per count)
    Linear(i32, i32),
    /// points (raw word, increasing; value), linear between them
    Table(Vec<(u16, i32)>),
}

impl Law {
    /// The engineering value of a raw word: linear, or interpolated between the table's points (held at its ends).
    pub fn eng(&self, raw: u16) -> i64 {
        match self {
            Law::Linear(off, scale) => *off as i64 + raw as i64 * *scale as i64 / 1_000_000,
            Law::Table(pts) => {
                let (r, (r0, v0), (r1, v1)) = (raw, pts[0], pts[pts.len() - 1]);
                if r <= r0 {
                    return v0 as i64;
                }
                if r >= r1 {
                    return v1 as i64;
                }
                let k = pts.windows(2).position(|w| r >= w[0].0 && r <= w[1].0).unwrap_or(0);
                let ((a, va), (b, vb)) = (pts[k], pts[k + 1]);
                va as i64 + (vb as i64 - va as i64) * (r - a) as i64 / (b - a) as i64
            }
        }
    }
}

/// P-SEN-6 (Table P-4): count (u8, at least 1); per sensor kind and index (u8, u8, as 0098: kind 2 PA temperature
/// with index 0-3, kind 4 supply current, kind 5 PA current, index 0; each pair at most once), law (u8: 0 linear,
/// 1 table); linear: offset (i32) and scale (i32); table: a point count (u8, 2-32), then each point's raw word
/// (u16, increasing) and value (i32). None where it does not decode (48).
pub fn sen6(v: &[u8]) -> Option<Vec<((u8, u8), Law)>> {
    let n = *v.first()? as usize;
    if n == 0 {
        return None;
    }
    let (mut i, mut out) = (1usize, Vec::new());
    for _ in 0..n {
        let (kind, index, law) = (*v.get(i)?, *v.get(i + 1)?, *v.get(i + 2)?);
        let ok_pair = match kind {
            2 => index <= 3,
            4 | 5 => index == 0,
            _ => false,
        };
        if !ok_pair || out.iter().any(|(p, _): &((u8, u8), Law)| *p == (kind, index)) {
            return None;
        }
        i += 3;
        let l = match law {
            0 => {
                let b = v.get(i..i + 8)?;
                i += 8;
                if i32_at(b, 4) == 0 {
                    return None; // spec dcfccb3: a linear scale of 0 gets 48
                }
                Law::Linear(i32_at(b, 0), i32_at(b, 4))
            }
            1 => {
                let k = *v.get(i)? as usize;
                if !(2..=32).contains(&k) {
                    return None;
                }
                let b = v.get(i + 1..i + 1 + 6 * k)?;
                i += 1 + 6 * k;
                let pts: Vec<(u16, i32)> = (0..k).map(|p| (u16::from_be_bytes([b[6 * p], b[6 * p + 1]]),
                                                           i32_at(b, 6 * p + 2))).collect();
                if pts.windows(2).any(|w| w[1].0 <= w[0].0) {
                    return None;
                }
                Law::Table(pts)
            }
            _ => return None,
        };
        out.push(((kind, index), l));
    }
    (i == v.len()).then_some(out)
}

/// A1.12 item 1 (spec d65c131, the strict reading): whether a set's entry decodes. A value with no encoding in Annex
/// P does not decode, whatever its bytes: P-RX-2 (Table P-1), P-SEN-1 (P-2), P-PWR-2 (P-3), the values of Table P-4,
/// P-SEN-6 among them; every other id gets 48.
pub fn decodes(id: &str, v: &[u8]) -> bool {
    match id {
        "P-RX-2" => crate::prx2::decode(v).is_some(),
        "P-SEN-1" => sen1(v).is_some(),
        "P-PWR-2" => pwr2_ok(v),
        "P-SEN-6" => sen6(v).is_some(),
        _ => p4_ok(id, v).unwrap_or(false),
    }
}
