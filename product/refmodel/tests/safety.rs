//! Sensors, sensor limits and the fault state (A3.4, Table A3-2, A3.5) of the model, with the simulated values of
//! safety.rs (placeholders until Annex P is measured). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use std::net::{Ipv4Addr, SocketAddrV4};

use g7250_refmodel::codes::*;
use g7250_refmodel::radio::{Config, Radio, Rx, Tx, MS, S};
use g7250_refmodel::safety::{code, sim};

const T3: i32 = 70_000; // Config builtin_pa_temp_t3_mc, LIMIT_PA_TEMP in force

fn host(p: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), p)
}
fn rx<'a>(src: SocketAddrV4, port: u16, data: &'a [u8]) -> Rx<'a> {
    Rx { src, local_port: port, to_ip: None, data }
}
fn hp(ptt: bool) -> Vec<u8> {
    let mut h = vec![0u8; 1444];
    h[4] = 1 | (ptt as u8) << 1;
    let pw = (14.1e6 * 4_294_967_296.0 / DSP_CLOCK_HZ as f64) as u32;
    h[329..333].copy_from_slice(&pw.to_be_bytes());
    h[345] = 255; // full drive
    h
}
fn regw(pairs: &[(u16, u32)]) -> Vec<u8> {
    let mut v = vec![0u8; 4];
    for (a, d) in pairs {
        v.extend_from_slice(&a.to_be_bytes());
        v.extend_from_slice(&d.to_be_bytes());
    }
    v
}
fn find(out: &[Tx], a: u16) -> Option<u32> {
    out.iter()
        .filter(|t| t.src_port == port::REGMAP)
        .flat_map(|t| t.data[4..].chunks(6).map(|c| (u16::from_be_bytes([c[0], c[1]]), u32::from_be_bytes([c[2], c[3], c[4], c[5]]))).collect::<Vec<_>>())
        .find(|(x, _)| *x == a)
        .map(|(_, v)| v)
}

struct B {
    r: Radio,
    a: SocketAddrV4,
    t: u64,
}

impl B {
    /// An armed owner session, TX unlocked (the simulated calibration set).
    fn armed() -> B {
        let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
        let a = host(50000);
        let mut g = vec![0u8; 60];
        g[37] = 0b1000;
        g[38] = 1;
        g[58] = 1;
        r.on_datagram(0, &rx(a, port::DISCOVERY, &g));
        r.on_datagram(0, &rx(a, port::HIGH_PRIORITY, &hp(false)));
        let mut b = B { r, a, t: 0 };
        b.w(&[(reg::TX_MODE_CLASS, 1)]);
        b.arm();
        b
    }
    fn at(&mut self, dt: u64) {
        let end = self.t + dt;
        while self.t < end {
            self.t += MS;
            self.r.tick(self.t);
            if self.t % (50 * MS) == 0 {
                let d = hp(self.r.session.as_ref().map_or(false, |s| s.s.hp.ptt));
                self.r.on_datagram(self.t, &rx(self.a, port::HIGH_PRIORITY, &d)); // keepalive, the same PTT
            }
        }
    }
    fn w(&mut self, pairs: &[(u16, u32)]) -> Vec<Tx> {
        self.t += MS;
        self.r.on_datagram(self.t, &rx(self.a, port::REGMAP, &regw(pairs)))
    }
    fn arm(&mut self) -> u32 {
        let tok = self.r.token;
        let out = self.w(&[(reg::TX_ARM, tok ^ ARM_MAGIC)]);
        find(&out, reg::TX_ARM_STATE).unwrap()
    }
    fn ptt(&mut self, on: bool) {
        self.at(20 * MS);
        self.t += MS;
        self.r.on_datagram(self.t, &rx(self.a, port::HIGH_PRIORITY, &hp(on)));
        self.at(50 * MS); // RF after the band relays (20 ms) and the T/R relay (20 ms) settled; RF gone 30 ms
    }
    fn set(&mut self, name: &str, v: Option<f64>) {
        self.r.sensors.set(name, v).unwrap();
    }
    fn reg(&self, a: u16) -> u32 {
        self.r.read(a).unwrap()
    }
    fn clear(&mut self) -> Option<u32> {
        let c = self.reg(reg::FAULT_CODE);
        find(&self.w(&[(reg::FAULT_CLEAR, c)]), reg::WRITE_STATUS).map(|v| v & 0xFF)
    }
}

#[test]
fn pa_temperature_t3_unkeys_and_inhibits_until_below_t3_minus_hysteresis() {
    let mut b = B::armed();
    b.ptt(true);
    assert!(b.r.tx.keyed);
    b.set("pa_temp_mc", Some(T3 as f64));
    b.at(2 * MS);
    assert!(!b.r.tx.keyed);
    assert_eq!(b.reg(reg::TX_STATE) >> 24, limit::PA_TEMP as u32, "limit id 3");
    assert_eq!(b.reg(reg::LIMIT_INHIBIT), 1 << limit::PA_TEMP);
    assert_eq!(b.reg(reg::TX_STATE) >> 5 & 1, 1, "TX_STATE bit 5");
    assert_eq!(b.reg(reg::TX_ARM_STATE) & 0xF, 2, "inhibited");
    assert_eq!(b.reg(reg::TRIP_COUNT), 1);
    b.ptt(false);
    b.ptt(true);
    assert!(!b.r.tx.keyed, "no key while inhibited");
    b.set("pa_temp_mc", Some((T3 - sim::HYST_MC + 1) as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::TX_ARM_STATE) & 0xF, 2, "inside the hysteresis: still inhibited");
    b.set("pa_temp_mc", Some((T3 - sim::HYST_MC - 1) as f64));
    b.at(2 * MS);
    assert_eq!((b.reg(reg::TX_ARM_STATE) & 0xF, b.reg(reg::LIMIT_INHIBIT)), (1, 0));
    b.ptt(false);
    b.ptt(true);
    assert!(b.r.tx.keyed, "a new edge keys");
}

