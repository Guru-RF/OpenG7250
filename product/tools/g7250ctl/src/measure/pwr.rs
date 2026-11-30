// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! P-PWR-2 sweep (Annex P: limit values, fold-back caps, maximum power at 50 MHz): a grid of
//! TX frequencies and drive levels. At each step the tool sets DUC0 and the drive, and either
//! captures the sensors without a key (dry run) or, with a `KeyPermit`, keys a short carrier
//! and captures the sensors while keyed. One CSV row per step; the limit values are decided
//! offline from these rows and the PA's own data (HIS-11, HIS-12).

use std::io::{self, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::capture::{self, Capture, Stats, WORDS};
use crate::p2::regs;
use crate::p2::session::{Carrier, Incoming, KeyPermit, Session};

/// A TX range of the capability record (`tx_band`, B4.8): start and stop in Hz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub start_hz: u64,
    pub stop_hz: u64,
}

/// `tx_band[0..tx_band_count]` from the record registers (B4.8: 0x21 count, 0x22 + 3i start,
/// stop, power).
pub fn bands(record: &[u32]) -> Vec<Band> {
    let n = record.get(0x21).copied().unwrap_or(0) as usize;
    (0..n.min(16)).filter_map(|i| Some(Band { start_hz: *record.get(0x22 + 3 * i)? as u64, stop_hz: *record.get(0x23 + 3 * i)? as u64 })).collect()
}

/// Record `tx` (0x20): bit 1 TX implemented, bit 4 TX calibrated (B4.8).
pub fn tx_bits(record: &[u32]) -> (bool, bool) {
    let tx = record.get(0x20).copied().unwrap_or(0);
    (tx & 2 != 0, tx & 16 != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub duc_hz: u64,
    pub drive: u8,
}

/// Every frequency with every drive level, in that order; a frequency outside every TX range
/// is refused (a TX request there does not key, B10, A3.4).
pub fn grid(freqs: &[u64], drives: &[u8], bands: &[Band]) -> Result<Vec<Step>, String> {
    if let Some(f) = freqs.iter().find(|f| !bands.iter().any(|b| (b.start_hz..=b.stop_hz).contains(*f))) {
        return Err(format!("{f} Hz is outside every TX range of the capability record"));
    }
    if freqs.is_empty() || drives.is_empty() {
        return Err("give at least one --freq and one --drive".into());
    }
    Ok(freqs.iter().flat_map(|&f| drives.iter().map(move |&d| Step { duc_hz: f, drive: d })).collect())
}

/// Registers read with each step besides the telemetry group.
pub const STATE: [u16; 3] = [regs::TX_STATE, regs::LIMIT_STATUS, regs::TX_ARM_STATE];

pub fn csv_header() -> String {
    let mut h = vec!["unix_time".to_string(), "duc_hz".into(), "drive".into(), "keyed_ms".into(), "hp_packets".into()];
    for w in WORDS {
        h.extend(["mean", "min", "max"].iter().map(|s| format!("{w}_{s}")));
    }
    h.push("adc0_overloads".into());
    h.extend(regs::TELEMETRY.iter().chain(&STATE).map(|a| regs::name(*a).unwrap_or("-").to_lowercase()));
    h.join(",")
}

pub fn csv_row(unix_time: f64, step: &Step, keyed: Option<Duration>, c: &Capture) -> String {
    let mut r = vec![format!("{unix_time:.3}"), step.duc_hz.to_string(), step.drive.to_string(), keyed.map(|d| d.as_millis().to_string()).unwrap_or("0".into()), c.words[0].n.to_string()];
    // A field the firmware does not fill (B4.8 status_fill) gives empty cells, not a 0.
    for (i, w) in c.words.iter().enumerate() {
        let filled = c.word_filled(i) && w.n > 0;
        r.push(if filled { w.mean().map(|m| format!("{m:.2}")).unwrap_or_default() } else { String::new() });
        r.push(if filled { w.min.to_string() } else { String::new() });
        r.push(if filled { w.max.to_string() } else { String::new() });
    }
    r.push(if c.overload_filled() { c.overloads.to_string() } else { String::new() });
    r.extend(regs::TELEMETRY.iter().chain(&STATE).map(|a| match c.registers.get(a) {
        None => String::new(),
        Some(v) if regs::TELEMETRY[..7].contains(a) => (*v as i32).to_string(),
        Some(v) => format!("0x{v:08x}"),
    }));
    r.join(",")
}

/// How each step runs.
pub struct Plan<'a> {
    pub steps: &'a [Step],
    /// Key time per step; ignored without a permit.
    pub key_for: Duration,
    pub amplitude: f64,
    /// Sensor window per step without a key.
    pub window: Duration,
    /// Pause after each keyed step (cooling).
    pub rest: Duration,
}

