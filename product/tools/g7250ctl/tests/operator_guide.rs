// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! OPERATOR.md, CALIBRATION.md, RUNBOOK.md and SECURITY.md name only commands and options the binary has.

use std::collections::BTreeSet;
use std::process::Command;

/// Both operator pages, one after the other.
fn guide() -> String {
    ["OPERATOR.md", "CALIBRATION.md", "RUNBOOK.md", "SECURITY.md"].iter().map(|f| std::fs::read_to_string(format!("{}/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap()).collect::<Vec<_>>().join("\n")
}

/// Every `g7250ctl ...` in backticks, as words.
fn commands(text: &str) -> Vec<Vec<String>> {
    text.split('`').skip(1).step_by(2).filter_map(|s| s.strip_prefix("g7250ctl ")).map(|s| s.split_whitespace().map(String::from).collect()).collect()
}

fn help(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_g7250ctl")).args(args).arg("--help").output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn every_command_in_the_guide_exists_with_its_options() {
    let cmds = commands(&guide());
    assert!(cmds.len() >= 10, "{cmds:?}");
    for words in cmds {
        // The subcommand: one word, two for the command groups.
        let n = if matches!(words[0].as_str(), "config" | "calibration" | "measure" | "p2") { 2 } else { 1 };
        let sub: Vec<&str> = words[..n].iter().map(String::as_str).collect();
        let (ok, text) = help(&sub);
        assert!(ok, "`g7250ctl {}` is not a command", sub.join(" "));
        for opt in words[n..].iter().filter(|w| w.starts_with("--")) {
            assert!(text.contains(opt.as_str()), "`g7250ctl {}` has no {opt}", sub.join(" "));
        }
    }
}

#[test]
fn every_option_the_guide_names_exists() {
    // Options named in the text outside a full command line.
    let text = guide();
    let named: BTreeSet<&str> = text
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|s| !s.starts_with("cargo "))
        .flat_map(|s| s.split_whitespace())
        .filter(|w| w.starts_with("--"))
        .collect();
    let all: String = ["discover", "net-check", "info", "logs", "config set", "set-secret", "change-secret", "restart", "install", "caps", "calibration add", "calibration save", "calibration restore", "measure sen", "measure rx", "measure rxlevel", "measure supply", "measure sen1-file", "measure rx1-file", "measure pwr1-file", "measure check", "measure pwr", "measure flag", "measure sensors-log", "measure sen2-file", "measure sen3-file", "measure rfpath", "measure rf3-file", "measure pwr5-file", "measure pwr2-file", "p2 rate", "p2 session", "check", "preflight", "capture", "report", "report day", "stats", "calibration status"]
        .iter()
        .map(|c| help(&c.split(' ').collect::<Vec<_>>()).1)
        .collect();
    for opt in named {
        assert!(all.contains(opt), "no command has {opt}");
    }
}
