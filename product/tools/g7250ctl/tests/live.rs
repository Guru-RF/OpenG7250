// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Integration tests against a live target: the reference model, emu's instance, or a radio.
//! They are `#[ignore]`, so `cargo test` never touches the network; run them with
//!
//! ```text
//! G7250_LIVE_HOST=127.0.0.1 G7250_LIVE_OFFSET=14000 [G7250_LIVE_LOCAL_PORT=40500] \
//!   [G7250_LIVE_SECRET_FILE=radio.secret] cargo test --test live -- --ignored --test-threads=1
//! ```
//!
//! `G7250_LIVE_OFFSET` is the distance of the mapped ports (radio port p at p + offset; 0 for a
//! radio). Nothing here keys: the arm is tried and its rejection checked, and the power sweep
//! is the dry run. The calibration test runs only with a secret file and restores the set.

use std::net::{IpAddr, UdpSocket};
use std::process::Command;
use std::time::{Duration, Instant};

use g7250ctl::measure::pwr::{self, Plan, Step};
use g7250ctl::p2::regs;
use g7250ctl::p2::packets::Signal;
use g7250ctl::p2::session::{self, Incoming, Radio, Session, Setup};

struct Live {
    radio: Radio,
    local_port: u16,
}

fn live() -> Option<Live> {
    let host = std::env::var("G7250_LIVE_HOST").ok()?;
    let ip: IpAddr = host.parse().expect("G7250_LIVE_HOST: an IP address");
    let offset = std::env::var("G7250_LIVE_OFFSET").map(|v| v.parse().expect("G7250_LIVE_OFFSET")).unwrap_or(0);
    let local_port = std::env::var("G7250_LIVE_LOCAL_PORT").map(|v| v.parse().expect("G7250_LIVE_LOCAL_PORT")).unwrap_or(0);
    Some(Live { radio: Radio { ip, offset }, local_port })
}

/// One live case at a time, also without `--test-threads=1`: two sessions from one host would end
/// each other's (a stop is a stop, whoever sends it), and two cases on one local port would fight
/// over it.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

macro_rules! need_live {
    () => {
        match live() {
            // The guard lives as long as the case's binding: `let (l, _one) = need_live!();`.
            Some(l) => (l, ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())),
            None => {
                eprintln!("G7250_LIVE_HOST not set: skipped");
                return;
            }
        }
    };
}

fn sock(l: &Live) -> UdpSocket {
    g7250ctl::transport::bind(l.local_port).unwrap()
}

