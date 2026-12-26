// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure pwr5-file` (P-PWR-5, protocol 6.1; spec a4bceb42, 5f440ce2) through the binary on the
//! unit fake: the codes per channel, 6.1-b from a P-SEN-3 file's step 1 rows, and measure check.

mod common;

use std::path::{Path, PathBuf};

use common::unit::fake;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("g7250ctl-pwr5-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("meta.txt"), "operator = ON8ST\nequipment = dmm, Fluke 87V, 9, 2026-05-01\n").unwrap();
    // Channel 2: 300 mA of rise at code 40; channel 7: 200 at 20; channel 8: 100 at 10; run 2.
    std::fs::write(
        d.join("bias.csv"),
        "run,channel,code,supply_current_ma,target_ma,keyed,note\n\
         1,2,0,500,300,true,\n1,2,20,650,300,true,\n1,2,40,800,300,true,\n\
         1,7,0,800,200,true,\n1,7,20,1000,200,true,\n\
         1,8,0,1000,100,true,\n1,8,10,1100,100,true,\n\
         2,2,40,790,300,true,after the power cycle\n2,7,20,1010,200,true,\n2,8,10,1100,100,true,\n",
    )
    .unwrap();
    d
}

fn run(offset: u16, dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "pwr5-file", "127.0.0.1", "--port-offset", &offset.to_string(), "--meta", "meta.txt", "--rows", "bias.csv"])
        .args(extra)
        .current_dir(dir)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn the_file(dir: &Path) -> (PathBuf, String) {
    let f = std::fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
    let j = std::fs::read_to_string(&f).unwrap();
    (f, j)
}

#[test]
fn bias_before_leakage_then_again_with_the_p_sen_3_file() {
    let offset = fake(Some("7250-0042"));
    let dir = scratch("run");
    // The radio day runs 6.1 before protocol 4: 6.1-b stays open, the file is kept with verdict
    // fail, and nothing is to be stored.
    let (code, text) = run(offset, &dir, &["--out-dir", "first"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("6.1-b        FAIL open: no P-SEN-3 file given"), "{text}");
    assert!(!text.contains("calibration add"), "{text}");
    let (_, j) = the_file(&dir.join("first"));
    assert!(j.contains("\"value\": {\"bias_ch2\":40,\"bias_ch7\":20,\"bias_ch8\":10}") && !j.contains("\"encoded\""), "{j}");
    // Protocol 4 logged its step 1 with these codes (sensors-log's bias columns): 6.1-b passes.
    std::fs::write(
        dir.join("p-sen-3.json"),
        "{\"parameter\":\"P-SEN-3\",\"readings\":[{\"label\":\"4.1-0\",\"raw\":400,\"bias_ch2\":40,\"bias_ch7\":20,\"bias_ch8\":10,\"used\":true}]}",
    )
    .unwrap();
    let (code, text) = run(offset, &dir, &["--psen3", "p-sen-3.json", "--out-dir", "again"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("6.1-b        pass 1 used step 1 rows of the P-SEN-3 file were logged with codes 40/20/10"), "{text}");
    assert!(text.contains("--entry P-PWR-5=00280014000a --source"), "{text}");
    let (f, j) = the_file(&dir.join("again"));
    assert!(f.file_name().unwrap().to_string_lossy().starts_with("0200000000aa-P-PWR-5-"));
    assert!(j.contains("\"encoded\": \"00280014000a\"") && j.contains("\"kind\": \"unit\""), "{j}");
    assert!(j.contains("{\"run\":2,\"channel\":2,\"code\":40,\"supply_current_ma\":790,\"target_ma\":300,\"keyed\":true,\"note\":\"after the power cycle\",\"used\":true}"), "{j}");
    assert!(!j.contains("\"source\""), "no raw word, no source: {j}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(["measure", "check"]).arg(&f).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stdout));
    std::fs::remove_dir_all(&dir).unwrap();
}