/// Run the steps; with `permit` None nothing is keyed. Returns the rows written.
pub fn run(s: &mut Session, plan: &Plan, permit: Option<&KeyPermit>, out: &mut dyn Write, say: &mut dyn FnMut(&str)) -> io::Result<u32> {
    let mut n = 0;
    for step in plan.steps {
        s.set_tx(step.duc_hz, step.drive)?;
        let (keyed, c) = match permit {
            None => {
                say(&format!("{} Hz drive {}: dry run, no key\n", step.duc_hz, step.drive));
                (None, capture::capture(s, plan.window)?)
            }
            Some(p) => {
                let mut c = Capture::default();
                let mut words = [Stats::default(); 5];
                let mut overloads = 0;
                let car = Carrier { duc_hz: step.duc_hz, drive: step.drive, amplitude: plan.amplitude, duration: plan.key_for };
                let keyed = s.key_carrier(p, &car, &mut |i| {
                    if let Incoming::HpStatus(h) = i {
                        for (k, v) in [h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max].into_iter().enumerate() {
                            words[k].add(v);
                        }
                        overloads += h.adc0_overload as u32;
                    }
                })?;
                c.words = words;
                c.overloads = overloads;
                c.registers = s.read_ro(&regs::TELEMETRY, Duration::from_millis(600))?;
                say(&format!("{} Hz drive {}: keyed {} ms\n", step.duc_hz, step.drive, keyed.as_millis()));
                s.pump(Instant::now() + plan.rest, &mut |_| {})?;
                (Some(keyed), c)
            }
        };
        let mut c = c;
        c.registers.extend(s.read_ro(&STATE, Duration::from_millis(600))?);
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        writeln!(out, "{}", csv_row(t, step, keyed, &c))?;
        out.flush()?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Vec<u32> {
        let mut r = vec![0u32; 0x40];
        r[0x20] = 0b0_1111;
        r[0x21] = 2;
        r[0x22] = 7_000_000;
        r[0x23] = 7_200_000;
        r[0x25] = 50_000_000;
        r[0x26] = 54_000_000;
        r
    }

    #[test]
    fn bands_and_bits() {
        assert_eq!(bands(&record()), vec![Band { start_hz: 7_000_000, stop_hz: 7_200_000 }, Band { start_hz: 50_000_000, stop_hz: 54_000_000 }]);
        assert_eq!(tx_bits(&record()), (true, false));
        let mut cal = record();
        cal[0x20] |= 16;
        assert_eq!(tx_bits(&cal), (true, true));
    }

    #[test]
    fn grids() {
        let b = bands(&record());
        assert_eq!(grid(&[7_100_000], &[10, 20], &b).unwrap(), vec![Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }]);
        assert!(grid(&[14_100_000], &[10], &b).unwrap_err().contains("outside"));
        assert!(grid(&[7_100_000], &[], &b).is_err());
    }

    #[test]
    fn csv_columns_match() {
        let row = csv_row(1.0, &Step { duc_hz: 7_100_000, drive: 9 }, Some(Duration::from_millis(500)), &Capture::default());
        assert_eq!(row.matches(',').count(), csv_header().matches(',').count());
        assert!(row.starts_with("1.000,7100000,9,500,0,"));
    }
}
