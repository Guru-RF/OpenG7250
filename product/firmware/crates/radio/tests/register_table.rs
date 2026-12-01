// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Every address of the spec's register table (B8, Table B8-2, as `product/spec/spec/register-map.yaml`
//! in this tree gives it) read through the register map, with the answer class it must give:
//! - a defined register answers with a value;
//! - a telemetry register of a sensor that is absent has no register: UNKNOWN_ADDRESS, and the
//!   record's `tlm_desc` does not list it (B8 "Every telemetry register exists only if the HIS
//!   confirms the sensor ... not reported as 0"; B8.4 "an address of an absent group"; T-B9-06);
//! - an address the table does not define answers UNKNOWN_ADDRESS (B8.4).
//! The table is read from the spec copy, so an address the spec adds that the firmware does not
//! answer fails here.

use g7250_radio::record::{build, Params};
use g7250_radio::regmap::RegMap;
use g7250_radio::telemetry;
use g7250_safety::tx::{MEASURED, TxCore};

const TABLE: &str = include_str!("../../../../spec/spec/register-map.yaml");

/// (first, last, name) of every register of the table.
fn spec_registers() -> Vec<(u16, u16, String)> {
    let mut out = Vec::new();
    for r in TABLE.split("\n  - name: ").skip(1) {
        let name = r.lines().next().unwrap().trim().trim_matches('"').to_string();
        let field = |k: &str| {
            r.lines().map(str::trim).find_map(|l| l.strip_prefix(k)).map(|v| u16::from_str_radix(v.trim().trim_start_matches("0x"), 16).unwrap())
        };
        let Some(a) = field("address: ") else { continue };
        let e = field("address_end: ").unwrap_or(a);
        out.push((a, e, name));
    }
    out
}

/// Registers that proposed decisions add before the spec's table holds them (prep branches only):
/// each must answer, and is not "undefined". Removed when the decision is accepted into the table.
const PROPOSED: &[(u16, &str)] = &[
    (0x0402, "ATU_MODE (proposed 0100)"),
    (0x0501, "ANT_SELECT (proposed 0099)"),
];

fn map() -> RegMap {
    RegMap::new(build(&Params { fw_version: 0x0001_0001, tx_implemented: true, tx_calibrated: false, rate_384: false, rx_rates: None }))
}

#[test]
fn every_register_of_the_spec_table_answers_with_its_class_b8() {
    let regs = spec_registers();
    assert!(regs.len() >= 30, "the table was read: {} registers", regs.len());
    let m = map();
    let tx = TxCore::new(1, &MEASURED);
    let record = |a: usize| m.read(a as u16, &tx).unwrap();
    // The record's tlm_desc (B4.8 0xBE-0xCE): the telemetry registers that exist.
    let (count, desc) = (record(0xBE), (0..8).map(|i| record(0xBF + 2 * i) >> 16).collect::<Vec<_>>());
    let listed = &desc[..count as usize];
    let mut absent = Vec::new();
    for (first, last, name) in &regs {
        for a in *first..=*last {
            let got = m.read(a, &tx);
            let tlm = (0x0300..=0x0306).contains(&a);
            if tlm && !telemetry::present(a) {
                // An absent sensor: no register, and not described in the record.
                assert_eq!(got, None, "{name} {a:#06x}: an absent sensor has no register (T-B9-06)");
                assert!(!listed.contains(&(a as u32)), "{name} {a:#06x}: absent but in tlm_desc");
                absent.push(a);
            } else {
                assert!(got.is_some(), "{name} {a:#06x}: defined by the spec, but no answer");
                if tlm {
                    assert!(listed.contains(&(a as u32)), "{name} {a:#06x}: present but not in tlm_desc");
                }
            }
        }
    }
    // This build's absent sensors (HIS-11): PA temperature sensors 1-3, a separate supply current.
    assert_eq!(absent, [0x0301, 0x0302, 0x0303, 0x0305]);
    // Every address the table does not define, over the whole map: UNKNOWN_ADDRESS (no value).
    let defined = |a: u16| regs.iter().any(|(f, l, _)| (*f..=*l).contains(&a)) || PROPOSED.iter().any(|(p, _)| *p == a);
    for (a, name) in PROPOSED {
        assert!(!regs.iter().any(|(f, l, _)| (*f..=*l).contains(a)), "{name} {a:#06x} is in the spec's table now: drop it from PROPOSED");
        assert!(m.read(*a, &tx).is_some(), "{name} {a:#06x}: proposed, but no answer");
    }
    for a in 0x0000..=0x0FFFu16 {
        if !defined(a) {
            assert_eq!(m.read(a, &tx), None, "{a:#06x}: not in the spec's table, but answered");
        }
    }
}

#[test]
fn an_unknown_address_is_answered_with_unknown_address_in_write_status_b8_4() {
    use g7250_radio::regmap::{addr, WriteCtx};
    use g7250_safety::keypath::{KeyPath, Keyer};
    use g7250_safety::tx::{ArmContext, KeyContext, KeyPermit, RfActuator};
    struct Rf;
    impl RfActuator for Rf {
        fn unkey(&mut self) {}
    }
    impl Keyer for Rf {
        fn key(&mut self, _: &KeyPermit<'_>) -> bool {
            false
        }
        fn cw_element(&mut self, _: bool) {}
        fn atu_step(&mut self, _: u64) -> Option<bool> {
            None
        }
    }
    let mut m = map();
    let mut tx = TxCore::new(1, &MEASURED);
    let mut k = KeyPath::new();
    // A write to an absent sensor's slot and to an undefined address, from the owner.
    for a in [0x0301u16, 0x0104] {
        let mut p = vec![0u8, 0, 0, 1];
        p.extend_from_slice(&a.to_be_bytes());
        p.extend_from_slice(&5u32.to_be_bytes());
        let mut c = WriteCtx { from_owner: true, busy: false, tx: &mut tx, rf: &mut Rf, arm: ArmContext::default(), key: KeyContext::default(), path: &mut k, now: 0 };
        let ans = m.handle(&p, &mut c);
        assert!(ans.pairs.contains(&(a, 0)), "{a:#06x}: answered with 0");
        let ws = ans.pairs.iter().find(|p| p.0 == addr::WRITE_STATUS).expect("WRITE_STATUS");
        assert_eq!((ws.1 >> 16, ws.1 & 0xFF), (a as u32, 1), "{a:#06x}: UNKNOWN_ADDRESS (1)");
    }
}