#[test]
fn pa_overtemp_fault_hold_off_condition_and_no_rearm() {
    let mut b = B::armed();
    b.ptt(true);
    b.set("pa_temp_mc", Some(sim::T4_MC as f64));
    b.at(2 * MS);
    assert_eq!((b.reg(reg::SAFETY_STATE), b.reg(reg::FAULT_CODE), b.reg(reg::FAULT_CLASS)), (1, code::PA_OVERTEMP as u32, 1));
    assert!(!b.r.tx.keyed && !b.r.armed());
    assert_eq!(b.r.arm.drop, drop::FAULT);
    b.set("pa_temp_mc", Some(25_000.0));
    b.at(2 * MS);
    assert_eq!(b.clear(), Some(wr::NOT_CLEARABLE as u32), "within 10 s of the entry");
    b.at(10 * S);
    b.set("pa_temp_mc", Some(sim::T4_MC as f64 - 1.0)); // below T4 but not below T4 - hysteresis
    assert_eq!(b.clear(), Some(wr::NOT_CLEARABLE as u32), "condition not gone");
    b.set("pa_temp_mc", Some(25_000.0));
    let w = b.reg(reg::FAULT_CODE);
    assert_eq!(find(&b.w(&[(reg::FAULT_CLEAR, w + 1)]), reg::WRITE_STATUS).map(|v| v & 0xFF), Some(wr::BAD_VALUE as u32));
    assert_eq!(b.clear(), None, "cleared");
    assert_eq!((b.reg(reg::SAFETY_STATE), b.reg(reg::FAULT_FLAGS)), (0, 0));
    assert!(!b.r.armed(), "a clear does not re-arm");
    b.ptt(false); // an arm needs PTT 0 (B10.2 item 4)
    assert_eq!(b.arm() & 0xF, 1, "an arm is accepted again");
}

#[test]
fn arm_refused_in_fault() {
    let mut b = B::armed();
    b.set("pa_temp_mc", Some(sim::T4_MC as f64));
    b.at(2 * MS);
    let st = b.arm();
    assert_eq!((st & 0xF, st >> 8 & 0xFF), (0, arm::IN_FAULT as u32));
}

#[test]
fn three_swr_trips_in_10_s_are_swr_repeated() {
    let mut b = B::armed();
    for i in 0..3 {
        b.ptt(false);
        b.ptt(true);
        assert!(b.r.tx.keyed, "key {i}");
        b.set("fwd_power_mw", Some(10_000.0));
        b.set("rev_power_mw", Some(5_000.0)); // SWR about 5.8, above S2
        b.at(2 * MS);
        assert!(!b.r.tx.keyed);
        b.set("fwd_power_mw", Some(0.0)); // RF gone after the unkey
        b.set("rev_power_mw", Some(0.0));
    }
    assert_eq!((b.reg(reg::FAULT_CODE), b.reg(reg::TRIP_COUNT)), (code::SWR_REPEATED as u32, 3));
}

#[test]
fn a_missing_sensor_is_class_2_found_again_after_a_reset() {
    // 282ebbfa: the PA temperature, the sensor the simulated P-SEN-2 lists, missing past its detection time (600 s)
    let mut b = B::armed();
    b.set("pa_temp_mc", None);
    b.at(601 * S);
    assert_eq!((b.reg(reg::FAULT_CODE), b.reg(reg::FAULT_CLASS)), (code::SENSOR_IMPLAUSIBLE as u32, 2));
    b.at(11 * S);
    assert_eq!(b.clear(), Some(wr::NOT_CLEARABLE as u32), "class 2: only a reset");
    b.r.reset("software", Some("restart: management"));
    let t = b.t;
    b.r.tick(t + MS);
    assert_eq!(b.reg(reg::SAFETY_STATE), 0, "after the reset: not yet past the detection time");
    b.r.tick(t + 601 * S);
    assert_eq!(b.reg(reg::FAULT_CODE), code::SENSOR_IMPLAUSIBLE as u32, "found again after the reset");
    b.set("pa_temp_mc", Some(25_000.0));
    b.r.reset("software", Some("restart: management"));
    b.r.tick(t + 602 * S);
    assert_eq!(b.reg(reg::SAFETY_STATE), 0, "not stored across a reset");
}

#[test]
fn a_sensor_p_sen_2_does_not_list_is_not_judged_missing_or_not_282ebbfa() {
    let mut b = B::armed();
    for name in ["supply_mv", "current_ma", "rev_power_mw"] {
        b.set(name, None);
    }
    b.at(2 * S);
    assert_eq!(b.reg(reg::FAULT_CODE), 0, "supply, current and reverse power missing: not listed, not judged");
}

fn sen2_with(extra: &[(u8, u8, u32)]) -> Vec<u8> {
    // the simulated PA temperature entry (600 s), then (kind, index, detection ms) entries, raw words 0 to 4000
    let mut v = vec![1 + extra.len() as u8];
    for (k, i, d) in [(2u8, 0u8, 600_000u32)].iter().chain(extra.iter()) {
        v.extend_from_slice(&[*k, *i]);
        for x in [1_000u32, 2_000, *d] {
            v.extend_from_slice(&x.to_be_bytes());
        }
        v.extend_from_slice(&0u16.to_be_bytes());
        v.extend_from_slice(&4000u16.to_be_bytes());
    }
    v
}

#[test]
fn a_listed_sensor_the_model_does_not_read_is_missing_after_its_detection_time_282ebbfa() {
    for (kind, index) in [(4u8, 0u8), (6, 0)] {
        let cfg = Config { calibrated: true, sen2: Some(sen2_with(&[(kind, index, 5_000)])), ..Config::default() };
        let mut r = Radio::new(cfg, 0);
        r.reset("power-on", None);
        r.sensors.set("pa_temp_mc", Some(25_000.0)).unwrap();
        for t in [1u64, 2_000, 5_001] {
            r.tick(t * MS);
        }
        assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0, "kind {kind} index {index}: 5 s from the first read, not longer");
        r.tick(5_002 * MS);
        assert_eq!((r.read(reg::FAULT_CODE).unwrap(), r.read(reg::FAULT_CLASS).unwrap()),
                   (code::SENSOR_IMPLAUSIBLE as u32, 2), "kind {kind} index {index}: missing after its detection time");
    }
}

