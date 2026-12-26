// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-SEN logger (Annex P, P-SEN-1, P-SEN-2, P-SEN-5): at each point the operator types what the
//! reference instruments show; the tool captures the radio's raw words and telemetry registers
//! over a window and writes one CSV row. The detector laws and calibration are fitted offline
//! from these rows; nothing is written to the radio.
//!
//! A point line is `LABEL [NAME=VALUE]...`, NAME one of the reference names given to the
//! command. An empty line, `q` or the end of the input ends the run.

use std::io::{self, Write};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::capture::{self, Capture, WORDS};
use crate::p2::regs;
use crate::p2::session::Session;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub label: String,
    /// One value per reference name, in the order of the names; empty if not given.
    pub values: Vec<String>,
}

/// Parse a point line. `Ok(None)` ends the run.
pub fn parse_point(line: &str, refs: &[String]) -> Result<Option<Point>, String> {
    let mut words = line.split_whitespace();
    let Some(label) = words.next() else { return Ok(None) };
    if label == "q" {
        return Ok(None);
    }
    if label.contains('=') {
        return Err(format!("{label}: a point starts with its label, then NAME=VALUE"));
    }
    let mut values = vec![String::new(); refs.len()];
    for w in words {
        let (k, v) = w.split_once('=').ok_or(format!("{w}: expected NAME=VALUE"))?;
        let i = refs.iter().position(|r| r == k).ok_or(format!("{k}: not a reference name ({})", refs.join(", ")))?;
        if v.parse::<f64>().is_err() {
            return Err(format!("{k}={v}: not a number"));
        }
        values[i] = v.to_string();
    }
    Ok(Some(Point { label: label.to_string(), values }))
}

/// Raw words the spec names no command for yet (B9.5; question to spec, 2026-11-30): their
/// columns are written empty, so that the layout stays when they come.
pub const RAW_PENDING: [&str; 5] = ["raw_pa_temp0", "raw_pa_temp1", "raw_pa_temp2", "raw_pa_temp3", "raw_pa_current"];

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv_header(refs: &[String]) -> String {
    let mut h = vec!["unix_time".to_string(), "label".into()];
    h.extend(refs.iter().map(|r| format!("ref_{r}")));
    h.push("hp_packets".into());
    for w in WORDS {
        h.extend(["mean", "min", "max"].iter().map(|s| format!("{w}_{s}")));
    }
    h.push("adc0_overloads".into());
    h.extend(regs::TELEMETRY.iter().map(|a| regs::name(*a).unwrap_or("-").to_lowercase()));
    h.extend(RAW_PENDING.iter().map(|s| s.to_string()));
    h.join(",")
}

pub fn csv_row(unix_time: f64, p: &Point, c: &Capture) -> String {
    let mut r = vec![format!("{unix_time:.3}"), csv_field(&p.label)];
    r.extend(p.values.iter().cloned());
    r.push(c.words[0].n.to_string());
    // A field the firmware does not fill (B4.8 status_fill) gives empty cells, not a 0.
    for (i, w) in c.words.iter().enumerate() {
        let filled = c.word_filled(i) && w.n > 0;
        r.push(if filled { w.mean().map(|m| format!("{m:.2}")).unwrap_or_default() } else { String::new() });
        r.push(if filled { w.min.to_string() } else { String::new() });
        r.push(if filled { w.max.to_string() } else { String::new() });
    }
    r.push(if c.overload_filled() { c.overloads.to_string() } else { String::new() });
    // Signed for the analogue registers (B8.6); SENSOR_VALID as its bits.
    // A register the radio does not have, or whose SENSOR_VALID bits are clear, is an empty
    // cell, not a 0.
    r.extend(regs::TELEMETRY.iter().map(|a| match regs::telemetry_value(&c.registers, *a) {
        None => String::new(),
        Some(v) if *a == regs::SENSOR_VALID => v.to_string(),
        Some(v) => (v as i32).to_string(),
    }));
    r.extend(RAW_PENDING.iter().map(|_| String::new()));
    r.join(",")
}

/// Log points until the input ends. The session stays alive while the operator types.
/// `say` gets the prompts and the per-point summary (stderr for a person).
pub fn log_points(s: &mut Session, lines: &Receiver<String>, refs: &[String], window: Duration, out: &mut dyn Write, say: &mut dyn FnMut(&str)) -> io::Result<u32> {
    let mut n = 0;
    loop {
        say("point (LABEL NAME=VALUE..., empty to end)> ");
        let line = loop {
            match lines.try_recv() {
                Ok(l) => break Some(l),
                Err(TryRecvError::Empty) => s.pump(Instant::now() + Duration::from_millis(50), &mut |_| {})?,
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        let Some(line) = line else { break };
        let p = match parse_point(&line, refs) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                say(&format!("{e}\n"));
                continue;
            }
        };
        let c = capture::capture(s, window)?;
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        writeln!(out, "{}", csv_row(t, &p, &c))?;
        out.flush()?;
        n += 1;
        let m = |i: usize| if c.word_filled(i) { c.words[i].mean().map(|v| format!("{v:.1}")).unwrap_or("-".into()) } else { "not filled".into() };
        say(&format!(
            "{}: {} status packets; forward {} reverse {} supply {}; SENSOR_VALID {}\n",
            p.label,
            c.words[0].n,
            m(0),
            m(1),
            m(3),
            c.registers.get(&regs::SENSOR_VALID).map(|v| format!("0b{v:08b}")).unwrap_or("-".into())
        ));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs() -> Vec<String> {
        vec!["fwd_w".into(), "supply_v".into()]
    }

    #[test]
    fn point_lines() {
        assert_eq!(parse_point("p1 supply_v=13.8", &refs()).unwrap().unwrap(), Point { label: "p1".into(), values: vec!["".into(), "13.8".into()] });
        assert_eq!(parse_point("", &refs()).unwrap(), None);
        assert_eq!(parse_point("q", &refs()).unwrap(), None);
        assert!(parse_point("p1 temp=3", &refs()).unwrap_err().contains("not a reference name"));
        assert!(parse_point("p1 fwd_w=abc", &refs()).unwrap_err().contains("not a number"));
        assert!(parse_point("fwd_w=3", &refs()).unwrap_err().contains("label"));
    }

    #[test]
    fn csv_has_as_many_fields_as_the_header() {
        let mut c = Capture::default();
        c.words[0].add(100);
        c.registers.insert(regs::TELEMETRY[0], (-1500i32) as u32);
        c.registers.insert(regs::SENSOR_VALID, 0b101);
        let row = csv_row(1.5, &Point { label: "a,b".into(), values: vec!["1".into(), "".into()] }, &c);
        let header = csv_header(&refs());
        assert!(row.starts_with("1.500,\"a,b\",1,,1,100.00,100,100"), "{row}");
        assert!(row.contains(",-1500,") && row.ends_with(",5,,,,,"), "{row}");
        assert!(header.ends_with(",sensor_valid,raw_pa_temp0,raw_pa_temp1,raw_pa_temp2,raw_pa_temp3,raw_pa_current"));
        // The quoted label holds one comma.
        assert_eq!(row.matches(',').count() - 1, header.matches(',').count());
    }
}
