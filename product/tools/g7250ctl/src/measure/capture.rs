// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! One capture of the sensor values over a window: the raw words of the High Priority status
//! (B9.3, Table B9-1) as count, mean, minimum and maximum, and the telemetry registers with
//! `SENSOR_VALID` (Table B8-2, group 3).

use std::collections::BTreeMap;
use std::io;
use std::time::{Duration, Instant};

use crate::p2::regs;
use crate::p2::session::{Incoming, Session};

/// Count, mean, minimum and maximum of a raw word.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub n: u32,
    sum: u64,
    pub min: u16,
    pub max: u16,
}

impl Stats {
    pub fn add(&mut self, v: u16) {
        if self.n == 0 {
            self.min = v;
            self.max = v;
        }
        self.n += 1;
        self.sum += v as u64;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    pub fn mean(&self) -> Option<f64> {
        (self.n > 0).then(|| self.sum as f64 / self.n as f64)
    }
}

/// The raw words of the High Priority status, by name, in CSV column order.
pub const WORDS: [&str; 5] = ["forward", "reverse", "exciter", "supply", "adc0_max"];

/// The record field `status_fill` (B4.8, 0x00B9).
pub const STATUS_FILL: u16 = 0x00B9;
/// Its bit per entry of `WORDS`: bytes 14-15 bit 5, 22-23 bit 6, 6-7 bit 4, 49-50 bit 10,
/// 39-40 bit 9.
pub const WORD_FILL_BIT: [u32; 5] = [5, 6, 4, 10, 9];
/// Its bit for byte 5 (ADC0 overload, 0 while not read: Table B9-1).
pub const OVERLOAD_FILL_BIT: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capture {
    /// Per entry of `WORDS`.
    pub words: [Stats; 5],
    /// High Priority status packets with the ADC0 overload bit set.
    pub overloads: u32,
    /// The telemetry registers and `SENSOR_VALID` as read at the end of the window.
    pub registers: BTreeMap<u16, u32>,
    /// `status_fill` of the record; `None` when it could not be read (then every word counts as
    /// filled, as before the field existed).
    pub fill: Option<u32>,
}

impl Capture {
    /// Whether word `i` of `WORDS` carries data (B4.8 `status_fill`); an unfilled one is shown as
    /// such, not as a value.
    pub fn word_filled(&self, i: usize) -> bool {
        self.fill.is_none_or(|f| f >> WORD_FILL_BIT[i] & 1 == 1)
    }

    pub fn overload_filled(&self) -> bool {
        self.fill.is_none_or(|f| f >> OVERLOAD_FILL_BIT & 1 == 1)
    }
}

/// `status_fill`, from the record values the session holds, else read once (a record register is
/// read-only, so writing it reads it, B8.4a); the answer is kept in the session's registers.
pub fn status_fill(s: &mut Session) -> io::Result<Option<u32>> {
    if let Some(v) = s.registers.get(&STATUS_FILL) {
        return Ok(Some(*v));
    }
    Ok(s.read_ro(&[STATUS_FILL], Duration::from_millis(600))?.get(&STATUS_FILL).copied())
}

/// The telemetry registers this radio has: those its record's `tlm_desc` names (count at 0xBE,
/// descriptors at 0xBF + 2i, \[31:16\] the address; B4.8), and SENSOR_VALID. From the record values
/// the session holds, else read once. A count of 0, or descriptors naming no register of the
/// group, give SENSOR_VALID only. A record that cannot be read, or a count above 8, give the whole
/// group, as before the field was read.
pub fn telemetry(s: &mut Session) -> io::Result<Vec<u16>> {
    const COUNT: u16 = 0x00BE;
    const DESC: u16 = 0x00BF;
    let count = match s.registers.get(&COUNT) {
        Some(v) => Some(*v),
        None => s.read_ro(&[COUNT], Duration::from_millis(600))?.get(&COUNT).copied(),
    };
    let Some(n) = count.filter(|n| *n <= 8) else { return Ok(regs::TELEMETRY.to_vec()) };
    if n == 0 {
        return Ok(vec![regs::SENSOR_VALID]);
    }
    let addrs: Vec<u16> = (0..n as u16).map(|i| DESC + 2 * i).collect();
    let missing: Vec<u16> = addrs.iter().copied().filter(|a| !s.registers.contains_key(a)).collect();
    if !missing.is_empty() {
        let got = s.read_ro(&missing, Duration::from_millis(600))?;
        s.registers.extend(got);
    }
    let mut present: Vec<u16> = addrs.iter().filter_map(|a| s.registers.get(a)).map(|d| (d >> 16) as u16).filter(|a| regs::TELEMETRY.contains(a) && *a != regs::SENSOR_VALID).collect();
    present.push(regs::SENSOR_VALID);
    Ok(present)
}

/// Collect the High Priority status packets for `window`, then read the telemetry registers.
pub fn capture(s: &mut Session, window: Duration) -> io::Result<Capture> {
    let mut c = Capture::default();
    let end = Instant::now() + window;
    s.pump(end, &mut |i| {
        if let Incoming::HpStatus(h) = i {
            for (k, v) in [h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max].into_iter().enumerate() {
                c.words[k].add(v);
            }
            c.overloads += h.adc0_overload as u32;
        }
    })?;
    let present = telemetry(s)?;
    c.registers = s.read_ro(&present, Duration::from_millis(600))?;
    c.fill = status_fill(s)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats() {
        let mut s = Stats::default();
        assert_eq!(s.mean(), None);
        for v in [10, 30, 20] {
            s.add(v);
        }
        assert_eq!((s.n, s.min, s.max, s.mean()), (3, 10, 30, Some(20.0)));
    }

    #[test]
    fn fill_bits() {
        let mut c = Capture { fill: Some(1 << 5 | 1 << 10), ..Default::default() };
        assert!(c.word_filled(0) && c.word_filled(3), "forward and supply");
        assert!(!c.word_filled(1) && !c.word_filled(2) && !c.word_filled(4) && !c.overload_filled());
        c.fill = None;
        assert!((0..5).all(|i| c.word_filled(i)) && c.overload_filled(), "unknown: as before");
    }
}
