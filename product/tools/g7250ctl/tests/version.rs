// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `--version` names the package version and the commit it was built from (build.rs).

#[test]
fn version_names_the_commit() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_g7250ctl")).arg("--version").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let prefix = format!("g7250ctl {} (commit ", env!("CARGO_PKG_VERSION"));
    let rev = text.trim().strip_prefix(&prefix).and_then(|r| r.strip_suffix(')')).unwrap_or_else(|| panic!("{text:?}"));
    let id = rev.strip_suffix("-dirty").unwrap_or(rev);
    // A git checkout gives 12 hex digits; a source archive without git, "unknown" or what
    // G7250CTL_REV said.
    assert!(id == "unknown" || std::env::var("G7250CTL_REV").is_ok() || (id.len() == 12 && id.bytes().all(|b| b.is_ascii_hexdigit())), "{text:?}");
}
