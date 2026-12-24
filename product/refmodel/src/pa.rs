//! The forward-power measurement and bounds of A3.4c and Table A3-3 (model extension c2).
//!
//! PLACEHOLDERS: the PA transfer (P_FULL_MW at full drive and full-scale samples), `P_ssb_mean`, the AM carrier
//! bound's margin (P-PWR-3, 0 here) and the detector kind are simulated values for the reference model (Annex P
//! "Tests"); none is measured and none comes from the HIS. A pass on the model is no radio result.
//!
//! The PA is linear: the forward power of a sample is P_FULL_MW x (drive / 255)^2 x (I^2 + Q^2) / FS^2, times the
//! REDUCE scale. Sources: the owner's DUC I&Q while keyed by PTT (240 samples per packet, B10.7), and a constant
//! full-scale envelope while the keyer or an ATU tune cycle keys (one sample per ms). Over a sliding 100 ms window
//! the safety core sees the mean, the PEP, the carrier estimate (square of the mean envelope amplitude) and the
//! digital crest factor CF = max(I^2 + Q^2) / mean(I^2 + Q^2); the PEP estimate is mean x CF (A3.4c).
//!
//! REDUCE: where a bound of Table A3-3 for the detector kind and the TX mode class is exceeded, the scale becomes
//! bound / unreduced value (the strictest bound), at once (within the 10 ms of Table A3-2); the held value then
//! equals the bound. Since the scale meets the bound exactly, the UNKEY 200 ms after REDUCE never comes from this PA;
//! it comes where a coupler reading is injected while keyed (sensor.set fwd_power_mw, while_keyed: radio.rs).
//! Not modelled: the delay from the DUC input to the coupler (P-TIM-1), filter overshoot, a PA in compression,
//! the DUC FIFO.
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use std::collections::VecDeque;

pub const P_FULL_MW: f64 = 150_000.0; // simulated: above every bound, so that REDUCE shows
pub const P_SSB_MEAN_MW: f64 = 25_000.0; // P-PWR-2 starting value (A3.4c)
pub const AM_CARRIER_MW: f64 = 25_000.0; // [G7250-MAN], built in, not host-tunable
pub const WINDOW_US: u64 = 100_000;
pub const P_SWR_MW: f64 = 50_000.0; // the SWR fold-back cap P_swr (P-PWR-2; simulated, above P_min)
pub const P_TEMP_MW: f64 = 50_000.0; // the temperature fold-back cap P_temp (P-PWR-2; simulated)
pub const ATU_TUNE_MW: f64 = 10_000.0; // the ATU profile's tune power (P-ATU-1; simulated)
pub const FS: f64 = 8_388_608.0; // 2^23: full scale of a 24-bit sample

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detector {
    /// PEP and envelope samples
    PepEnv,
    /// PEP, no envelope samples
    Pep,
    /// mean only
    Mean,
}

