//! Sensors, the sensor limits of Table A3-2 and the fault state of A3.5 (model extension c1).
//!
//! PLACEHOLDERS: every threshold, hysteresis and time below is a simulated value for the reference model (Annex P
//! "Tests": the model runs with simulated values for the parameters of Table P-1). None is a measured value and none
//! comes from the HIS. A pass on the model with these values says nothing about the radio until Annex P is measured.
//!
//! Sensors are set by the model fixture `sensor.set {name, value}` (testlist-format section 4); a sensor set to
//! `null` is missing. The limits act only while TX is enabled (record `tx` bit 4 = 1): Annex P P-SEN-2's
//! placeholder, "sensors read, but not used for limits while TX is disabled".
//!
//! The forward-power bounds and the fold-back caps act on the simulated PA (pa.rs). "RF while not keyed" judges RF
//! commanded (A3.9a item 6): in the gaps between CW elements, in the hang delay, and inside a PTT transmission with
//! DUC I&Q from `t_blank` after the last non-zero sample; a PTT transmission with no DUC I&Q at all counts as
//! commanded throughout (the model's choice). A `while_keyed` sensor follows RF enabled.
//! Not modelled here: the temperature filter (P-SEN-4: the raw value is the filtered value); of sensor plausibility
//! only a missing sensor (a stuck or out-of-range sensor is not modelled). The under-voltage below the lower value acts only while
//! keyed (today's Table A3-2 text), and a reset clears the inhibits; proposed 0091 (a) and 0107 (a) item 2 follow
//! with --proposed 0091a and --proposed 0107a.
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

/// Simulated values (placeholders, see the module header).
pub mod sim {
    pub const S1_X1000: u32 = 2_000; // SWR REDUCE (P-PWR-2)
    // S2 and T3 are the built-in limits of Config (builtin_swr_s2, builtin_pa_temp_t3_mc), in force through LIMIT_SWR
    // and LIMIT_PA_TEMP (A3.4 rule 1)
    pub const P_MIN_MW: u32 = 1_000; // SWR evaluated only above it (P-PWR-2)
    pub const T1_MC: i32 = 50_000; // WARN
    pub const T2_MC: i32 = 60_000; // REDUCE (T3 built-in 70 000)
    pub const T4_MC: i32 = 80_000; // FAULT PA_OVERTEMP
    pub const HYST_MC: i32 = 5_000;
    pub const SUPPLY_LO_MV: u32 = 11_730; // 13.8 V -15 % [G7250-MAN] (Table A3-2 starting values)
    pub const SUPPLY_HI_MV: u32 = 15_870; // 13.8 V +15 %
    pub const SUPPLY_UNKEY_MV: u32 = 10_500; // the lower UNKEY value (HIS-12): simulated
    pub const CURRENT_MAX_MA: u32 = 23_000; // [G7250-MAN] (Table A3-2)
    pub const RF_NOT_KEYED_MW: u32 = 500; // P-SEN-3 threshold, not above P_rf_off
    pub const T_BLANK_US: u64 = 10_000; // P-SEN-3 t_blank
    pub const SUPPLY_OK_US: u64 = 2_000_000; // inhibit lifts after 2 s inside the range (Table A3-2)
    pub const HOLD_OFF_US: u64 = 10_000_000; // FAULT_CLEAR hold-off (A3.5)
    pub const SWR_WINDOW_US: u64 = 10_000_000; // 3 UNKEY trips within 10 s (A3.5)
}

/// An input that cannot be read (above Table A3-2; spec 074bdf0a, 604f2bc3; gate reviews 573 N1, 575 F1): the rows of
/// Table A3-2 (limit ids) each sensor of SENSORS feeds: forward power SWR, forward power and RF while not keyed;
/// reflected power SWR; PA temperature; supply voltage; current.
pub const ROWS_OF: [&[u8]; 5] = [&[2, 4, 10], &[2], &[3], &[5], &[6]];
/// LIMIT_SENSOR (Table B8-3): the limit id a failed reader unkeys with, however many rows it makes unreadable.
pub const LIMIT_SENSOR: u8 = 9;