#[test]
fn a_listed_unread_sensor_is_not_judged_with_tx_bit_4_clear_282ebbfa() {
    let cfg = Config { calibrated: false, sen2: Some(sen2_with(&[(4, 0, 5_000)])), ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    r.reset("power-on", None);
    for t in [1u64, 10_000, 20_000] {
        r.tick(t * MS);
    }
    assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0, "0090: with tx bit 4 = 0 nothing is judged");
}

#[test]
fn the_third_entry_of_a_class_1_code_escalates_until_power_on() {
    let mut b = B::armed();
    for n in 1..=3u32 {
        b.set("pa_temp_mc", Some(sim::T4_MC as f64));
        b.at(2 * MS);
        assert_eq!(b.reg(reg::FAULT_CLASS), if n < 3 { 1 } else { 2 }, "entry {n}");
        b.set("pa_temp_mc", Some(25_000.0));
        b.at(11 * S);
        if n < 3 {
            assert_eq!(b.clear(), None);
        }
    }
    assert_eq!(b.clear(), Some(wr::NOT_CLEARABLE as u32), "escalated");
    b.r.reset("software", Some("restart: management"));
    b.set("pa_temp_mc", Some(sim::T4_MC as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::FAULT_CLASS), 2, "the count survives a RESTART");
    b.set("pa_temp_mc", Some(25_000.0));
    b.r.reset("power-on", None);
    b.set("pa_temp_mc", Some(sim::T4_MC as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::FAULT_CLASS), 1, "a power cycle clears the count");
}

#[test]
fn rf_while_not_keyed_after_t_blank() {
    let mut b = B::armed();
    b.set("fwd_power_mw", Some(sim::RF_NOT_KEYED_MW as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::SAFETY_STATE), 0, "at the threshold: not above it, no fault");
    b.set("fwd_power_mw", Some(sim::RF_NOT_KEYED_MW as f64 + 1.0));
    b.at(sim::T_BLANK_US / 2);
    assert_eq!(b.reg(reg::SAFETY_STATE), 1, "unkeyed since the start: past t_blank at once");
    assert_eq!((b.reg(reg::FAULT_CODE), b.reg(reg::FAULT_CLASS)), (code::RF_NOT_KEYED as u32, 2));
}

#[test]
fn tx_locked_nothing_acts() {
    let mut r = Radio::new(Config::default(), 0);
    r.sensors.set("pa_temp_mc", Some(200_000.0)).unwrap();
    r.sensors.set("supply_mv", None).unwrap();
    r.tick(MS);
    assert_eq!((r.read(reg::SAFETY_STATE), r.read(reg::LIMIT_INHIBIT)), (Some(0), Some(0)));
}

#[test]
fn a_while_keyed_sensor_reads_0_unkeyed() {
    // sensor.set while_keyed: the PA's output stops with the key, so an SWR trip is no RF while not keyed
    let mut b = B::armed();
    for _ in 0..3 {
        b.ptt(false);
        b.ptt(true);
        b.r.sensors.set_with("fwd_power_mw", Some(10_000.0), true).unwrap();
        b.r.sensors.set_with("rev_power_mw", Some(9_000.0), true).unwrap();
        b.at(50 * MS);
        assert!(!b.r.tx.keyed);
    }
    assert_eq!(b.reg(reg::FAULT_FLAGS), 1 << code::SWR_REPEATED, "SWR_REPEATED, no RF_NOT_KEYED");
}

#[test]
fn fault_action_trips_count_and_set_the_tripped_bit() {
    // Table B8-2: TRIP_COUNT and LIMIT_STATUS bit 16 + id count trips "UNKEY or stronger", FAULT included
    let mut b = B::armed();
    b.set("pa_temp_mc", Some(sim::T4_MC as f64));
    b.at(2 * MS);
    assert!(b.reg(reg::LIMIT_STATUS) & 1 << (16 + limit::PA_TEMP) != 0);
    assert!(b.reg(reg::TRIP_COUNT) >= 1);
    let mut b = B::armed();
    b.set("pa_temp_mc", None); // 282ebbfa: the listed PA temperature, missing past its detection time
    b.at(601 * S);
    assert_eq!(b.reg(reg::TRIP_COUNT), 1, "sensor plausibility (FAULT) is a trip");
    assert!(b.reg(reg::LIMIT_STATUS) & 1 << (16 + limit::SENSOR) != 0);
}