/// The binary with the target's local port.
fn ctl(l: &Live, args: &[&str]) -> (i32, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_g7250ctl"));
    if l.local_port != 0 {
        c.args(["--local-port", &l.local_port.to_string()]);
    }
    let out = c.args(args).output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
#[ignore]
fn p2_discovery_finds_board_200() {
    let (l, _one) = need_live!();
    let (code, text) = ctl(&l, &["discover", "--p2", "--broadcast", &l.radio.ip.to_string(), "--p2-port", &l.radio.addr(1024).port().to_string()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("board 200 (G7250)"), "{text}");
}

#[test]
#[ignore]
fn capability_record_reads() {
    let (l, _one) = need_live!();
    let (code, text) = ctl(&l, &["caps", &l.radio.addr(7250).to_string()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("cap_magic") && text.contains("tx_band[0]"), "{text}");
}

#[test]
#[ignore]
fn registers_read_without_a_session() {
    let (l, _one) = need_live!();
    let got = session::read_registers(&sock(&l), l.radio, &[regs::STREAM_STATUS, regs::LINK_STATUS, regs::WATCHDOG_STATE, regs::SENSOR_VALID], Duration::from_secs(2)).unwrap();
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(got[&regs::LINK_STATUS] & 0xFFFF, 100, "100 Mbit/s");
}

/// How a session went, from this host's side: the times of the status packets from the moment
/// `start` returned (the run packet sent), whether a takeover notice came, and when the stop went.
struct Timeline {
    status_ms: Vec<u64>,
    taken_over: bool,
    stop_ms: u64,
}

impl Timeline {
    /// One line: the count, the first and last status packet, the longest gap, who ended it.
    fn text(&self) -> String {
        let gap = self.status_ms.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0);
        let ended = if self.taken_over { "a takeover notice came (another host's session)" } else { "ended by this host's stop" };
        match (self.status_ms.first(), self.status_ms.last()) {
            (Some(a), Some(b)) => format!(
                "{} status packets: the first {a} ms after the run packet, the last at {b} ms, the longest gap {gap} ms; {ended} at {} ms",
                self.status_ms.len(),
                self.stop_ms
            ),
            _ => format!("no status packet; {ended} at {} ms", self.stop_ms),
        }
    }
}

/// A receive-only session; returns the register pushes in arrival order, the status count,
/// `WATCHDOG_STATE` read inside the session (B8.4a; it is pushed only on change, Table B8-2), and
/// the session's timeline.
fn session_with_gap(l: &Live, gap: Duration, run_for: Duration) -> (Vec<(u16, u32)>, u32, Option<u32>, Timeline) {
    let mut s = Session::new(sock(l), l.radio);
    s.setup_gap = gap;
    s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 7_100_000 }).unwrap();
    let t0 = Instant::now();
    let (mut pushes, mut status_ms) = (Vec::new(), Vec::new());
    s.pump(t0 + run_for, &mut |i| match i {
        Incoming::Registers(p) => pushes.extend(p.iter().copied()),
        Incoming::HpStatus(_) => status_ms.push(t0.elapsed().as_millis() as u64),
        _ => {}
    })
    .unwrap();
    let w = s.read_ro(&[regs::WATCHDOG_STATE], Duration::from_millis(600)).unwrap().get(&regs::WATCHDOG_STATE).copied();
    let taken_over = s.taken_over();
    let stop_ms = t0.elapsed().as_millis() as u64;
    s.stop().unwrap();
    let hp = status_ms.len() as u32;
    (pushes, hp, w, Timeline { status_ms, taken_over, stop_ms })
}

#[test]
#[ignore]
fn a_session_runs_with_status_record_and_token() {
    let (l, _one) = need_live!();
    // B4.4 item 2: no unasked record to a destination that got one less than 1 s before, and
    // the tests before this one sent records to the same port.
    std::thread::sleep(Duration::from_millis(1100));
    let run = || session_with_gap(&l, Duration::from_millis(50), Duration::from_secs(2));
    // Every run prints its timeline, so a short count shows whether the radio started late or
    // the session ended early (PLAN 27: 6 to 11 in 2 s now and then on emu's instance).
    let (mut pushes, mut hp, mut w, t) = run();
    eprintln!("session: {}; {}", t.text(), g7250ctl::hostload::text());
    // A rate outside 30-50 is repeated once before it counts (RUNBOOK; a busy host slows it).
    if !(30..=50).contains(&hp) {
        eprintln!("{hp} status packets in 2 s: repeating once");
        std::thread::sleep(Duration::from_millis(1100));
        let t;
        (pushes, hp, w, t) = run();
        eprintln!("session (repeat): {}; {}", t.text(), g7250ctl::hostload::text());
    }
    assert!((30..=50).contains(&hp), "{hp} status packets in 2 s (50 ms, B9.4), twice; {}", g7250ctl::hostload::text());
    assert!(pushes.iter().any(|p| p.0 == 0x0000 && p.1 == 0x4737_3235), "the record, unasked (B4.4)");
    assert!(pushes.iter().any(|p| p.0 == regs::TX_ARM_TOKEN && p.1 != 0), "TX_ARM_TOKEN (B10.2)");
    assert_eq!(w, Some(3), "written 1, effective 1 (B5.6)");
}

