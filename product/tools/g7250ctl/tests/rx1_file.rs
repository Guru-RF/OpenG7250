// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure rx1-file` through the binary: the capture, the parameter file and the two runs give
//! the P-RX-2 data file of measurement-protocols.md 0.5 and 1.3.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;
use g7250ctl::measure::rx::{result_text, RateResult};
use g7250ctl::measure::rx1::CAPTURE_COLUMNS;
use g7250ctl::measure::spectrum::Tone;

fn frame(ddc0: u32, b9: u8, idx: u8) -> String {
    let mut b = vec![0x11];
    b.extend(ddc0.to_be_bytes());
    b.extend(0x0300_0000u32.to_be_bytes());
    b.extend([b9; 10]);
    b.extend(7u32.to_be_bytes());
    b.push(idx);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn tone(off: f64, lvl: f64) -> Tone {
    Tone { offset_hz: off, level_dbfs: lvl, image_db: 45.0 }
}

fn inputs(dir: &Path, repeat_ok: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let mut c = CAPTURE_COLUMNS.join(",") + "\n";
    for (k, idx, b9) in [(48u16, 3u8, 0xa0u8), (96, 2, 0xb0)] {
        for (hz, w) in [(1_850_000u64, 0x0100_0000u32), (50_100_000, 0x2000_0000)] {
            c += &format!("{},{k},{hz},default,{}\n", 1_797_328_800 + idx as u64, frame(w, b9, idx));
        }
    }
    c += &format!("1797328900,48,1850000,attenuator 10 dB,{}\n", frame(0x0100_0000, 0xa0, 3));
    std::fs::write(dir.join("capture.csv"), c).unwrap();
    std::fs::write(
        dir.join("cand.txt"),
        "flags = 0\ntuning_offset = 1\nother_word = 0x03000000\nword19 = 7\nrate = 48 byte0=0x11 bytes9_18=a0a0a0a0a0a0a0a0a0a0\nrate = 96 byte0=0x11 bytes9_18=b0b0b0b0b0b0b0b0b0b0\n",
    )
    .unwrap();
    let res = [RateResult { ksps: 48, upper: tone(1000.5, -20.0), lower: tone(-999.5, -20.1) }, RateResult { ksps: 96, upper: tone(1001.0, -20.6), lower: tone(-1000.2, -20.5) }];
    let a = "1.2-a writing the frame keys nothing: forward word idle 10..12, while the frames were written 10..13 (at most 4 above idle) ok".to_string();
    std::fs::write(dir.join("rx-1.txt"), result_text(&res, 14_000_000, 1000.0, &[a.clone(), "T-B6-28 on this run: PASS".into()])).unwrap();
    let e = format!("1.2-e the results repeat after a power cycle: {}", if repeat_ok { "ok" } else { "FAIL" });
    std::fs::write(dir.join("rx-2.txt"), result_text(&res, 14_000_000, 1000.0, &[a, e])).unwrap();
    std::fs::write(dir.join("meta.txt"), "operator = ON8ST\nequipment = generator, SG-1, 9, 2026-04-01\nequipment = logic analyser, LA-1, 10, -\n").unwrap();
}

fn run(offset: u16, dir: &Path) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "rx1-file", "127.0.0.1", "--port-offset", &offset.to_string()])
        .arg("--meta")
        .arg(dir.join("meta.txt"))
        .arg("--params")
        .arg(dir.join("cand.txt"))
        .arg("--capture")
        .arg(dir.join("capture.csv"))
        .arg("--run1")
        .arg(dir.join("rx-1.txt"))
        .arg("--run2")
        .arg(dir.join("rx-2.txt"))
        .arg("--out-dir")
        .arg(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-rx1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Named after the earliest capture time: the 96 ksps frames, at 1797328802.
const NAME: &str = "0200000000aa-P-RX-2-20261215T100002Z.json";

#[test]
fn a_candidate_that_passed_gives_the_data_file_with_the_entry() {
    let d = scratch("pass");
    inputs(&d, true);
    let (code, text) = run(fake(Some("7250-0042")), &d);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(&format!("{NAME} written: verdict pass")), "{text}");
    assert!(text.contains("--entry P-RX-2=000103000000000000070311a0a0"), "{text}");
    let j = std::fs::read_to_string(d.join(NAME)).unwrap();
    for want in [
        "\"parameter\": \"P-RX-2\"",
        "\"protocol\": \"measurement-protocols.md 1, spec/draft 6c0e125\"",
        "\"value\": {\"flags\":0,\"tuning_word_offset\":1,\"other_tuning_word\":50331648,\"word_at_offset_19\":7,\"rates\":[{\"rate_index\":3,",
        "\"settings\":\"attenuator 10 dB\"",
        "{\"run\":2,\"f0_hz\":14000000,\"delta_hz\":1000,\"ksps\":96,",
        "{\"id\":\"1.2-e\",\"pass\":true,",
        "\"verdict\": \"pass\"",
        "\"encoded\": \"000103000000000000070311a0a0",
    ] {
        assert!(j.contains(want), "{want}\n{j}");
    }
    // The four default frames and the four run rows are used; the attenuator frame is not.
    assert_eq!((j.matches("\"used\":true").count(), j.matches("\"used\":false").count()), (8, 1));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_run_that_did_not_repeat_gives_fail_and_no_entry() {
    let d = scratch("fail");
    inputs(&d, false);
    let (code, text) = run(fake(Some("7250-0042")), &d);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("1.2-e        FAIL run 2 does not repeat run 1"), "{text}");
    let j = std::fs::read_to_string(d.join(NAME)).unwrap();
    assert!(j.contains("\"verdict\": \"fail\"") && !j.contains("encoded"));
    std::fs::remove_dir_all(&d).unwrap();
}
