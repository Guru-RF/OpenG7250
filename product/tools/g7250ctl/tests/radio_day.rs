// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The radio-day rehearsal: the measure commands in the order of measurement-protocols.md 0.1,
//! through the binary, against the bench fake (tests/common/bench.rs), with the operator's
//! inputs typed at the prompts: the supply step (2.2), the P-RX-2 confirmation twice (1.2) and
//! its data file (1.3), the keyed sweeps (2.3, 2.4-cw, 2.4-two_tone, 2.5 at 25 and 100 ohm, 6.2
//! twice), then the P-SEN-1 and P-PWR-1 data files. Every data file must come out with verdict
//! "pass".
//!
//! At the end, `report day` packs the folder (the data files in, the secret file out).
//!
//! `G7250_RADIO_DAY_DIR=DIR cargo test --test radio_day` keeps the day's files in DIR (a new
//! folder) and its archive beside it; without it they go to a temporary folder that is removed.

mod common;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::bench::{bench_fake, power_mw, reflected_mw, Bench, BenchFake, SECRET};

/// One command, run as the operator runs it: stdin typed at the prompts, stderr watched.
struct Operator {
    child: Child,
    err: Arc<Mutex<String>>,
    out: Arc<Mutex<String>>,
    seen: usize,
    what: String,
}

fn pump(mut r: impl Read + Send + 'static, into: Arc<Mutex<String>>) {
    thread::spawn(move || {
        let mut b = [0u8; 4096];
        while let Ok(n) = r.read(&mut b) {
            if n == 0 {
                break;
            }
            into.lock().unwrap().push_str(&String::from_utf8_lossy(&b[..n]));
        }
    });
}

impl Operator {
    fn start(dir: &Path, args: &[String]) -> Operator {
        let mut child = Command::new(env!("CARGO_BIN_EXE_g7250ctl")).current_dir(dir).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (err, out) = (Arc::new(Mutex::new(String::new())), Arc::new(Mutex::new(String::new())));
        pump(child.stderr.take().unwrap(), err.clone());
        pump(child.stdout.take().unwrap(), out.clone());
        Operator { child, err, out, seen: 0, what: args[..2].join(" ") }
    }

    /// Wait for the next of `prompts` on stderr; the text since the last one, or None once
    /// the command has ended without another prompt.
    fn next(&mut self, prompts: &[&str]) -> Option<String> {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            {
                let e = self.err.lock().unwrap();
                let rest = &e[self.seen..];
                if let Some(at) = prompts.iter().filter_map(|p| rest.find(p).map(|i| i + p.len())).min() {
                    let t = rest[..at].to_string();
                    self.seen += at;
                    return Some(t);
                }
            }
            if self.child.try_wait().unwrap().is_some() {
                thread::sleep(Duration::from_millis(50));
                let e = self.err.lock().unwrap();
                if !prompts.iter().any(|p| e[self.seen..].contains(p)) {
                    return None;
                }
                continue;
            }
            assert!(Instant::now() < end, "{}: no prompt {prompts:?} within 30 s:\n{}", self.what, self.err.lock().unwrap());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn prompt(&mut self, p: &str) -> String {
        let what = self.what.clone();
        self.next(&[p]).unwrap_or_else(|| panic!("{what}: ended before \"{p}\":\n{}", self.err.lock().unwrap()))
    }

    fn typed(&mut self, line: &str) {
        let s = self.child.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
    }

    /// Close stdin, wait for the end; the exit code and stdout. A code other than 0 fails the
    /// rehearsal with everything the command printed.
    fn done(mut self) -> String {
        drop(self.child.stdin.take());
        let code = self.child.wait().unwrap().code();
        thread::sleep(Duration::from_millis(100));
        let (out, err) = (self.out.lock().unwrap().clone(), self.err.lock().unwrap().clone());
        assert_eq!(code, Some(0), "{}:\n{out}\n{err}", self.what);
        out
    }
}

struct Day {
    dir: PathBuf,
    fake: BenchFake,
}

impl Day {
    fn args(&self, cmd: &str, extra: &[&str]) -> Vec<String> {
        let mut a: Vec<String> = cmd.split(' ').map(String::from).collect();
        a.extend(["127.0.0.1".to_string(), "--port-offset".into(), self.fake.radio.offset.to_string()]);
        a.extend(extra.iter().map(|s| s.to_string()));
        a
    }

