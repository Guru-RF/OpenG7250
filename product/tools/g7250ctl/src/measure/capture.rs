// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capture {
    /// Per entry of `WORDS`.
    pub words: [Stats; 5],
    /// High Priority status packets with the ADC0 overload bit set.
    pub overloads: u32,
    /// The telemetry registers and `SENSOR_VALID` as read at the end of the window.
    pub registers: BTreeMap<u16, u32>,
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
    c.registers = s.read_ro(&regs::TELEMETRY, Duration::from_millis(600))?;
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
}
