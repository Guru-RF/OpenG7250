// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The freeze rule of Annex P as data, and record `tx` bit 4 from it (A1.12 item 3; 0035, 0096,
//! 0094 (b) point 6; 0115 (a)).
//!
//! Annex P, "Freeze rule": "Transmit stays disabled until every parameter of groups P-RF, P-PWR
//! and P-TIM, P-SEN-1 to P-SEN-4 and P-SEN-6, and P-RX-2, P-TX-1, P-ATU-1, P-ANT-1 and P-SYS-9, is
//! set". A1.12 item 3: "A unit value of Table P-1 counts as held when the stored set holds it; a
//! board value, and a fact or drill result the freeze rule names (P-TX-1, P-SYS-9), when the build
//! holds it (0094)." 0094 point 6: P-SEN-3, P-RF-2 and P-SEN-6 ("unit or board") are unit values
//! until a spec change marks them board.
//!
//! So bit 4 is a judgement over two sources: the stored set (unit values, written over the
//! network) and this build ([`BUILD_HOLDS`]: board values, facts and drill results, fixed in Table
//! P-1 by a spec change and built in). This build holds none of them, so no stored set can make
//! bit 4 = 1, whatever it holds: [`build_holds_its_part`] is false, a constant that
//! `board/app/src/main.rs` asserts at compile time.

/// Where a parameter of the freeze rule counts as held (A1.12 item 3; Table P-1 column "Kind").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// A unit value: when the stored calibration set holds it, and the firmware accepts it.
    Set,
    /// A board value, or a fact or drill result ("—"): when the build holds it.
    Build,
}

/// Every parameter the freeze rule names, with where it counts as held (Table P-1, "Kind":
/// unit, and "unit or board" until a spec change, is [`Held::Set`]; board and "—" are
/// [`Held::Build`]).
pub const FREEZE_RULE: [(&str, Held); 22] = [
    ("P-RF-1", Held::Build),
    ("P-RF-2", Held::Set),
    ("P-RF-3", Held::Build),
    ("P-RF-4", Held::Build),
    ("P-RF-5", Held::Build),
    ("P-PWR-1", Held::Set),
    ("P-PWR-2", Held::Build),
    ("P-PWR-3", Held::Build),
    ("P-PWR-4", Held::Build),
    ("P-PWR-5", Held::Set),
    ("P-TIM-1", Held::Build),
    ("P-TIM-2", Held::Build),
    ("P-SEN-1", Held::Set),
    ("P-SEN-2", Held::Build),
    ("P-SEN-3", Held::Set),
    ("P-SEN-4", Held::Build),
    ("P-SEN-6", Held::Set),
    ("P-RX-2", Held::Set),
    ("P-TX-1", Held::Build),
    // 0122 (b): a board value (Table P-1), no longer a unit value of the set.
    ("P-ATU-1", Held::Build),
    ("P-ANT-1", Held::Build),
    ("P-SYS-9", Held::Build),
];

/// The parameters of the freeze rule this build holds: board values, facts and drill results,
/// each added by a spec change that fixes it in Table P-1 (0094 (b) point 3). None yet.
#[cfg(not(feature = "emu-keys"))]
pub const BUILD_HOLDS: &[&str] = &[];

