// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The register-map face of the M2 values that wait for radio measurements (PLAN 22; Annex P,
//! Table P-1): each register shows the safe placeholder of its row until the value is measured.
//! - P-ATU-1: `ATU_STATE` 5 (unknown), `ATU_TUNE` 1 rejected with `NOT_CALIBRATED`;
//! - P-ANT-1: `ANT_STATE` 0 (unknown), read-only;
//! - P-SEN-1: `TLM_*` 0, `SENSOR_VALID` 0, read-only; record `coupler` 0.
//!
//! The latch strobes behind P-ATU-1 and P-ANT-1 (PD13, PG2, PG5) are held inactive by the safe
//! state and never pulsed; that is tested in g7250-safety (safe_state.rs) and by the `forbidden`
//! source scan (g7250-layout).

use g7250_radio::record;
use g7250_radio::regmap::{ATU_STATE_UNKNOWN, Answer, Pair, RegMap, WriteCtx, addr::*};
use g7250_radio::telemetry::{self, Registers};
use g7250_safety::keypath::{KeyPath, Keyer};
use g7250_safety::tx::{ArmContext, KeyContext, MEASURED, TxCore, WriteReject};

struct Rf;
impl g7250_safety::tx::RfActuator for Rf {
    fn unkey(&mut self) {}
}
impl Keyer for Rf {
    fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
        false
    }
    fn cw_element(&mut self, _on: bool) {}
    fn atu_step(&mut self, _now: u64) -> Option<bool> {
        panic!("no ATU cycle may run before P-ATU-1")
    }
}

fn map() -> RegMap {
    RegMap::new(record::build(&record::Params { fw_version: 0x0001_0001, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None }))
}

fn write(m: &mut RegMap, tx: &mut TxCore, p: &[Pair]) -> Answer {
    let mut v = vec![0u8, 0, 0, 0];
    for (a, d) in p {
        v.extend_from_slice(&a.to_be_bytes());
        v.extend_from_slice(&d.to_be_bytes());
    }
    let mut rf = Rf;
    let mut path = KeyPath::new();
    let arm = ArmContext { run: true, level1_active: true, ..Default::default() };
    let mut c = WriteCtx { from_owner: true, busy: false, tx, rf: &mut rf, arm, key: KeyContext::default(), path: &mut path, now: 0 };
    m.handle(&v, &mut c)
}

/// The reject code of the `WRITE_STATUS` pair that follows the echo of a single write.
fn reject(a: &Answer) -> u32 {
    assert_eq!(a.pairs[1].0, WRITE_STATUS, "{:?}", a.pairs);
    a.pairs[1].1 & 0xFF
}

#[test]
fn atu_reads_unknown_and_a_tune_is_not_calibrated() {
    let (mut m, mut tx) = (map(), TxCore::new(1, &MEASURED));
    assert_eq!(m.read(ATU_STATE, &tx), Some(ATU_STATE_UNKNOWN));
    assert_eq!(ATU_STATE_UNKNOWN, 5);
    let a = write(&mut m, &mut tx, &[(ATU_TUNE, 1)]);
    assert_eq!(reject(&a), WriteReject::NotCalibrated as u32);
    assert_eq!(m.read(ATU_STATE, &tx), Some(5), "no tune started");
    // 0 aborts nothing and is accepted; any other value is BAD_VALUE.
    let a = write(&mut m, &mut tx, &[(ATU_TUNE, 0)]);
    assert!(a.pairs.iter().all(|&(r, _)| r != WRITE_STATUS), "{:?}", a.pairs);
    let a = write(&mut m, &mut tx, &[(ATU_TUNE, 2)]);
    assert_eq!(reject(&a), WriteReject::BadValue as u32);
    assert_eq!(m.read(ATU_STATE, &tx), Some(5));
}

#[test]
fn atu_state_is_read_only() {
    let (mut m, mut tx) = (map(), TxCore::new(1, &MEASURED));
    for v in [0, 1, 3] {
        let a = write(&mut m, &mut tx, &[(ATU_STATE, v)]);
        assert_eq!(a.pairs[0], (ATU_STATE, 5), "answered with the current value");
        assert_eq!(reject(&a), WriteReject::ReadOnly as u32);
    }
}