/// The rows that cannot be read (bit n: limit id n) and the one limit id to unkey with: a failed reader ADC1 makes
/// every row it serves unreadable (SWR, PA temperature, forward power, supply voltage, current, RF while not keyed,
/// [HIS] HIS 85) and unkeys with LIMIT_SENSOR, its bit included; else each missing sensor's rows, every fed row's bit
/// set, unkeying with the lowest id (spec edb77ad1: any one fed row's id; the lowest is the model's choice). None:
/// every input reads.
pub fn unreadable(s: &Sensors) -> Option<(u8, u32)> {
    if s.reader_failed {
        let rows = ROWS_OF.iter().flat_map(|r| r.iter()).fold(1u32 << LIMIT_SENSOR, |m, &n| m | 1 << n);
        return Some((LIMIT_SENSOR, rows));
    }
    let rows = (0..SENSORS.len()).filter(|i| s.missing >> i & 1 != 0)
        .flat_map(|i| ROWS_OF[i].iter()).fold(0u32, |m, &n| m | 1 << n);
    (rows != 0).then(|| (rows.trailing_zeros() as u8, rows))
}

/// Fault codes, Table B8-3.
pub mod code {
    pub const SWR_REPEATED: u8 = 2;
    pub const PA_OVERTEMP: u8 = 3;
    pub const SENSOR_IMPLAUSIBLE: u8 = 9;
    pub const RF_NOT_KEYED: u8 = 10;
    pub const TX_PATH_NOT_BLOCKED: u8 = 16;
    pub const WDT_RESET_AT_START: u8 = 17;
    pub const SELFTEST_FAILED: u8 = 18;
    pub const INTERNAL_ERROR: u8 = 19;
}

/// The class of a fault code (Table B8-3): 1 host-clearable, 2 latched until reset.
pub fn class_of(c: u8) -> u8 {
    match c {
        code::SWR_REPEATED | code::PA_OVERTEMP | code::WDT_RESET_AT_START => 1,
        _ => 2,
    }
}

/// The limit id of a fault code entered by a limit trip with action FAULT (Table A3-2), for TRIP_COUNT and the
/// LIMIT_STATUS tripped bit ("UNKEY or stronger", Table B8-2).
pub fn limit_of(c: u8) -> Option<u8> {
    match c {
        code::PA_OVERTEMP => Some(3),
        code::SENSOR_IMPLAUSIBLE => Some(9),
        code::RF_NOT_KEYED => Some(10),
        _ => None,
    }
}

/// Sensor names of `sensor.set` and their bit in `Sensors::missing`.
pub const SENSORS: [&str; 5] = ["fwd_power_mw", "rev_power_mw", "pa_temp_mc", "supply_mv", "current_ma"];

/// The model's simulated 12-bit conversion per sensor: engineering value = raw x scale + offset (placeholders for
/// P-SEN-1 and P-SEN-6, not from the HIS). The endpoint lists them (`model.sensor_conv`), so a bench can turn an
/// engineering value into the raw word and back. GET_SENSORS_RAW kinds (0098): 0 forward, 1 reverse, 2 PA
/// temperature, 3 supply voltage, 5 PA current.
pub const SIM_CONV: [(&str, u8, i64, i64); 5] = [("fwd_power_mw", 0, 50, 0), ("rev_power_mw", 1, 50, 0),
    ("pa_temp_mc", 2, 50, -50_000), ("supply_mv", 3, 5, 0), ("current_ma", 5, 10, 0)];

/// The raw word of an engineering value (the conversion of SIM_CONV inverted, clamped to 12 bits).
pub fn raw_of(name: &str, eng: i64) -> u16 {
    let (_, _, scale, off) = SIM_CONV.iter().find(|c| c.0 == name).expect("a sensor of SIM_CONV");
    ((eng - off) / scale).clamp(0, 4095) as u16
}

