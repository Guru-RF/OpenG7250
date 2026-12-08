// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Receive level log (Annex P: P-RX-2 level per rate, P-SEN-5): at each point the operator
//! types the generator's level and frequency, or `off`; at every rate asked the tool tunes DDC0,
//! checks that it runs, captures the I&Q and writes one CSV row with the raw values (mean I and
//! Q, largest sample, ADC0 maximum and overloads, lost packets) and their analysis (the tone's
//! offset and level, its image, the noise density). From the rows with a tone, the level at ADC
//! full scale (generator dBm minus tone dBFS) is the value P-SEN-5 asks for (Table P-4,
//! 0106); it is fitted offline from the CSV, the summary only shows it. Never arms or
//! keys; writes nothing to the radio but the session's own packets.
//!
//! A point line is `LABEL dbm=VALUE hz=VALUE` or `LABEL off`. An empty line, `q` or the end of
//! the input ends the run.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::capture::{self, OVERLOAD_FILL_BIT, WORD_FILL_BIT};
use super::spectrum::{self, Tone, FULL_SCALE};
use crate::p2::ddcseq::Block;
use crate::p2::regs;
use crate::p2::session::{Incoming, Session};

/// The generator at a point: level in dBm at the antenna port, and frequency; `None` is `off`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Generator {
    pub dbm: f64,
    pub hz: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub label: String,
    pub generator: Option<Generator>,
}

/// Parse a point line. `Ok(None)` ends the run. The label is also a file name (`--iq`), so
/// only letters, digits, `_`, `-` and `.` are taken.
pub fn parse_point(line: &str) -> Result<Option<Point>, String> {
    let mut words = line.split_whitespace();
    let Some(label) = words.next() else { return Ok(None) };
    if label == "q" {
        return Ok(None);
    }
    if label.contains('=') || label.starts_with('.') || !label.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) {
        return Err(format!("{label}: a point starts with its label (letters, digits, _ - .), then dbm= and hz=, or off"));
    }
    let rest: Vec<&str> = words.collect();
    if rest == ["off"] {
        return Ok(Some(Point { label: label.into(), generator: None }));
    }
    let (mut dbm, mut hz) = (None, None);
    for w in rest {
        match w.split_once('=') {
            Some(("dbm", v)) => dbm = Some(v.parse::<f64>().ok().filter(|d| d.is_finite() && (-160.0..=10.0).contains(d)).ok_or(format!("dbm={v}: a level in dBm, -160 to 10"))?),
            Some(("hz", v)) => hz = Some(v.parse::<u64>().ok().filter(|h| *h > 0).ok_or(format!("hz={v}: a frequency in Hz"))?),
            _ => return Err(format!("{w}: expected dbm=VALUE, hz=VALUE or off")),
        }
    }
    match (dbm, hz) {
        (Some(dbm), Some(hz)) => Ok(Some(Point { label: label.into(), generator: Some(Generator { dbm, hz }) })),
        _ => Err(format!("{label}: give both dbm= and hz=, or off")),
    }
}

/// What one capture at one rate gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capture {
    pub samples: Vec<(i32, i32)>,
    /// DDC0 packets missing between the first and the last one received (sequence gaps).
    pub lost: u64,
    /// High Priority status packets with byte 30 bit 0 (a DDC FIFO overrun, B11.7) in the window.
    pub overrun_flags: u64,
    /// The largest `adc0_max` word of the High Priority status in the window, if it is filled.
    pub adc0_max: Option<u16>,
    /// High Priority status packets with the ADC0 overload bit, if it is filled.
    pub overloads: Option<u32>,
}

/// The analysis of a capture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Analysis {
    pub mean_i: f64,
    pub mean_q: f64,
    /// The largest |I| or |Q|, in counts.
    pub peak: i32,
    pub tone: Option<Tone>,
    pub noise_dbfs_hz: Option<f64>,
}

/// Bins this close to the centre are not taken as the tone (the receiver's DC offset).
pub const DC_GUARD_HZ: f64 = 50.0;

pub fn analyse(samples: &[(i32, i32)], rate_hz: f64) -> Analysis {
    let n = samples.len().max(1) as f64;
    Analysis {
        mean_i: samples.iter().map(|s| s.0 as f64).sum::<f64>() / n,
        mean_q: samples.iter().map(|s| s.1 as f64).sum::<f64>() / n,
        peak: samples.iter().map(|s| s.0.unsigned_abs().max(s.1.unsigned_abs())).max().unwrap_or(0).min(i32::MAX as u32) as i32,
        tone: spectrum::strongest_tone(samples, rate_hz, DC_GUARD_HZ),
        noise_dbfs_hz: spectrum::noise_dbfs_hz(samples, rate_hz),
    }
}