/// Backlog 5: the set-up packets and the run bit back to back. B5.1a: the set-up counts however
/// it arrives, so `WATCHDOG_STATE` reads 3 in every run once the session runs.
#[test]
#[ignore]
fn watchdog_state_is_written_without_a_setup_gap() {
    let (l, _one) = need_live!();
    let mut seen = Vec::new();
    for _ in 0..5 {
        let (_, _, w, _) = session_with_gap(&l, Duration::ZERO, Duration::from_millis(400));
        seen.push(w);
        std::thread::sleep(Duration::from_millis(300));
    }
    assert!(seen.iter().all(|w| *w == Some(3)), "WATCHDOG_STATE per run: {seen:?}");
}

#[test]
#[ignore]
fn the_arm_is_rejected_on_an_uncalibrated_target() {
    let (l, _one) = need_live!();
    let mut s = Session::new(sock(&l), l.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let r = s.arm(4, Duration::from_secs(1)).unwrap();
    s.stop().unwrap();
    assert!(!r.armed);
    let why = regs::arm_reject(r.reject_reason());
    assert!(matches!(why, "NOT_CALIBRATED" | "IN_FAULT"), "{why}");
}

#[test]
#[ignore]
fn the_power_sweep_dry_run_keys_nothing() {
    let (l, _one) = need_live!();
    let mut s = Session::new(sock(&l), l.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    let steps = [Step { duc_hz: 7_100_000, drive: 0 }, Step { duc_hz: 7_100_000, drive: 64 }];
    let bands = [pwr::Band { start_hz: 7_000_000, stop_hz: 7_300_000, max_mw: 100_000 }];
    let plan = Plan { steps: &steps, key_for: Duration::from_millis(100), amplitude: 0.1, window: Duration::from_millis(500), rest: Duration::ZERO, section: "dry", load_ohm: 50, bands: &bands, power_limit_mw: None, signal: Signal::Cw };
    let mut out = Vec::new();
    let sum = pwr::run(&mut s, &plan, None, None, &mut out, None, &mut |_| {}).unwrap();
    assert_eq!((sum.rows, sum.keyed_steps), (2, 0), "{sum:?}");
    s.stop().unwrap();
    let text = String::from_utf8(out).unwrap();
    let header = pwr::csv_header();
    let col = |name: &str| header.split(',').position(|h| h == name).unwrap();
    for row in text.lines() {
        let f: Vec<&str> = row.split(',').collect();
        assert_eq!(f[col("keyed_ms")], "0", "keyed_ms: {row}");
        let tx_state = u32::from_str_radix(f[col("tx_state")].trim_start_matches("0x"), 16).unwrap();
        assert_eq!(tx_state & 1, 0, "TX_STATE not keyed: {row}");
    }
}

#[test]
#[ignore]
fn measure_rx_leaves_the_stored_set_unchanged() {
    let (l, _one) = need_live!();
    let Ok(secret) = std::env::var("G7250_LIVE_SECRET_FILE") else {
        eprintln!("G7250_LIVE_SECRET_FILE not set: skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("g7250ctl-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let params = dir.join("params.txt");
    std::fs::write(&params, "flags = 0\ntuning_offset = 1\nother_word = 0\nword19 = 0\nrate = 48 byte0=0 bytes9_18=00000000000000000000\n").unwrap();
    let mgmt = l.radio.addr(7251).to_string();
    let before = ctl(&l, &["calibration", "get", &mgmt]);
    let backup = dir.join("backup.txt");
    let (code, text) = ctl(
        &l,
        &[
            "measure", "rx", &l.radio.ip.to_string(), "--port-offset", &l.radio.offset.to_string(), "--secret-file", &secret,
            "--params", params.to_str().unwrap(), "--f0", "7100000", "--backup", backup.to_str().unwrap(),
        ],
    );
    let after = ctl(&l, &["calibration", "get", &mgmt]);
    let _ = std::fs::remove_dir_all(&dir);
    // A product build refuses the candidate (48); a test build takes it into RAM, and on fw/v2's
    // closed bus gate the run stops there. Either way the stored set is the same as before.
    assert!(text.contains("this build takes no P-RX-2 candidate") || text.contains("the FPGA bus gate is closed") || text.contains("the stored calibration set is unchanged"), "{code}: {text}");
    assert_eq!(before, after, "the stored set is the same before and after");
}

/// GET_STATS counters by name, from the management port (a second local port: the session
/// holds the first).
fn stats(l: &Live) -> std::collections::BTreeMap<String, u64> {
    let port = if l.local_port == 0 { 0 } else { l.local_port + 1 };
    let mut c = g7250ctl::transport::Client::on_port(port).unwrap();
    let a = g7250ctl::reads::call(&mut c, l.radio.addr(7251), g7250_proto::mgmt::Command::GetStats, &[]).unwrap();
    g7250_proto::mgmt::payload::stats(&a.payload).map_while(Result::ok).map(|(n, v)| (String::from_utf8_lossy(n).into_owned(), v)).collect()
}

/// B11.6a on the target: numbered packets engage numbered mode; a copy with an old number is
/// discarded and counted (`hp_stale`); the fifth not-newer packet in a row resynchronises
/// (`hp_resync`) and is acted on, not discarded. The copies carry the state in force (PTT 0).
///
/// The copies are paced `COPY_GAP` apart, and the session sends nothing else while they go out
/// (no `pump`, so no keepalive): the radio's socket for port 1027 holds two High Priority
/// datagrams and is emptied every few ms, so a burst of more than two is lost before the
/// firmware counts it (fw-m2). `hp_rx` is checked first: every copy must have arrived before
/// the stale and resync counts mean anything.
#[test]
#[ignore]
fn stale_high_priority_packets_are_dropped_and_five_resynchronise() {
    const COPY_GAP: Duration = Duration::from_millis(15);
    let (l, _one) = need_live!();
    let mut s = Session::new(sock(&l), l.radio);
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
    s.pump(Instant::now() + Duration::from_millis(400), &mut |_| {}).unwrap();
    let d = |a: &std::collections::BTreeMap<String, u64>, b: &std::collections::BTreeMap<String, u64>, k: &str| b.get(k).copied().unwrap_or(0) - a.get(k).copied().unwrap_or(0);
    // `n` copies of an old number, paced, with nothing else sent; the counters around them.
    let copies = |s: &mut Session, n: usize| {
        let before = stats(&l);
        let old = s.hp_last_number().saturating_sub(3).max(1);
        for _ in 0..n {
            s.resend_hp_as(old).unwrap();
            std::thread::sleep(COPY_GAP);
        }
        (before, stats(&l))
    };
    // Two stale copies: discarded, no resync.
    let (a, b) = copies(&mut s, 2);
    assert_eq!(d(&a, &b, "hp_rx"), 2, "both copies reached the firmware: {b:?}");
    assert_eq!((d(&a, &b, "hp_stale"), d(&a, &b, "hp_resync")), (2, 0), "two stale copies dropped, no resync: {b:?}");
    // Newer packets again (the keepalive), then five in a row: four discarded, the fifth
    // resynchronises.
    s.pump(Instant::now() + Duration::from_millis(400), &mut |_| {}).unwrap();
    let (a, b) = copies(&mut s, 5);
    s.stop().unwrap();
    assert_eq!(d(&a, &b, "hp_rx"), 5, "all five copies reached the firmware: {b:?}");
    assert_eq!((d(&a, &b, "hp_stale"), d(&a, &b, "hp_resync")), (4, 1), "five in a row: four dropped, the fifth resynchronises: {b:?}");
}

/// B11.6a, the key side (cargo feature `live-tests`; loopback targets only): after a key, a stale
/// copy of a keyed High Priority packet (PTT 1, old number) must not key again; it is dropped
/// and counted (`hp_stale`). Needs a target that can arm: G7250_LIVE_SECRET_FILE, and
/// G7250_LIVE_TX_CALSET, a file of `ID=HEX` lines forming a complete synthetic calibration set
/// (as the target's owner gives it). The target's set is saved first and restored by its id at
/// the end, also when the test fails.
#[cfg(feature = "live-tests")]
#[test]
#[ignore]
fn a_stale_keyed_copy_does_not_key_again() {
    use g7250ctl::p2::session::{Carrier, KeyPermit};
    use g7250ctl::{reads, secret::Secret, transport::Client, writes};
    let (l, _one) = need_live!();
    assert!(l.radio.ip.is_loopback(), "keying tests run on loopback targets only");
    let (Ok(key), Ok(calset)) = (std::env::var("G7250_LIVE_SECRET_FILE"), std::env::var("G7250_LIVE_TX_CALSET")) else {
        eprintln!("G7250_LIVE_SECRET_FILE or G7250_LIVE_TX_CALSET not set: skipped");
        return;
    };
    let secret = Secret::load(Some(std::path::Path::new(&key))).unwrap();
    let entries: Vec<(String, Vec<u8>)> = std::fs::read_to_string(&calset)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| g7250ctl::args::parse_entry(l.trim()).unwrap())
        .collect();
    let mgmt = l.radio.addr(7251);
    let mport = if l.local_port == 0 { 0 } else { l.local_port + 1 };
    let mut c = Client::on_port(mport).unwrap();
    let old = reads::get_calibration(&mut c, mgmt).unwrap();
    let (_, tx) = writes::set_calibration(&mut c, mgmt, &secret, 1, "g7250ctl live test: synthetic, restored after the test", &entries).unwrap();
    drop(c);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(tx, "the synthetic set must unlock TX (record tx bit 4) on this target");
        let before = stats(&l);
        let mut s = Session::new(sock(&l), l.radio);
        s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).unwrap();
        s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {}).unwrap();
        let arm = s.arm(4, Duration::from_secs(1)).unwrap();
        let permit = KeyPermit::grant(true, tx, &arm).unwrap_or_else(|e| panic!("{e}"));
        let mut keyed_seen = false;
        // Every TX_STATE and TX_ARM_STATE seen around the key, with its time, for the message.
        let t0 = Instant::now();
        let mut trace: Vec<String> = vec![format!("arm {}", regs::describe(regs::TX_ARM_STATE, arm.state))];
        let note = |i: &Incoming, trace: &mut Vec<String>| {
            if let Incoming::Registers(p) = i {
                for (a, v) in p.iter().filter(|p| matches!(p.0, regs::TX_STATE | regs::TX_ARM_STATE | regs::STREAM_STATUS)) {
                    trace.push(format!("{:>5} ms {} {}", t0.elapsed().as_millis(), regs::name(*a).unwrap_or("-"), regs::describe(*a, *v)));
                }
            }
        };
        s.key_carrier(&permit, &Carrier { duc_hz: 7_100_000, drive: 1, amplitude: 0.05, duration: Duration::from_millis(200), signal: Signal::Cw }, &mut |i| {
            note(i, &mut trace);
            if let Incoming::Registers(p) = i {
                keyed_seen |= p.iter().any(|(a, v)| *a == regs::TX_STATE && v & 1 != 0);
            }
        })
        .unwrap();
        s.pump(Instant::now() + Duration::from_millis(300), &mut |i| note(i, &mut trace)).unwrap();
        assert!(keyed_seen, "the key itself did not key, so the test would prove nothing:\n{}", trace.join("\n"));
        let mid = stats(&l);
        let n = s.send_stale_keyed_copy().unwrap();
        let mut rekeyed = false;
        s.pump(Instant::now() + Duration::from_millis(400), &mut |i| {
            if let Incoming::Registers(p) = i {
                rekeyed |= p.iter().any(|(a, v)| *a == regs::TX_STATE && v & 1 != 0);
            }
        })
        .unwrap();
        let tx_state = s.read_ro(&[regs::TX_STATE], Duration::from_millis(600)).unwrap();
        s.disarm().unwrap();
        s.stop().unwrap();
        let after = stats(&l);
        assert!(!rekeyed && tx_state.get(&regs::TX_STATE).is_some_and(|v| v & 1 == 0), "the stale copy {n} keyed again");
        let d = |a: &std::collections::BTreeMap<String, u64>, b: &std::collections::BTreeMap<String, u64>| b.get("hp_stale").copied().unwrap_or(0) - a.get("hp_stale").copied().unwrap_or(0);
        assert_eq!(d(&mid, &after), 1, "the copy is dropped and counted once (before the key: {before:?})");
    }));
    // Restore the target's set by its id, whatever happened above.
    let mut c = Client::on_port(mport).unwrap();
    let restored = if old.is_none() {
        writes::clear_calibration(&mut c, mgmt, &secret).map(|_| true)
    } else {
        writes::set_calibration(&mut c, mgmt, &secret, old.date, &old.source, &old.entries).map(|(id, _)| id == old.id)
    };
    assert!(matches!(restored, Ok(true)), "the target's calibration set was not restored: {restored:?}");
    if let Err(p) = result {
        std::panic::resume_unwind(p);
    }
}