#[test]
fn temperature_cap_lifts_below_t2_minus_hysteresis() {
    let mut b = B::armed();
    b.set("pa_temp_mc", Some(sim::T2_MC as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 1, "REDUCE at T2");
    b.set("pa_temp_mc", Some((sim::T2_MC - sim::HYST_MC + 1) as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 1, "still capped inside the hysteresis");
    b.set("pa_temp_mc", Some((sim::T2_MC - sim::HYST_MC - 1) as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 0, "lifted below T2 minus the hysteresis");
}

#[test]
fn a_t3_below_t2_lowers_t2_and_t1_in_force_no_row_skipped_0138() {
    // T3 = 55 degC: between T1 (50) and T2 (60). T2 in force 55, T1 50.
    let t3 = 55_000;
    let mut b = B::armed();
    let out = b.w(&[(reg::LIMIT_PA_TEMP, t3 as u32)]);
    assert_eq!(find(&out, reg::LIMIT_PA_TEMP), Some(t3 as u32), "stricter: accepted");
    b.ptt(true);
    assert!(b.r.tx.keyed);
    b.set("pa_temp_mc", Some(52_000.0)); // above T1, below T3
    b.at(2 * MS);
    assert!(b.r.tx.keyed, "below T3: keyed");
    assert_eq!((b.reg(reg::LIMIT_STATUS) >> limit::PA_TEMP & 1, b.reg(reg::TX_STATE) >> 2 & 1), (1, 0), "WARN only");
    b.set("pa_temp_mc", Some(t3 as f64)); // at T3 = T2 in force: the strongest action, REDUCE and WARN with it
    b.at(2 * MS);
    assert!(!b.r.tx.keyed, "UNKEY at T3");
    assert_eq!(b.reg(reg::TX_STATE) >> 24, limit::PA_TEMP as u32);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 1, "REDUCE no later than the unkey (T2 in force = T3)");
    assert_eq!(b.reg(reg::LIMIT_STATUS) >> limit::PA_TEMP & 1, 1, "WARN or REDUCE bit");
    // writing 0 restores T3 and with it T1 and T2
    let out = b.w(&[(reg::LIMIT_PA_TEMP, 0)]);
    assert_eq!(find(&out, reg::LIMIT_PA_TEMP), Some(T3 as u32));
    b.set("pa_temp_mc", Some(25_000.0));
    b.at(2 * MS);
    b.ptt(false);
    b.ptt(true);
    assert!(b.r.tx.keyed, "inhibit lifted: keyed again");
    b.set("pa_temp_mc", Some(57_000.0)); // above the old T3 and below T2 60
    b.at(2 * MS);
    assert!(b.r.tx.keyed, "T3 70 again: keyed at 57 degC");
    assert_eq!((b.reg(reg::LIMIT_STATUS) >> limit::PA_TEMP & 1, b.reg(reg::TX_STATE) >> 2 & 1), (1, 0),
               "T2 60 again: WARN, no REDUCE at 57 degC");
}

#[test]
fn a_t3_below_t1_puts_all_three_rows_at_t3_0138() {
    let mut b = B::armed();
    b.w(&[(reg::LIMIT_PA_TEMP, 40_000)]);
    b.ptt(true);
    b.set("pa_temp_mc", Some(39_000.0));
    b.at(2 * MS);
    assert!(b.r.tx.keyed);
    assert_eq!(b.reg(reg::LIMIT_STATUS) >> limit::PA_TEMP & 1, 0, "below T1 in force (40): nothing");
    b.set("pa_temp_mc", Some(40_000.0));
    b.at(2 * MS);
    assert!(!b.r.tx.keyed);
    assert_eq!((b.reg(reg::TX_STATE) >> 2 & 1, b.reg(reg::LIMIT_STATUS) >> limit::PA_TEMP & 1), (1, 1));
}

#[test]
fn swr_judged_only_above_p_min() {
    let mut s = g7250_refmodel::safety::Sensors::default();
    s.set("fwd_power_mw", Some(sim::P_MIN_MW as f64)).unwrap();
    s.set("rev_power_mw", Some(sim::P_MIN_MW as f64 * 0.9)).unwrap();
    assert_eq!(s.swr_x1000(), None, "at P_min: not judged");
    s.set("fwd_power_mw", Some(sim::P_MIN_MW as f64 + 1.0)).unwrap();
    assert!(s.swr_x1000().is_some());
}

#[test]
fn under_voltage_while_unkeyed_0091a() {
    // 0091 (a), accepted 5 Dec 2026: below the lower value the inhibit is set unkeyed too
    let mut b = B::armed();
    b.set("supply_mv", Some((sim::SUPPLY_UNKEY_MV - 1) as f64));
    b.at(2 * MS);
    assert_eq!(b.reg(reg::LIMIT_INHIBIT), 1 << limit::SUPPLY_VOLTAGE);
    assert_eq!(b.reg(reg::TRIP_COUNT), 0, "an inhibit while unkeyed is no trip");
}

#[test]
fn inhibits_at_a_reset_0107a() {
    for proposed in [true] { // 0107 (a), accepted 5 Dec 2026
        let mut b = B::armed();
        b.set("supply_mv", Some(20_000.0)); // over-voltage: inhibit
        b.at(2 * MS);
        b.set("supply_mv", Some(13_800.0));
        b.r.reset("software", Some("restart: management"));
        b.at(MS);
        let want = if proposed { 1 << limit::SUPPLY_VOLTAGE } else { 0 };
        assert_eq!(b.reg(reg::LIMIT_INHIBIT), want, "0107a {proposed}: right after the reset");
        b.at(sim::SUPPLY_OK_US + 10 * MS);
        assert_eq!(b.reg(reg::LIMIT_INHIBIT), 0, "lifted 2 s inside the range from the first reading");
    }
}

#[test]
fn rf_log_carries_the_safety_actions_for_the_reaction_times() {
    // T-A3-02: REDUCE, LIMIT_STATUS and the fault entry are logged with their time (model only)
    let mut b = B::armed();
    b.r.rf.log = Some(Vec::new());
    b.ptt(true);
    let t0 = b.r.now;
    b.set("pa_temp_mc", Some(65_000.0)); // above T2: REDUCE
    b.at(2 * MS);
    b.set("pa_temp_mc", Some(85_000.0)); // above T4: FAULT PA_OVERTEMP
    b.at(2 * MS);
    let ev = b.r.rf.log.clone().unwrap();
    let first = |k: &str, v: u32| ev.iter().find(|(t, kk, vv)| *t >= t0 && *kk == k && *vv == v).map(|e| e.0);
    let red = first("reduce", 1).expect("reduce logged");
    assert!(red - t0 <= 2 * MS, "{} us", red - t0);
    assert!(first("fault", code::PA_OVERTEMP as u32).is_some(), "{ev:?}");
    assert!(ev.iter().any(|(_, k, v)| *k == "status" && v & (1 << limit::PA_TEMP) != 0), "{ev:?}");
}

#[test]
fn an_under_voltage_reduce_is_logged() {
    // the supply REDUCE reads the sensor directly: set between two ticks, it is logged at the next one
    let mut b = B::armed();
    b.r.rf.log = Some(Vec::new());
    b.ptt(true);
    let t0 = b.r.now;
    b.set("supply_mv", Some(11_000.0));
    b.at(2 * MS);
    let ev = b.r.rf.log.clone().unwrap();
    assert!(ev.iter().any(|(t, k, v)| *t >= t0 && *k == "reduce" && *v == 1 && *t - t0 <= 2 * MS), "{ev:?}");
}

#[test]
fn rf_log_gives_the_c_and_c_ages_at_the_keyed_timeout_and_the_standby() {
    // T-A3-13: the keyed timeout (B10.5, by KEYED_TIMEOUT + 10 ms) and the watchdog standby (B5.6, 1000-1100 ms),
    // each logged with the age of the last packet it judges. PTT without DUC I&Q: the underrun (B10.5, on by default) would unkey first: off here
    let mut b = B::armed();
    b.r.cfg.underrun = false;
    b.r.rf.log = Some(Vec::new());
    b.ptt(true);
    for _ in 0..1200 {
        b.t += MS;
        b.r.tick(b.t); // no High Priority packet any more
    }
    let ev = b.r.rf.log.clone().unwrap();
    let age = |k: &str| ev.iter().find(|e| e.1 == k).map(|e| e.2 as u64).unwrap_or_else(|| panic!("{k}: {ev:?}"));
    let kt = age("keyed_timeout");
    assert!(kt > 500 * MS && kt <= 510 * MS, "{kt}");
    let sb = age("standby");
    assert!(sb > 1000 * MS && sb <= 1100 * MS, "{sb}");
}

#[test]
fn a_watchdog_reset_is_wdt_reset_at_start_class_1_drop_reason_still_reset() {
    // A3.5 (T-A3-15, T-A3-38): the fault at the start after a processor watchdog reset; the drop reason stays 5
    let mut b = B::armed();
    b.r.reset("watchdog", None);
    b.at(2 * MS);
    assert_eq!((b.reg(reg::SAFETY_STATE), b.reg(reg::FAULT_CODE)), (1, code::WDT_RESET_AT_START as u32));
    assert_eq!(b.reg(reg::FAULT_FLAGS) >> code::WDT_RESET_AT_START & 1, 1);
    assert_eq!(b.reg(reg::TX_ARM_STATE) >> 16 & 0xFF, drop::RESET as u32);
    let mut p = B::armed();
    p.r.reset("power-on", None);
    p.at(2 * MS);
    assert_eq!(p.reg(reg::FAULT_CODE), 0, "a power-on is no fault");
}

#[test]
fn proposed_0107a_at_a_start_the_temperature_inhibit_comes_from_the_first_reading() {
    // 0107 (a), Table A3-2 PA temperature recovery: set if the first reading is at or above T3 minus the hysteresis
    let t3 = 70_000.0;
    for (on, temp, want) in [(true, t3 - 4_000.0, 1u32), (true, t3 - 6_000.0, 0)] {
        let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
        r.sensors.set("pa_temp_mc", Some(temp)).unwrap();
        r.reset("software", None);
        for t in 1..5u64 {
            r.tick(t * MS);
        }
        assert_eq!(r.read(reg::LIMIT_INHIBIT).unwrap() >> limit::PA_TEMP & 1, want, "0107a {on}, {temp}");
    }
}

fn ticked(cal: bool, temp: Option<f64>) -> Radio {
    let mut r = Radio::new(Config { calibrated: cal, ..Config::default() }, 0);
    r.sensors.set("pa_temp_mc", temp).unwrap();
    r.reset("power-on", None);
    for t in 1..5u64 {
        r.tick(t * MS);
    }
    r
}

#[test]
fn proposed_0090_an_out_of_range_temperature_is_implausible_only_with_tx_bit_4() {
    let code = |r: &Radio| r.read(reg::FAULT_CODE).unwrap();
    assert_eq!(code(&ticked(true, Some(200_000.0))), code::SENSOR_IMPLAUSIBLE as u32, "0090, calibrated");
    assert_eq!(code(&ticked(false, Some(200_000.0))), 0, "tx bit 4 = 0: read, not judged");
}

#[test]
fn proposed_0089_a_sensor_missing_at_start_is_sensor_implausible_class_2() {
    // 0137: the PA temperature is a P-SEN-2 sensor: missing once no word is read for longer than its detection time
    let mut r = ticked(true, None);
    assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0, "within the detection time (600 s): not yet");
    r.tick(601 * S);
    assert_eq!((r.read(reg::FAULT_CODE).unwrap(), r.read(reg::FAULT_CLASS).unwrap()), (code::SENSOR_IMPLAUSIBLE as u32, 2));
}

/// The radio after ticks at the given times (ms, from a power-on), the PA temperature set by `temp(t)` before each.
fn ticked_at(times_ms: &[u64], temp: impl Fn(u64) -> Option<f64>) -> Radio {
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    r.reset("power-on", None);
    for t in times_ms {
        r.sensors.set("pa_temp_mc", temp(*t)).unwrap();
        r.tick(*t * MS);
    }
    r
}

#[test]
fn p_sen_2_decodes_18_bytes_per_sensor_with_low_below_high_0137() {
    use g7250_refmodel::encodings::{decodes, sen2, simulated};
    let v = simulated("P-SEN-2").unwrap();
    assert_eq!(v.len(), 19);
    assert!(decodes("P-SEN-2", &v));
    let e = sen2(&v)[0];
    assert_eq!((e.kind, e.index, e.read_us, e.response_us, e.detect_ms, e.low, e.high), (2, 0, 1_000, 2_000, 600_000, 0, 4000));
    let mut eq = v.clone();
    eq[15..17].copy_from_slice(&4000u16.to_be_bytes());
    assert!(!decodes("P-SEN-2", &eq), "low at high: 48");
    eq[15..17].copy_from_slice(&4001u16.to_be_bytes());
    assert!(!decodes("P-SEN-2", &eq), "low above high: 48");
    assert!(!decodes("P-SEN-2", &v[..15]), "the old 14-byte entry");
}

#[test]
fn plausibility_out_of_range_on_the_raw_word_at_a_read_0137() {
    let code = |r: &Radio| r.read(reg::FAULT_CODE).unwrap();
    // raw = (T + 50 degC) / 0.05 degC: 150 degC is 4000 (inside), 150.05 degC 4001 (above high)
    assert_eq!(code(&ticked_at(&[1, 2], |_| Some(150_000.0))), code::PA_OVERTEMP as u32,
               "raw 4000: inside the range, so the T4 limit acts (PA_OVERTEMP), not plausibility");
    assert_eq!(code(&ticked_at(&[1, 2], |_| Some(25_000.0))), 0, "25 degC: raw 1500");
    assert_eq!(code(&ticked_at(&[1, 2], |_| Some(150_050.0))), code::SENSOR_IMPLAUSIBLE as u32, "raw 4001: out of range");
}

#[test]
fn plausibility_missing_after_the_detection_time_0137() {
    let code = |r: &Radio| r.read(reg::FAULT_CODE).unwrap();
    let missing_from_10 = |t: u64| if t >= 10 { None } else { Some(25_000.0) };
    let wobble = |t: u64| Some(25_000.0 + (t % 2) as f64 * 100.0); // not stuck meanwhile
    assert_eq!(code(&ticked_at(&[1, 10, 600_001], missing_from_10)), 0, "600 s without a word: not longer");
    assert_eq!(code(&ticked_at(&[1, 10, 600_002], wobble)), 0);
    assert_eq!(code(&ticked_at(&[1, 10, 600_002], missing_from_10)), code::SENSOR_IMPLAUSIBLE as u32,
               "the last word at 1 ms, none for 600.001 s");
}

#[test]
fn plausibility_stuck_temperature_over_the_detection_time_0137() {
    // Table A3-2 (7182a8db): temperature is expected to change over P-SEN-2's detection time, so a steady word
    // longer than that is stuck
    let code = |r: &Radio| r.read(reg::FAULT_CODE).unwrap();
    assert_eq!(code(&ticked_at(&[1, 300_000, 600_001], |_| Some(25_000.0))), 0, "600 s unchanged: not longer");
    assert_eq!(code(&ticked_at(&[1, 300_000, 600_002], |_| Some(25_000.0))), code::SENSOR_IMPLAUSIBLE as u32,
               "the same word for longer than 600 s: stuck");
    assert_eq!(code(&ticked_at(&[1, 300_000, 600_002], |t| Some(if t == 300_000 { 25_100.0 } else { 25_000.0 }))), 0,
               "a word that changed at 300 s: not stuck");
}

#[test]
fn plausibility_counts_from_the_first_judged_read_0137() {
    // tx bit 4 = 0: read, not judged; the stuck time starts when judging starts, and again at every start
    let mut r = Radio::new(Config { calibrated: false, ..Config::default() }, 0);
    r.reset("power-on", None);
    r.tick(MS);
    r.tick(700 * S);
    assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0);
    let mut r = ticked_at(&[1, 500_000], |_| Some(25_000.0));
    r.reset("software", Some("restart: management"));
    r.tick(500_001 * MS);
    r.tick(700_000 * MS);
    assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0, "200 s since the start: not stuck");
}