/// The engineering value of a raw word (SIM_CONV).
pub fn eng_of(name: &str, raw: u16) -> i64 {
    let (_, _, scale, off) = SIM_CONV.iter().find(|c| c.0 == name).expect("a sensor of SIM_CONV");
    raw as i64 * scale + off
}

#[derive(Debug, Clone)]
pub struct Sensors {
    pub fwd_mw: u32,
    pub refl_mw: u32,
    pub pa_temp_mc: i32,
    pub supply_mv: u32,
    pub current_ma: u32,
    /// bit n: SENSORS[n] missing (set to null)
    pub missing: u32,
    /// bit n: SENSORS[n] reads its value only while the radio keys, 0 while unkeyed (sensor.set while_keyed: the
    /// PA's output follows the key at once)
    pub while_keyed: u32,
    /// The model's sensor reader ADC1 failed (fixture sensor.reader; spec 32b32083): every sensor of SENSORS reads
    /// as missing while it stays failed ([HIS] HIS 85: ADC1 serves forward, reflected, PA temperature, supply and
    /// current). The model's second reader (PA temperature sensors 1-3, kind 2 index 1-3) does not fail; it is a
    /// model construct, not the board's layout (a real second reader would come through the HIS and the gate).
    pub reader_failed: bool,
}

impl Default for Sensors {
    fn default() -> Self {
        Sensors { fwd_mw: 0, refl_mw: 0, pa_temp_mc: 25_000, supply_mv: 13_800, current_ma: 0, missing: 0, while_keyed: 0,
                  reader_failed: false }
    }
}

impl Sensors {
    /// `sensor.set {name, value}`; value None: the sensor is missing. Err: an unknown name.
    pub fn set(&mut self, name: &str, value: Option<f64>) -> Result<(), String> {
        self.set_with(name, value, false)
    }

    /// `sensor.set {name, value, while_keyed}`.
    pub fn set_with(&mut self, name: &str, value: Option<f64>, while_keyed: bool) -> Result<(), String> {
        let i = SENSORS.iter().position(|n| *n == name).ok_or_else(|| format!("sensor not offered: {name}"))?;
        if while_keyed {
            self.while_keyed |= 1 << i;
        } else {
            self.while_keyed &= !(1 << i);
        }
        match value {
            None => self.missing |= 1 << i,
            Some(v) => {
                self.missing &= !(1 << i);
                match i {
                    0 => self.fwd_mw = v.max(0.0) as u32,
                    1 => self.refl_mw = v.max(0.0) as u32,
                    2 => self.pa_temp_mc = v as i32,
                    3 => self.supply_mv = v.max(0.0) as u32,
                    _ => self.current_ma = v.max(0.0) as u32,
                }
            }
        }
        Ok(())
    }

    /// The readings as the safety core sees them: a while_keyed sensor reads 0 while unkeyed.
    pub fn seen(&self, keyed: bool) -> Sensors {
        let mut s = self.clone();
        if s.reader_failed {
            s.missing |= (1 << SENSORS.len()) - 1; // a failed reader: none of its sensors read (spec 32b32083)
        }
        if !keyed {
            if s.while_keyed & 1 != 0 {
                s.fwd_mw = 0;
            }
            if s.while_keyed & 2 != 0 {
                s.refl_mw = 0;
            }
            if s.while_keyed & 16 != 0 {
                s.current_ma = 0;
            }
        }
        s
    }

    /// 1000 x SWR from forward and reflected power; None below P_min (not evaluated) or without a valid reading.
    pub fn swr_x1000(&self) -> Option<u32> {
        if self.fwd_mw <= sim::P_MIN_MW || self.missing & 0b11 != 0 { // judged only above P_min (Table A3-2)
            return None;
        }
        let g = (self.refl_mw as f64 / self.fwd_mw as f64).sqrt();
        if g >= 1.0 {
            return Some(u32::MAX);
        }
        Some(((1.0 + g) / (1.0 - g) * 1000.0).round() as u32)
    }
}