/// `g7250ctl check` on an uncalibrated target: every step passes or notes, with no STOP.
#[test]
#[ignore]
fn the_check_command_passes() {
    let (l, _one) = need_live!();
    std::thread::sleep(Duration::from_millis(1100));
    let (code, text) = ctl(&l, &["check", &l.radio.ip.to_string(), "--port-offset", &l.radio.offset.to_string()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("check passed: no STOP") && text.contains("arm refused: NOT_CALIBRATED"), "{text}");
}

#[test]
#[ignore]
fn the_supply_logger_takes_20_words_per_point() {
    let (l, _one) = need_live!();
    let dir = std::env::temp_dir().join(format!("g7250ctl-live-supply-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("points.txt"), "s0 supply_set_mV=13800 dmm_mV=13790\ns1 supply_set_mV=13800 dmm_mV=13795\n").unwrap();
    let (out, points) = (dir.join("supply.csv"), dir.join("points.txt"));
    let (code, text) = ctl(&l, &["measure", "supply", &l.radio.ip.to_string(), "--port-offset", &l.radio.offset.to_string(), "--out", out.to_str().unwrap(), "--points", points.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("2 supply points written") && text.contains("source hp_status"), "{text}");
    let csv = std::fs::read_to_string(&out).unwrap();
    let rows: Vec<Vec<&str>> = csv.lines().skip(1).map(|r| r.split(',').collect()).collect();
    assert_eq!(rows.len(), 2, "{csv}");
    assert_eq!(csv.lines().next().unwrap(), g7250ctl::measure::psen1::SUPPLY_COLUMNS.join(","));
    // 20 status words per point (2.2-b), within the 5 s the logger waits for them.
    assert!(rows.iter().all(|r| r[4] == "20"), "{csv}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore]
fn preflight_reads_the_target_and_lists_the_protocols() {
    let (l, _one) = need_live!();
    let (code, text) = ctl(&l, &["preflight", &l.radio.ip.to_string(), "--port-offset", &l.radio.offset.to_string()]);
    assert_eq!(code, 0, "every part read: {text}");
    for want in ["P2 discovery", "session        none", "record tx      implemented", "DDC0", "calibration", "protocols (measurement-protocols.md 0.1):"] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    let line = |s: &str| text.lines().find(|x| x.starts_with(&format!("  {s} "))).unwrap_or_else(|| panic!("{s}\n{text}")).to_string();
    // Since 0105, TX not calibrated is a note (each key needs the measurement flag), not a block;
    // since 0123, without --rf-path every keyed step waits on step 3b.
    assert!(line("2.3-2.5").ends_with("not now") && text.contains("waits on step 3b (0.7, 0123)"), "{text}");
    if text.contains("calibrated no") {
        assert!(text.contains("tx bit 4 is 0: each key needs the measurement flag"), "{text}");
    }
    // The supply step needs no TX: it can start unless a word is not filled.
    if text.contains("supply filled") {
        assert!(line("2.2").ends_with("can start"), "{text}");
    }
    // Protocol 3 has its logger (0098) and the keyed steps' rules, so it starts when 2.3-2.5
    // does; protocol 5 has no ctl command yet.
    let state = |s: &str| line(s).rsplit("  ").next().unwrap_or_default().trim().to_string();
    assert_eq!(state("3"), state("2.3-2.5"), "{text}");
    assert!(line("5").ends_with("not now"), "{text}");
}