#[test]
fn the_simulated_conversion_round_trips_within_a_step() {
    use g7250_refmodel::safety::{eng_of, raw_of};
    for (name, v) in [("pa_temp_mc", 25_000i64), ("pa_temp_mc", 65_432), ("supply_mv", 13_800), ("fwd_power_mw", 5_000)] {
        let back = eng_of(name, raw_of(name, v));
        assert!((back - v).abs() < 50, "{name} {v} -> {back}");
    }
    assert_eq!(raw_of("pa_temp_mc", 1_000_000), 4095, "clamped to 12 bits");
}

#[test]
fn proposed_0102_tlm_pa_temp_valid_from_the_raw_word() {
    for on in [true] { // 0102, accepted 5 Dec 2026
        let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
        r.sensors.set("pa_temp_mc", Some(41_234.0)).unwrap();
        let want = g7250_refmodel::safety::eng_of("pa_temp_mc", g7250_refmodel::safety::raw_of("pa_temp_mc", 41_234));
        let (t, v) = (r.read(0x0300).unwrap() as i32 as i64, r.read(reg::SENSOR_VALID).unwrap());
        if on {
            assert_eq!((t, v >> 2 & 1), (want, 1), "0102: converted and valid");
        } else {
            assert_eq!((t, v), (0, 0), "without 0102: invalid");
        }
    }
}

