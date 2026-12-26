// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! DEPENDENCIES.md lists every crate of Cargo.lock at its version, and every licence in it is
//! one g7250ctl (MIT, decision 0151) can take.

use std::collections::BTreeMap;

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// (name, version) of every package in Cargo.lock but g7250ctl itself.
fn locked() -> BTreeMap<String, String> {
    let lock = read("Cargo.lock");
    let mut out = BTreeMap::new();
    let mut name = None;
    for line in lock.lines() {
        if let Some(n) = line.strip_prefix("name = ") {
            name = Some(n.trim_matches('"').to_string());
        } else if let (Some(v), Some(n)) = (line.strip_prefix("version = "), name.take()) {
            out.insert(n, v.trim_matches('"').to_string());
        }
    }
    out.remove("g7250ctl");
    out
}

/// (name, (version, licence)) from the table of DEPENDENCIES.md.
fn listed() -> BTreeMap<String, (String, String)> {
    read("DEPENDENCIES.md")
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Crate"))
        .map(|l| {
            let f: Vec<&str> = l.split('|').map(str::trim).collect();
            (f[1].to_string(), (f[2].to_string(), f[3].to_string()))
        })
        .collect()
}

/// A licence expression g7250ctl can take: every AND part offers MIT or Apache-2.0, or is
/// Unicode-3.0 (a permissive licence for data tables).
fn accepted(expr: &str) -> bool {
    expr.split(" AND ").all(|part| {
        let p = part.trim_matches(|c| c == '(' || c == ')');
        p.split(" OR ").any(|alt| matches!(alt.trim(), "MIT" | "Apache-2.0")) || p == "Unicode-3.0"
    })
}

#[test]
fn every_locked_crate_is_listed_at_its_version() {
    let (lock, list) = (locked(), listed());
    for (name, version) in &lock {
        match list.get(name) {
            Some((v, _)) => assert_eq!(v, version, "{name}: Cargo.lock has {version}, DEPENDENCIES.md {v}"),
            None => panic!("{name} {version} is in Cargo.lock but not in DEPENDENCIES.md"),
        }
    }
    for name in list.keys() {
        assert!(lock.contains_key(name), "{name} is in DEPENDENCIES.md but no longer in Cargo.lock");
    }
}

#[test]
fn every_licence_is_one_g7250ctl_can_take() {
    for (name, (_, licence)) in listed() {
        if name == "g7250-proto" {
            assert_eq!(licence, "MIT", "the in-repository protocol crate");
        } else {
            assert!(accepted(&licence), "{name}: {licence} is not in the accepted set");
        }
    }
    assert!(accepted("(MIT OR Apache-2.0) AND Unicode-3.0"));
    assert!(accepted("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT"));
    assert!(!accepted("GPL-2.0-only"));
    assert!(!accepted("MIT AND SSPL-1.0"));
}
