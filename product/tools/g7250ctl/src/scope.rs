// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl capture`: a scope's CSV export into the testbench's readings file, for the radio
//! harness's RF-path tests (tb/v1.1 readings.py `capture`, t_m3_rfpath.py). Each trigger's
//! capture becomes `"scope T<n>": [{"kind", "value", "t_ms"}, ...]` under the test's id, with
//! `t_ms` from that trigger.
//!
//! The kinds are the testbench's own (`KINDS`). The probe points are named as the testbench
//! names them, from the cleared HIS (HIS 85). Nothing here adds a pin or a meaning: the map file
//! says which scope channel is which line, and a bus value (relay, atu_relay) comes only from
//! the decode table the operator gives. An unknown pattern is an error, not a guess.
//!
//! Map file, one line each, `#` starts a comment. Each line is `CHANNEL[!]@PROBE`: the scope
//! channel, `!` if active low, and the probe point by the testbench's name (`PROBES`):
//! ```text
//! rf = CH1@detector                         # a level kind: 1 above the threshold, 0 below
//! send = CH2@A7 threshold=1.6                # a threshold in the channel's unit; else mid-swing
//! tr = CH3!@PF4 CH4@PF6 CH5@PC7 CH6@PH11     # tr 1 while every line has left its RX level
//! key = CH3!@PF4 CH4@PF6 CH5@PC7 CH6@PH11    # key 1 from the first line leaving to the last back
//! atu_recall = CH7!@PD13 CH8!@PG2 CH9!@PG5   # a pulse kind: value 1 at each active edge
//! relay = bits CH10@A0 CH11@A1 CH12@A2 latch CH13!@PA11   # a bus: bits LSB first, at the latch edge
//! relay.decode 0b001 = 3 source=the bench's observation   # bits to value, with where the row came from
//! ```
//! `!` marks a line active low (the T/R lines: PF4 is high in RX, the others low, HIS 85). The
//! chain A bits are `A0` to `A7`.
//!
//! The testbench's rules (tb, 2026-12-01):
//! - trigger 0, the test's start, also gives each level and bus kind's state at t_ms 0;
//! - later triggers give changes only, none at 0; a bus too: a latch whose decoded value equals
//!   the last one written is no event;
//! - events before the trigger are dropped (they belong to the previous trigger's capture);
//! - a trigger whose bus cannot be decoded is left out whole, never written without that kind;
//! - an empty capture is written as [] ("captured, nothing happened").
//!
//! The map's probes and decode sources go into the file under "scope map".

use std::fmt::Write as _;

use crate::render::Json;

/// The probe points a kind's lines may name, by the testbench's names (PROBES, HIS 85).
pub fn probes(kind: &str) -> &'static [&'static str] {
    match kind {
        "relay" => &["A0", "A1", "A2", "A3", "A4", "A5", "A6", "PA11"],
        "send" => &["A7", "PA11", "PA10"],
        "tr" | "key" => &["PF4", "PF6", "PC7", "PH11"],
        "rf" => &["detector"],
        "atu_recall" | "atu_relay" => &["PD13", "PG2", "PG5"],
        "reduce" | "tune_power" => &["PB12"],
        _ => &[],
    }
}

/// The testbench's kinds (t_m3_rfpath.py RFLOG_KINDS), with their probe points (HIS 85), for the
/// help and the map check.
pub const KINDS: [(&str, Shape, &str); 9] = [
    ("relay", Shape::Bus, "SPI1 chain A bits 0-6 latched by PA11, the TX low-pass bank; value: the 1-based tx_band entry, 0 none"),
    ("tr", Shape::All, "the T/R lines PF4, PF6, PC7, PH11 (RX levels PF4 high, the others low); value 1 TX, 0 RX"),
    ("send", Shape::Level, "SPI1 chain A bit 7 latched by PA11 with OE PA10 low; value 1, 0"),
    ("rf", Shape::Level, "the RF detector or sampler at the dummy load; value 1 RF, 0 none"),
    ("key", Shape::Any, "the start of the key sequence: the T/R lines leaving their RX levels; value 1 key, 0 the unkey"),
    ("atu_recall", Shape::Pulse, "the ATU latch strobes PD13, PG2, PG5; value 1"),
    ("reduce", Shape::Pulse, "the PA drive DAC word (SPI2, latched by PB12) lowered; value 1"),
    ("tune_power", Shape::Pulse, "the PA drive DAC word (SPI2, latched by PB12) set to the tune power; value 1"),
    ("atu_relay", Shape::Bus, "the ATU latch strobes PD13, PG2, PG5; value: the step"),
];