/// A sample at or above this fraction of full scale may be clipped: the row is not used for the
/// level at full scale.
pub const CLIP_FRACTION: f64 = 0.9;

/// One CSV row: the point, the rate, the capture and its analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub unix_time: f64,
    pub point: Point,
    pub ddc0_hz: u64,
    pub ksps: u16,
    pub n: usize,
    pub lost: u64,
    pub adc0_max: Option<u16>,
    pub overloads: Option<u32>,
    pub a: Analysis,
}

impl Row {
    /// Where the generator's tone should appear: its frequency minus the DDC0 centre.
    pub fn expected_offset_hz(&self) -> Option<f64> {
        self.point.generator.map(|g| g.hz as f64 - self.ddc0_hz as f64)
    }

    /// The tone is the generator's: found within the T-B6-28 offset tolerance.
    pub fn offset_ok(&self) -> Option<bool> {
        let g = self.point.generator?;
        Some(self.a.tone.is_some_and(|t| spectrum::offset_ok(t.offset_hz, self.expected_offset_hz().unwrap_or(0.0), g.hz as f64)))
    }

    /// Generator dBm minus tone dBFS: the level at ADC full scale (P-SEN-5), from a row whose
    /// tone is the generator's, with no overload and no sample near full scale.
    pub fn fs_dbm(&self) -> Option<f64> {
        let g = self.point.generator?;
        let t = self.a.tone?;
        let clean = self.offset_ok() == Some(true) && self.overloads.unwrap_or(0) == 0 && (self.a.peak as f64) < CLIP_FRACTION * FULL_SCALE;
        clean.then_some(g.dbm - t.level_dbfs)
    }
}

pub const COLUMNS: [&str; 21] = [
    "unix_time",
    "label",
    "gen_dbm",
    "gen_hz",
    "ddc0_hz",
    "ksps",
    "samples",
    "packets_lost",
    "mean_i",
    "mean_q",
    "peak_counts",
    "adc0_max",
    "adc0_overloads",
    "expected_offset_hz",
    "tone_offset_hz",
    "tone_dbfs",
    "image_db",
    "offset_ok",
    "noise_dbfs_hz",
    "fs_dbm",
    "note",
];

pub fn csv_header() -> String {
    COLUMNS.join(",")
}

fn opt<T>(v: Option<T>, f: impl Fn(T) -> String) -> String {
    v.map(f).unwrap_or_default()
}

pub fn csv_row(r: &Row) -> String {
    let g = r.point.generator;
    let t = r.a.tone;
    let note = match (g, r.offset_ok(), r.fs_dbm()) {
        _ if r.n > 0 && r.a.peak == 0 => "all samples 0",
        (None, _, _) => "generator off",
        (Some(_), Some(false), _) => "tone not at the generator's offset",
        (Some(_), _, None) => "clipped or overloaded: not used for fs_dbm",
        _ => "",
    };
    [
        format!("{:.3}", r.unix_time),
        r.point.label.clone(),
        opt(g, |g| format!("{:.2}", g.dbm)),
        opt(g, |g| g.hz.to_string()),
        r.ddc0_hz.to_string(),
        r.ksps.to_string(),
        r.n.to_string(),
        r.lost.to_string(),
        format!("{:.1}", r.a.mean_i),
        format!("{:.1}", r.a.mean_q),
        r.a.peak.to_string(),
        opt(r.adc0_max, |v| v.to_string()),
        opt(r.overloads, |v| v.to_string()),
        opt(r.expected_offset_hz(), |v| format!("{v:.1}")),
        opt(t, |t| format!("{:.2}", t.offset_hz)),
        opt(t, |t| format!("{:.2}", t.level_dbfs)),
        opt(t, |t| format!("{:.1}", t.image_db)),
        opt(r.offset_ok(), |b| if b { "1".into() } else { "0".into() }),
        opt(r.a.noise_dbfs_hz, |v| format!("{v:.2}")),
        opt(r.fs_dbm(), |v| format!("{v:.2}")),
        note.to_string(),
    ]
    .join(",")
}

