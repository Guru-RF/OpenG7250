// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! DEPENDENCIES.md lists every crate of both lockfiles (`Cargo.lock`, `board/Cargo.lock`) at its
//! version, each in its workspace's table, and every licence in it is one the firmware
//! (MIT, decision 0151) can take (r1.0 readiness A5; as g7250ctl's
//! `tests/dependencies.rs`).

use std::collections::BTreeMap;

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// (name, version) of every package in a lockfile.
fn locked(rel: &str) -> BTreeMap<(String, String), ()> {
    let lock = read(rel);
    let mut out = BTreeMap::new();
    let mut name = None;
    for line in lock.lines() {
        if let Some(n) = line.strip_prefix("name = ") {
            name = Some(n.trim_matches('"').to_string());
        } else if let (Some(v), Some(n)) = (line.strip_prefix("version = "), name.take()) {
            out.insert((n, v.trim_matches('"').to_string()), ());
        }
    }
    out
}

/// (name, version) -> licence, from the table under the heading that names `lockfile`.
fn listed(lockfile: &str) -> BTreeMap<(String, String), String> {
    let doc = read("DEPENDENCIES.md");
    let mut out = BTreeMap::new();
    let mut inside = false;
    for l in doc.lines() {
        if l.starts_with("## ") {
            inside = l.contains(&format!("(`{lockfile}`)"));
            continue;
        }
        if inside && l.starts_with("| ") && !l.starts_with("| Crate") {
            let f: Vec<&str> = l.split('|').map(str::trim).collect();
            let prev = out.insert((f[1].to_string(), f[2].to_string()), f[3].to_string());
            assert!(prev.is_none(), "{} {} listed twice under {lockfile}", f[1], f[2]);
        }
    }
    assert!(!out.is_empty(), "no table for {lockfile} in DEPENDENCIES.md");
    out
}

/// A licence expression the firmware can take: every AND part offers MIT or Apache-2.0 (the old
/// `/` form read as OR), or is Unicode-3.0 (a permissive licence for data tables).
fn accepted(expr: &str) -> bool {
    expr.split(" AND ").all(|part| {
        let p = part.trim_matches(|c| c == '(' || c == ')');
        p.split([' ', '/']).filter(|w| !w.is_empty() && *w != "OR").any(|alt| matches!(alt, "MIT" | "Apache-2.0")) || p == "Unicode-3.0"
    })
}

fn check(lockfile: &str) {
    let (lock, list) = (locked(lockfile), listed(lockfile));
    for (name, version) in lock.keys() {
        assert!(list.contains_key(&(name.clone(), version.clone())), "{name} {version} is in {lockfile} but not in DEPENDENCIES.md");
    }
    for ((name, version), licence) in &list {
        assert!(lock.contains_key(&(name.clone(), version.clone())), "{name} {version} is in DEPENDENCIES.md but not in {lockfile}");
        if name.starts_with("g7250-") {
            assert_eq!(licence, "MIT", "{name}: the firmware's own crate (decision 0151)");
        } else {
            assert!(accepted(licence), "{name} {version}: {licence} is not in the accepted set");
        }
    }
}

#[test]
fn every_crate_of_the_host_lockfile_is_listed_with_a_licence_the_firmware_can_take() {
    check("Cargo.lock");
}

#[test]
fn every_crate_of_the_board_lockfile_is_listed_with_a_licence_the_firmware_can_take() {
    check("board/Cargo.lock");
}

#[test]
fn the_accepted_set_takes_mit_or_apache_and_refuses_the_rest() {
    for ok in ["MIT", "MIT OR Apache-2.0", "Apache-2.0 OR MIT", "MIT/Apache-2.0", "Apache-2.0 / MIT", "Unlicense OR MIT", "(MIT OR Apache-2.0) AND Unicode-3.0"] {
        assert!(accepted(ok), "{ok}");
    }
    for bad in ["GPL-2.0-only", "MIT AND SSPL-1.0", "Unlicense", "BSD-3-Clause", "MITX"] {
        assert!(!accepted(bad), "{bad}");
    }
}