/// How a kind's events come from its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One line: 1 when active, 0 when not, at each change.
    Level,
    /// Several lines: 1 when every line is active, 0 when not.
    All,
    /// Several lines: 1 when any line is active, 0 when none is.
    Any,
    /// Value 1 at each active edge of any line.
    Pulse,
    /// Bits read at each active edge of the latch, through the decode table.
    Bus,
}

/// A scope capture: the time in seconds and one column per channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pub channels: Vec<String>,
    pub t_s: Vec<f64>,
    pub cols: Vec<Vec<f64>>,
}

/// Parse a scope's CSV export: the header is the last line before the numbers start (a scope
/// writes its settings above it); its first column is the time, in `time_scale` seconds a unit.
pub fn parse_scope(text: &str, time_scale: f64) -> Result<Scope, String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let numeric = |l: &str| l.split(',').all(|f| f.trim().parse::<f64>().is_ok());
    let first = lines.iter().position(|l| numeric(l)).ok_or("no line of numbers: not a scope CSV")?;
    let header = lines.get(first.wrapping_sub(1)).filter(|_| first > 0).ok_or("no header line above the numbers")?;
    let names: Vec<String> = header.split(',').map(|s| s.trim().trim_matches('"').to_string()).collect();
    if names.len() < 2 {
        return Err("the header names no channel after the time".into());
    }
    let mut s = Scope { channels: names[1..].to_vec(), t_s: Vec::new(), cols: vec![Vec::new(); names.len() - 1] };
    for (i, l) in lines[first..].iter().enumerate() {
        let v: Vec<f64> = l.split(',').map(|f| f.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| format!("data line {}: not numbers", i + 1))?;
        if v.len() != names.len() {
            return Err(format!("data line {}: {} fields, the header has {}", i + 1, v.len(), names.len()));
        }
        if s.t_s.last().is_some_and(|t| v[0] * time_scale < *t) {
            return Err(format!("data line {}: the time goes back", i + 1));
        }
        s.t_s.push(v[0] * time_scale);
        for (c, x) in v[1..].iter().enumerate() {
            s.cols[c].push(*x);
        }
    }
    Ok(s)
}

/// One line of a kind: a scope channel, active low or high.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub channel: String,
    pub active_low: bool,
    /// The probe point, by the testbench's name.
    pub probe: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub kind: String,
    pub shape: Shape,
    pub lines: Vec<Line>,
    /// For a bus: its latch line.
    pub latch: Option<Line>,
    pub threshold: Option<f64>,
    /// The hysteresis as a fraction of the channel's swing.
    pub hysteresis: f64,
    /// For a bus: the bits (LSB first) to the value, and where the row came from.
    pub decode: Vec<(u32, i64, String)>,
}

fn line(kind: &str, w: &str) -> Result<Line, String> {
    let (ch, probe) = w.split_once('@').ok_or(format!("{w}: CHANNEL[!]@PROBE (the probe point by the testbench's name: {})", probes(kind).join(", ")))?;
    if !probes(kind).contains(&probe) {
        return Err(format!("{probe}: not a probe point of {kind} (the testbench's names, HIS 85: {})", probes(kind).join(", ")));
    }
    Ok(match ch.strip_suffix('!') {
        Some(c) => Line { channel: c.to_string(), active_low: true, probe: probe.into() },
        None => Line { channel: ch.to_string(), active_low: false, probe: probe.into() },
    })
}