/// The fault state (A3.5) and the limit state of the sensor limits.
#[derive(Debug, Clone, Default)]
pub struct Faults {
    /// FAULT_FLAGS: bit c for every code c since the last clear
    pub flags: u32,
    /// FAULT_CODE: the first cause since the last clear
    pub code: u8,
    pub last_entry: Option<u64>,
    /// fault entries per code since power-on (fault_<code>); the third of a class-1 code escalates it
    pub entries: [u8; 32],
    pub trip_count: u32,
    /// times of SWR UNKEY trips (the last 10 s)
    pub swr_trips: Vec<u64>,
    /// LIMIT_INHIBIT: bit n, limit id n holds an inhibit
    pub inhibit: u32,
    /// LIMIT_STATUS: bit n limiting (WARN or REDUCE), bit 16 + n tripped since the last TX request
    pub status: u32,
    /// since when the supply has been inside its range (the supply inhibit lifts after 2 s)
    pub supply_in_since: Option<u64>,
    /// the SWR cap holds to the end of the continuous transmission (A3.4a)
    pub swr_reduce: bool,
    /// the temperature cap: from T2, lifted below T2 minus the hysteresis (A3.4a; Table A3-2)
    pub temp_reduce: bool,
}

impl Faults {
    pub fn in_fault(&self) -> bool {
        self.flags != 0
    }

    pub fn escalated(&self, c: u8) -> bool {
        class_of(c) == 1 && self.entries[c as usize] >= 3
    }

    /// FAULT_CLASS: the highest class among the flagged codes (an escalated class-1 code counts as 2).
    pub fn class(&self) -> u32 {
        (1..32u8)
            .filter(|c| self.flags & 1 << c != 0)
            .map(|c| if self.escalated(c) { 2 } else { class_of(c) as u32 })
            .max()
            .unwrap_or(0)
    }

    /// A fault entry of code c at `now`; false where c is already flagged (no new entry).
    pub fn enter(&mut self, c: u8, now: u64) -> bool {
        if self.flags & 1 << c != 0 {
            return false;
        }
        self.flags |= 1 << c;
        if self.code == 0 {
            self.code = c;
        }
        self.entries[c as usize] = self.entries[c as usize].saturating_add(1);
        self.last_entry = Some(now);
        true
    }

    /// FAULT_CLEAR with value v (A3.5 "Clearing"); Err(write reject reason) where nothing is cleared.
    pub fn clear(&mut self, v: u32, now: u64, gone: impl Fn(u8) -> bool) -> Result<(), u8> {
        use crate::codes::wr;
        if v != self.code as u32 || v == 0 {
            return Err(if self.flags == 0 && v == 0 { wr::NOT_CLEARABLE } else { wr::BAD_VALUE });
        }
        let flagged: Vec<u8> = (1..32u8).filter(|c| self.flags & 1 << c != 0).collect();
        let hold = self.last_entry.map_or(false, |t| now < t + sim::HOLD_OFF_US);
        if hold || flagged.iter().any(|&c| class_of(c) != 1 || self.escalated(c) || !gone(c)) {
            return Err(wr::NOT_CLEARABLE);
        }
        self.flags = 0;
        self.code = 0;
        Ok(())
    }

    /// A reset without loss of power: the fault state is not stored (class 2 found again by the start-up check);
    /// the counters since power-on stay (A3.5 "Counters").
    pub fn reset_kept_counts(&mut self) {
        let (entries, trips) = (self.entries, self.trip_count);  // A3.5 "Counters"
        *self = Faults { entries, trip_count: trips, ..Faults::default() };
    }
}