/// The emulator keying build (0129 (a)): every board id of the freeze rule, SIMULATED. The values
/// are the reference model's simulated ones (tb/v1.1 7e7ea26, encodings::simulated, byte for
/// byte: g7250_radio::calset::values's BUILD_P_* in this build); P-RF-1, P-RF-5, P-TX-1 and
/// P-SYS-9 are held by name with no value, P-RF-4 and P-ANT-1 by simulated values of this build
/// (coordinator, 10 Dec; spec names them in m4-evidence section 7). Never a unit's values.
#[cfg(feature = "emu-keys")]
pub const BUILD_HOLDS: &[&str] = &[
    "P-RF-1", "P-RF-3", "P-RF-4", "P-RF-5", "P-PWR-2", "P-PWR-3", "P-PWR-4", "P-TIM-1", "P-TIM-2", "P-SEN-2", "P-SEN-4", "P-TX-1", "P-ATU-1", "P-ANT-1",
    "P-SYS-9",
];

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn listed(id: &str, ids: &[&str]) -> bool {
    let mut i = 0;
    while i < ids.len() {
        if same(id, ids[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `build` holds every parameter of the freeze rule that counts as held by the build.
/// Only those count: an id of the rule held by the set does not count when the build names it.
pub const fn build_holds_part(build: &[&str]) -> bool {
    let mut i = 0;
    while i < FREEZE_RULE.len() {
        if matches!(FREEZE_RULE[i].1, Held::Build) && !listed(FREEZE_RULE[i].0, build) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether this build holds its part of the freeze rule ([`BUILD_HOLDS`]). False in every build
/// until the spec fixes the board values.
pub const fn build_holds_its_part() -> bool {
    build_holds_part(BUILD_HOLDS)
}

/// Record `tx` bit 4 (A1.12 item 3): every unit value of the freeze rule held by the stored set
/// (`set_holds(id)`: the set holds the id and the firmware accepts its value), and every other
/// parameter of the rule held by `build`. The caller passes [`BUILD_HOLDS`]; host tests pass
/// their own.
pub fn tx_calibrated(set_holds: impl Fn(&str) -> bool, build: &[&str]) -> bool {
    tx_calibrated_by(set_holds, |id| listed(id, build))
}

/// [`tx_calibrated`] with the build's side as a judgement per id (`build_holds(id)`), for a caller
/// that holds a board value only when the build's value for it is there and valid
/// (`g7250_radio::calset::values::build_holds`).
pub fn tx_calibrated_by(set_holds: impl Fn(&str) -> bool, build_holds: impl Fn(&str) -> bool) -> bool {
    FREEZE_RULE.iter().all(|&(id, held)| match held {
        Held::Set => set_holds(id),
        Held::Build => build_holds(id),
    })
}

/// The first parameter of the freeze rule not held, for a log line or a test.
pub fn first_missing(set_holds: impl Fn(&str) -> bool, build: &[&str]) -> Option<&'static str> {
    FREEZE_RULE.iter().find(|&&(id, held)| match held {
        Held::Set => !set_holds(id),
        Held::Build => !listed(id, build),
    }).map(|&(id, _)| id)
}

/// [`first_missing`] with the build's side as a judgement per id, as [`tx_calibrated_by`]: `None`
/// exactly when [`tx_calibrated_by`] is true.
pub fn first_missing_by(set_holds: impl Fn(&str) -> bool, build_holds: impl Fn(&str) -> bool) -> Option<&'static str> {
    FREEZE_RULE.iter().find(|&&(id, held)| match held {
        Held::Set => !set_holds(id),
        Held::Build => !build_holds(id),
    }).map(|&(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spec, from the copy in this tree (as `crates/radio/tests/register_table.rs`).
    const SPEC: &str = include_str!("../../../../spec/spec/network-interface.md");

    fn set_ids() -> std::vec::Vec<&'static str> {
        FREEZE_RULE.iter().filter(|e| e.1 == Held::Set).map(|e| e.0).collect()
    }
    fn build_ids() -> std::vec::Vec<&'static str> {
        FREEZE_RULE.iter().filter(|e| e.1 == Held::Build).map(|e| e.0).collect()
    }

    #[test]
    #[cfg(not(feature = "emu-keys"))]
    fn this_build_holds_no_part_of_the_rule_so_no_set_sets_bit_4() {
        assert!(BUILD_HOLDS.is_empty());
        assert!(!build_holds_its_part());
        // Whatever the stored set holds.
        assert!(!tx_calibrated(|_| true, BUILD_HOLDS));
        assert_eq!(first_missing(|_| true, BUILD_HOLDS), Some("P-RF-1"));
    }

    #[test]
    #[cfg(feature = "emu-keys")]
    fn the_emulator_keying_build_holds_every_board_id_simulated_0129() {
        let mut want = build_ids();
        let mut got = BUILD_HOLDS.to_vec();
        want.sort();
        got.sort();
        assert_eq!(got, want, "exactly the build's part of the rule");
        assert!(build_holds_its_part());
        assert!(!tx_calibrated(|_| false, BUILD_HOLDS), "a set holding nothing still calibrates nothing");
        assert!(tx_calibrated(|_| true, BUILD_HOLDS), "with every unit value in the stored set");
    }

    #[test]
    fn first_missing_by_is_none_exactly_when_tx_calibrated_by_holds_and_names_the_first_gap() {
        let build = build_ids();
        let holds = |id: &str| build.contains(&id);
        assert_eq!(first_missing_by(|_| true, holds), None);
        assert!(tx_calibrated_by(|_| true, holds));
        for &(id, held) in &FREEZE_RULE {
            let (set_ok, build_ok) = (|i: &str| held != Held::Set || i != id, |i: &str| holds(i) && (held != Held::Build || i != id));
            assert_eq!(first_missing_by(set_ok, build_ok), Some(id), "{id} alone missing");
            assert!(!tx_calibrated_by(set_ok, build_ok), "{id}");
        }
        // Several missing: the first in the rule's order.
        assert_eq!(first_missing_by(|_| false, |_| false), Some(FREEZE_RULE[0].0));
        assert_eq!(first_missing_by(|_| false, holds), Some(set_ids()[0]));
    }

    #[test]
    fn bit_4_needs_every_set_value_and_every_build_value_each_one_missing_clears_it() {
        let set = set_ids();
        let build = build_ids();
        assert_eq!(set.len() + build.len(), FREEZE_RULE.len());
        assert!(tx_calibrated(|_| true, &build), "everything held");
        assert_eq!(first_missing(|_| true, &build), None);
        // The whole build part held: its check runs to the end of the rule (boundary mutation,
        // m4-plan H1: an index past the end panics).
        assert!(build_holds_part(&build), "the build's whole part");
        for missing in &set {
            assert!(!tx_calibrated(|id| id != *missing, &build), "set without {missing}");
            assert_eq!(first_missing(|id| id != *missing, &build), Some(*missing));
        }
        for missing in &build {
            let less: std::vec::Vec<&str> = build.iter().copied().filter(|id| id != missing).collect();
            assert!(!tx_calibrated(|_| true, &less), "build without {missing}");
            assert!(!build_holds_part(&less));
        }
    }

    #[test]
    fn each_side_counts_only_its_own_ids() {
        let set = set_ids();
        let build = build_ids();
        // A set naming the build's ids does not stand in for the build (a set never holds them:
        // 48, 0094 point 6), and the build naming the set's ids does not stand in for the set.
        let mut all = build.clone();
        all.extend(set.iter().copied());
        assert!(!tx_calibrated(|id| build.contains(&id), &all), "the set holds only build ids");
        assert!(!tx_calibrated(|_| true, &set), "the build holds only set ids");
        // Ids outside the rule change nothing.
        let mut more = build.clone();
        more.extend(["P-SEN-5", "P-NET-1", "P-SYS-5"]);
        assert!(tx_calibrated(|_| true, &more));
        assert!(tx_calibrated(|id| set.contains(&id), &build), "exactly the set's ids");
    }

    #[test]
    fn the_rule_is_the_annex_p_list_and_the_kinds_are_table_p_1s() {
        // The freeze rule's text names these, groups P-RF, P-PWR and P-TIM in full.
        let start = SPEC.find("**Freeze rule**").expect("the freeze rule in the spec");
        // The rule's paragraph, up to its blank line (not a byte count: the text is UTF-8).
        let rule = SPEC[start..].split("\n\n").next().unwrap();
        assert!(rule.contains("Transmit stays disabled") && rule.contains("NOT_CALIBRATED"), "the whole paragraph: {rule}");
        for named in ["P-RF,", "P-PWR", "P-TIM", "P-SEN-1 to P-SEN-4", "P-SEN-6", "P-RX-2", "P-TX-1", "P-ATU-1", "P-ANT-1", "P-SYS-9", "P-SEN-5"] {
            assert!(rule.contains(named), "{named} in the rule's text");
        }
        // Every row of Table P-1 in the groups P-RF, P-PWR, P-TIM is in the list, and each id's
        // kind is Table P-1's: unit and "unit or board" are the set's, board and "—" the build's.
        let mut rows = 0;
        for line in SPEC.lines() {
            let cells: std::vec::Vec<&str> = line.split('|').map(str::trim).collect();
            if cells.len() < 4 || !cells[1].starts_with("P-") || cells[1].contains(' ') {
                continue;
            }
            let (id, kind) = (cells[1], cells[2]);
            if !["unit", "board", "unit or board", "—"].contains(&kind) {
                continue;
            }
            rows += 1;
            let in_group = ["P-RF-", "P-PWR-", "P-TIM-"].iter().any(|g| id.starts_with(g));
            match FREEZE_RULE.iter().find(|e| e.0 == id) {
                Some(&(_, held)) => {
                    let want = if kind.starts_with("unit") { Held::Set } else { Held::Build };
                    assert_eq!(held, want, "{id}: kind {kind}");
                }
                None => assert!(!in_group && !["P-SEN-1", "P-SEN-2", "P-SEN-3", "P-SEN-4", "P-SEN-6"].contains(&id), "{id} of Table P-1 missing from the rule"),
            }
        }
        assert!(rows >= 39, "Table P-1 read: {rows} rows");
        // And every id of the list has a row in Table P-1.
        for (id, _) in FREEZE_RULE {
            assert!(SPEC.contains(&format!("| {id} |")), "{id} in Table P-1");
        }
    }
}