/// Parse a map file (see the module text).
pub fn parse_map(text: &str) -> Result<Vec<Rule>, String> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut decodes: Vec<(String, u32, i64, String, usize)> = Vec::new();
    for (no, raw) in text.lines().enumerate() {
        let l = raw.split('#').next().unwrap_or("").trim();
        if l.is_empty() {
            continue;
        }
        let at = |e: String| format!("map line {}: {e}", no + 1);
        let (k, v) = l.split_once('=').ok_or_else(|| at("expected KIND = LINES".into()))?;
        let (k, v) = (k.trim(), v.trim());
        if let Some((kind, rest)) = k.split_once(".decode") {
            let bits = rest.trim();
            let b = bits.strip_prefix("0b").map(|b| u32::from_str_radix(b, 2)).unwrap_or_else(|| bits.parse()).map_err(|_| at(format!("{bits}: bits as 0b... or a number")))?;
            let (val, source) = v.split_once(" source=").map(|(a, b)| (a.trim(), b.trim())).ok_or_else(|| at("a decode row needs source=WHERE IT CAME FROM (P-RF-1 is pending)".into()))?;
            let val: i64 = val.parse().map_err(|_| at(format!("{val}: the value, a number")))?;
            if source.is_empty() {
                return Err(at("source= is empty".into()));
            }
            decodes.push((kind.to_string(), b, val, source.to_string(), no + 1));
            continue;
        }
        let (_, shape, _) = KINDS.iter().find(|x| x.0 == k).ok_or_else(|| at(format!("{k}: not a testbench kind ({})", KINDS.iter().map(|x| x.0).collect::<Vec<_>>().join(", "))))?;
        if rules.iter().any(|r| r.kind == k) {
            return Err(at(format!("{k} mapped twice")));
        }
        let mut r = Rule { kind: k.into(), shape: *shape, lines: Vec::new(), latch: None, threshold: None, hysteresis: 0.1, decode: Vec::new() };
        let mut words = v.split_whitespace().peekable();
        if *shape == Shape::Bus && words.next() != Some("bits") {
            return Err(at(format!("{k} is a bus: {k} = bits CH... latch CH")));
        }
        while let Some(w) = words.next() {
            if let Some(t) = w.strip_prefix("threshold=") {
                r.threshold = Some(t.parse().map_err(|_| at(format!("{w}: a number")))?);
            } else if let Some(h) = w.strip_prefix("hysteresis=") {
                r.hysteresis = h.parse::<f64>().ok().filter(|h| (0.0..0.5).contains(h)).ok_or_else(|| at(format!("{w}: a fraction of the swing, 0 to 0.5")))?;
            } else if w == "latch" {
                r.latch = Some(line(k, words.next().ok_or_else(|| at("latch needs its channel".into()))?).map_err(at)?);
            } else {
                r.lines.push(line(k, w).map_err(at)?);
            }
        }
        if r.lines.is_empty() {
            return Err(at(format!("{k}: no channel")));
        }
        if r.shape == Shape::Level && r.lines.len() > 1 {
            return Err(at(format!("{k} is one line")));
        }
        if r.shape == Shape::Bus && r.latch.is_none() {
            return Err(at(format!("{k}: a bus needs its latch")));
        }
        rules.push(r);
    }
    for (kind, b, val, source, no) in decodes {
        let r = rules.iter_mut().find(|r| r.kind == kind && r.shape == Shape::Bus).ok_or(format!("map line {no}: {kind}.decode, but {kind} is not a mapped bus"))?;
        if r.decode.iter().any(|d| d.0 == b) {
            return Err(format!("map line {no}: {kind}.decode of 0b{b:b} twice"));
        }
        r.decode.push((b, val, source));
    }
    if let Some(r) = rules.iter().find(|r| r.shape == Shape::Bus && r.decode.is_empty()) {
        return Err(format!("{}: a bus needs its decode table ({}.decode BITS = VALUE)", r.kind, r.kind));
    }
    Ok(rules)
}

