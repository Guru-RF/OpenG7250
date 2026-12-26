// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The commit for `--version`: the short id of HEAD, with "-dirty" when the tool's own folder
//! has uncommitted changes. Without git (a source archive), G7250CTL_REV is taken as given, else
//! "unknown". The build runs again when HEAD, its branch or the index changes.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

fn main() {
    println!("cargo:rerun-if-env-changed=G7250CTL_REV");
    let rev = match std::env::var("G7250CTL_REV") {
        Ok(r) if !r.is_empty() => r,
        _ => match git(&["rev-parse", "--short=12", "HEAD"]) {
            Some(id) => {
                // Uncommitted changes in this folder (the tool) make the build "dirty".
                let dirty = Command::new("git").args(["diff-index", "--quiet", "HEAD", "--", "."]).status().map(|s| !s.success()).unwrap_or(false);
                for p in ["HEAD", "index", "packed-refs"] {
                    if let Some(path) = git(&["rev-parse", "--git-path", p]) {
                        println!("cargo:rerun-if-changed={path}");
                    }
                }
                if let Some(head_ref) = git(&["symbolic-ref", "-q", "HEAD"])
                    && let Some(path) = git(&["rev-parse", "--git-path", &head_ref])
                {
                    println!("cargo:rerun-if-changed={path}");
                }
                if dirty { format!("{id}-dirty") } else { id }
            }
            None => "unknown".into(),
        },
    };
    println!("cargo:rustc-env=G7250CTL_REV={rev}");
}