    fn run(&self, cmd: &str, extra: &[&str]) -> Operator {
        Operator::start(&self.dir, &self.args(cmd, extra))
    }

    fn bench(&self, f: impl FnOnce(&mut Bench)) {
        f(&mut self.fake.bench.lock().unwrap());
        // Let the next status packets show it.
        thread::sleep(Duration::from_millis(60));
    }

    /// One keyed sweep: at each wattmeter prompt, the reading of the step just keyed.
    fn sweep(&self, out: &str, section: &str, load: u32, drives: &[u8], two_tone: bool) {
        self.bench(|b| b.load_ohm = load);
        let drives: Vec<String> = drives.iter().map(|d| d.to_string()).collect();
        let mut extra = vec!["--out", out, "--key", "--power-limit-mw", "100000", "--meter", "--key-ms", "200", "--rest", "0", "--freq", "7100000", "--section", section, "--drive-cap", "255"];
        let load_s = load.to_string();
        extra.extend(["--load-ohm", &load_s]);
        if two_tone {
            extra.extend(["--signal", "two-tone"]);
        }
        for d in &drives {
            extra.extend(["--drive", d]);
        }
        let mut op = self.run("measure pwr", &extra);
        let (thermometer, wattmeter) = ("thermometer: the PA heat spreader before the first key, pa_C=VALUE, or q to stop> ", "wattmeter: fwd_mW=VALUE [rev_mW=VALUE] pa_C=VALUE, or q to stop> ");
        while let Some(text) = op.next(&[thermometer, wattmeter]) {
            if text.ends_with(thermometer) {
                op.typed("pa_C=24");
                continue;
            }
            let drive: u8 = text.rsplit(" drive ").next().and_then(|t| t.split(':').next()).and_then(|t| t.parse().ok()).unwrap_or_else(|| panic!("no step before the prompt: {text}"));
            let fwd = power_mw(drive);
            op.typed(&format!("fwd_mW={fwd:.0} rev_mW={:.1} pa_C=31", reflected_mw(fwd, load)));
        }
        let out = op.done();
        assert!(out.contains(&format!("{} steps written", drives.len())) && !out.contains("STOP"), "{out}");
    }
}

fn frame(ddc0: u32, b9: u8, idx: u8) -> String {
    let mut b = vec![0x11];
    b.extend(ddc0.to_be_bytes());
    b.extend(0x0300_0000u32.to_be_bytes());
    b.extend([b9; 10]);
    b.extend(7u32.to_be_bytes());
    b.push(idx);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn data_file(dir: &Path, parameter: &str) -> String {
    let names: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.file_name().unwrap().to_string_lossy().contains(&format!("-{parameter}-"))).collect();
    assert_eq!(names.len(), 1, "one {parameter} data file: {names:?}");
    std::fs::read_to_string(&names[0]).unwrap()
}

#[test]
fn a_radio_day_in_the_protocols_order_gives_every_data_file() {
    let (dir, keep) = match std::env::var_os("G7250_RADIO_DAY_DIR") {
        Some(d) => (PathBuf::from(d), true),
        None => (std::env::temp_dir().join(format!("g7250ctl-radio-day-{}", std::process::id())), false),
    };
    if !keep {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir(&dir).unwrap_or_else(|e| panic!("{}: {e} (a new folder)", dir.display()));
    let day = Day { dir: dir.clone(), fake: bench_fake(Bench::test_build()) };
    std::fs::write(dir.join("secret.txt"), SECRET.iter().map(|b| format!("{b:02x}")).collect::<String>() + "\n").unwrap();
    std::fs::write(dir.join("meta.txt"), "operator = rehearsal\nsupply_mV = 13800\nambient_mC = 21000\nequipment = dmm, fake, 1, -\nequipment = wattmeter, fake, 2, -\nequipment = generator, fake, 3, -\n").unwrap();

    // 2.2: the supply, no RF.
    let mut op = day.run("measure supply", &["--out", "supply.csv"]);
    for (i, mv) in [11_800u32, 12_500, 13_200, 13_800, 14_500, 15_200, 15_800].iter().enumerate() {
        op.prompt("point (LABEL supply_set_mV=V dmm_mV=V, empty to end)> ");
        day.bench(|b| b.supply_mv = *mv);
        op.typed(&format!("s{i} supply_set_mV={mv} dmm_mV={mv}"));
    }
    op.prompt("empty to end)> ");
    op.typed("");
    assert!(op.done().contains("7 supply points written"));
    day.bench(|b| b.supply_mv = 13_800);

    // 1.2: the candidate confirmed twice, the second run "after a power cycle".
    std::fs::write(
        dir.join("cand.txt"),
        "flags = 0\ntuning_offset = 1\nother_word = 0x03000000\nword19 = 7\nrate = 48 byte0=0x11 bytes9_18=a0a0a0a0a0a0a0a0a0a0\nrate = 96 byte0=0x11 bytes9_18=b0b0b0b0b0b0b0b0b0b0\n",
    )
    .unwrap();
    for (run, extra) in [(1, vec![]), (2, vec!["--compare", "rx-1.txt"])] {
        let (backup, result) = (format!("rx-backup-{run}.txt"), format!("rx-{run}.txt"));
        let mut args = vec!["--secret-file", "secret.txt", "--params", "cand.txt", "--f0", "14000000", "--samples", "4096", "--backup", &backup, "--result", &result, "--meter", "--rf-off-mw", "1"];
        args.extend(extra);
        let mut op = day.run("measure rx", &args);
        for _ in 0..4 {
            let t = op.prompt(" Hz, then press Enter> ");
            let hz: u64 = t.trim_end_matches(" Hz, then press Enter> ").rsplit("= ").next().and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{t}"));
            day.bench(|b| b.generator = Some((hz, -73.0)));
            op.typed("");
        }
        op.prompt("fwd_mW=VALUE> ");
        day.bench(|b| b.generator = None);
        op.typed("fwd_mW=0");
        let out = op.done();
        assert!(out.contains("T-B6-28 on this run: PASS") && out.contains("the stored calibration set is unchanged"), "{out}");
    }

    // 1.1: the logic capture (not a g7250ctl step), then the P-RX-2 data file.
    let mut cap = "capture_time,rate_ksps,freq_Hz,settings,frame_hex\n".to_string();
    for (k, idx, b9) in [(48u16, 3u8, 0xa0u8), (96, 2, 0xb0)] {
        for (hz, w) in [(1_850_000u64, 0x0100_0000u32), (50_100_000, 0x2000_0000)] {
            cap += &format!("1797328800,{k},{hz},default,{}\n", frame(w, b9, idx));
        }
    }
    cap += &format!("1797328900,48,1850000,attenuator 10 dB,{}\n", frame(0x0100_0000, 0xa0, 3));
    std::fs::write(dir.join("capture.csv"), cap).unwrap();
    let out = day.run("measure rx1-file", &["--meta", "meta.txt", "--params", "cand.txt", "--capture", "capture.csv", "--run1", "rx-1.txt", "--run2", "rx-2.txt", "--out-dir", "."]).done();
    assert!(out.contains("verdict pass"), "{out}");

    // The keyed sweeps (2.3, 2.4, 2.5, 6.2).
    day.sweep("pwr-2.3.csv", "2.3", 50, &[20, 40, 60, 80, 100], false);
    day.sweep("pwr-2.4-cw.csv", "2.4-cw", 50, &[20, 50], false);
    day.sweep("pwr-2.4-two_tone.csv", "2.4-two_tone", 50, &[20, 50], true);
    day.sweep("pwr-2.5-25.csv", "2.5", 25, &[20, 40], false);
    day.sweep("pwr-2.5-100.csv", "2.5", 100, &[20, 40], false);
    let drives: Vec<u8> = (0..=240).step_by(16).chain([255]).collect();
    day.sweep("pwr-6.2-a.csv", "6.2", 50, &drives, false);
    day.sweep("pwr-6.2-b.csv", "6.2", 50, &drives, false);

    // The data files of P-SEN-1 and P-PWR-1.
    let mut a = vec!["--meta", "meta.txt", "--supply", "supply.csv", "--n-divisor", "4000", "--coupler", "1", "--out-dir", "."];
    for f in ["pwr-2.3.csv", "pwr-2.4-cw.csv", "pwr-2.4-two_tone.csv", "pwr-2.5-25.csv", "pwr-2.5-100.csv"] {
        a.extend(["--power", f]);
    }
    let out = day.run("measure sen1-file", &a).done();
    assert!(out.contains("verdict pass"), "{out}");
    let out = day.run("measure pwr1-file", &["--meta", "meta.txt", "--sweep", "pwr-6.2-a.csv", "--sweep", "pwr-6.2-b.csv", "--out-dir", "."]).done();
    assert!(out.contains("verdict pass"), "{out}");
    // Each keyed sweep left its words file; both data files again with a longer settle (as
    // protocol 3 may ask), from those files, with no new keying.
    for f in ["pwr-2.3", "pwr-2.4-cw", "pwr-2.4-two_tone", "pwr-2.5-25", "pwr-2.5-100", "pwr-6.2-a", "pwr-6.2-b"] {
        assert!(dir.join(format!("{f}.words.csv")).exists(), "{f}");
    }
    std::fs::create_dir(dir.join("settle-100")).unwrap();
    a.retain(|x| *x != "." && *x != "--out-dir");
    a.extend(["--out-dir", "settle-100", "--settle-ms", "100"]);
    let out = day.run("measure sen1-file", &a).done();
    assert!(out.contains("verdict pass"), "{out}");
    let out = day.run("measure pwr1-file", &["--meta", "meta.txt", "--sweep", "pwr-6.2-a.csv", "--sweep", "pwr-6.2-b.csv", "--out-dir", "settle-100", "--settle-ms", "100"]).done();
    assert!(out.contains("verdict pass"), "{out}");
    let resettled = data_file(&dir.join("settle-100"), "P-SEN-1");
    assert!(resettled.contains("\"settle_ms\":100,"), "the readings name the settle");

    for p in ["P-RX-2", "P-SEN-1", "P-PWR-1"] {
        let j = data_file(&dir, p);
        assert!(j.contains("\"verdict\": \"pass\"") && j.contains("\"encoded\":"), "{p}: {j}");
        assert!(j.contains("\"unit\": {\"mac\":\"0200000000aa\",\"serial\":\"7250-0042\"}"), "{p}");
    }
    // Telemetry as fw/v2 gives it: only the registers tlm_desc names are read, and with
    // SENSOR_VALID 0 (P-SEN-1 not decoded) every value cell is empty, not 0.
    let sweep = std::fs::read_to_string(dir.join("pwr-2.3.csv")).unwrap();
    let header: Vec<&str> = sweep.lines().next().unwrap().split(',').collect();
    let row: Vec<&str> = sweep.lines().nth(1).unwrap().split(',').collect();
    let cell = |n: &str| row[header.iter().position(|h| *h == n).unwrap()];
    for n in ["tlm_pa_temp0", "tlm_pa_temp1", "tlm_pa_current", "tlm_supply_current", "tlm_swr"] {
        assert_eq!(cell(n), "", "{n}: {sweep}");
    }
    assert_eq!(cell("sensor_valid"), "0x00000000");
    let sen1 = data_file(&dir, "P-SEN-1");
    assert!(sen1.contains("\"detector_kind\":1,\"coupler\":1,\"filled\":11,\"n_divisor\":4000,\"supply_c\":"), "a peak detector: {sen1}");
    // The fitted constants are the bench's: c = 20, forward c1 = 2 √50, reverse c1 = 1.6 √50.
    let num = |k: &str| -> f64 { sen1.split(&format!("\"{k}\":")).nth(1).and_then(|t| t.split([',', '}']).next()).and_then(|t| t.parse().ok()).unwrap() };
    for (k, want) in [("supply_c", 20.0), ("fwd_c1", 2.0 * 50f64.sqrt()), ("rev_c1", 1.6 * 50f64.sqrt())] {
        assert!((num(k) / 1e6 - want).abs() < 1e-3 * want, "{k} {} against {want}", num(k));
    }

    // Every data file of the day passes measure check (0.5 and the value forms); a changed
    // value does not.
    let mut files: Vec<String> = Vec::new();
    for d in [dir.clone(), dir.join("settle-100")] {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "json") {
                files.push(p.to_string_lossy().into_owned());
            }
        }
    }
    assert_eq!(files.len(), 5, "{files:?}");
    let check = |files: &[String]| Command::new(env!("CARGO_BIN_EXE_g7250ctl")).arg("measure").arg("check").args(files).output().unwrap();
    let out = check(&files);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!((out.status.code(), text.matches(": ok\n").count()), (Some(0), 5), "{text}{}", String::from_utf8_lossy(&out.stderr));
    let bad_dir = std::env::temp_dir().join(format!("g7250ctl-radio-day-bad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&bad_dir);
    std::fs::create_dir(&bad_dir).unwrap();
    let sen1_path = files.iter().find(|f| f.contains("-P-SEN-1-") && !f.contains("settle-100")).unwrap();
    let bad = bad_dir.join(Path::new(sen1_path).file_name().unwrap());
    std::fs::write(&bad, std::fs::read_to_string(sen1_path).unwrap().replace("\"coupler\":1", "\"coupler\":2")).unwrap();
    let out = check(&[bad.to_string_lossy().into_owned()]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("encoded: does not follow from value"), "{text}");
    std::fs::remove_dir_all(&bad_dir).unwrap();

    // The day as one archive for spec (report day): the data files in, the secret out.
    let out = Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["report", "day"]).arg(&dir).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for p in ["P-RX-2    pass", "P-SEN-1   pass", "P-PWR-1   pass", "secret.txt: a secret or key file"] {
        assert!(text.contains(p), "{p}: {text}");
    }
    let tar = dir.with_file_name(format!("{}-day.tar", dir.file_name().unwrap().to_string_lossy()));
    assert!(!String::from_utf8_lossy(&std::fs::read(&tar).unwrap()).contains(&SECRET.iter().map(|b| format!("{b:02x}")).collect::<String>()), "no secret in the archive");
    if !keep {
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_file(&tar).unwrap();
    }
}

/// measure rx on the bench: the generator prompts answered, the candidate route of fw/v2.
fn rx_run(day: &Day, extra: &[&str]) -> (Option<i32>, String) {
    let mut args = vec!["--secret-file", "secret.txt", "--params", "cand.txt", "--f0", "14000000", "--samples", "4096"];
    args.extend(extra);
    let mut op = day.run("measure rx", &args);
    while let Some(t) = op.next(&[" Hz, then press Enter> "]) {
        let hz: u64 = t.trim_end_matches(" Hz, then press Enter> ").rsplit("= ").next().and_then(|v| v.parse().ok()).unwrap();
        day.bench(|b| b.generator = Some((hz, -73.0)));
        op.typed("");
    }
    drop(op.child.stdin.take());
    let code = op.child.wait().unwrap().code();
    thread::sleep(Duration::from_millis(100));
    let text = op.out.lock().unwrap().clone() + &op.err.lock().unwrap();
    (code, text)
}

/// `calibration status` on the bench's management port.
fn cal_status(day: &Day) -> String {
    let addr = format!("127.0.0.1:{}", 7251 + day.fake.radio.offset);
    Operator::start(&day.dir, &["calibration".to_string(), "status".into(), addr]).done()
}

fn rx_day(name: &str, bench: Bench) -> Day {
    let dir = std::env::temp_dir().join(format!("g7250ctl-rx-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("secret.txt"), SECRET.iter().map(|b| format!("{b:02x}")).collect::<String>() + "\n").unwrap();
    std::fs::write(dir.join("cand.txt"), "flags = 0\ntuning_offset = 1\nother_word = 0x03000000\nword19 = 7\nrate = 48 byte0=0x11 bytes9_18=a0a0a0a0a0a0a0a0a0a0\n").unwrap();
    Day { dir, fake: bench_fake(bench) }
}

#[test]
fn a_keyed_sweep_rehearsed_with_dry_run_keys_nothing_and_sets_no_flag() {
    // PLAN 26: the RUNBOOK's step 6 line with --dry-run added runs every check of the keyed
    // command, sends no SET_MEASUREMENT_FLAG (the bench does not know it: it would answer 16),
    // and writes rows of section "dry" with nothing keyed.
    let day = rx_day("dryrun", Bench::test_build());
    std::fs::write(day.dir.join("readings.txt"), "fwd_mW=0\nfwd_mW=0\n").unwrap();
    let args = [
        "--out", "s.csv", "--key", "--dry-run", "--measurement", "--power-limit-mw", "5000", "--drive-cap", "25", "--secret-file", "secret.txt", "--readings", "readings.txt",
        "--section", "6.2", "--freq", "7100000", "--drive", "10", "--drive", "25", "--key-ms", "200", "--rest", "0",
    ];
    let out = day.run("measure pwr", &args).done();
    assert!(out.contains("dry run of the keyed sweep, nothing keyed, no flag set"), "{out}");
    let csv = std::fs::read_to_string(day.dir.join("s.csv")).unwrap();
    let c = g7250ctl::measure::datafile::parse_csv(&csv).unwrap();
    assert_eq!(c.rows.len(), 2, "{csv}");
    for r in 0..c.rows.len() {
        assert_eq!(c.text(r, "section"), Some("dry"), "{csv}");
        assert_eq!(c.num(r, "keyed_ms"), Some(0.0), "{csv}");
    }
    assert!(!day.dir.join("s.words.csv").exists(), "no words file without a key");
    // The keyed command's own checks still apply: a drive above the drive cap is refused.
    let mut over = args.to_vec();
    over[1] = "s2.csv";
    let n = over.len();
    over[n - 5] = "26";
    let mut op = day.run("measure pwr", &over);
    drop(op.child.stdin.take());
    assert_eq!(op.child.wait().unwrap().code(), Some(2), "a usage refusal");
    // --dry-run belongs to --key.
    let mut op = day.run("measure pwr", &["--out", "s3.csv", "--dry-run", "--freq", "7100000", "--drive", "10"]);
    drop(op.child.stdin.take());
    assert_eq!(op.child.wait().unwrap().code(), Some(2));
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn protocol_5_keys_50_mhz_under_the_flag_only_with_its_confirmed_bit() {
    // 0128 (a): the record's 50 MHz entry is 0 W until P-PWR-2. Under --measurement in
    // --section 5 it keys at the flag's cap, and only with a passing P-RF-path file that confirms
    // its filter bit. Elsewhere the 0 W band stays closed.
    let day = rx_day("p50", Bench { band50: true, ..Bench::test_build() });
    std::fs::write(day.dir.join("readings.txt"), "fwd_mW=0\n").unwrap();
    std::fs::write(day.dir.join("not-rf-path.json"), "{\"parameter\": \"P-SEN-3\"}").unwrap();
    let run = |out: &str, section: &str, extra: &[&str]| {
        let mut args = vec![
            "--out", out, "--key", "--dry-run", "--measurement", "--power-limit-mw", "5000", "--drive-cap", "25", "--secret-file", "secret.txt", "--readings", "readings.txt",
            "--section", section, "--freq", "50100000", "--drive", "10", "--key-ms", "200", "--rest", "0",
        ];
        args.extend(extra);
        let mut op = day.run("measure pwr", &args);
        drop(op.child.stdin.take());
        let code = op.child.wait().unwrap().code();
        thread::sleep(Duration::from_millis(100));
        (code, op.out.lock().unwrap().clone() + &op.err.lock().unwrap())
    };
    let (code, text) = run("a.csv", "6.2", &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("the band maximum is 0 W in the record") && text.contains("0128"), "{text}");
    let (code, text) = run("b.csv", "5", &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("tx_band 1 (50 MHz) keys only with its TX filter bit confirmed by 0.7: give --rf-path FILE"), "{text}");
    let (code, text) = run("c.csv", "5", &["--rf-path", "not-rf-path.json"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("--rf-path not-rf-path.json: parameter \"P-SEN-3\", not P-RF-path"), "{text}");
    for f in ["a.csv", "b.csv", "c.csv"] {
        assert!(!day.dir.join(f).exists(), "{f}");
    }
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn a_step_1_log_runs_on_one_fixed_local_port() {
    // The second rehearsal (tb's model, 2026-12-06): sensors-log --label 4.1-B --local-port read
    // the stored set's bias codes on a second socket while the polling one held the port (exit 4).
    let day = rx_day("log41", Bench::test_build());
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let mut op = day.run("measure sensors-log", &["--out", "p-sen-3.csv", "--label", "4.1-0", "--seconds", "0.3", "--local-port", &port]);
    drop(op.child.stdin.take());
    let _ = op.child.wait().unwrap();
    thread::sleep(Duration::from_millis(100));
    let text = op.out.lock().unwrap().clone() + &op.err.lock().unwrap();
    assert!(!text.contains("cannot open a UDP socket"), "{text}");
    assert!(text.contains("bias codes in force (P-PWR-5): none in the stored set"), "{text}");
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn measure_rx_runs_on_one_fixed_local_port() {
    // The live run on emu's instance (2026-12-05, job mxaxqqff) gave --local-port: the record
    // request opened a second socket on the port the management client held (exit 4). Every
    // socket of the run now opens after the one before it closed.
    let day = rx_day("port", Bench::test_build());
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let (code, text) = rx_run(&day, &["--backup", "b1.txt", "--local-port", &port]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("cannot open a UDP socket") && text.contains("the stored calibration set is unchanged"), "{text}");
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn measure_rx_uses_the_candidate_route_and_keeps_only_a_pass() {
    // A product build answers the candidate with 48: nothing is written.
    let day = rx_day("product", Bench { product_build: true, ..Bench::test_build() });
    let (code, text) = rx_run(&day, &["--backup", "b1.txt"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("status 48: this build takes no P-RX-2 candidate") && text.contains("Nothing was written"), "{text}");
    assert!(cal_status(&day).contains("no calibration set"), "the stored set untouched");
    std::fs::remove_dir_all(&day.dir).unwrap();

    // A build that stores the candidate instead: the stored id changed, so the run stops and
    // names the backup (the reply's id, the payload's SHA-256 either way, cannot tell).
    let day = rx_day("stores", Bench { stores_candidate: true, ..Bench::test_build() });
    let (code, text) = rx_run(&day, &["--backup", "b1.txt"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("the radio stored the candidate as its calibration set instead of taking it into RAM") && text.contains("calibration restore"), "{text}");
    std::fs::remove_dir_all(&day.dir).unwrap();

    // The bus gate closed: the candidate is taken, DDC0 still not offered: stop before measuring.
    let day = rx_day("gate", Bench { gate_open: false, ..Bench::test_build() });
    let (code, text) = rx_run(&day, &["--backup", "b1.txt"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("candidate P-RX-2 taken") && text.contains("still not offered with the candidate taken: the FPGA bus gate is closed"), "{text}");
    std::fs::remove_dir_all(&day.dir).unwrap();

    // A pass without --keep leaves the store as it was; with --keep the stored set holds P-RX-2,
    // and then a closed gate is refused up front.
    // The radio counts the session as running 400 ms after its stop: --keep's write gets 57
    // first and is tried again.
    let day = rx_day("keep", Bench { session_end_ms: 400, ..Bench::test_build() });
    let (code, text) = rx_run(&day, &["--backup", "b1.txt"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("the stored calibration set is unchanged; the candidate stays in RAM"), "{text}");
    assert!(cal_status(&day).contains("no calibration set"));
    let (code, text) = rx_run(&day, &["--backup", "b2.txt", "--keep"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("candidate written into the stored calibration set (PASS, --keep)"), "{text}");
    let status = cal_status(&day);
    assert!(status.contains("P-RX-2"), "{status}");
    // A session end that takes longer than the retries: the pass is reported, the write failed.
    day.bench(|b| b.session_end_ms = 3_000);
    let (code, text) = rx_run(&day, &["--backup", "b2b.txt", "--keep"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("the run passed, but writing the stored set with the candidate failed") && text.contains("57"), "{text}");
    thread::sleep(Duration::from_millis(3_000));
    day.bench(|b| b.gate_open = false);
    let (code, text) = rx_run(&day, &["--backup", "b3.txt"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("although the stored set holds a P-RX-2: the FPGA bus gate is closed") && !day.dir.join("b3.txt").exists(), "refused before anything: {text}");
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn measure_pwr_keys_only_with_its_limits_in_force() {
    // The radio takes LIMIT_FWD_POWER up to 4 W: a keyed sweep asking 5 W is refused before the
    // arm, with the reject and the value in force; a dry run shows it and goes on.
    let day = rx_day("limits", Bench { fwd_limit_max_mw: 4_000, ..Bench::test_build() });
    let base = ["--freq", "7100000", "--drive", "10", "--power-limit-mw", "5000"];
    let mut keyed: Vec<&str> = vec!["--out", "k.csv", "--key", "--drive-cap", "25", "--meter", "--section", "2.3"];
    keyed.extend(base);
    let mut op = day.run("measure pwr", &keyed);
    assert!(op.next(&["thermometer:"]).is_none(), "nothing asked: refused before any key");
    drop(op.child.stdin.take());
    let code = op.child.wait().unwrap().code();
    thread::sleep(Duration::from_millis(100));
    let err = op.err.lock().unwrap().clone();
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("--key refused: LIMIT_FWD_POWER 5000 refused, LOOSER_LIMIT (in force: 4000"), "{err}");
    let mut dry: Vec<&str> = vec!["--out", "d.csv"];
    dry.extend(base);
    let out = day.run("measure pwr", &dry);
    let err = out.err.clone();
    let text = out.done();
    assert!(text.contains("1 steps written") && err.lock().unwrap().contains("a dry run: going on"), "{text}");
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn a_command_does_not_take_another_hosts_session() {
    let day = rx_day("owner", Bench { other_owner: true, ..Bench::test_build() });
    std::fs::write(day.dir.join("points.txt"), "s0 supply_set_mV=13800 dmm_mV=13800\n").unwrap();
    let op = day.run("measure supply", &["--out", "s.csv", "--points", "points.txt"]);
    let (err, mut child) = (op.err.clone(), op.child);
    let code = child.wait().unwrap().code();
    thread::sleep(Duration::from_millis(100));
    let err = err.lock().unwrap().clone();
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("a P2 session runs (owner 192.168.1.10:50000): end it first; starting one would take it over"), "{err}");
    std::fs::remove_dir_all(&day.dir).unwrap();
}

#[test]
fn a_radio_with_no_telemetry_descriptor_is_asked_sensor_valid_only() {
    // tlm_count 0: no telemetry register is present (B4.8), so only SENSOR_VALID is read.
    let day = rx_day("tlm0", Bench { tlm_count: 0, ..Bench::test_build() });
    std::fs::write(day.dir.join("points.txt"), "p1 supply_v=13.8\n").unwrap();
    day.run("measure sen", &["--out", "sen.csv", "--ref", "supply_v", "--window", "0.2", "--points", "points.txt"]).done();
    let asked = day.fake.asked.lock().unwrap().clone();
    assert!(asked.contains(&g7250ctl::p2::regs::SENSOR_VALID), "{asked:?}");
    assert!(!asked.iter().any(|a| (0x0300..=0x0306).contains(a)), "no telemetry register asked: {asked:?}");
    // With fw/v2's three descriptors, those three and SENSOR_VALID, and none of the others.
    let day2 = rx_day("tlm3", Bench::test_build());
    std::fs::write(day2.dir.join("points.txt"), "p1 supply_v=13.8\n").unwrap();
    day2.run("measure sen", &["--out", "sen.csv", "--ref", "supply_v", "--window", "0.2", "--points", "points.txt"]).done();
    let asked = day2.fake.asked.lock().unwrap().clone();
    assert!([0x0300, 0x0304, 0x0306].iter().all(|a| asked.contains(a)) && ![0x0301, 0x0302, 0x0303, 0x0305].iter().any(|a| asked.contains(a)), "{asked:?}");
    std::fs::remove_dir_all(&day.dir).unwrap();
    std::fs::remove_dir_all(&day2.dir).unwrap();
}