/// Per rate: the level at full scale over the rows that give one (mean, spread), and the
/// noise density with the generator off. A summary for the operator; the fit is offline.
pub fn summary(rows: &[Row]) -> Vec<String> {
    let mut rates: Vec<u16> = rows.iter().map(|r| r.ksps).collect();
    rates.sort_unstable();
    rates.dedup();
    let mut lines = Vec::new();
    for k in rates {
        let fs: Vec<f64> = rows.iter().filter(|r| r.ksps == k).filter_map(Row::fs_dbm).collect();
        let off: Vec<f64> = rows.iter().filter(|r| r.ksps == k && r.point.generator.is_none()).filter_map(|r| r.a.noise_dbfs_hz).collect();
        let mut l = format!("{k:>4} ksps: ");
        match (fs.iter().copied().reduce(f64::min), fs.iter().copied().reduce(f64::max)) {
            (Some(lo), Some(hi)) => {
                let mean = fs.iter().sum::<f64>() / fs.len() as f64;
                let _ = write!(l, "level at ADC full scale {mean:.2} dBm over {} points (spread {:.2} dB)", fs.len(), hi - lo);
            }
            _ => l.push_str("no point gives the level at full scale"),
        }
        if let Some(n) = off.iter().copied().reduce(f64::max) {
            let _ = write!(l, "; noise with the generator off {n:.1} dBFS/Hz");
        }
        lines.push(l);
    }
    lines
}

/// The capture file of `--iq`: a comment header, then one `I Q` line per sample, in counts.
pub fn iq_file(r: &Row, samples: &[(i32, i32)]) -> String {
    let mut s = String::new();
    let g = r.point.generator.map(|g| format!("{:.2} dBm at {} Hz", g.dbm, g.hz)).unwrap_or("off".into());
    let _ = writeln!(s, "# g7250ctl measure rxlevel: point {}, generator {g}, DDC0 {} Hz, {} ksps, {} samples, 24-bit counts (B6.3)", r.point.label, r.ddc0_hz, r.ksps, samples.len());
    for (i, q) in samples {
        let _ = writeln!(s, "{i} {q}");
    }
    s
}

/// DDC0 packets missing between sequence numbers `last` and `seq` (B6.4, numbers wrap); a
/// packet that comes late or twice counts none.
pub fn missing(last: u32, seq: u32) -> u64 {
    let d = seq.wrapping_sub(last);
    if d == 0 || d > u32::MAX / 2 { 0 } else { (d - 1) as u64 }
}

/// Collect `n` contiguous DDC0 samples, or what comes before `limit`; a sequence skip (an
/// overrun, or samples the radio discarded at a retune or rate change, B11.7) starts the block
/// again, so no block spans a gap. The High Priority status gives the ADC0 maximum and
/// overloads, as far as the record's `status_fill` says they are filled, and the overrun flags.
pub fn capture_ddc(s: &mut Session, n: usize, limit: Duration, fill: Option<u32>) -> io::Result<Capture> {
    let mut b = Block::new(n);
    let (mut max, mut over) = (0u16, 0u32);
    let end = Instant::now() + limit;
    while !b.full() && Instant::now() < end {
        s.pump((Instant::now() + Duration::from_millis(50)).min(end), &mut |i| match i {
            Incoming::Ddc(d) => b.ddc(d),
            Incoming::HpStatus(h) => {
                b.status(h);
                max = max.max(h.adc0_max);
                over += h.adc0_overload as u32;
            }
            _ => {}
        })?;
    }
    let mut c = Capture { lost: b.tracker.lost, overrun_flags: b.tracker.overrun_flags, samples: b.samples, ..Default::default() };
    let filled = |bit: u32| fill.is_none_or(|f| f >> bit & 1 == 1);
    c.adc0_max = filled(WORD_FILL_BIT[4]).then_some(max);
    c.overloads = filled(OVERLOAD_FILL_BIT).then_some(over);
    Ok(c)
}

/// How a run goes.
pub struct Plan<'a> {
    pub ddc0_hz: u64,
    pub rates: &'a [u16],
    pub samples: usize,
    /// Where each capture is kept as text, if asked; the folder exists.
    pub iq_dir: Option<&'a Path>,
}

