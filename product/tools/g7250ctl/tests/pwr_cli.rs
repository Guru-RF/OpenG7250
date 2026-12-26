// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure pwr` refuses a keyed sweep that breaks the item 3 rules before it contacts a radio.

fn pwr(extra: &[&str]) -> (Option<i32>, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl"))
        .args(["measure", "pwr", "127.0.0.1", "--port-offset", "9", "--out", "never-written.csv", "--freq", "7100000", "--drive", "10"])
        .args(extra)
        .output()
        .unwrap();
    (out.status.code(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_keyed_sweep_needs_the_meter_and_a_section() {
    for (extra, why) in [
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--section", "2.3"][..], "--key needs --meter or --readings"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter"][..], "--key needs --section"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "2.4-two_tone"][..], "--section 2.4-two_tone needs --signal two-tone"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "2.3", "--signal", "two-tone"][..], "--signal two-tone is for --section 2.4-two_tone or 5 only"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "2.4-two_tone", "--signal", "two-tone", "--tone-spacing-hz", "9000"][..], "10 to 5000 Hz"),
        (&["--power-limit-mw", "100001"][..], "100001 is not in 1..=100000"),
        (&["--section", "7.1"][..], "--section 7.1: one of 2.3, 2.4-cw, 2.4-two_tone, 2.5, 6.2, 5, 6.1, 4.1"),
        // 4.1 (protocol 4 step 1): zero I&Q, and the only section with keys above 2 s, up to 10 s.
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "4.1", "--key-ms", "10000"][..], "--section 4.1 keys zero I&Q only: give --amplitude 0"),
        (&["--key", "--drive-cap", "10", "--power-limit-mw", "5000", "--meter", "--section", "6.2", "--key-ms", "2001"][..], "--key-ms 2001: at most 2000 in --section 6.2"),
        (&["--key", "--drive-cap", "10", "--power-limit-mw", "5000", "--meter", "--section", "6.1", "--amplitude", "0", "--key-ms", "3000"][..], "--key-ms 3000: at most 2000 in --section 6.1"),
        (&["--key", "--drive-cap", "10", "--power-limit-mw", "5000", "--meter", "--section", "4.1", "--amplitude", "0", "--key-ms", "10001"][..], "10001 is not in 100..=10000"),
        // 6.1 (the PA bias) keys zero I&Q at the drive cap in force only.
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "6.1"][..], "--section 6.1 keys zero I&Q only: give --amplitude 0"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "6.1", "--amplitude", "0.1"][..], "give --amplitude 0 (it is 0.1)"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "6.1", "--amplitude", "0"][..], "--section 6.1 keys at the drive cap in force: give one --drive 25"),
        (&["--key", "--drive-cap", "25", "--power-limit-mw", "5000", "--meter", "--section", "6.1", "--amplitude", "0", "--signal", "two-tone"][..], "--signal two-tone is for --section 2.4-two_tone or 5 only"),
        (&["--key", "--drive-cap", "25", "--meter", "--section", "2.3"][..], "--key needs --power-limit-mw"),
        (&["--key", "--power-limit-mw", "5000", "--meter", "--section", "2.3"][..], "--key needs --drive-cap N"),
        (&["--key", "--drive-cap", "5", "--power-limit-mw", "5000", "--meter", "--section", "2.3"][..], "--drive 10 is above the drive cap in force (5)"),
    ] {
        let (code, text) = pwr(extra);
        assert_eq!(code, Some(2), "{extra:?}: {text}");
        assert!(text.contains(why), "{extra:?}: {text}");
    }
    assert!(!std::path::Path::new("never-written.csv").exists());
}
