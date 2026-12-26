// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! T-B6-28 confirmation of a candidate P-RX-2 (Annex P "P-RX-2 route", 0060): the candidate
//! entry from a parameter file, its encoding (Table P-1), and the verdict over the tones
//! measured at every rate. The values themselves come from the logic capture on the radio,
//! not from this tool.
//!
//! Parameter file, one item per line, `#` starts a comment:
//! ```text
//! flags = 0                 # bit 0 I and Q swapped, bit 1 spectrum inverted
//! tuning_offset = 1         # 1 or 5
//! other_word = 0x00000000   # the other receive tuning word, as captured
//! word19 = 0x00000000       # the word at offset 19, as captured
//! rate = 48 byte0=0x00 bytes9_18=00000000000000000000
//! ```
//! Multi-byte values are written MSB first, in frame order (Table P-1, spec 8da4764). The rate
//! index is byte 23 of the captured frame: 0, 1, 2, 3 for 384, 192, 96, 48 kS/s, the reverse of
//! the `ddc_rates` bits (Table P-1, spec 8da4764). The tool derives it from the rate; an
//! `index=` in the file must agree with it.

use std::fmt::Write as _;

use super::capture::Stats;
use super::spectrum::{self, Tone};

/// The calibration entry id (Table P-1).
pub const ENTRY_ID: &str = "P-RX-2";