/// Run points until the input ends; one row per point and rate. A rate where DDC0 does not run
/// ends the run with an error (`InvalidData`) that names the reason. Returns the rows.
pub fn log_points(s: &mut Session, lines: &Receiver<String>, plan: &Plan, out: &mut dyn Write, say: &mut dyn FnMut(&str)) -> io::Result<Vec<Row>> {
    let fill = capture::status_fill(s)?;
    let mut rows = Vec::new();
    loop {
        say("point (LABEL dbm=VALUE hz=VALUE, or LABEL off; empty to end)> ");
        let line = loop {
            match lines.try_recv() {
                Ok(l) => break Some(l),
                Err(TryRecvError::Empty) => s.pump(Instant::now() + Duration::from_millis(50), &mut |_| {})?,
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        let Some(line) = line else { break };
        let p = match parse_point(&line) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                say(&format!("{e}\n"));
                continue;
            }
        };
        if rows.iter().any(|r: &Row| r.point.label == p.label) {
            say(&format!("{}: label used already\n", p.label));
            continue;
        }
        for &k in plan.rates {
            s.set_ddc0_rate(Some(k))?;
            s.set_ddc0_hz(plan.ddc0_hz)?;
            s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {})?;
            let st = s.read_ro(&[regs::STREAM_STATUS], Duration::from_millis(600))?;
            match st.get(&regs::STREAM_STATUS).map(|v| *v as u8) {
                Some(b) if b & 0x80 != 0 => {}
                other => {
                    let why = other.map(|b| regs::stream_reason(b & 0x7F)).unwrap_or("no STREAM_STATUS answer");
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("DDC0 does not run at {k} ksps: {why}")));
                }
            }
            let rate_hz = k as f64 * 1e3;
            let limit = Duration::from_secs_f64(plan.samples as f64 / rate_hz + 3.0);
            let c = capture_ddc(s, plan.samples, limit, fill)?;
            let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let row = Row { unix_time: t, point: p.clone(), ddc0_hz: plan.ddc0_hz, ksps: k, n: c.samples.len(), lost: c.lost, adc0_max: c.adc0_max, overloads: c.overloads, a: analyse(&c.samples, rate_hz) };
            writeln!(out, "{}", csv_row(&row))?;
            out.flush()?;
            if let Some(dir) = plan.iq_dir {
                let path = dir.join(format!("{}-{k}k.txt", p.label));
                std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(iq_file(&row, &c.samples).as_bytes())?;
            }
            say(&format!(
                "{} {k} ksps: {} samples, {} lost{}; tone {}; noise {}\n",
                p.label,
                row.n,
                row.lost,
                if c.overrun_flags > 0 { format!(", {} overrun flags (byte 30 bit 0)", c.overrun_flags) } else { String::new() },
                row.a.tone.map(|t| format!("{:+.1} Hz {:.2} dBFS", t.offset_hz, t.level_dbfs)).unwrap_or("-".into()),
                row.a.noise_dbfs_hz.map(|v| format!("{v:.1} dBFS/Hz")).unwrap_or("-".into()),
            ));
            if row.n < plan.samples {
                return Err(io::Error::new(io::ErrorKind::TimedOut, format!("{} {k} ksps: {} of {} samples received", p.label, row.n, plan.samples)));
            }
            rows.push(row);
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::spectrum::synth;

    #[test]
    fn point_lines() {
        assert_eq!(parse_point("p1 dbm=-73 hz=14001000").unwrap().unwrap(), Point { label: "p1".into(), generator: Some(Generator { dbm: -73.0, hz: 14_001_000 }) });
        assert_eq!(parse_point("quiet off").unwrap().unwrap(), Point { label: "quiet".into(), generator: None });
        assert_eq!(parse_point("").unwrap(), None);
        assert_eq!(parse_point("q").unwrap(), None);
        for (bad, why) in [
            ("p1 dbm=-73", "both"),
            ("p1 hz=14001000", "both"),
            ("p1 dbm=abc hz=1", "-160 to 10"),
            ("p1 dbm=20 hz=1", "-160 to 10"),
            ("p1 dbm=-50 hz=0", "frequency"),
            ("p1 temp=3", "expected"),
            ("a/b off", "label"),
            ("..x off", "label"),
            ("dbm=-3 hz=1", "label"),
        ] {
            assert!(parse_point(bad).unwrap_err().contains(why), "{bad}");
        }
    }

    fn row(label: &str, g: Option<Generator>, samples: &[(i32, i32)], overloads: u32) -> Row {
        Row {
            unix_time: 1.0,
            point: Point { label: label.into(), generator: g },
            ddc0_hz: 14_000_000,
            ksps: 48,
            n: samples.len(),
            lost: 0,
            adc0_max: Some(1000),
            overloads: Some(overloads),
            a: analyse(samples, 48_000.0),
        }
    }

    #[test]
    fn level_at_full_scale_from_a_tone() {
        // A tone at -20 dBFS from -73 dBm at +1 kHz: full scale is at -53 dBm.
        let g = Some(Generator { dbm: -73.0, hz: 14_001_000 });
        let r = row("p1", g, &synth(16_384, 48_000.0, 1_000.0, 0.1, 0.0), 0);
        assert!((r.fs_dbm().unwrap() + 53.0).abs() < 0.5, "{r:?}");
        assert_eq!(r.offset_ok(), Some(true));
        let line = csv_row(&r);
        assert_eq!(line.matches(',').count(), csv_header().matches(',').count(), "{line}");
        assert!(line.starts_with("1.000,p1,-73.00,14001000,14000000,48,16384,0,"), "{line}");
        assert!(line.ends_with(','), "no note on a clean row: {line}");
        // Overloaded, clipped, or a tone that is not the generator's: no full-scale value.
        assert_eq!(row("o", g, &synth(16_384, 48_000.0, 1_000.0, 0.1, 0.0), 1).fs_dbm(), None);
        let loud = row("c", g, &synth(16_384, 48_000.0, 1_000.0, 0.95, 0.0), 0);
        assert_eq!(loud.fs_dbm(), None);
        assert!(csv_row(&loud).ends_with("clipped or overloaded: not used for fs_dbm"));
        let wrong = row("w", g, &synth(16_384, 48_000.0, -1_000.0, 0.1, 0.0), 0);
        assert_eq!((wrong.offset_ok(), wrong.fs_dbm()), (Some(false), None), "spectrum inverted");
        assert!(csv_row(&wrong).ends_with("tone not at the generator's offset"));
        // The generator off: noise only.
        let off = row("off", None, &synth(16_384, 48_000.0, 0.0, 0.0, 0.0), 0);
        assert_eq!((off.offset_ok(), off.fs_dbm(), off.expected_offset_hz()), (None, None, None));
        assert!(csv_row(&off).ends_with(",,,,,,all samples 0"), "no tone, no noise value: {}", csv_row(&off));
        let quiet = row("off", None, &synth(16_384, 48_000.0, 3_000.0, 0.001, 0.0), 0);
        assert!(csv_row(&quiet).ends_with("generator off"));
    }

    #[test]
    fn summary_per_rate() {
        let g = |dbm| Some(Generator { dbm, hz: 14_001_000 });
        let rows = [
            row("a", g(-73.0), &synth(16_384, 48_000.0, 1_000.0, 0.1, 0.0), 0),
            row("b", g(-83.0), &synth(16_384, 48_000.0, 1_000.0, 0.0316, 0.0), 0),
            row("c", g(-73.0), &synth(16_384, 48_000.0, 1_000.0, 0.1, 0.0), 3),
        ];
        let s = summary(&rows);
        assert_eq!(s.len(), 1);
        let v: f64 = s[0].strip_prefix("  48 ksps: level at ADC full scale ").and_then(|t| t.split(' ').next()).and_then(|t| t.parse().ok()).unwrap();
        assert!((v + 53.0).abs() < 0.2 && s[0].contains("dBm over 2 points"), "{s:?}");
        assert_eq!(summary(&rows[2..]), vec!["  48 ksps: no point gives the level at full scale".to_string()]);
    }

    #[test]
    fn lost_packets() {
        assert_eq!(missing(5, 6), 0);
        assert_eq!(missing(5, 9), 3);
        assert_eq!(missing(u32::MAX, 1), 1, "across the wrap");
        assert_eq!(missing(9, 5), 0, "late");
        assert_eq!(missing(9, 9), 0, "twice");
    }

    #[test]
    fn iq_file_has_one_line_per_sample() {
        let r = row("p1", None, &[(1, -2); 1024], 0);
        let t = iq_file(&r, &[(1, -2), (3, 4)]);
        assert!(t.starts_with("# g7250ctl measure rxlevel: point p1, generator off, DDC0 14000000 Hz, 48 ksps, 2 samples"));
        assert!(t.ends_with("\n1 -2\n3 4\n"));
    }
}