#[test]
fn arm_during_a_commanded_reset_gets_maintenance_a1_9() {
    // spec 976e69e1 (T-A1-49): from a commanded reset's acceptance until the reset or its 59, an arm gets MAINTENANCE
    let mut b = B::armed();
    b.w(&[(reg::TX_ARM, 0)]); // disarmed
    b.r.reset_pending = true;
    let st = b.arm();
    assert_eq!((st & 0xF, st >> 8 & 0xFF), (0, arm::MAINTENANCE as u32));
    b.r.reset_pending = false;
    assert_eq!(b.arm() & 0xF, 1);
}

/// A coupler reading injected while keyed (sensor.set fwd_power_mw, while_keyed), as the emulator's T-A3-73 and
/// T-A3-02 give it.
fn coupler(b: &mut B, mw: f64) {
    b.r.sensors.set_with("fwd_power_mw", Some(mw), true).unwrap();
}

/// dt of radio time keyed by PTT: a DUC I&Q packet every ms, so the TX underrun (P-TIM-2, 75 ms) does not unkey, with
/// non-zero samples, so RF stays commanded (a run of zero samples longer than t_blank is a gap where "RF while not
/// keyed" judges the coupler, A3.9a item 6).
fn fed(b: &mut B, dt: u64) {
    let end = b.t + dt;
    while b.t < end {
        b.at(MS);
        let mut d = vec![0x01u8; 1444];
        d[0..4].copy_from_slice(&((b.t / MS) as u32).to_be_bytes());
        b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &d));
    }
}

