// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `preflight HOST` through the binary against the bench fake (a calibrated record, DDC0 at 48
//! and 96 ksps, one 100 W band, no session, no fault).

mod common;

use common::bench::{bench_fake, Bench};

#[test]
fn preflight_shows_the_radio_and_what_can_start() {
    let f = bench_fake(Bench::test_build());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &f.radio.offset.to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for want in [
        "P2 discovery   127.0.0.1",
        "session        none",
        "safety         SAFETY_STATE 0, FAULT_CODE 0",
        "record tx      implemented yes, calibrated yes",
        "DDC0           not offered",
        "status words   forward filled, reverse filled, supply filled",
        "tx_band[0]     7000000-7200000 Hz, maximum 100 W",
        "calibration    0 entries; freeze rule set: none;",
        "  2.2      P-SEN-1 supply constant (no RF)",
        "  6.2      P-PWR-1 drive to power",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    // What the fake can start, and what nothing can start today.
    let line = |s: &str| text.lines().find(|l| l.starts_with(&format!("  {s} "))).unwrap_or_else(|| panic!("{s}\n{text}")).to_string();
    // DDC0 waits for a P-RX-2 (none stored yet); the candidate of 1.2 is what brings it.
    assert!(line("4a").ends_with("not now"), "{}", line("4a"));
    for s in ["1.2", "2.2", "0.7"] {
        assert!(line(s).ends_with("can start"), "{}", line(s));
    }
    // No --rf-path: every keyed step waits on step 3b (0.7, 0123).
    for s in ["6.1", "2.3-2.5", "6.2", "3", "4", "5"] {
        assert!(line(s).ends_with("not now"), "{}", line(s));
    }
    assert!(text.contains("- waits on step 3b (0.7, 0123)"), "{text}");
    assert!(text.contains("measure pwr --key --measurement --section 5, the readings typed into the rows, then measure pwr2-file"), "{text}");
    assert!(text.contains("GET_SENSORS_RAW (0098): a firmware without it answers 16"), "{text}");
}

#[test]
fn preflight_takes_the_3b_file_and_opens_the_keyed_steps() {
    let f = bench_fake(Bench::test_build());
    let off = f.radio.offset.to_string();
    let dir = std::env::temp_dir().join(format!("g7250ctl-preflight-3b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("meta.txt"), "operator = ON8ST\nequipment = oscilloscope, Rigol DS1104Z, 12, 2026-05-01\n").unwrap();
    // The bench's one band (7.0-7.2 MHz) confirmed on bit 1; rx/tx and back timed.
    std::fs::write(dir.join("rows.csv"), "check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us\n0.7-1,0,1,K2,8100000,,,\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5900\n").unwrap();
    let rec = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .current_dir(&dir)
        .args(["measure", "rfpath", "127.0.0.1", "--port-offset", &off, "--step", "record", "--rows", "rows.csv", "--meta", "meta.txt", "--check1-method", "receive_path", "--out-dir", "3b"])
        .output()
        .unwrap();
    assert_eq!(rec.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&rec.stdout), String::from_utf8_lossy(&rec.stderr));
    let file = std::fs::read_dir(dir.join("3b")).unwrap().next().unwrap().unwrap().path();
    let run_with = |rf: &std::path::Path, extra: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &off, "--rf-path"]).arg(rf).args(extra).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    let run = |rf: &std::path::Path| run_with(rf, &[]);
    // The file alone does not open the gate: fw's start lines must show its values.
    let (code, text) = run(&file);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("no \"measurement build:\" start lines since the last start"), "{text}");
    let json = std::fs::read_to_string(&file).unwrap();
    let hex = |k: &str| {
        let at = json.find(&format!("\"{k}\":\"")).unwrap() + k.len() + 4;
        json[at..at + json[at..].find('"').unwrap()].to_string()
    };
    f.log.lock().unwrap().push(format!("measurement build: P-RF-2 {} P-RF-3 none", hex("P-RF-2")));
    f.log.lock().unwrap().push("measurement build: chain A bits 1".into());
    let (_, text) = run(&file);
    assert!(text.contains(&format!("the build logs P-RF-2 {} P-RF-3 none, ", hex("P-RF-2"))) && text.contains("does not carry 3b's values"), "{text}");
    f.log.lock().unwrap().push("start after reset: log kept".into());
    f.log.lock().unwrap().push(format!("measurement build: P-RF-2 {} P-RF-3 {}", hex("P-RF-2"), hex("P-RF-3")));
    f.log.lock().unwrap().push("measurement build: chain A bits 1".into());
    let (code, text) = run(&file);
    assert_eq!(code, Some(0), "{text}");
    let line = |s: &str| text.lines().find(|l| l.starts_with(&format!("  {s} "))).unwrap_or_else(|| panic!("{s}\n{text}")).to_string();
    for s in ["6.1", "2.3-2.5", "6.2", "3", "4"] {
        assert!(line(s).ends_with("can start"), "{}\n{text}", line(s));
    }
    assert!(text.contains("note: done: --rf-path ") && text.contains("fw's start lines show") && !text.contains("waits on step 3b"), "{text}");
    // A file that is not 3b's keeps the gate shut; a missing one is a usage error.
    std::fs::write(dir.join("other.json"), "{\"parameter\": \"P-SEN-1\"}").unwrap();
    let (code, text) = run(&dir.join("other.json"));
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("waits on step 3b (0.7): --rf-path ") && text.contains("not P-RF-path"), "{text}");
    let (code, text) = run(&dir.join("none.json"));
    assert_eq!(code, Some(2), "{text}");
    // 0127: a 5-byte test state in the log since the last power-on start holds every key back,
    // --dc-removed or not; the log line is named.
    f.log.lock().unwrap().push("rf-path test: frame 0x00 tr 0 source 127.0.0.1:50000".into());
    f.log.lock().unwrap().push("rf-path test latches 0x10 0x00 0x00".into());
    for extra in [&[][..], &["--dc-removed"][..]] {
        let (code, text) = run_with(&file, extra);
        assert_eq!(code, Some(0), "{text}");
        let line = |s: &str| text.lines().find(|l| l.starts_with(&format!("  {s} "))).unwrap().to_string();
        assert!(line("6.2").ends_with("not now") && line("0.7").ends_with("can start"), "{text}");
        assert!(text.contains("the log shows the ATU latches written since the last power-on start (seq 7: rf-path test latches 0x10 0x00 0x00)"), "{text}");
    }
    // After a power-on start the log is clean, and the operator's word is the rule (c54361ab).
    f.log.lock().unwrap().push("start after power-on: log kept".into());
    f.log.lock().unwrap().push(format!("measurement build: P-RF-2 {} P-RF-3 {}", hex("P-RF-2"), hex("P-RF-3")));
    f.log.lock().unwrap().push("measurement build: chain A bits 1".into());
    let (_, text) = run(&file);
    assert!(text.contains("no register can prove the power was removed") && text.contains("give --dc-removed"), "{text}");
    let (code, text) = run_with(&file, &["--dc-removed"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(!text.contains("power-off rule") && !text.contains("waits on step 3b") && text.contains("note: --dc-removed: DC power was removed since step 5"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn preflight_names_the_closed_bus_gate() {
    // A P-RX-2 stored (written with calibration add), the FPGA bus gate closed (fw/v2).
    let f = bench_fake(Bench { gate_open: false, ..Bench::test_build() });
    let dir = std::env::temp_dir().join(format!("g7250ctl-preflight-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("secret.txt"), common::bench::SECRET.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap();
    let addr = format!("127.0.0.1:{}", 7251 + f.radio.offset);
    let add = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .current_dir(&dir)
        .args(["calibration", "add", &addr, "--secret-file", "secret.txt", "--entry", "P-RX-2=0001030000000000000703", "--source", "the-bench", "--backup", "b.txt"])
        .output()
        .unwrap();
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &f.radio.offset.to_string()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{text}");
    let line = |s: &str| text.lines().find(|x| x.starts_with(&format!("  {s} "))).unwrap().to_string();
    assert!(line("1.2").ends_with("not now") && text.contains("although the stored set holds a P-RX-2: the FPGA bus gate is closed"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn p2_regs_shows_what_the_radio_does_not_have_as_absent() {
    // The bench's record ends at 0x00CE (cap_length 0xCF), and 0x0301 is a register fw/v2 does
    // not have (UNKNOWN_ADDRESS).
    let f = bench_fake(Bench::test_build());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["p2", "regs", "127.0.0.1", "--port-offset", &f.radio.offset.to_string(), "0x00D0", "0x0301", "0x0300", "0x00BE"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x00d0") && l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x0301") && l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x0300") && !l.contains("absent")), "{text}");
    assert!(text.lines().any(|l| l.starts_with("0x00be") && l.contains("0x00000003")), "tlm_count: {text}");
}

#[test]
fn preflight_frames_the_swd_flash_of_a_measurement_build() {
    // Checklist 4.5 (a1), spec 72d7ef6: the running slot, no trial and no staging before; the same
    // radio and slot and a measurement build after the reset.
    let f = bench_fake(Bench::test_build());
    let off = f.radio.offset.to_string();
    let dir = std::env::temp_dir().join(format!("g7250ctl-preflight-flash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("flash.txt");
    let run = |flag: &str| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["preflight", "127.0.0.1", "--port-offset", &off, flag]).arg(&file).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    // A staging open, then a trial pending: refused, no file.
    f.bench.lock().unwrap().update_status = 1;
    let (code, text) = run("--flash-before");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("UPDATE_STATUS state 1") && text.contains("nothing written") && !file.exists(), "{text}");
    f.bench.lock().unwrap().update_status = 0;
    f.bench.lock().unwrap().update_state = 1;
    let (code, text) = run("--flash-before");
    assert!(code == Some(1) && text.contains("update state 1 (IDENTIFY tag 10") && !file.exists(), "{text}");
    f.bench.lock().unwrap().update_state = 0;
    // Clear: the file names the radio and slot B, and the slot's sectors (tag 25: B from 3, 2).
    let (code, text) = run("--flash-before");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("flash slot B only") && text.contains("sectors 3..4"), "{text}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "g7250ctl preflight --flash-before (checklist 4.5)\nmac 0200000000aa\nrunning_slot 2\n");
    // After the reset: no start lines yet (a release), then fw's two lines.
    f.log.lock().unwrap().push("start after reset: log kept".into());
    let (code, text) = run("--flash-after");
    assert!(code == Some(1) && text.contains("no \"measurement build:\" start lines since the last start"), "{text}");
    f.log.lock().unwrap().push("measurement build: P-RF-2 none P-RF-3 none".into());
    f.log.lock().unwrap().push("measurement build: chain A bits -".into());
    let (code, text) = run("--flash-after");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("the same slot runs a measurement build"), "{text}");
    // Discovery byte 23 is 0 (0105 addendum): not confirmed, start lines or not.
    f.bench.lock().unwrap().beta = false;
    let (code, text) = run("--flash-after");
    assert!(code == Some(1) && text.contains("byte 23 is 0: not a measurement build"), "{text}");
    f.bench.lock().unwrap().beta = true;
    // The other slot runs: not confirmed.
    f.bench.lock().unwrap().running_slot = 1;
    let (code, text) = run("--flash-after");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("running slot A, before the flash B"), "{text}");
    // A file that is not --flash-before's: a usage error, before the radio is asked.
    std::fs::write(&file, "x\n").unwrap();
    assert_eq!(run("--flash-after").0, Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}