impl Detector {
    pub fn parse(s: &str) -> Option<Detector> {
        match s {
            "pep_env" => Some(Detector::PepEnv),
            "pep" => Some(Detector::Pep),
            "mean" => Some(Detector::Mean),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Observe {
    pub mean_mw: f64,
    pub pep_mw: f64,
    pub carrier_mw: f64,
    pub estimate_mw: f64,
    pub cf: f64,
    pub reduce: f64,
    /// the cap in force on the PEP (A3.4a fold-back, A3.9b tune power), 0 none
    pub cap_mw: f64,
}

#[derive(Debug, Clone)]
pub struct Pa {
    pub detector: Detector,
    /// (time, (I^2 + Q^2) / FS^2, drive) of the samples fed to the DUC in the window
    samples: VecDeque<(u64, f64, u8)>,
    /// the REDUCE scale on power: 1 none
    pub reduce: f64,
    /// the time of the next evaluation (every 5 ms of radio time)
    pub next_eval: u64,
    /// the cap on the PEP in force at the last evaluation (A3.4a, A3.9b item 3)
    pub cap: Option<f64>,
}

impl Default for Pa {
    fn default() -> Self {
        Pa { detector: Detector::Mean, samples: VecDeque::new(), reduce: 1.0, next_eval: 0, cap: None }
    }
}

impl Pa {
    pub fn push(&mut self, t: u64, s2: f64, drive: u8) {
        self.samples.push_back((t, s2, drive));
    }

    /// The samples of one DUC I&Q packet (B10.7): 240 x (I, Q), 24-bit big-endian, after the 4-byte number.
    pub fn push_packet(&mut self, t: u64, d: &[u8], drive: u8) {
        let s24 = |b: &[u8]| -> f64 {
            let v = ((b[0] as i32) << 24 | (b[1] as i32) << 16 | (b[2] as i32) << 8) >> 8;
            v as f64
        };
        for k in 0..240 {
            let o = 4 + 6 * k;
            if o + 6 > d.len() {
                break;
            }
            let (i, q) = (s24(&d[o..o + 3]), s24(&d[o + 3..o + 6]));
            self.push(t, (i * i + q * q) / (FS * FS), drive);
        }
    }

    /// The end of a transmission: the window empties and REDUCE lifts (the next transmission starts uncapped).
    pub fn clear(&mut self) {
        self.samples.clear();
        self.reduce = 1.0;
        self.cap = None;
    }

    /// The scale that puts a constant full-scale envelope at `drive` at `p_mw` (the tune power set before RF,
    /// A3.9b item 3).
    pub fn scale_for(p_mw: f64, drive: u8) -> f64 {
        let full = P_FULL_MW * (drive as f64 / 255.0).powi(2);
        if full <= 0.0 { 1.0 } else { (p_mw / full).min(1.0) }
    }

    /// Unreduced window values: (mean, pep, carrier, cf) in mW.
    fn raw(&mut self, now: u64) -> Option<(f64, f64, f64, f64)> {
        while self.samples.front().map_or(false, |s| s.0 + WINDOW_US < now) {
            self.samples.pop_front();
        }
        if self.samples.is_empty() {
            return None;
        }
        let n = self.samples.len() as f64;
        let p = |s2: f64, d: u8| P_FULL_MW * (d as f64 / 255.0).powi(2) * s2;
        let mean = self.samples.iter().map(|&(_, s2, d)| p(s2, d)).sum::<f64>() / n;
        let pep = self.samples.iter().map(|&(_, s2, d)| p(s2, d)).fold(0.0, f64::max);
        let amp = self.samples.iter().map(|&(_, s2, d)| p(s2, d).sqrt()).sum::<f64>() / n;
        let ms2 = self.samples.iter().map(|s| s.1).sum::<f64>() / n;
        let cf = if ms2 > 0.0 { self.samples.iter().map(|s| s.1).fold(0.0, f64::max) / ms2 } else { 0.0 };
        Some((mean, pep, amp * amp, cf))
    }

    /// Whether an evaluation is due at `now` (every `every_us`; the tick times need not be multiples of it).
    pub fn due(&mut self, now: u64, every_us: u64) -> bool {
        if now < self.next_eval {
            return false;
        }
        self.next_eval = now + every_us;
        true
    }

    /// Table A3-3: set the REDUCE scale for the limit in force `l_mw` (PEP) and the TX mode class; true where it
    /// reduces.
    pub fn evaluate(&mut self, now: u64, l_mw: f64, class: u8, cap: Option<f64>) -> bool {
        self.cap = cap;
        let Some((mean, pep, carrier, cf)) = self.raw(now) else { return self.reduce < 1.0 };
        let est = mean * cf;
        let mut bounds: Vec<(f64, f64)> = Vec::new(); // (value, bound)
        if let Some(c) = cap {
            // a fold-back cap (P_swr, P_temp; A3.4a) or the tune power (A3.9b item 3): on the PEP, and on the
            // estimate where the detector gives no PEP
            bounds.push((if self.detector == Detector::Mean { est } else { pep }, c));
        }
        match self.detector {
            Detector::PepEnv => {
                bounds.push((pep, l_mw));
                if class == 3 {
                    bounds.push((carrier, AM_CARRIER_MW));
                }
            }
            Detector::Pep => {
                bounds.push((pep, l_mw));
                if class == 3 {
                    bounds.push((mean, AM_CARRIER_MW));
                }
            }
            Detector::Mean => {
                bounds.push((est, l_mw));
                let class_bound = match class {
                    1 => l_mw * P_SSB_MEAN_MW / 100_000.0,
                    3 => (l_mw / 4.0).min(AM_CARRIER_MW),
                    _ => l_mw,
                };
                bounds.push((mean, class_bound));
            }
        }
        let r = bounds.iter().filter(|(v, _)| *v > 0.0).map(|(v, b)| (b / v).min(1.0)).fold(1.0, f64::min);
        self.reduce = r;
        r < 1.0
    }

    /// The window as the coupler sees it, REDUCE applied.
    pub fn observe(&mut self, now: u64) -> Observe {
        let r = self.reduce;
        match self.raw(now) {
            Some((mean, pep, carrier, cf)) => Observe {
                mean_mw: mean * r, pep_mw: pep * r, carrier_mw: carrier * r, estimate_mw: mean * cf * r, cf, reduce: r,
                cap_mw: self.cap.unwrap_or(0.0),
            },
            None => Observe { reduce: r, cap_mw: self.cap.unwrap_or(0.0), ..Observe::default() },
        }
    }
}