#[test]
// P-ANT-1 pending in this build: not the emulator keying build's simulated one (0129 (a)).
#[cfg(not(feature = "emu-keys"))]
fn antenna_reads_unknown_and_is_read_only() {
    let (mut m, mut tx) = (map(), TxCore::new(1, &MEASURED));
    assert_eq!(m.read(ANT_STATE, &tx), Some(0), "P-ANT-1: 0 unknown");
    for v in [1, 2] {
        let a = write(&mut m, &mut tx, &[(ANT_STATE, v)]);
        assert_eq!(a.pairs[0], (ANT_STATE, 0));
        assert_eq!(reject(&a), WriteReject::ReadOnly as u32);
    }
    assert_eq!(m.read(ANT_STATE, &tx), Some(0));
}

#[test]
fn telemetry_registers_read_as_the_uncalibrated_set_and_are_read_only() {
    let (mut m, mut tx) = (map(), TxCore::new(1, &MEASURED));
    // What the register map reads is what telemetry gives without a sensor calibration.
    let want = Registers::from_reading(Some(&telemetry::Raw { fwd: 100, rev: 10, pa_current: 5, pa_temp: 2000, supply: 3000 }), None);
    for (a, v) in want.pairs() {
        assert_eq!(m.read(a, &tx), Some(v), "{a:#06x}");
        let ans = write(&mut m, &mut tx, &[(a, 1)]);
        assert_eq!(reject(&ans), WriteReject::ReadOnly as u32, "{a:#06x}");
    }
    assert_eq!(m.read(SENSOR_VALID, &tx), Some(0));
}

#[test]
fn record_coupler_is_the_pending_value() {
    let r = record::build(&record::Params { fw_version: 0x0001_0001, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
    assert_eq!(r[0xBB], telemetry::pending::COUPLER, "record coupler (P-SEN-1)");
    assert_eq!(r[0x57] >> 16, telemetry::ADC_FULL_SCALE as u32, "cal_info N");
    assert_eq!(r[0x57] & 0x1F, 0, "cal_info: no constants filled (P-SEN-1)");
}

#[test]
fn absent_sensors_have_no_register_and_the_record_says_so_t_b9_06() {
    // One NTC (TLM_PA_TEMP 0 only) and no separate supply-current input ([HIS] HIS 85).
    let (mut m, mut tx) = (map(), TxCore::new(1, &MEASURED));
    for a in [TLM_PA_TEMP0 + 1, TLM_PA_TEMP0 + 2, TLM_PA_TEMP3, TLM_SUPPLY_CURRENT] {
        assert_eq!(m.read(a, &tx), None, "{a:#06x} is not in the map");
        let ans = write(&mut m, &mut tx, &[(a, 1)]);
        assert_eq!(ans.pairs[0], (a, 0), "answered with value 0");
        assert_eq!(reject(&ans), WriteReject::UnknownAddress as u32, "{a:#06x}");
    }
    for a in telemetry::PRESENT {
        assert_eq!(m.read(a, &tx), Some(0), "{a:#06x} present");
    }
    // The record: tlm_count descriptors, one per present register, the rest 0.
    let r = record::build(&record::Params { fw_version: 0x0001_0001, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
    assert_eq!(r[0xBE], 3, "tlm_count");
    let described: Vec<u16> = (0..3).map(|i| (r[0xBF + 2 * i] >> 16) as u16).collect();
    assert_eq!(described, telemetry::PRESENT);
    assert!(r[0xBF + 6..=0xCE].iter().all(|&w| w == 0));
    // Nothing pushes an absent register.
    let pushed: Vec<u16> = Registers::default().pairs().iter().map(|&(a, _)| a).collect();
    assert!(!pushed.iter().any(|a| [0x0301, 0x0302, 0x0303, 0x0305].contains(a)), "{pushed:?}");
}

#[test]
fn computed_telemetry_reads_back_and_sensor_valid_starts_the_session() {
    // With a law set (test values here), the register map reads what telemetry computed.
    let (mut m, tx) = (map(), TxCore::new(1, &MEASURED));
    m.tlm = Registers { pa_temp: -5_000, pa_current: 12_345, swr: 1_500, sensor_valid: telemetry::valid::PA_TEMP | telemetry::valid::PA_CURRENT };
    assert_eq!(m.read(TLM_PA_TEMP0, &tx), Some(-5_000i32 as u32), "m°C, signed");
    assert_eq!(m.read(TLM_PA_CURRENT, &tx), Some(12_345));
    assert_eq!(m.read(TLM_SWR, &tx), Some(1_500));
    assert_eq!(m.read(SENSOR_VALID, &tx), Some(0b10_0100));
    assert!(m.session_start_pairs(&tx).contains(&(SENSOR_VALID, 0b10_0100)), "pushed at a session start");
}