#[test]
fn forward_power_held_over_l_unkeys_200_to_210_ms_after_the_reduce_6c5f83f1() {
    let mut b = B::armed();
    b.ptt(true);
    assert!(b.r.tx.keyed);
    coupler(&mut b, 150_000.0); // above L 100 W, and it stays there: the PA's REDUCE cannot bring the reading under
    fed(&mut b, MS);
    let start = b.r.fwd_reduce_since.expect("REDUCE started");
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 1, "REDUCE reported");
    while b.t < start + 199 * MS {
        fed(&mut b, MS);
    }
    assert!(b.r.tx.keyed, "still keyed 199 ms after the REDUCE");
    while b.r.tx.keyed && b.t < start + 220 * MS {
        fed(&mut b, MS);
    }
    assert!(!b.r.tx.keyed);
    assert!(b.t >= start + 200 * MS && b.t <= start + 210 * MS, "UNKEY {} ms after the REDUCE", (b.t - start) / MS);
    let ts = b.reg(reg::TX_STATE);
    assert_eq!((ts >> 16 & 0xFF, ts >> 2 & 1), (unkey::LIMIT as u32, 1), "reason LIMIT, REDUCE held to the next request");
    fed(&mut b, 100 * MS);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 1, "still held, unkeyed");
    coupler(&mut b, 0.0);
    b.ptt(false);
    b.ptt(true);
    assert!(b.r.tx.keyed);
    assert_eq!(b.reg(reg::TX_STATE) >> 2 & 1, 0, "the next TX request ends it");
}

#[test]
fn a_100_ms_window_back_inside_ends_the_run_and_a_new_excursion_starts_its_own_200_ms() {
    let mut b = B::armed();
    b.ptt(true);
    coupler(&mut b, 150_000.0);
    fed(&mut b, MS);
    let first = b.r.fwd_reduce_since.unwrap();
    fed(&mut b, 50 * MS);
    coupler(&mut b, 50_000.0); // back inside
    fed(&mut b, 120 * MS); // more than a 100 ms window inside: the run ends
    assert!(b.r.fwd_reduce_since.is_none());
    coupler(&mut b, 150_000.0);
    fed(&mut b, MS);
    let second = b.r.fwd_reduce_since.unwrap();
    assert!(second > first + 150 * MS);
    let d = first + 215 * MS - b.t;
    fed(&mut b, d); // past the first excursion's 200 ms: no UNKEY from it
    assert!(b.r.tx.keyed);
    while b.r.tx.keyed && b.t < second + 220 * MS {
        fed(&mut b, MS);
    }
    assert!(!b.r.tx.keyed && b.t >= second + 200 * MS && b.t <= second + 210 * MS);
}

#[test]
fn a_reading_inside_l_while_keyed_reduces_nothing() {
    let mut b = B::armed();
    b.ptt(true);
    coupler(&mut b, 50_000.0);
    fed(&mut b, 300 * MS);
    assert!(b.r.tx.keyed);
    assert!(b.r.fwd_reduce_since.is_none());
}

#[test]
fn an_underflow_feeds_zeros_rf_counted_from_the_last_non_zero_sample_fed_a3_9a_6() {
    // T-A3-57's underflow half: the host's DUC I&Q stops (shorter than the underrun time); the FIFO still holds what
    // the host sent ahead and feeds it first, then zeros. RF while not keyed is judged t_blank after the FIFO ran dry,
    // not t_blank after the last packet's arrival.
    let mut b = B::armed();
    b.ptt(true);
    fed(&mut b, 100 * MS); // a packet per ms, 240 samples, while the DUC takes 192: the FIFO fills ahead
    let (last, queued) = (b.t, b.r.duc_fifo.fill() as u64);
    let dry = last + queued * 1000 / g7250_refmodel::duc::SAMPLES_PER_MS;
    assert!(dry >= last + 15 * MS, "the FIFO holds at least 15 ms ({} samples)", queued);
    b.set("fwd_power_mw", Some((sim::RF_NOT_KEYED_MW + 1_000) as f64)); // RF present, not only while keyed
    while b.t < dry + sim::T_BLANK_US - MS {
        b.at(MS);
    }
    assert_eq!(b.reg(reg::FAULT_CODE), 0, "the queued samples are still fed: RF commanded");
    assert!(b.r.tx.keyed, "shorter than the underrun time: still keyed");
    b.at(3 * MS);
    assert_eq!(b.reg(reg::FAULT_CODE), code::RF_NOT_KEYED as u32, "t_blank after the FIFO ran dry");
}