/// A channel as active (true) or not per sample: a threshold at mid-swing unless given, with
/// hysteresis, then the active level.
fn digital(s: &Scope, l: &Line, threshold: Option<f64>, hysteresis: f64) -> Result<Vec<bool>, String> {
    let c = s.channels.iter().position(|n| *n == l.channel).ok_or(format!("{}: no such scope channel ({})", l.channel, s.channels.join(", ")))?;
    let col = &s.cols[c];
    let (lo, hi) = col.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    // A line that does not move in this capture has no mid-swing: its level needs a threshold.
    if threshold.is_none() && hi - lo < 1e-6 * hi.abs().max(lo.abs()).max(1e-3) {
        return Err(format!("{}: no swing in this capture, so its level cannot be told: give threshold= (in the channel's unit)", l.channel));
    }
    let th = threshold.unwrap_or((lo + hi) / 2.0);
    let band = (hi - lo) * hysteresis / 2.0;
    let mut high = col.first().is_some_and(|x| *x > th);
    Ok(col
        .iter()
        .map(|x| {
            if high && *x < th - band {
                high = false;
            } else if !high && *x > th + band {
                high = true;
            }
            high != l.active_low
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub kind: String,
    pub value: i64,
    pub t_ms: f64,
}

/// The events of one capture, sorted by time, from t_ms 0 (the trigger) on. Level kinds give
/// an event at each change, pulse kinds at each active edge. With `start` (trigger 0, the test's
/// start) each level and bus kind also gives its state at t_ms 0.
///
/// A bus gives an event at a latch edge only when the decoded value differs from the last one
/// written (`last`: this capture's earlier event, else the previous capture's last), so it is
/// "changes only" too: the bench reads every relay event as "a relay moved" (tb, 2026-12-01).
/// `last` is advanced only when the whole capture decodes.
pub fn events(s: &Scope, rules: &[Rule], start: bool, last: &mut std::collections::BTreeMap<String, i64>) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    let mut next_last = last.clone();
    // The first sample at or after the trigger.
    let zero = s.t_s.iter().position(|t| *t >= 0.0).ok_or("no sample at or after the trigger (t 0)")?;
    for r in rules {
        let lines: Vec<Vec<bool>> = r.lines.iter().map(|l| digital(s, l, r.threshold, r.hysteresis)).collect::<Result<_, _>>()?;
        let at = |i: usize| s.t_s[i] * 1e3;
        let bits_at = |i: usize| lines.iter().enumerate().fold(0u32, |b, (k, l)| b | (l[i] as u32) << k);
        let decode = |bits: u32, t: f64| r.decode.iter().find(|d| d.0 == bits).map(|d| d.1).ok_or(format!("{} at {t:.3} ms: bits 0b{bits:0w$b}, not in the decode table (an unknown pattern is not guessed)", r.kind, w = lines.len()));
        let from = zero.max(1);
        match r.shape {
            Shape::Level | Shape::All | Shape::Any => {
                let state = |i: usize| match r.shape {
                    Shape::Any => lines.iter().any(|l| l[i]),
                    _ => lines.iter().all(|l| l[i]),
                };
                if start {
                    out.push(Event { kind: r.kind.clone(), value: state(zero) as i64, t_ms: 0.0 });
                }
                for i in from..s.t_s.len() {
                    if state(i) != state(i - 1) && !(start && i == zero) {
                        out.push(Event { kind: r.kind.clone(), value: state(i) as i64, t_ms: at(i) });
                    }
                }
            }
            Shape::Pulse => {
                for i in from..s.t_s.len() {
                    if lines.iter().any(|l| l[i] && !l[i - 1]) {
                        out.push(Event { kind: r.kind.clone(), value: 1, t_ms: at(i) });
                    }
                }
            }
            Shape::Bus => {
                let latch = digital(s, r.latch.as_ref().unwrap(), r.threshold, r.hysteresis)?;
                if start {
                    // The state at the test's start: the bits as they stand at t 0.
                    let v = decode(bits_at(zero), 0.0)?;
                    out.push(Event { kind: r.kind.clone(), value: v, t_ms: 0.0 });
                    next_last.insert(r.kind.clone(), v);
                }
                for i in from..s.t_s.len() {
                    if latch[i] && !latch[i - 1] {
                        let v = decode(bits_at(i), at(i))?;
                        if next_last.get(&r.kind) != Some(&v) {
                            out.push(Event { kind: r.kind.clone(), value: v, t_ms: at(i) });
                            next_last.insert(r.kind.clone(), v);
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
    *last = next_last;
    Ok(out)
}

/// What the map says, for the file: each kind's lines with their probe and RX level (the active
/// level's opposite), and each decode row with its source.
pub fn map_json(rules: &[Rule]) -> String {
    let line = |l: &Line| Json::obj().s("channel", &l.channel).s("probe", &l.probe).s("rx_level", if l.active_low { "high" } else { "low" }).end();
    let mut o = Json::obj();
    for r in rules {
        let mut k = Json::obj().raw("lines", Json::array(r.lines.iter().map(line)));
        if let Some(l) = &r.latch {
            k = k.raw("latch", line(l));
        }
        if !r.decode.is_empty() {
            k = k.raw("decode", Json::array(r.decode.iter().map(|(b, v, src)| Json::obj().s("bits", &format!("0b{b:0w$b}", w = r.lines.len())).raw("value", v).s("source", src).end())));
        }
        o = o.raw(&r.kind, k.end());
    }
    o.end()
}

/// The readings file: `{"<test>": {"scope map": {...}, "scope T<n>": [events]}}`, captures in
/// trigger order.
pub fn readings_json(test: &str, map: &str, captures: &[(u32, Vec<Event>)]) -> String {
    let mut s = String::from("{\n  ");
    let _ = write!(s, "{}: {{\n    \"scope map\": {map}", Json::str(test));
    if !captures.is_empty() {
        s.push(',');
    }
    let body: Vec<String> = captures
        .iter()
        .map(|(n, evs)| {
            let e: Vec<String> = evs.iter().map(|e| format!("{{\"kind\":{},\"value\":{},\"t_ms\":{}}}", Json::str(&e.kind), e.value, (e.t_ms * 1e4).round() / 1e4)).collect();
            format!("\n    \"scope T{n}\": [{}]", e.join(", "))
        })
        .collect();
    let _ = write!(s, "{}\n  }}\n}}\n", body.join(","));
    s
}

/// Merge this test's captures into a readings file's text: the test's entry keeps its other
/// keys (the operator's confirmations and readings), and its `"scope map"` and `"scope T<n>"` keys are
/// replaced by `new`, an object text from `readings_json`.
pub fn merge(existing: &str, new: &str) -> Result<String, String> {
    use crate::json::{parse, Value};
    let Value::Obj(mut top) = parse(existing).map_err(|e| format!("the readings file: {e}"))? else { return Err("the readings file is not a JSON object".into()) };
    let Value::Obj(add) = parse(new).map_err(|e| format!("internal: {e}"))? else { return Err("internal: not an object".into()) };
    for (test, entry) in add {
        let Value::Obj(keys) = entry else { continue };
        match top.iter_mut().find(|(k, _)| *k == test) {
            Some((_, Value::Obj(old))) => {
                old.retain(|(k, _)| !(k == "scope map" || k.starts_with("scope T")));
                old.extend(keys);
            }
            Some(_) => return Err(format!("the readings file's {test} is not an object")),
            None => top.push((test, Value::Obj(keys))),
        }
    }
    Ok(Value::Obj(top).write() + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic capture at 10 µs a sample from -1 ms: rf rises at 2 ms; the T/R lines leave
    /// their RX levels one by one at 1, 1.5, 2, 2.5 ms (PF4 active low); the relay bits 0b101,
    /// latched at -0.5 ms (before the trigger: dropped) and at 3 ms.
    fn capture() -> String {
        let mut t = String::from("Model,SCOPE-1\nSample interval,1e-05\nTIME,RF,PF4,PF6,PC7,PH11,B0,B1,B2,LATCH\n");
        for i in 0..600 {
            let ts = -0.001 + i as f64 * 1e-5;
            let ms = ts * 1e3;
            let v = |on: bool| if on { 3.3 } else { 0.0 };
            let noise = if i % 2 == 0 { 0.02 } else { -0.02 };
            let _ = writeln!(
                t,
                "{ts:.6},{},{},{},{},{},{},{},{},{}",
                v(ms >= 2.0) + noise,
                v(ms < 1.0),
                v(ms >= 1.5),
                v(ms >= 2.0),
                v(ms >= 2.5),
                v(true),
                v(false),
                v(true),
                v((3.0..3.1).contains(&ms) || (-0.5..-0.4).contains(&ms)),
            );
        }
        t
    }

    const MAP: &str = "rf = RF@detector\ntr = PF4!@PF4 PF6@PF6 PC7@PC7 PH11@PH11\nkey = PF4!@PF4 PF6@PF6 PC7@PC7 PH11@PH11\n\
        relay = bits B0@A0 B1@A1 B2@A2 latch LATCH@PA11 threshold=1.65\nrelay.decode 0b101 = 3 source=the bench's observation, 2026-12-15\n";

    fn of(ev: &[Event], k: &str) -> Vec<(i64, f64)> {
        ev.iter().filter(|e| e.kind == k).map(|e| (e.value, (e.t_ms * 100.0).round() / 100.0)).collect()
    }

    #[test]
    fn the_start_and_a_later_trigger() {
        let s = parse_scope(&capture(), 1.0).unwrap();
        assert_eq!(s.channels.len(), 9);
        let rules = parse_map(MAP).unwrap();
        // Trigger 0: the state at t 0, then the changes; the latch before t 0 is dropped.
        let ev = events(&s, &rules, true, &mut Default::default()).unwrap();
        assert_eq!(of(&ev, "rf"), vec![(0, 0.0), (1, 2.0)], "the noise does not chatter");
        assert_eq!(of(&ev, "key"), vec![(0, 0.0), (1, 1.0)], "key at the first line leaving its RX level");
        assert_eq!(of(&ev, "tr"), vec![(0, 0.0), (1, 2.5)], "tr when every line has left it");
        assert_eq!(of(&ev, "relay"), vec![(3, 0.0)], "the bits at t 0; the latch at 3 ms changes nothing, so no event");
        assert!(ev.windows(2).all(|w| w[0].t_ms <= w[1].t_ms) && ev.iter().all(|e| e.t_ms >= 0.0));
        // A later trigger: changes only. With no value written before, the latch is one.
        let ev = events(&s, &rules, false, &mut Default::default()).unwrap();
        assert_eq!((of(&ev, "rf"), of(&ev, "key"), of(&ev, "tr"), of(&ev, "relay")), (vec![(1, 2.0)], vec![(1, 1.0)], vec![(1, 2.5)], vec![(3, 3.0)]));
        let j = readings_json("T-A3-20", &map_json(&rules), &[(0, vec![]), (1, ev)]);
        assert!(j.starts_with("{\n  \"T-A3-20\": {\n    \"scope map\": {\"rf\":{\"lines\":[{\"channel\":\"RF\",\"probe\":\"detector\",\"rx_level\":\"low\"}]}"), "{j}");
        assert!(j.contains("{\"channel\":\"PF4\",\"probe\":\"PF4\",\"rx_level\":\"high\"}"), "{j}");
        assert!(j.contains("\"decode\":[{\"bits\":\"0b101\",\"value\":3,\"source\":\"the bench's observation, 2026-12-15\"}]"), "{j}");
        assert!(j.contains("\n    \"scope T0\": [],\n    \"scope T1\": [{\"kind\":\"key\",\"value\":1,\"t_ms\":1}"), "an empty capture is []: {j}");
        assert!(crate::json::parse(&j).is_ok(), "{j}");
        // After trigger 0 wrote relay 3, a later latch of 3 is no move: not written.
        let mut last = Default::default();
        events(&s, &rules, true, &mut last).unwrap();
        assert_eq!(of(&events(&s, &rules, false, &mut last).unwrap(), "relay"), vec![], "the same value as the last written");
        // A capture that does not decode leaves the last values as they were.
        let mut keep: std::collections::BTreeMap<String, i64> = [("relay".to_string(), 7)].into();
        assert!(events(&s, &parse_map(&MAP.replace("0b101", "0b100")).unwrap(), false, &mut keep).is_err());
        assert_eq!(keep.get("relay"), Some(&7));
    }

    #[test]
    fn merged_into_a_readings_file() {
        let old = "{\"*\":{\"loads keyed\":true},\"T-A3-20\":{\"wattmeter\":true,\"scope T5\":[]}}";
        let new = readings_json("T-A3-20", "{}", &[(0, vec![Event { kind: "rf".into(), value: 0, t_ms: 0.0 }])]);
        let m = merge(old, &new).unwrap();
        assert_eq!(m, "{\"*\":{\"loads keyed\":true},\"T-A3-20\":{\"wattmeter\":true,\"scope map\":{},\"scope T0\":[{\"kind\":\"rf\",\"value\":0,\"t_ms\":0}]}}\n", "the old trigger 5 is replaced, the rest kept");
        assert!(merge("[]", &new).unwrap_err().contains("not a JSON object"));
        let other = merge("{}", &new).unwrap();
        assert!(other.starts_with("{\"T-A3-20\":{\"scope map\""), "{other}");
    }

    #[test]
    fn an_unknown_pattern_is_not_guessed() {
        let s = parse_scope(&capture(), 1.0).unwrap();
        let e = events(&s, &parse_map(&MAP.replace("0b101", "0b100")).unwrap(), false, &mut Default::default()).unwrap_err();
        assert!(e.contains("bits 0b101, not in the decode table"), "{e}");
    }

    #[test]
    fn map_and_scope_refusals() {
        for (bad, why) in [
            ("power = RF@detector\n", "not a testbench kind"),
            ("rf = RF@detector\nrf = PF4@detector\n", "twice"),
            ("rf = RF@detector PF4@detector\n", "one line"),
            ("rf = RF\n", "CHANNEL[!]@PROBE"),
            ("tr = PF4!@PB12\n", "not a probe point of tr"),
            ("relay = B0@A0 latch L@PA11\nrelay.decode 1 = 1 source=x\n", "a bus"),
            ("relay = bits B0@A0\nrelay.decode 1 = 1 source=x\n", "needs its latch"),
            ("relay = bits B0@A0 latch L@PA11\n", "decode table"),
            ("relay = bits B0@A0 latch L@PA11\nrelay.decode 1 = 1\n", "source="),
            ("rf.decode 1 = 1 source=x\nrf = RF@detector\n", "not a mapped bus"),
            ("rf = RF@detector hysteresis=0.7\n", "fraction"),
        ] {
            assert!(parse_map(bad).unwrap_err().contains(why), "{bad}");
        }
        assert!(parse_scope("a,b\nx,y\n", 1.0).unwrap_err().contains("no line of numbers"));
        assert!(parse_scope("TIME,A\n0,1\n0,1,2\n", 1.0).unwrap_err().contains("3 fields"));
        assert!(parse_scope("TIME,A\n1,1\n0,1\n", 1.0).unwrap_err().contains("goes back"));
        let s = parse_scope("TIME,A\n0,1\n", 1.0).unwrap();
        assert!(events(&s, &parse_map("rf = B@detector\n").unwrap(), true, &mut Default::default()).unwrap_err().contains("no such scope channel"));
        assert!(events(&parse_scope("TIME,A\n-1,1\n", 1.0).unwrap(), &parse_map("rf = A@detector\n").unwrap(), true, &mut Default::default()).unwrap_err().contains("no sample at or after the trigger"));
        // A flat line without a threshold cannot be read.
        let flat = parse_scope("TIME,A\n0,3.3\n1,3.3\n", 1.0).unwrap();
        assert!(events(&flat, &parse_map("rf = A@detector\n").unwrap(), true, &mut Default::default()).unwrap_err().contains("no swing"));
        assert_eq!(events(&flat, &parse_map("rf = A@detector threshold=1.65\n").unwrap(), true, &mut Default::default()).unwrap(), vec![Event { kind: "rf".into(), value: 1, t_ms: 0.0 }]);
        // A time column in ms.
        assert_eq!(parse_scope("TIME (ms),A\n2,1\n", 1e-3).unwrap().t_s, vec![0.002]);
    }
}