/// The rate index of a rate in kS/s: byte 23 of the captured frame, 0 = 384, 1 = 192, 2 = 96,
/// 3 = 48 (Table P-1, spec 8da4764).
pub fn rate_index(ksps: u16) -> Option<u8> {
    match ksps {
        384 => Some(0),
        192 => Some(1),
        96 => Some(2),
        48 => Some(3),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RateFrame {
    pub ksps: u16,
    pub index: u8,
    pub byte0: u8,
    pub bytes9_18: [u8; 10],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params {
    pub flags: u8,
    pub tuning_offset: u8,
    pub other_word: u32,
    pub word19: u32,
    pub rates: Vec<RateFrame>,
}

fn num(s: &str) -> Result<u64, String> {
    let r = match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.map_err(|_| format!("{s}: not a number"))
}

fn small<T: TryFrom<u64>>(s: &str, what: &str) -> Result<T, String> {
    T::try_from(num(s)?).map_err(|_| format!("{what} = {s}: out of range"))
}

pub fn parse_params(text: &str) -> Result<Params, String> {
    let mut p = Params::default();
    let mut seen = [false; 4];
    for (no, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |e: String| format!("line {}: {e}", no + 1);
        let (k, v) = line.split_once('=').ok_or_else(|| at("expected KEY = VALUE".into()))?;
        let (k, v) = (k.trim(), v.trim());
        match k {
            "flags" => {
                p.flags = small(v, k).map_err(at)?;
                if p.flags > 3 {
                    return Err(at("flags: only bits 0 and 1 exist".into()));
                }
                seen[0] = true;
            }
            "tuning_offset" => {
                p.tuning_offset = small(v, k).map_err(at)?;
                if !matches!(p.tuning_offset, 1 | 5) {
                    return Err(at("tuning_offset: 1 or 5".into()));
                }
                seen[1] = true;
            }
            "other_word" => {
                p.other_word = small(v, k).map_err(at)?;
                seen[2] = true;
            }
            "word19" => {
                p.word19 = small(v, k).map_err(at)?;
                seen[3] = true;
            }
            "rate" => {
                let mut it = v.split_whitespace();
                let mut f = RateFrame { ksps: small(it.next().unwrap_or(""), "rate").map_err(at)?, ..Default::default() };
                f.index = rate_index(f.ksps).ok_or_else(|| at(format!("rate {}: one of 48, 96, 192, 384 kS/s (B6.7)", f.ksps)))?;
                let mut have = [true, false, false];
                for kv in it {
                    let (a, b) = kv.split_once('=').ok_or_else(|| at(format!("{kv}: expected NAME=VALUE")))?;
                    match a {
                        "index" => {
                            let i: u8 = small(b, a).map_err(at)?;
                            if i != f.index {
                                return Err(at(format!("index={i} does not match rate {} (frame byte 23: {} for {} kS/s)", f.ksps, f.index, f.ksps)));
                            }
                        }
                        "byte0" => (f.byte0, have[1]) = (small(b, a).map_err(at)?, true),
                        "bytes9_18" => {
                            let bytes: Result<Vec<u8>, _> = (0..b.len()).step_by(2).map(|i| u8::from_str_radix(b.get(i..i + 2).unwrap_or("x"), 16)).collect();
                            f.bytes9_18 = bytes.ok().and_then(|v| v.try_into().ok()).ok_or_else(|| at("bytes9_18: 20 hex digits".into()))?;
                            have[2] = true;
                        }
                        _ => return Err(at(format!("{a}: unknown (index, byte0, bytes9_18)"))),
                    }
                }
                if have != [true; 3] {
                    return Err(at("rate needs byte0= and bytes9_18=".into()));
                }
                if p.rates.iter().any(|r| r.ksps == f.ksps) {
                    return Err(at(format!("rate {} given twice", f.ksps)));
                }
                p.rates.push(f);
            }
            _ => return Err(at(format!("{k}: unknown key"))),
        }
    }
    if seen != [true; 4] {
        return Err("flags, tuning_offset, other_word and word19 are all needed".into());
    }
    if p.rates.is_empty() {
        return Err("no rate: a rate without a captured frame is not offered".into());
    }
    Ok(p)
}

/// The entry value of Table P-1.
pub fn encode(p: &Params) -> Vec<u8> {
    let mut v = vec![p.flags, p.tuning_offset];
    v.extend(p.other_word.to_be_bytes());
    v.extend(p.word19.to_be_bytes());
    for r in &p.rates {
        v.push(r.index);
        v.push(r.byte0);
        v.extend(r.bytes9_18);
    }
    v
}

/// What was measured at one rate: the tone at f0 + delta and at f0 - delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateResult {
    pub ksps: u16,
    pub upper: Tone,
    pub lower: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub pass: bool,
    pub lines: Vec<String>,
}

/// How far the forward-power word may rise above its idle maximum while the frame is written
/// before 1.2-a fails, in counts (ctl's choice: the 4-count spread of 2.2-b).
pub const RF_IDLE_COUNTS: u16 = 4;

/// Protocol 1.2-a, "writing the frame keys nothing": the forward-power word of the High
/// Priority status before DDC0 runs (idle) and while the frames are written at every rate, the
/// `TX_STATE` pushes, and the operator's wattmeter if one is logged (its highest reading during
/// the run, against the limit given for `P_rf_off`, pending P-RF-3).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RfWatch {
    /// The forward word is filled (record `status_fill` bit 5, B4.8).
    pub filled: bool,
    pub idle: Stats,
    pub run: Stats,
    pub keyed_seen: bool,
    /// (highest forward reading, limit), in mW.
    pub meter: Option<(f64, f64)>,
}

/// 1.2-a: pass, and the line that says why.
pub fn check_rf(rf: &RfWatch) -> (bool, String) {
    let mut why = Vec::new();
    let mut pass = !rf.keyed_seen;
    if rf.keyed_seen {
        why.push("TX_STATE showed keyed".to_string());
    }
    let words = match (rf.filled, rf.idle.n, rf.run.n) {
        (false, _, _) => None,
        (true, 0, _) | (true, _, 0) => Some((false, format!("forward word: {} idle and {} run status packets, too few to judge", rf.idle.n, rf.run.n))),
        (true, _, _) => {
            let ok = rf.run.max <= rf.idle.max.saturating_add(RF_IDLE_COUNTS);
            Some((ok, format!("forward word idle {}..{}, while the frames were written {}..{} (at most {} above idle)", rf.idle.min, rf.idle.max, rf.run.min, rf.run.max, RF_IDLE_COUNTS)))
        }
    };
    match (&words, rf.meter) {
        (None, None) => {
            pass = false;
            why.push("the forward word is not filled (status_fill) and no wattmeter was logged: give --meter".into());
        }
        _ => {
            if let Some((ok, w)) = &words {
                pass &= ok;
                why.push(w.clone());
            }
            if let Some((m, lim)) = rf.meter {
                pass &= m <= lim;
                why.push(format!("wattmeter at most {m} mW (limit {lim} mW)"));
            }
        }
    }
    (pass, format!("1.2-a writing the frame keys nothing: {} {}", why.join("; "), if pass { "ok" } else { "FAIL" }))
}

/// T-B6-28 against the results: offsets, images, the level spread over the rates, and that
/// writing the frame keyed nothing (1.2-a).
pub fn evaluate(results: &[RateResult], f0_hz: u64, delta_hz: f64, rf: &RfWatch) -> Verdict {
    let mut lines = Vec::new();
    let mut pass = !results.is_empty();
    let up_hz = f0_hz as f64 + delta_hz;
    let down_hz = f0_hz as f64 - delta_hz;
    for r in results {
        let ok_up = spectrum::offset_ok(r.upper.offset_hz, delta_hz, up_hz);
        let ok_down = spectrum::offset_ok(r.lower.offset_hz, -delta_hz, down_hz);
        let ok_img = r.upper.image_db >= spectrum::IMAGE_MIN_DB && r.lower.image_db >= spectrum::IMAGE_MIN_DB;
        pass &= ok_up && ok_down && ok_img;
        lines.push(format!(
            "{:>4} ksps  +delta at {:+.1} Hz {}  -delta at {:+.1} Hz {}  images {:.1} / {:.1} dB {}  level {:.2} dBFS",
            r.ksps,
            r.upper.offset_hz,
            if ok_up { "ok" } else { "FAIL" },
            r.lower.offset_hz,
            if ok_down { "ok" } else { "FAIL" },
            r.upper.image_db,
            r.lower.image_db,
            if ok_img { "ok" } else { "FAIL" },
            r.upper.level_dbfs
        ));
    }
    if let (Some(lo), Some(hi)) = (
        results.iter().map(|r| r.upper.level_dbfs).reduce(f64::min),
        results.iter().map(|r| r.upper.level_dbfs).reduce(f64::max),
    ) {
        let ok = hi - lo <= spectrum::LEVEL_SPREAD_DB;
        pass &= ok;
        lines.push(format!("1.2-d level spread over the rates {:.2} dB {}", hi - lo, if ok { "ok" } else { "FAIL (more than 1 dB)" }));
    }
    let (rf_ok, rf_line) = check_rf(rf);
    pass &= rf_ok;
    lines.push(rf_line);
    lines.push(if pass { "T-B6-28 on this run: PASS".into() } else { "T-B6-28 on this run: FAIL".into() });
    Verdict { pass, lines }
}

/// The columns of a result line (the first five are what `compare` reads).
pub const RESULT_COLUMNS: [&str; 7] = ["ksps", "upper_offset_hz", "upper_level_dbfs", "lower_offset_hz", "lower_level_dbfs", "upper_image_db", "lower_image_db"];

/// One line per rate, for the result file and the repeat after a power cycle. f0, delta and
/// the verdict lines follow as comments (`# f0_hz=...`, `# 1.2-a ...`), for the P-RX-2 data
/// file.
pub fn result_text(results: &[RateResult], f0_hz: u64, delta_hz: f64, verdict: &[String]) -> String {
    let mut s = format!("# {}\n# f0_hz={f0_hz} delta_hz={delta_hz}\n", RESULT_COLUMNS.join(" "));
    for l in verdict {
        let _ = writeln!(s, "# {l}");
    }
    for r in results {
        let _ = writeln!(s, "{} {:.3} {:.3} {:.3} {:.3} {:.1} {:.1}", r.ksps, r.upper.offset_hz, r.upper.level_dbfs, r.lower.offset_hz, r.lower.level_dbfs, r.upper.image_db, r.lower.image_db);
    }
    s
}

/// The repeat after a power cycle: the same rates, levels within 1 dB, offsets within 10 Hz.
pub fn compare(previous: &str, now: &[RateResult]) -> Result<Vec<String>, Vec<String>> {
    let mut lines = Vec::new();
    let mut ok = true;
    for line in previous.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<f64> = line.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        // Five fields in a result file written before the images were added, seven since.
        if f.len() != 5 && f.len() != RESULT_COLUMNS.len() {
            return Err(vec![format!("{line}: not a result line")]);
        }
        let Some(r) = now.iter().find(|r| r.ksps as f64 == f[0]) else {
            ok = false;
            lines.push(format!("{} ksps: in the earlier run, not in this one", f[0]));
            continue;
        };
        let d_lvl = (r.upper.level_dbfs - f[2]).abs().max((r.lower.level_dbfs - f[4]).abs());
        let d_off = (r.upper.offset_hz - f[1]).abs().max((r.lower.offset_hz - f[3]).abs());
        let good = d_lvl <= spectrum::LEVEL_SPREAD_DB && d_off <= 10.0;
        ok &= good;
        lines.push(format!("{} ksps: level within {d_lvl:.2} dB, offset within {d_off:.1} Hz of the earlier run {}", r.ksps, if good { "ok" } else { "FAIL" }));
    }
    if ok { Ok(lines) } else { Err(lines) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "flags = 3\ntuning_offset = 5  # DDC0\nother_word = 0x01020304\nword19 = 7\n\
        rate = 48 byte0=0x11 bytes9_18=000102030405060708ff\nrate = 96 index=2 byte0=0 bytes9_18=00000000000000000000\n";

    #[test]
    fn rate_indices_are_frame_byte_23() {
        assert_eq!(rate_index(48), Some(3), "48 kS/s is index 3");
        assert_eq!(rate_index(96), Some(2));
        assert_eq!(rate_index(192), Some(1));
        assert_eq!(rate_index(384), Some(0));
        assert_eq!(rate_index(768), None);
    }

    #[test]
    fn params_and_encoding() {
        let p = parse_params(FILE).unwrap();
        assert_eq!((p.flags, p.tuning_offset, p.rates.len()), (3, 5, 2));
        let e = encode(&p);
        assert_eq!(&e[..10], &[3, 5, 1, 2, 3, 4, 0, 0, 0, 7]);
        // 48 kS/s is rate index 3 (frame byte 23, Table P-1), 96 kS/s index 2.
        assert_eq!(&e[10..22], &[3, 0x11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 0xff]);
        assert_eq!(e[22], 2);
        assert_eq!(e.len(), 10 + 2 * 12);
    }

    #[test]
    fn bad_params() {
        for (bad, why) in [
            (FILE.replace("tuning_offset = 5", "tuning_offset = 2"), "1 or 5"),
            (FILE.replace("flags = 3", "flags = 4"), "bits 0 and 1"),
            (FILE.replace("word19 = 7\n", ""), "all needed"),
            (FILE.replace("rate = 96 index=2", "rate = 48"), "twice"),
            (FILE.replace("index=2", "index=1"), "does not match rate 96"),
            (FILE.replace("rate = 96", "rate = 768"), "one of 48, 96, 192, 384"),
            (FILE.replace("bytes9_18=000102030405060708ff", "bytes9_18=0001"), "20 hex"),
            ("flags=0\ntuning_offset=1\nother_word=0\nword19=0\n".to_string(), "no rate"),
        ] {
            let e = parse_params(&bad).unwrap_err();
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    fn words(v: &[u16]) -> Stats {
        let mut s = Stats::default();
        v.iter().for_each(|x| s.add(*x));
        s
    }

    /// Forward word idle at 10..12, and so while the frames are written.
    fn quiet() -> RfWatch {
        RfWatch { filled: true, idle: words(&[10, 12, 11]), run: words(&[11, 12, 10]), keyed_seen: false, meter: None }
    }

    #[test]
    fn writing_the_frame_keys_nothing() {
        let (ok, line) = check_rf(&quiet());
        assert!(ok && line.starts_with("1.2-a ") && line.ends_with(" ok"), "{line}");
        assert!(check_rf(&RfWatch { run: words(&[11, 16]), ..quiet() }).0, "4 above idle is still idle");
        let (ok, line) = check_rf(&RfWatch { run: words(&[11, 17]), ..quiet() });
        assert!(!ok && line.contains("while the frames were written 11..17"), "{line}");
        assert!(!check_rf(&RfWatch { run: Stats::default(), ..quiet() }).0, "no status packets");
        // Not filled: only the wattmeter can judge.
        let (ok, line) = check_rf(&RfWatch { filled: false, ..quiet() });
        assert!(!ok && line.contains("give --meter"), "{line}");
        assert!(check_rf(&RfWatch { filled: false, meter: Some((0.5, 1.0)), ..quiet() }).0);
        assert!(!check_rf(&RfWatch { filled: false, meter: Some((2.0, 1.0)), ..quiet() }).0);
        assert!(!check_rf(&RfWatch { meter: Some((2.0, 1.0)), ..quiet() }).0, "both judged when both logged");
    }

    fn tone(off: f64, lvl: f64, img: f64) -> Tone {
        Tone { offset_hz: off, level_dbfs: lvl, image_db: img }
    }

    #[test]
    fn verdicts() {
        let good = [
            RateResult { ksps: 48, upper: tone(1000.5, -20.0, 45.0), lower: tone(-999.0, -20.1, 44.0) },
            RateResult { ksps: 96, upper: tone(1001.0, -20.6, 41.0), lower: tone(-1000.2, -20.5, 40.0) },
        ];
        assert!(evaluate(&good, 14_000_000, 1000.0, &quiet()).pass);
        assert!(!evaluate(&good, 14_000_000, 1000.0, &RfWatch { keyed_seen: true, ..quiet() }).pass, "keyed");
        let mut img = good;
        img[1].lower.image_db = 29.0;
        assert!(!evaluate(&img, 14_000_000, 1000.0, &quiet()).pass);
        let mut inv = good;
        inv[0].upper.offset_hz = -1000.0;
        assert!(!evaluate(&inv, 14_000_000, 1000.0, &quiet()).pass, "spectrum inverted");
        let mut lvl = good;
        lvl[1].upper.level_dbfs = -21.2;
        assert!(!evaluate(&lvl, 14_000_000, 1000.0, &quiet()).pass, "1.2 dB spread");
        assert!(!evaluate(&[], 14_000_000, 1000.0, &quiet()).pass);
        // The repeat after a power cycle.
        let text = result_text(&good, 14_000_000, 1000.0, &["1.2-a ok".to_string()]);
        assert!(text.contains("\n# f0_hz=14000000 delta_hz=1000\n# 1.2-a ok\n"), "{text}");
        assert!(text.contains("\n48 1000.500 -20.000 -999.000 -20.100 45.0 44.0\n"), "{text}");
        // A result file of five columns (before the images) still compares.
        assert!(compare("48 1000.5 -20 -999 -20.1\n96 1001 -20.6 -1000.2 -20.5\n", &good).is_ok());
        assert!(compare(&text, &good).is_ok());
        assert!(compare(&text, &lvl).is_ok(), "0.6 dB from the earlier run");
        let mut moved = good;
        moved[0].lower.level_dbfs = -21.5;
        assert!(compare(&text, &moved).is_err(), "1.4 dB from the earlier run");
        assert!(compare(&text, &good[..1]).is_err(), "a rate missing");
    }
}