#[test]
fn the_second_readers_pa_temperatures_are_read_not_missing_t_a3_84() {
    // T-A3-84 (e): PA temperature sensors 1-3 (kind 2, index 1-3) on the model's second reader are read, not missing
    let cfg = Config { calibrated: true, sen2: Some(sen2_with(&[(2, 1, 5_000)])), ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    r.reset("power-on", None);
    r.sensors.set("pa_temp_mc", Some(25_000.0)).unwrap();
    for t in [1u64, 2_000, 6_000, 10_000] {
        r.tick(t * MS);
    }
    assert_eq!(r.read(reg::FAULT_CODE).unwrap(), 0, "read by the second reader: in range, never missing");
}

fn sen2_only(entries: &[(u8, u8)]) -> Vec<u8> {
    let mut v = vec![entries.len() as u8];
    for (k, i) in entries {
        v.extend_from_slice(&[*k, *i]);
        for x in [1_000u32, 2_000, 600_000] {
            v.extend_from_slice(&x.to_be_bytes());
        }
        v.extend_from_slice(&0u16.to_be_bytes());
        v.extend_from_slice(&4000u16.to_be_bytes());
    }
    v
}

const LIM_SENSOR: u32 = 9;

#[test]
fn a_failed_reader_unkeys_with_limit_sensor_and_every_row_it_serves_t_a3_84_a() {
    // (a): keyed, ADC1 failed: unkey reason 4 with LIMIT_SENSOR, LIMIT_STATUS bits 16 + 9, + 2 and each row it serves
    // (3, 4, 5, 6, 10); the PA temperature P-SEN-2 lists on it: SENSOR_IMPLAUSIBLE in the same tick, after the trip
    let mut b = B::armed();
    b.ptt(true);
    assert!(b.r.tx.keyed);
    b.r.sensors.reader_failed = true;
    b.at(2 * MS);
    assert!(!b.r.tx.keyed);
    let ts = b.reg(reg::TX_STATE);
    assert_eq!((ts >> 16 & 0xFF, ts >> 24), (unkey::LIMIT as u32, LIM_SENSOR), "reason 4, LIMIT_SENSOR, not LIMIT_SWR");
    let ls = b.reg(reg::LIMIT_STATUS);
    for n in [9u32, 2, 3, 4, 5, 6, 10] {
        assert_eq!(ls >> (16 + n) & 1, 1, "LIMIT_STATUS bit 16 + {n}");
    }
    assert_eq!(b.reg(reg::FAULT_CODE), code::SENSOR_IMPLAUSIBLE as u32, "the listed PA temperature: detected at once");
}

#[test]
fn a_failed_reader_refuses_the_next_key_unlatched_t_a3_84_ab() {
    // (b): armed and unkeyed, the same failure: the next PTT edge does not key and is not latched. A P-SEN-2 with no
    // sensor on ADC1 (the second reader's only), so no fault ends the arm
    let mut b = B::armed();
    b.r.cfg.sen2 = Some(sen2_only(&[(2, 1)]));
    b.r.sensors.reader_failed = true;
    b.at(5 * MS);
    b.ptt(true);
    assert!(!b.r.tx.keyed, "the next PTT edge does not key");
    assert_eq!(b.reg(reg::FAULT_CODE), 0);
    b.r.sensors.reader_failed = false;
    b.at(100 * MS);
    assert!(!b.r.tx.keyed, "not latched: the PTT held through the failure does not key once the reader reads");
    b.ptt(false);
    b.ptt(true);
    assert!(b.r.tx.keyed, "a new PTT edge keys once the reader reads again");
}

#[test]
fn the_supply_value_alone_unknown_unkeys_with_its_own_id_t_a3_84_c() {
    // (c): keyed, the supply value alone unknown (missing), before P-SEN-2's detection time: reason 4 with id 5,
    // LIMIT_STATUS bit 16 + 5 set and bit 16 + 9 clear
    let mut b = B::armed();
    b.ptt(true);
    b.set("supply_mv", None);
    b.at(2 * MS);
    assert!(!b.r.tx.keyed);
    let ts = b.reg(reg::TX_STATE);
    assert_eq!((ts >> 16 & 0xFF, ts >> 24), (unkey::LIMIT as u32, limit::SUPPLY_VOLTAGE as u32));
    let ls = b.reg(reg::LIMIT_STATUS);
    assert_eq!((ls >> (16 + 5) & 1, ls >> (16 + 9) & 1), (1, 0));
    assert_eq!(b.reg(reg::FAULT_CODE), 0, "the supply is not listed, and before any detection time");
}

#[test]
fn uncalibrated_unknown_values_trip_nothing_t_a3_84_d() {
    // (d): tx bit 4 = 0, values unknown for want of calibration only: no trip from this rule
    let mut r = Radio::new(Config { calibrated: false, ..Config::default() }, 0);
    r.reset("power-on", None);
    for t in [1u64, 100, 1_000] {
        r.tick(t * MS);
    }
    assert_eq!((r.read(reg::LIMIT_STATUS).unwrap() >> 16, r.read(reg::FAULT_CODE).unwrap()), (0, 0));
}

#[test]
fn a_failed_reader_none_of_whose_sensors_is_listed_trips_alone_t_a3_84_e() {
    // (e): keyed, ADC1 failed with P-SEN-2 listing only the second reader's sensor: reason 4 with LIMIT_SENSOR, bit
    // 16 + 9, no SENSOR_IMPLAUSIBLE and no fault; the next key refused; once it reads again a new edge keys (no reset)
    let mut b = B::armed();
    b.r.cfg.sen2 = Some(sen2_only(&[(2, 1)]));
    b.ptt(true);
    assert!(b.r.tx.keyed);
    b.r.sensors.reader_failed = true;
    b.at(2 * MS);
    let ts = b.reg(reg::TX_STATE);
    assert_eq!((ts & 1, ts >> 16 & 0xFF, ts >> 24), (0, unkey::LIMIT as u32, LIM_SENSOR));
    assert_eq!(b.reg(reg::LIMIT_STATUS) >> (16 + 9) & 1, 1);
    assert_eq!((b.reg(reg::FAULT_CODE), b.reg(reg::SAFETY_STATE)), (0, 0), "no SENSOR_IMPLAUSIBLE, no fault");
    b.ptt(false);
    b.ptt(true);
    assert!(!b.r.tx.keyed, "refused while the reader stays failed");
    b.r.sensors.reader_failed = false;
    b.ptt(false);
    b.ptt(true);
    assert!(b.r.tx.keyed, "the model's form: a new PTT edge keys once the reader reads, no reset");
}

#[test]
fn the_forward_value_alone_unknown_unkeys_with_a_fed_rows_id_t_a3_84_f() {
    // (f), spec edb77ad1: keyed, forward power alone unknown: reason 4 with 2, 4 or 10 (the model: the lowest, 2),
    // LIMIT_STATUS bits 18, 20 and 26 set, 25 clear
    let mut b = B::armed();
    b.ptt(true);
    b.set("fwd_power_mw", None);
    b.at(2 * MS);
    assert!(!b.r.tx.keyed);
    let ts = b.reg(reg::TX_STATE);
    assert_eq!(ts >> 16 & 0xFF, unkey::LIMIT as u32);
    assert!([2u32, 4, 10].contains(&(ts >> 24)), "a fed row's id");
    let ls = b.reg(reg::LIMIT_STATUS);
    for n in [2u32, 4, 10] {
        assert_eq!(ls >> (16 + n) & 1, 1, "bit 16 + {n}");
    }
    assert_eq!(ls >> (16 + 9) & 1, 0, "LIMIT_SENSOR clear");
}
