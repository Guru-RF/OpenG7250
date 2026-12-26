// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The measurement build's 0.7 constants (`provisional_rf::P_RF_2`, `P_RF_3`, `CHAIN_A_BIT`; 0123
//! (a)) equal step 3b's data file, as its fixture `tests/rf_path_0_7.txt` records it
//! (`tools/rf_path_fixture.py`; docs/radio-day-build.md section 2). With no fixture, nothing is
//! built in. With one, every constant is the file's, byte for byte, so a hand transcription that
//! differs fails here. build.sh --measurement-image names the same file and SHA-256 in
//! out-measurement/BUILD.txt.
#![cfg(feature = "measurement")]

use g7250_radio::provisional_rf::{CHAIN_A_BIT, P_RF_2, P_RF_3};
use g7250_radio::record::TX_BANDS;

#[derive(Debug, PartialEq)]
struct Fixture {
    file: String,
    sha256: String,
    p_rf_2: Vec<u8>,
    p_rf_3: Vec<u8>,
    chain_a_bit: Vec<Option<u8>>,
}

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2) && s.bytes().all(|c| c.is_ascii_hexdigit()), "not hex: {s}");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn parse(text: &str) -> Fixture {
    let field = |k: &str| {
        let mut v = text.lines().filter_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix(": ")));
        let one = v.next().unwrap_or_else(|| panic!("the fixture has no {k}"));
        assert!(v.next().is_none(), "{k} twice");
        one.trim().to_string()
    };
    let sha256 = field("sha256");
    assert!(sha256.len() == 64 && sha256.bytes().all(|c| c.is_ascii_hexdigit()), "sha256: {sha256}");
    let bits = field("chain_a_bit").split_whitespace().map(|b| if b == "-" { None } else { Some(b.parse::<u8>().unwrap()) }).collect();
    Fixture { file: field("file"), sha256, p_rf_2: hex(&field("P-RF-2")), p_rf_3: hex(&field("P-RF-3")), chain_a_bit: bits }
}

fn fixture() -> Option<Fixture> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("rf_path_0_7.txt");
    std::fs::read_to_string(p).ok().map(|t| parse(&t))
}

#[test]
fn the_built_in_0_7_values_are_step_3b_s_file_byte_for_byte() {
    match fixture() {
        // Before step 3b: nothing built in, so the measurement build has no relays and keys
        // nothing (Annex P "Measurement build").
        None => {
            assert_eq!((P_RF_2, P_RF_3), (None, None), "constants built in without tests/rf_path_0_7.txt (tools/rf_path_fixture.py)");
            assert!(CHAIN_A_BIT.iter().all(Option::is_none), "a chain A bit built in without tests/rf_path_0_7.txt");
        }
        Some(f) => {
            assert_eq!(P_RF_2.map(|b| b.to_vec()), Some(f.p_rf_2.clone()), "P_RF_2 is not {}'s encoded P-RF-2", f.file);
            assert_eq!(P_RF_3.map(|b| b.to_vec()), Some(f.p_rf_3.clone()), "P_RF_3 is not {}'s encoded P-RF-3", f.file);
            assert_eq!(f.chain_a_bit.len(), TX_BANDS.len(), "{}: one bit per tx_band entry", f.file);
            assert_eq!(CHAIN_A_BIT.to_vec(), f.chain_a_bit, "CHAIN_A_BIT is not {}'s chain_a_bit", f.file);
            // The pair decodes and holds B10.5's bound, as the relays will take it.
            assert!(g7250_radio::calset::relay_timing(&f.p_rf_2, &f.p_rf_3).is_some(), "{}: the pair does not give a timing", f.file);
        }
    }
}

#[test]
fn the_fixture_format_reads_as_tools_rf_path_fixture_py_writes_it() {
    // The tool's output for ctl's sample pair (ctl_encodings.rs) and bits on bands 0-3.
    let text = "file: 00-11-22-33-44-55-P-RF-path-20261215T100000Z.json\n\
                sha256: 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n\
                P-RF-2: 00001a3600\n\
                P-RF-3: 010000000000016788\n\
                chain_a_bit: 0 1 2 3 - - - - - -\n";
    let f = parse(text);
    assert_eq!((f.p_rf_2.len(), f.p_rf_3.len()), (5, 9));
    assert_eq!(f.chain_a_bit, [Some(0), Some(1), Some(2), Some(3), None, None, None, None, None, None]);
    assert!(g7250_radio::calset::relay_timing(&f.p_rf_2, &f.p_rf_3).is_some());
}
