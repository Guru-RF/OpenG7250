//! The RF path of A3.1b, A3.9 and A3.9a on the model (rfpath.rs; simulated t_settle 20 ms, t_rf_off 30 ms,
//! P_rf_off 1 W). No network. MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

use std::net::{Ipv4Addr, SocketAddrV4};

use g7250_refmodel::codes::*;
use g7250_refmodel::radio::{Config, Radio, Rx, MS};
use g7250_refmodel::rfpath::{T_RF_OFF_US, T_SETTLE_US};

fn rx<'a>(src: SocketAddrV4, port: u16, data: &'a [u8]) -> Rx<'a> {
    Rx { src, local_port: port, to_ip: None, data }
}
fn phase(hz: f64) -> [u8; 4] {
    ((hz * 4_294_967_296.0 / DSP_CLOCK_HZ as f64) as u32).to_be_bytes()
}
fn regw(pairs: &[(u16, u32)]) -> Vec<u8> {
    let mut v = vec![0u8; 4];
    for (a, d) in pairs {
        v.extend_from_slice(&a.to_be_bytes());
        v.extend_from_slice(&d.to_be_bytes());
    }
    v
}

struct B {
    r: Radio,
    a: SocketAddrV4,
    t: u64,
    ddc: f64,
    duc: f64,
    ptt: bool,
    /// CWX dot paddle held (High Priority byte 5 bits 0 and 1)
    dot: bool,
}

impl B {
    /// Armed, SSB, DDC0 7.1 MHz and DUC0 14.2 MHz (split, A3.1b), RF delay `rf_delay_ms`.
    fn new(rf_delay_ms: u8) -> B {
        let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
        let a = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 50000);
        let mut g = vec![0u8; 60];
        g[37] = 0b1000;
        g[38] = 1;
        g[58] = 1;
        r.on_datagram(0, &rx(a, port::DISCOVERY, &g));
        let mut duc = vec![0u8; 60];
        duc[13] = rf_delay_ms;
        r.on_datagram(0, &rx(a, port::DUC_SPECIFIC, &duc));
        let mut b = B { r, a, t: 0, ddc: 7.1e6, duc: 14.2e6, ptt: false, dot: false };
        b.hp();
        b.w(&[(reg::TX_MODE_CLASS, 1)]);
        let tok = b.r.token;
        b.w(&[(reg::TX_ARM, tok ^ ARM_MAGIC)]);
        b.r.rf.log = Some(Vec::new());
        b.at(50 * MS);
        b
    }
    fn hp(&mut self) {
        let mut h = vec![0u8; 1444];
        h[4] = 1 | (self.ptt as u8) << 1;
        h[5] = if self.dot { 0b011 } else { 0 };
        h[9..13].copy_from_slice(&phase(self.ddc));
        h[329..333].copy_from_slice(&phase(self.duc));
        self.t += MS;
        self.r.on_datagram(self.t, &rx(self.a, port::HIGH_PRIORITY, &h));
    }
    fn w(&mut self, pairs: &[(u16, u32)]) {
        self.t += MS;
        self.r.on_datagram(self.t, &rx(self.a, port::REGMAP, &regw(pairs)));
    }
    fn at(&mut self, dt: u64) {
        let end = self.t + dt;
        while self.t < end {
            self.t += MS;
            self.r.tick(self.t);
            if self.t % (40 * MS) == 0 {
                self.hp();
            }
        }
    }
    fn events(&self) -> Vec<(u64, &'static str, u32)> {
        self.r.rf.log.clone().unwrap_or_default()
    }
    fn when(&self, kind: &str, v: u32, after: u64) -> Option<u64> {
        self.events().iter().find(|e| e.1 == kind && e.2 == v && e.0 >= after).map(|e| e.0)
    }
}

#[test]
fn split_receive_in_7_mhz_state_key_in_14_mhz_with_settle_send_rf_delay() {
    let mut b = B::new(5);
    assert_eq!(b.r.rf.state, 3, "unkeyed: the state of DDC0 7.1 MHz (tx_band entry 3)");
    b.ptt = true;
    b.hp();
    let edge = b.t;
    assert!(b.r.keying() && !b.r.tx.keyed, "the edge accepted; the band relays settle while unkeyed first");
    b.at(80 * MS);
    let relay = b.when("relay", 5, edge).expect("relays to the 14 MHz TX state");
    let tr = b.when("tr", 1, edge).expect("T/R to TX");
    let send = b.when("send", 1, edge).expect("SEND");
    let rf = b.when("rf", 1, edge).expect("RF");
    assert!(relay + T_SETTLE_US <= tr, "the band relays settle before the key moves T/R (A3.9a items 3, 4)");
    assert!(tr + T_SETTLE_US <= send, "the T/R settle before SEND");
    assert_eq!(rf - send, 5 * MS, "the RF delay of DUC-specific byte 13");
    assert!(b.r.tx.keyed);
    // unkey: RF off at once, SEND released and T/R back after RF gone, then the receive state
    b.ptt = false;
    b.hp();
    let off = b.t;
    assert!(!b.r.tx.keyed);
    b.at(60 * MS);
    let send0 = b.when("send", 0, off).unwrap();
    let tr0 = b.when("tr", 0, off).unwrap();
    assert!(send0 >= off + T_RF_OFF_US && tr0 >= send0);
    assert_eq!(b.r.rf.state, 3, "back to the 7 MHz state");
}

#[test]
fn at_the_unkey_the_relays_move_in_a_later_write_than_sends_release() {
    // spec 8686ac46 (A3.9a): SEND released, then the relays (T/R, the band relays) in a later write, not the same one
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    assert!(b.r.tx.keyed);
    b.ptt = false;
    b.hp();
    let off = b.t;
    b.at(60 * MS);
    let send0 = b.when("send", 0, off).expect("SEND released");
    let tr0 = b.when("tr", 0, off).expect("T/R back");
    let relay = b.when("relay", 3, off).expect("the 7 MHz state");
    assert!(send0 >= off + T_RF_OFF_US, "SEND released after t_rf_off");
    assert!(tr0 > send0 && relay > send0, "the T/R relay and the band relays after SEND's release, in a later write");
    let same: Vec<_> = b.events().into_iter().filter(|e| e.0 == send0 && e.1 != "send").collect();
    assert!(same.is_empty(), "nothing else in SEND's release write: {:?}", same);
}

#[test]
fn while_keyed_a_duc0_change_to_another_state_unkeys_first() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(40 * MS);
    b.duc = 14.3e6; // the same tx_band entry: followed
    b.hp();
    assert!(b.r.tx.keyed);
    b.duc = 21.2e6; // entry 7: another TX state
    b.hp();
    assert!(!b.r.tx.keyed);
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() >> 16 & 0xFF, unkey::RF_PATH as u32);
    b.ptt = false;
    b.hp();
    b.at(60 * MS);
    b.duc = 14.2e6;
    b.ptt = true;
    b.hp();
    b.at(40 * MS);
    b.duc = 13.0e6; // out of every range
    b.hp();
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF, ts >> 24), (0, unkey::LIMIT as u32, limit::TX_FREQ as u32));
}

#[test]
fn a_waiting_key_is_refused_when_the_tx_state_changes() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(5 * MS);
    b.duc = 21.2e6;
    b.hp();
    assert!(!b.r.keying(), "refused, not latched");
    b.at(60 * MS);
    assert!(!b.r.tx.keyed);
}

#[test]
fn a_ddc0_change_while_keyed_is_deferred_to_the_return() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(40 * MS);
    b.ddc = 3.6e6; // entry 2
    b.hp();
    assert_eq!(b.r.rf.state, 5, "keyed: the TX state stays");
    b.ptt = false;
    b.hp();
    b.at(10 * MS);
    assert_eq!(b.r.rf.state, 5, "RF still going: no relay moves");
    b.at(50 * MS);
    assert_eq!(b.r.rf.state, 2, "after RF gone: the state of the new receive frequency");
}

#[test]
fn an_edge_while_rf_goes_waits_and_goes_straight_to_tx() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(40 * MS);
    b.ptt = false;
    b.hp();
    b.at(20 * MS); // inside t_rf_off
    b.ptt = true;
    b.hp();
    let edge = b.t;
    b.at(60 * MS);
    assert!(b.r.tx.keyed, "keyed within t_rf_off + t_settle");
    assert!(b.when("relay", 3, edge).is_none(), "no return to the receive state in between (item 3a)");
    // spec 8686ac46: the waiting key's relays in a later write than SEND's release
    let send0 = b.when("send", 0, edge).expect("SEND released");
    let same: Vec<_> = b.events().into_iter().filter(|e| e.0 == send0 && e.1 != "send").collect();
    assert!(same.is_empty(), "nothing else in SEND's release write: {:?}", same);
}

#[test]
fn rf_held_after_the_unkey_blocks_relays_and_faults_at_2_s() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(40 * MS);
    b.r.sensors.set("fwd_power_mw", Some(5_000.0)).unwrap();
    b.ptt = false;
    b.hp();
    b.r.sensors.set("fwd_power_mw", Some(5_000.0)).unwrap();
    b.at(500 * MS);
    assert!(b.r.rf.tr_tx, "RF present: no relay moves");
    b.at(1_600 * MS);
    assert_eq!(b.r.read(reg::FAULT_CODE).unwrap(), 10, "RF_NOT_KEYED at t_reset_wait");
}

#[test]
fn the_tune_carrier_comes_after_the_tx_state_and_settle() {
    let mut b = B::new(0);
    // the simulated full set (calibrated) holds P-ATU-1
    b.w(&[(reg::TX_MODE_CLASS, 2)]);
    b.w(&[(reg::ATU_TUNE, 1)]);
    let start = b.t;
    b.at(40 * MS);
    let relay = b.when("relay", 5, start).expect("14 MHz TX state");
    let rf = b.when("rf", 1, start).expect("tune carrier");
    assert!(rf >= relay + T_SETTLE_US);
    assert_eq!(b.r.tx.source, 4);
}

impl B {
    /// CW class, break-in, `iambic` or a straight key, 20 wpm (unit 60 ms), weight 50, hang delay `hang` ms.
    fn cw_with(hang: u16, iambic: bool) -> B {
        let mut b = B::new(0);
        let mut duc = vec![0u8; 60];
        duc[5] = 0x80 | if iambic { 0x08 } else { 0 };
        duc[9] = 20;
        duc[10] = 50;
        duc[11..13].copy_from_slice(&hang.to_be_bytes());
        b.t += MS;
        b.r.on_datagram(b.t, &rx(b.a, port::DUC_SPECIFIC, &duc));
        b.w(&[(reg::TX_MODE_CLASS, 2)]);
        b
    }
    fn cw(hang: u16) -> B {
        B::cw_with(hang, false)
    }
    fn paddle(&mut self, dot: bool) {
        self.dot = dot;
        self.hp();
    }
    fn hold(&mut self, ms: u64, dot: bool) {
        for _ in 0..ms / 10 {
            self.at(10 * MS - MS);
            self.paddle(dot);
        }
    }
}

/// DDC0 moved to DUC0's band and the relays settled: the receive state is the TX state, so a key needs no RF-path
/// change (no wait of A3.9a item 3; the switch to the TX state at the key is one, A3.1b).
fn same_band(b: &mut B) {
    b.ddc = b.duc;
    b.hp();
    b.at(50 * MS);
}

/// spec 6775dca2 (B10.5a item 4): with DDC0 in another band the key switches the band relays to the TX state (A3.9a
/// item 3); an iambic dot released during that wait forms no element and no RF, and is not latched.
#[test]
fn an_iambic_dot_released_in_item_3_s_wait_forms_no_element() {
    let mut b = B::cw_with(200, true);
    b.paddle(true);
    let edge = b.t;
    assert!(b.r.keying() && !b.r.tx.keyed, "the key waits for the band relays");
    b.at(5 * MS);
    b.paddle(false);
    b.at(300 * MS);
    let ev = b.events();
    assert!(!ev.iter().any(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge), "no RF: {ev:?}");
    assert!(!ev.iter().any(|e| e.1 == "key" && e.2 == 1 && e.0 >= edge), "no key");
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() & 1, 0, "not keyed");
    // the same with DUC0 moved to another band in the press packet itself (T-B10-51 (2))
    same_band(&mut b);
    b.duc = 7.1e6;
    b.paddle(true);
    let edge = b.t;
    b.at(5 * MS);
    b.paddle(false);
    b.at(300 * MS);
    assert!(!b.events().iter().any(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge), "no RF with the DUC0 change");
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() & 1, 0, "not keyed");
    // a dot held past the wait keys
    b.paddle(true);
    let edge = b.t;
    b.at(45 * MS);
    b.paddle(false);
    b.at(100 * MS);
    assert!(b.events().iter().any(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge), "held past the wait: keyed");
}

#[test]
fn first_cw_element_waits_for_rf_and_keeps_its_length_then_the_hang_delay() {
    let mut b = B::cw_with(200, true); // iambic: one dot of 1 unit (60 ms at 20 wpm)
    same_band(&mut b); // no RF-path change at the key: a release in item 4's sequence (spec 6775dca2)
    b.paddle(true);
    let edge = b.t;
    assert!(b.r.tx.keyed && !b.r.hw.tx_levels, "keyed at the press (no relay to move), no RF before the T/R settle");
    b.at(10 * MS);
    b.paddle(false); // released inside the mark: one dot (mode A)
    b.at(100 * MS);
    let ev = b.events();
    let on = ev.iter().find(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge).unwrap().0;
    let off = ev.iter().find(|e| e.1 == "rf" && e.2 == 0 && e.0 > on).unwrap().0;
    assert!(on >= edge + T_SETTLE_US, "RF after T/R and the settle");
    assert_eq!(off - on, 60 * MS, "the dot's full 60 ms from RF on, not shortened by the wait (B10.5a item 4)");
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() & 1, 1, "TX_STATE keyed through the hang delay");
    assert!(b.r.rf.send && b.r.rf.tr_tx, "SEND and T/R stay in TX between elements");
    // a second element inside the hang delay, after the dot's 1-unit space (the keyer decides at its end): RF at
    // once, no sequence
    b.at(50 * MS);
    b.paddle(true);
    let edge2 = b.t;
    b.at(2 * MS);
    let on2 = b.events().iter().find(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge2).unwrap().0;
    assert!(on2 - edge2 <= MS, "no sequence inside the transmission");
    b.paddle(false);
    let off2 = b.t;
    b.at(150 * MS);
    assert!(b.r.tx.keyed, "still inside the 200 ms hang delay");
    b.at(150 * MS); // the hang delay runs from the end of the dot's mark (60 ms after its RF on)
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF), (0, unkey::RELEASED as u32), "one unkey when the hang delay ends");
    b.at(50 * MS);
    let send0 = b.when("send", 0, off2).unwrap();
    assert!(send0 >= on2 + 60 * MS + 200 * MS + T_RF_OFF_US, "SEND released after the hang delay and RF gone");
    assert!(!b.r.rf.tr_tx);
}

#[test]
fn a_hang_delay_of_0_makes_every_element_a_transmission() {
    let mut b = B::cw_with(0, true);
    b.paddle(true); // dots held: each dot its own transmission, each with the key sequence
    let edge = b.t;
    b.at(400 * MS);
    b.paddle(false);
    let ons: Vec<u64> = b.events().iter().filter(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge).map(|e| e.0).collect();
    let trs = b.events().iter().filter(|e| e.1 == "tr" && e.2 == 1 && e.0 >= edge).count();
    assert!(ons.len() >= 2, "the keyer goes on after each element's unkey: {ons:?}");
    assert!(trs >= 2, "T/R to TX again for each element");
}

#[test]
fn the_keyed_timeout_ends_the_hang_delay_with_reason_2() {
    let mut b = B::cw(2000);
    b.paddle(true);
    b.hold(60, true);
    b.paddle(false);
    // no High Priority packets from here: the keyed timeout (500 ms) ends the hang delay
    let last = b.t;
    while b.t < last + 600 * MS {
        b.t += MS;
        b.r.tick(b.t);
    }
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF), (0, unkey::KEYED_TIMEOUT as u32));
}

#[test]
fn a_held_first_element_at_60_wpm_is_not_advanced_by_paddle_packets() {
    // unit 20 ms = t_settle: the paddle keepalives during the wait must not run the held mark out
    let mut b = B::cw_with(500, true);
    let mut duc = vec![0u8; 60];
    duc[5] = 0x88;
    duc[9] = 60;
    duc[10] = 50;
    duc[11..13].copy_from_slice(&500u16.to_be_bytes());
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::DUC_SPECIFIC, &duc));
    b.paddle(true);
    let edge = b.t;
    for _ in 0..19 {
        b.at(9 * MS);
        b.paddle(true);
    }
    b.paddle(false);
    b.at(100 * MS);
    let ev = b.events();
    let ons: Vec<u64> = ev.iter().filter(|e| e.1 == "rf" && e.2 == 1 && e.0 >= edge).map(|e| e.0).collect();
    let offs: Vec<u64> = ev.iter().filter(|e| e.1 == "rf" && e.2 == 0 && e.0 >= edge).map(|e| e.0).collect();
    assert!(ons.len() >= 4, "dots keep coming: {ons:?}");
    assert_eq!(offs[0] - ons[0], 20 * MS, "the first mark full length");
}

#[test]
fn a_straight_key_first_key_down_keeps_its_held_length() {
    let mut b = B::cw(500);
    b.paddle(true);
    let press = b.t;
    for _ in 0..30 {
        b.at(9 * MS);
        b.paddle(true);
    }
    b.paddle(false);
    let release = b.t;
    b.at(100 * MS);
    let ev = b.events();
    let on = ev.iter().find(|e| e.1 == "rf" && e.2 == 1 && e.0 >= press).unwrap().0;
    let off = ev.iter().find(|e| e.1 == "rf" && e.2 == 0 && e.0 > on).unwrap().0;
    assert_eq!(off - on, release - press, "held {} us, key-down {} us", release - press, off - on);
}

#[test]
fn a_key_released_before_rf_returns_to_receive() {
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(2 * MS);
    assert_eq!(b.r.rf.state, 5, "the band relays move to the TX state during the wait");
    assert!(!b.r.tx.keyed && !b.r.rf.tr_tx, "no key yet: the relays settle first");
    b.ptt = false;
    b.hp();
    b.at(2 * MS);
    assert!(!b.r.keying() && !b.r.rf.tr_tx && !b.r.rf.send, "released in the wait: no key, back to receive");
    assert_eq!(b.r.rf.state, 3, "the receive state of DDC0");
}

#[test]
fn keyed_rises_at_the_key_not_at_rf_and_a_release_in_the_sequence_unkeys() {
    // spec's check of the RF path (30 Nov): TX_STATE bit 0 and keyed_at at T/R to TX (A3.4d, Table B8-2, B10.9)
    let mut b = B::new(10); // RF delay 10 ms
    b.ptt = true;
    b.hp();
    let edge = b.t;
    b.at(25 * MS); // the band relays settled (20 ms), T/R moved: keyed, no RF yet
    let tr = b.when("tr", 1, edge).expect("T/R to TX");
    assert!(b.r.tx.keyed, "keyed from the key (T/R)");
    assert!(!b.r.hw.tx_levels, "no RF yet: the T/R settle and the RF delay come first");
    assert_eq!(b.r.session.as_ref().unwrap().keyed_at, Some(tr), "the TX time counts from the key");
    b.ptt = false;
    b.hp();
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF), (0, unkey::RELEASED as u32), "a release in the sequence is an unkey");
    b.at(60 * MS);
    assert!(b.when("rf", 1, edge).is_none(), "no RF came");
    assert!(!b.r.rf.tr_tx, "T/R back after RF gone");
}

#[test]
fn a_cwx_element_while_a_ptt_key_waits_stops_the_keyer() {
    let mut b = B::cw_with(500, true);
    b.ptt = true;
    b.hp(); // the PTT key waits for the band relays
    b.paddle(true); // a CWX element meanwhile: refused, the keyer stops (A3.1a, A3.9a item 3)
    b.ptt = false;
    b.hp();
    b.at(100 * MS);
    let ev = b.events();
    assert!(!ev.iter().any(|e| e.1 == "rf" && e.2 == 1), "no element keys while held after the refusal: {ev:?}");
    b.paddle(false);
    b.at(60 * MS);
    b.paddle(true); // a new request edge keys
    b.at(100 * MS);
    assert!(b.events().iter().any(|e| e.1 == "rf" && e.2 == 1));
}

#[test]
fn atu_tune_while_a_ptt_key_waits_gets_keyed_a3_9a_item_3() {
    let mut b = B::new(0);
    b.w(&[(reg::TX_MODE_CLASS, 2)]);
    b.ptt = true;
    b.hp(); // the PTT key waits for the band relays (7 -> 14 MHz)
    let mut v = vec![0u8; 4];
    v.extend_from_slice(&reg::ATU_TUNE.to_be_bytes());
    v.extend_from_slice(&1u32.to_be_bytes());
    b.t += MS;
    let out = b.r.on_datagram(b.t, &rx(b.a, port::REGMAP, &v));
    let ws = out.iter().filter(|t| t.src_port == port::REGMAP)
        .flat_map(|t| t.data[4..].chunks(6).map(|c| (u16::from_be_bytes([c[0], c[1]]), u32::from_be_bytes([c[2], c[3], c[4], c[5]]))).collect::<Vec<_>>())
        .find(|(a, _)| *a == reg::WRITE_STATUS).map(|(_, v)| v & 0xFF);
    assert_eq!(ws, Some(wr::KEYED as u32));
    b.at(60 * MS);
    assert_eq!(b.r.tx.source, 1, "the PTT keys, no tune cycle");
}

#[test]
fn the_maximum_continuous_tx_time_from_the_key_hang_delay_included() {
    // Table A3-2 / A3.4d: LIMIT_TX_TIME 2000 ms (stricter than the built-in 5 min): CW elements with gaps shorter
    // than the hang delay make one transmission, unkeyed 2 s after its key with reason 4, limit id 7, arm kept
    let mut b = B::cw_with(500, true);
    b.w(&[(reg::LIMIT_TX_TIME, 2000)]);
    let edge = b.t;
    for _ in 0..30 {
        // a dot every 100 ms: gaps well inside the hang delay, and no paddle bit held over 1 s (the cap, B10.5a)
        b.paddle(true);
        b.at(40 * MS);
        b.paddle(false);
        b.at(60 * MS);
    }
    let key = b.when("key", 1, edge).unwrap();
    let end = b.when("key", 0, edge).expect("unkeyed by the TX time");
    assert!((end - key) >= 2000 * MS && end - key <= 2000 * MS + 10 * MS, "{} ms", (end - key) / MS);
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts >> 16 & 0xFF, ts >> 24), (unkey::LIMIT as u32, limit::TX_TIME as u32));
    assert!(b.r.armed(), "arm kept");
}

#[test]
fn the_tune_power_comes_before_rf_and_before_the_first_atu_relay_a3_9b_item_3() {
    let mut b = B::new(0);
    b.w(&[(reg::TX_MODE_CLASS, 2)]);
    b.w(&[(reg::ATU_TUNE, 1)]);
    let start = b.t;
    b.at(120 * MS);
    let ev = b.events();
    let idx = |k: &str| ev.iter().position(|e| e.0 >= start && e.1 == k);
    let (tp, rf, relay) = (idx("tune_power").expect("tune power"), idx("rf").expect("rf"), idx("atu_relay").expect("atu relay"));
    assert!(tp < rf && rf < relay, "{ev:?}");
    assert!(ev[relay].0 >= ev[rf].0 + g7250_refmodel::radio::ATU_STEP_US);
    let steps = ev.iter().filter(|e| e.1 == "atu_relay").count();
    assert!(steps >= 2, "a step every 20 ms of tune carrier");
    // the steps stop with the cycle
    b.w(&[(reg::ATU_TUNE, 0)]);
    b.at(100 * MS);
    let after = b.events().iter().filter(|e| e.1 == "atu_relay").count();
    b.at(100 * MS);
    assert_eq!(b.events().iter().filter(|e| e.1 == "atu_relay").count(), after, "no step after the abort");
}

impl B {
    /// `ms` of time with a DUC I&Q packet (small non-zero samples) about every 1.25 ms: 4 in every 5 ms.
    fn iq(&mut self, ms: u64, seq: &mut u32) {
        for _ in 0..ms {
            self.at(MS);
            if self.t / MS % 5 != 0 {
                let mut p = vec![0u8; 1444];
                p[0..4].copy_from_slice(&seq.to_be_bytes());
                for k in 0..240 {
                    p[4 + 6 * k + 2] = 64;
                }
                *seq += 1;
                self.r.on_datagram(self.t, &rx(self.a, port::DUC_IQ, &p));
            }
        }
    }
}

fn underrun_on(b: &mut B) {
    b.r.cfg.underrun = true;
}

#[test]
fn without_the_switch_no_underrun_unkey() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false; // --underrun off (on by default since step 3)
    b.ptt = true;
    b.hp();
    b.at(500 * MS);
    assert!(b.r.tx.keyed, "--underrun off: PTT without DUC I&Q stays keyed");
}

#[test]
fn ptt_without_duc_iq_unkeys_after_the_underrun_time_from_the_key_b10_5() {
    let mut b = B::new(0);
    underrun_on(&mut b);
    b.ptt = true;
    b.hp();
    let edge = b.t;
    b.at(300 * MS);
    let key = b.when("key", 1, edge).expect("keyed");
    let end = b.when("key", 0, edge).expect("unkeyed by the underrun");
    let d = end - key;
    assert!(d > g7250_refmodel::duc::UNDERRUN_US && d <= g7250_refmodel::duc::UNDERRUN_US + 10 * MS, "{d}");
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!(ts >> 16 & 0xFF, 3, "reason 3");
    assert!(b.r.armed(), "arm kept");
}

#[test]
fn a_stream_at_the_nominal_rate_keeps_the_key_and_its_end_unkeys_after_the_underrun_time() {
    let mut b = B::new(0);
    underrun_on(&mut b);
    let mut seq = 1;
    b.iq(20, &mut seq);
    b.ptt = true;
    b.hp();
    b.iq(400, &mut seq);
    assert!(b.r.tx.keyed, "fed: no underrun");
    let stop = b.t;
    b.at(300 * MS);
    let end = b.when("key", 0, stop).expect("unkeyed after the stream stopped");
    // the FIFO runs empty a few ms after the last packet; then the underrun time
    assert!(end - stop > g7250_refmodel::duc::UNDERRUN_US, "{}", end - stop);
    assert!(end - stop <= g7250_refmodel::duc::UNDERRUN_US + 60 * MS, "{}", end - stop);
}

#[test]
fn the_underrun_is_waived_with_cw_selected_and_break_in_clear_b10_5b() {
    let mut b = B::new(0);
    underrun_on(&mut b);
    let mut duc = vec![0u8; 60];
    duc[5] = 0x02; // CW selected, break-in clear
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::DUC_SPECIFIC, &duc));
    b.ptt = true;
    b.hp();
    b.at(500 * MS);
    assert!(b.r.tx.keyed);
}

/// Split (DDC0 7.1 MHz receive state 3, DUC0 14.2 MHz TX state 5): key, release, and wait until the return to the
/// receive state starts (relay 3 after the unkey); its time.
fn key_release_until_return(b: &mut B) -> u64 {
    b.r.cfg.underrun = false; // PTT without DUC I&Q: the underrun would unkey first
    b.ptt = true;
    b.hp();
    b.at(60 * MS);
    assert!(b.r.tx.keyed);
    let un = b.t;
    b.ptt = false;
    b.hp();
    for _ in 0..100 {
        b.at(MS);
        if let Some(t) = b.when("relay", 3, un) {
            return t;
        }
    }
    panic!("no return to the receive state");
}

#[test]
fn relays_settle_variant_an_edge_during_the_return_waits_for_it_then_the_tx_state_a3_9a_3a() {
    let mut b = B::new(0);
    b.r.rf.settle_first = true;
    let ret = key_release_until_return(&mut b);
    b.at(5 * MS);
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    let tx = b.when("relay", 5, edge).expect("the TX state commanded");
    let key = b.when("key", 1, edge).expect("keyed");
    assert!(tx >= ret + T_SETTLE_US, "the TX state only after the return settled: {} us", tx - ret);
    assert!(key >= tx + T_SETTLE_US, "and settled again");
    assert!(key - edge <= 30_000 + T_SETTLE_US, "within the bound: {} us", key - edge);
}

#[test]
fn relays_settle_variant_with_a_shorter_bound_the_edge_is_refused_a3_9a_3() {
    let mut b = B::new(0);
    b.r.rf.settle_first = true;
    b.r.rf.t_rf_off_us = 5_000; // bound 5 + 20 = 25 ms
    let _ret = key_release_until_return(&mut b);
    b.at(2 * MS);
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(100 * MS);
    assert_eq!(b.when("key", 1, edge), None, "refused: the wait (return settle + TX settle) exceeds the bound");
    assert!(!b.r.tx.keyed);
    b.at(100 * MS);
    assert!(!b.r.tx.keyed, "not latched");
}

#[test]
fn redirect_default_an_edge_during_the_return_goes_straight_to_the_tx_state_a3_9a_3a() {
    let mut b = B::new(0);
    let ret = key_release_until_return(&mut b);
    b.at(2 * MS);
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    let tx = b.when("relay", 5, edge).expect("the TX state commanded");
    assert!(tx < ret + T_SETTLE_US, "commanded at once, not after the return settled");
    assert!(b.when("key", 1, edge).is_some());
}

impl B {
    /// A DUC-specific packet: break-in (iambic off), 20 wpm, weight 50, hang delay `hang`, byte 59 `att`.
    fn duc59(&mut self, hang: u16, att: u8, cw: bool) {
        let mut duc = vec![0u8; 60];
        if cw {
            duc[5] = 0x80;
            duc[9] = 20;
            duc[10] = 50;
            duc[11..13].copy_from_slice(&hang.to_be_bytes());
        }
        duc[59] = att;
        self.t += MS;
        self.r.on_datagram(self.t, &rx(self.a, port::DUC_SPECIFIC, &duc));
    }
    fn att_events(&self, after: u64) -> Vec<(u64, u32)> {
        self.events().into_iter().filter(|e| e.0 >= after && e.1 == "rx_att").map(|e| (e.0, e.2)).collect()
    }
}

#[test]
fn byte_59_unkeyed_applies_at_once_keyed_by_ptt_at_the_return_spec_ef61499() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    let t0 = b.t;
    b.duc59(0, 3, false);
    assert_eq!(b.att_events(t0).last().map(|e| e.1), Some(3), "unkeyed: at once");
    b.ptt = true;
    b.hp();
    b.at(60 * MS);
    assert!(b.r.tx.keyed);
    let t1 = b.t;
    b.duc59(0, 5, false);
    b.at(20 * MS);
    assert!(b.att_events(t1).is_empty(), "keyed: deferred");
    assert!(b.r.tx.keyed, "PTT: no unkey");
    let un = b.t;
    b.ptt = false;
    b.hp();
    b.at(80 * MS);
    let ev = b.att_events(un);
    assert_eq!(ev.last().map(|e| e.1), Some(5));
    assert!(ev[0].0 >= un + 30_000, "after RF gone");
}

#[test]
fn byte_59_in_a_cw_gap_ends_the_hang_delay_during_an_element_it_is_deferred_spec_ef61499() {
    let mut b = B::cw_with(500, false);
    b.duc59(500, 1, true);
    // a change in the gap ends the hang delay, reason 6, applied after RF gone
    b.paddle(true);
    b.at(60 * MS);
    b.paddle(false);
    b.at(80 * MS);
    assert!(b.r.tx.keyed, "in the hang delay");
    let g = b.t;
    b.duc59(500, 2, true);
    b.at(60 * MS);
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF), (0, 6), "the hang delay ended, reason 6");
    assert_eq!(b.att_events(g).last().map(|e| e.1), Some(2));
    // a change during an element: deferred; repeated in the next gap it keeps the hang delay; applied at the end
    b.at(100 * MS);
    let t = b.t;
    b.paddle(true);
    b.at(60 * MS);
    b.duc59(500, 4, true);
    b.at(10 * MS);
    b.paddle(false);
    b.at(80 * MS);
    b.duc59(500, 4, true);
    b.at(50 * MS);
    assert!(b.r.tx.keyed, "the repeat in the gap keeps the hang delay");
    assert!(b.att_events(t).is_empty(), "deferred while keyed");
    b.at(600 * MS);
    assert!(!b.r.tx.keyed);
    assert_eq!(b.att_events(t).last().map(|e| e.1), Some(4), "applied at the end of the transmission");
}

#[test]
fn after_a_stop_or_a_watchdog_standby_the_band_relays_keep_the_receive_state_a3_6_b5_4() {
    // A3.6 (spec, 1 Dec): at a stop, a watchdog standby, a link loss or a takeover only the TX-side part of the safe
    // state applies; the receive relay state that follows DDC0 stays for a restart by the same host (B5.4)
    for standby in [false, true] {
        let mut b = B::new(0);
        b.ddc = 14.2e6;
        b.hp();
        b.at(30 * MS);
        assert_eq!(b.r.rf.state, 5);
        let t0 = b.t;
        if standby {
            for _ in 0..1_200 {
                b.t += MS;
                b.r.tick(b.t); // no C&C: the watchdog standby after 1 s
            }
            assert!(b.r.session.is_none(), "standby");
        } else {
            let mut h = vec![0u8; 1444]; // a stop
            h[9..13].copy_from_slice(&phase(14.2e6));
            b.t += MS;
            b.r.on_datagram(b.t, &rx(b.a, port::HIGH_PRIORITY, &h));
            for _ in 0..50 {
                b.t += MS;
                b.r.tick(b.t);
            }
        }
        let moved: Vec<_> = b.events().into_iter().filter(|e| e.0 >= t0 && e.1 == "relay").collect();
        assert!(moved.is_empty(), "standby {standby}: no band relay moves: {moved:?}");
        assert_eq!(b.r.rf.state, 5);
    }
}

fn band_closed_14(b: &mut B, _on: bool) {
    b.r.cfg.underrun = false;
    b.r.mgmt_mut().conf.band_limits[4] = 0; // the 14 MHz entry at 0 W
}

#[test]
fn proposed_0084_a_band_at_0_w_is_closed_no_key_bit_3() {
    let mut b = B::new(0);
    band_closed_14(&mut b, true);
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(100 * MS);
    assert_eq!(b.when("key", 1, edge), None, "no key");
    assert_eq!((b.when("tr", 1, edge), b.when("send", 1, edge)), (None, None), "no T/R, no SEND");
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() >> 3 & 1, 1, "TX_STATE bit 3");
}

#[test]
fn proposed_0084_keyed_a_retune_into_a_closed_band_unkeys_tx_freq() {
    let mut b = B::new(0);
    band_closed_14(&mut b, true);
    b.duc = 7.1e6;
    b.hp();
    b.ptt = true;
    b.hp();
    b.at(100 * MS);
    assert!(b.r.tx.keyed, "keyed on 7.1 MHz");
    b.duc = 14.2e6;
    b.hp();
    b.at(5 * MS);
    let ts = b.r.read(reg::TX_STATE).unwrap();
    assert_eq!((ts & 1, ts >> 16 & 0xFF, ts >> 24), (0, 4, 1), "reason 4, LIMIT_TX_FREQ");
    assert!(b.r.armed(), "arm kept");
}

fn stop_with_7_1(b: &mut B) {
    let mut h = vec![0u8; 1444];
    h[4] = 0; // run clear
    h[9..13].copy_from_slice(&phase(7.1e6));
    h[329..333].copy_from_slice(&phase(14.2e6));
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::HIGH_PRIORITY, &h));
}

#[test]
fn proposed_0108_a_stop_moves_no_relay_and_a_restart_on_the_same_frequency_none_b5_4() {
    for on in [true] { // 0108, accepted 5 Dec 2026
        let mut b = B::new(0);
        b.ddc = 14.2e6;
        b.hp();
        b.at(30 * MS);
        assert_eq!(b.r.rf.state, 5, "receiving in the 14 MHz state");
        let t0 = b.t;
        stop_with_7_1(&mut b);
        for _ in 0..50 {
            b.t += MS;
            b.r.tick(b.t);
        }
        let moved: Vec<_> = b.events().into_iter().filter(|e| e.0 >= t0 && e.1 == "relay").collect();
        // with or without the switch: today's text keeps the receive relay state at a stop (A3.6, B5.4; 998fea6),
        // and the model applies no field of a stop packet
        assert!(moved.is_empty(), "0108 {on}: no relay moves after the stop: {moved:?}");
        let t1 = b.t;
        b.hp(); // the restart: run and DDC0 14.2 MHz
        b.at(30 * MS);
        assert!(b.events().iter().all(|e| !(e.0 >= t1 && e.1 == "relay")), "no relay at the restart");
    }
}

#[test]
fn proposed_0099_ant_select_ant_state_and_keyed() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    b.w(&[(reg::ANT_SELECT, 2)]);
    assert_eq!((b.r.read(reg::ANT_SELECT).unwrap(), b.r.read(reg::ANT_STATE).unwrap()), (2, 2));
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    assert!(b.r.tx.keyed);
    b.w(&[(reg::ANT_SELECT, 1)]);
    assert_eq!(b.r.read(reg::ANT_STATE).unwrap(), 2, "KEYED: not applied");
    assert!(b.r.tx.keyed, "PTT keyed: a refusal, no unkey");
}

#[test]
fn proposed_0100_atu_mode_sets_atu_state_and_is_keyed_while_keyed() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    b.w(&[(reg::ATU_MODE, 1)]);
    assert_eq!(b.r.read(reg::ATU_STATE).unwrap(), 1);
    b.w(&[(reg::ATU_MODE, 0)]);
    assert_eq!(b.r.read(reg::ATU_STATE).unwrap(), 0);
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    b.w(&[(reg::ATU_MODE, 1)]);
    assert_eq!(b.r.read(reg::ATU_MODE).unwrap(), 0, "KEYED: not applied");
}

#[test]
fn proposed_0103_the_tuned_state_per_band_and_antenna_lost_at_a_restart() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    b.w(&[(reg::TX_MODE_CLASS, 2)]);
    b.w(&[(reg::ATU_TUNE, 1)]); // DUC0 14.2 MHz, antenna 1
    b.at(500 * MS);
    assert_eq!(b.r.read(reg::ATU_STATE).unwrap(), 3, "tuned");
    let stored = *b.r.atu.memory.values().next().expect("stored");
    // a key on 7.1 MHz, then back to 14.2 MHz: the 14 MHz state recalled at that key
    b.at(2_100 * MS);
    b.duc = 7.1e6;
    b.hp();
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    b.ptt = false;
    b.hp();
    b.at(100 * MS);
    b.duc = 14.2e6;
    b.hp();
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    let rec: Vec<_> = b.events().into_iter().filter(|e| e.0 >= edge && e.1 == "atu_recall").collect();
    assert!(b.r.tx.keyed && rec.iter().any(|e| e.2 == stored), "the 14 MHz state recalled: {rec:?}");
    b.ptt = false;
    b.hp();
    b.at(100 * MS);
    // a RESTART: in RAM only, the ATU bypassed on 14 MHz
    b.r.reset("software", None);
    assert!(b.r.atu.memory.is_empty() && b.r.atu.current == 0);
}

fn hp_att(b: &mut B, att: u8) {
    let mut h = vec![0u8; 1444];
    h[4] = 1 | (b.ptt as u8) << 1;
    h[9..13].copy_from_slice(&phase(b.ddc));
    h[329..333].copy_from_slice(&phase(b.duc));
    h[1443] = att;
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::HIGH_PRIORITY, &h));
}

#[test]
fn proposed_0101_byte_1443_steps_frontend_state_deferred_while_keyed_preamp_keyed() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    b.r.record[0x53] |= 1 << 6; // group 6 present: the simulated set holds P-RF-4
    let fe = |b: &B| b.r.read(reg::FRONTEND_STATE).unwrap() & 0xFF;
    hp_att(&mut b, 12);
    assert_eq!(fe(&b), 10, "12 dB: the nearest step, 10");
    hp_att(&mut b, 15);
    assert_eq!(fe(&b), 20, "15 dB: a tie, the higher step");
    b.ptt = true;
    hp_att(&mut b, 15);
    b.at(80 * MS);
    assert!(b.r.tx.keyed);
    let t0 = b.t;
    hp_att(&mut b, 0);
    b.at(5 * MS);
    assert_eq!(fe(&b), 20, "keyed: deferred");
    b.w(&[(reg::RX_PREAMP, 1)]);
    assert_eq!(b.r.read(reg::RX_PREAMP).unwrap(), 0, "RX_PREAMP while keyed: KEYED");
    b.ptt = false;
    hp_att(&mut b, 0);
    b.at(80 * MS);
    let at = b.events().into_iter().find(|e| e.0 >= t0 && e.1 == "fe_att").expect("applied after the unkey");
    assert!(at.2 == 0 && at.0 >= b.when("key", 0, t0).unwrap() + 30_000, "after RF gone: {at:?}");
}

#[test]
fn without_p_rf_4_byte_1443_changes_nothing_and_group_6_is_absent() {
    let mut b = B::new(0);
    // the record's group 6 bit stays clear: no P-RF-4 here
    b.r.record[0x53] &= !(1 << 6);
    hp_att(&mut b, 20);
    assert_eq!(b.r.read(reg::FRONTEND_STATE), None, "group 6 absent");
}

/// 0128 (accepted 6 Dec 2026): in a measurement build, while the flag is set, 50 MHz keys under the flag's cap (the
/// cap in force there, not the lower of it and the band's 0 W maximum); the record's entry and the C-3 limit stay
/// 0 W; with the flag cleared 50 MHz is closed (0084); another band keeps the lower of the cap and its maximum.
#[test]
fn proposed_0128_50_mhz_under_the_flag_keys_at_the_flag_cap() {
    let flagged = |cap_mw: u32| {
        let mut b = B::new(0);
        b.r.cfg.underrun = false;
        b.r.cfg.measurement_build = true;
        b.r.meas_cap_mw = cap_mw;
        b.duc = 50.1e6;
        b.hp();
        b.at(30 * MS);
        b
    };
    let mut b = flagged(5_000);
    assert_eq!(b.r.mgmt_mut().conf.band_limits[9], 0, "C-3 (GET_CONFIG tag 8) at 50 MHz stays 0 W");
    assert_eq!(b.r.band_max_mw(9), 0, "the record's 50 MHz entry stays 0 W");
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(100 * MS);
    assert!(b.when("key", 1, edge).is_some() && b.r.tx.keyed, "keyed at 50.1 MHz under the flag");
    assert_eq!(b.r.read(reg::TX_STATE).unwrap() >> 3 & 1, 0, "not outside the ranges");
    assert_eq!(b.r.l_band_mw(), 5_000.0, "the cap in force at 50 MHz is the flag's cap");
    // the flag cleared: closed again, as 0084
    let mut c = flagged(0);
    let edge = c.t + MS;
    c.ptt = true;
    c.hp();
    c.at(100 * MS);
    assert_eq!(c.when("key", 1, edge), None, "flag cleared: no key at 50.1 MHz");
    assert_eq!(c.r.read(reg::TX_STATE).unwrap() >> 3 & 1, 1, "TX_STATE bit 3");
    // another band under the flag: the lower of the cap and its maximum (0105 item 4)
    let mut d = flagged(5_000);
    d.duc = 14.2e6;
    d.hp();
    d.at(10 * MS);
    assert!(d.r.band_max_mw(4) > 5_000 && d.r.l_band_mw() <= 5_000.0, "14 MHz: at most the cap");
    d.r.meas_cap_mw = 0;
    d.at(5 * MS);
    assert!(d.r.l_band_mw() > 5_000.0, "without the flag the cap does not act");
}

#[test]
fn hw_observe_tr_lines_follow_the_relay_not_rf_on() {
    // openg7250, 6 Dec 2026: the T/R lines of hw.observe follow the T/R relay (rf.log "tr"), so between CW elements
    // inside the hang delay they stay at TX while RF is off, and return to RX only with the relay, after RF gone
    let mut b = B::cw_with(200, true);
    same_band(&mut b);
    assert!(!b.r.tr_lines_tx(), "unkeyed: RX");
    b.paddle(true);
    b.at(10 * MS);
    b.paddle(false); // one dot
    b.at(100 * MS); // the dot's mark over: RF off, inside the hang delay
    assert!(!b.r.hw.tx_levels, "RF off between elements");
    assert!(b.r.rf.tr_tx && b.r.tr_lines_tx(), "the relay and the T/R lines stay at TX in the hang delay");
    b.at(400 * MS); // the hang delay over and RF gone
    assert!(!b.r.rf.tr_tx && !b.r.tr_lines_tx(), "back to RX with the relay");
}

/// 0142 item 1 (B10.7 "DDC0 beside a DUC stream"): with `ddc0_keyed_max` 0, DDC0 at 192 ksps pauses while keyed
/// beside the owner's DUC I&Q stream (STREAM_STATUS DDC0 reason 15) and resumes at the unkey with its numbers skipped
/// by the packets not sent; keyed without a DUC stream it runs on.
fn ddc0_run(b: &mut B, ms: u64, duc: bool, seq: &mut u32) -> Vec<(u64, u32)> {
    let mut got = Vec::new();
    for _ in 0..ms {
        b.t += MS;
        let t = b.t;
        for x in b.r.tick(t).into_iter().filter(|x| x.src_port == port::DDC0_IQ) {
            got.push((t, u32::from_be_bytes([x.data[0], x.data[1], x.data[2], x.data[3]])));
        }
        if t % (40 * MS) == 0 {
            b.hp();
        }
        if duc && t / MS % 5 != 0 {
            let mut p = vec![0u8; 1444];
            p[0..4].copy_from_slice(&seq.to_be_bytes());
            *seq += 1;
            b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &p));
        }
    }
    got
}

fn ddc0_on(b: &mut B) {
    let mut d = vec![0u8; 1444];
    d[7] = 1;
    d[18..20].copy_from_slice(&192u16.to_be_bytes());
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::DDC_SPECIFIC, &d));
}

#[test]
fn ddc0_pauses_while_keyed_beside_a_duc_stream_0142() {
    let mut b = B::new(0);
    ddc0_on(&mut b);
    let mut seq = 1;
    let before = ddc0_run(&mut b, 100, true, &mut seq);
    assert!(before.len() > 60, "DDC0 runs unkeyed beside the stream: {}", before.len());
    assert!(before.windows(2).all(|w| w[1].1 == w[0].1 + 1), "no skip unkeyed");
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0);
    b.ptt = true;
    b.hp();
    let key_t = b.t;
    let keyed = ddc0_run(&mut b, 500, true, &mut seq);
    assert!(b.r.tx.keyed);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 15, "reason 15 while keyed");
    let key_t = b.when("key", 1, key_t).expect("keyed"); // the key itself, after the T/R settle
    assert!(keyed.iter().all(|(t, _)| *t <= key_t), "no DDC0 packet while keyed: {:?}", &keyed[..keyed.len().min(3)]);
    b.ptt = false;
    b.hp();
    let unkey_t = b.t;
    let after = ddc0_run(&mut b, 300, true, &mut seq);
    assert!(!b.r.tx.keyed);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0, "running again");
    let last = keyed.last().map_or(before.last().unwrap().1, |x| x.1);
    let first = after.first().expect("DDC0 resumes").1;
    let skipped = (first - last - 1) as u64;
    let paused_us = after.first().unwrap().0 - key_t;
    let expect = paused_us * 192_000 / 238 / 1_000_000;
    assert!(skipped + 3 >= expect && skipped <= expect + 3, "skip {skipped} for {paused_us} us (about {expect})");
    assert!(after.first().unwrap().0 >= unkey_t);
    assert!(after.windows(2).all(|w| w[1].1 == w[0].1 + 1));
}

#[test]
fn ddc0_runs_on_while_keyed_without_a_duc_stream_0142() {
    let mut b = B::new(0);
    b.r.cfg.underrun = false;
    ddc0_on(&mut b);
    let mut seq = 1;
    ddc0_run(&mut b, 100, false, &mut seq);
    b.ptt = true;
    b.hp();
    let keyed = ddc0_run(&mut b, 300, false, &mut seq);
    assert!(b.r.tx.keyed);
    assert!(keyed.len() > 200, "DDC0 runs keyed with no DUC stream: {}", keyed.len());
    assert!(keyed.windows(2).all(|w| w[1].1 == w[0].1 + 1));
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0);
}

#[test]
fn ddc0_runs_on_keyed_with_cw_selected_beside_a_duc_stream_spec_ad70470b() {
    // CW selected, break-in clear: the host's I&Q does not feed the DUC (B10.5b), so DDC0 runs at its rate
    let mut b = B::new(0);
    let mut duc = vec![0u8; 60];
    duc[5] = 0x02;
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::DUC_SPECIFIC, &duc));
    ddc0_on(&mut b);
    let mut seq = 1;
    ddc0_run(&mut b, 100, true, &mut seq);
    b.ptt = true;
    b.hp();
    let keyed = ddc0_run(&mut b, 300, true, &mut seq);
    assert!(b.r.tx.keyed);
    assert!(keyed.len() > 200, "DDC0 runs: {}", keyed.len());
    assert!(keyed.windows(2).all(|w| w[1].1 == w[0].1 + 1));
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0);
}

/// 0144 (B6.1): while armed or keyed a new DDC0 rate or frequency waits for the safe state: STREAM_STATUS DDC0 reason
/// 16, no DDC0 packet (a planned pause, the numbers going on), only the newest held set-up written at the disarm.
fn ddc0_rate(b: &mut B, rate: u16) {
    let mut d = vec![0u8; 1444];
    d[7] = 1;
    d[18..20].copy_from_slice(&rate.to_be_bytes());
    b.t += MS;
    b.r.on_datagram(b.t, &rx(b.a, port::DDC_SPECIFIC, &d));
}

fn reason(b: &B) -> u32 {
    b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F
}

#[test]
fn ddc0_rate_change_while_armed_waits_for_the_disarm_0144() {
    let mut b = B::new(0);
    ddc0_rate(&mut b, 48); // the first set-up of the session: written at once
    let mut seq = 1;
    let before = ddc0_run(&mut b, 200, false, &mut seq);
    assert!(before.len() >= 38, "DDC0 at 48 ksps: {}", before.len());
    assert_eq!(reason(&b), 0);
    ddc0_rate(&mut b, 96);
    let mut pushed = Vec::new();
    for _ in 0..5 {
        b.t += MS;
        pushed.extend(b.r.tick(b.t).into_iter().filter(|x| x.src_port == port::REGMAP));
    }
    assert!(!pushed.is_empty(), "STREAM_STATUS pushed on the change");
    assert_eq!(reason(&b), 16, "reason 16 while armed");
    let held = ddc0_run(&mut b, 200, false, &mut seq);
    assert!(held.is_empty(), "no DDC0 packet while the set-up waits: {}", held.len());
    ddc0_rate(&mut b, 192); // a second change replaces the first
    assert_eq!(reason(&b), 16);
    ddc0_run(&mut b, 100, false, &mut seq);
    b.w(&[(reg::TX_ARM, 0)]); // the disarm: the safe state
    let after = ddc0_run(&mut b, 300, false, &mut seq);
    assert_eq!(reason(&b), 0, "running again");
    assert!(after.len() > 200, "resumes at 192 ksps, the newest set-up, not 96: {}", after.len());
    let (last, first) = (before.last().unwrap().1, after.first().unwrap().1);
    assert!(first > last + 1, "the numbers skip by the packets not sent: {last} then {first}");
    assert!(after.windows(2).all(|w| w[1].1 == w[0].1 + 1));
}

#[test]
fn ddc0_retune_while_armed_waits_for_the_disarm_0144() {
    let mut b = B::new(0);
    ddc0_rate(&mut b, 48);
    let mut seq = 1;
    let before = ddc0_run(&mut b, 100, false, &mut seq);
    b.ddc = 7.15e6;
    b.hp();
    b.t += MS;
    b.r.tick(b.t);
    assert_eq!(reason(&b), 16, "reason 16 after a retune while armed");
    let held = ddc0_run(&mut b, 200, false, &mut seq);
    assert!(held.is_empty(), "no DDC0 packet: {}", held.len());
    b.w(&[(reg::TX_ARM, 0)]);
    let after = ddc0_run(&mut b, 200, false, &mut seq);
    assert_eq!(reason(&b), 0);
    assert!(after.first().unwrap().1 > before.last().unwrap().1 + 1);
}

#[test]
fn ddc0_back_to_the_set_up_in_force_or_a_rate_not_offered_holds_nothing_0144() {
    let mut b = B::new(0);
    ddc0_rate(&mut b, 48);
    let mut seq = 1;
    ddc0_run(&mut b, 50, false, &mut seq);
    ddc0_rate(&mut b, 96);
    ddc0_run(&mut b, 5, false, &mut seq);
    assert_eq!(reason(&b), 16);
    ddc0_rate(&mut b, 48); // back to the rate in force: nothing to write
    ddc0_run(&mut b, 5, false, &mut seq);
    assert_eq!(reason(&b), 0);
    assert!(ddc0_run(&mut b, 100, false, &mut seq).len() >= 18, "DDC0 runs on at 48");
    ddc0_rate(&mut b, 384); // not offered in this model: refused (3), no set-up held
    ddc0_run(&mut b, 5, false, &mut seq);
    assert_eq!(reason(&b), 3);
}

/// 0145 (B10.7 "DDC0 beside a DUC stream" item 1): with `ddc0_keyed_max` 48 and DDC0 at 48 ksps, keyed beside the
/// owner's DUC stream, DDC0 takes a slot only while the DUC FIFO holds at least 5 ms; else it waits, and after one
/// packet period the reason 17 pause (0148).
fn keyed_max_48() -> B {
    let mut b = B::new(0);
    b.r.cfg.ddc0_keyed_max = 48;
    b.r.record[0xCF] = 48;
    ddc0_rate(&mut b, 48);
    b
}

/// ms of ticks with the DUC I&Q fed at the nominal rate while `feed(t)`: the DDC0 (t, seq) and the status byte 30s.
fn run_0145(b: &mut B, ms: u64, seq: &mut u32, feed: &dyn Fn(u64) -> bool) -> (Vec<(u64, u32)>, Vec<u8>) {
    let (mut ddc, mut st) = (Vec::new(), Vec::new());
    for _ in 0..ms {
        b.t += MS;
        let t = b.t;
        for x in b.r.tick(t) {
            if x.src_port == port::DDC0_IQ {
                ddc.push((t, u32::from_be_bytes([x.data[0], x.data[1], x.data[2], x.data[3]])));
            } else if x.src_port == port::DDC_SPECIFIC && x.data.len() > 30 {
                st.push(x.data[30]);
            }
        }
        if t % (40 * MS) == 0 {
            b.hp();
        }
        if feed(t) && t / MS % 5 != 0 {
            let mut p = vec![0u8; 1444];
            p[0..4].copy_from_slice(&seq.to_be_bytes());
            *seq += 1;
            b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &p));
        }
    }
    (ddc, st)
}

#[test]
fn ddc0_runs_keyed_in_the_duc_slack_at_or_below_the_field_0145() {
    let mut b = keyed_max_48();
    let mut seq = 1;
    run_0145(&mut b, 200, &mut seq, &|_| true); // the FIFO about 25 ms ahead at the key
    b.ptt = true;
    b.hp();
    let (keyed, st) = run_0145(&mut b, 500, &mut seq, &|_| true);
    assert!(b.r.tx.keyed);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0, "running, no reason 15");
    assert!(keyed.len() >= 90, "DDC0 at 48 ksps keyed: {} packets in 500 ms", keyed.len());
    assert!(keyed.windows(2).all(|w| w[1].1 == w[0].1 + 1), "no skip");
    assert!(st.iter().all(|x| x & 1 == 0), "byte 30 bit 0 clear");
    assert_eq!(b.r.stats.get("rx_lost").copied().unwrap_or(0), 0);
}

/// Keyed at 48 ksps with the DUC FIFO held under 5 ms (the host's I&Q starts 3 ms before the key, held back until
/// about 3 ms remain, then at the nominal rate): the DDC0 (t, seq) and status byte 30s of `n` x 5 ms, whether the FIFO
/// stayed between 0 and 5 ms, and the time the low interval began.
fn low_0148(b: &mut B, seq: &mut u32, n: usize) -> (Vec<(u64, u32)>, Vec<u8>, bool, u64) {
    run_0145(b, 200, seq, &|_| false);
    run_0145(b, 3, seq, &|_| true);
    b.ptt = true;
    b.hp();
    run_0145(b, 40, seq, &|_| true); // the key sequence: the samples gather until RF on
    assert!(b.r.tx.keyed);
    let fill_ms = b.r.duc_fifo.fill() as u64 / 192;
    run_0145(b, fill_ms.saturating_sub(3), seq, &|_| false);
    let t0 = b.t;
    let mut low = true;
    let (mut keyed, mut st) = (Vec::new(), Vec::new());
    for _ in 0..n {
        let (k, s) = run_0145(b, 5, seq, &|_| true);
        keyed.extend(k);
        st.extend(s);
        low &= b.r.duc_fifo.fill() < 5 * 192 && b.r.duc_fifo.fill() > 0;
    }
    (keyed, st, low, t0)
}

/// 0148 (B10.7 "DDC0 beside a DUC stream" item 1): with the DUC FIFO below 5 ms, after one DDC0 packet period without a
/// slot DDC0 pauses as a planned pause: reason 17 (not 15), no packet, no byte 30 bit [0], rx_lost and rx_late
/// unchanged; at the unkey it resumes with its numbers skipped by at least one.
#[test]
fn ddc0_pauses_with_reason_17_keyed_with_the_duc_fifo_below_5_ms_0148() {
    let mut b = keyed_max_48();
    let mut seq = 1;
    let before: Vec<u32> = run_0145(&mut b, 0, &mut seq, &|_| true).0.iter().map(|x| x.1).collect();
    assert!(before.is_empty());
    let (keyed, st, low, t0) = low_0148(&mut b, &mut seq, 100);
    assert!(b.r.tx.keyed, "still keyed: no underflow unkey");
    assert!(low, "the FIFO stayed between 0 and 5 ms");
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 17, "reason 17, not 15");
    assert!(keyed.iter().all(|(t, _)| *t <= t0 + 21 * MS), "no slot with the FIFO below 5 ms: {:?}",
            keyed.iter().filter(|(t, _)| *t > t0 + 21 * MS).take(3).collect::<Vec<_>>());
    assert!(st.iter().all(|x| x & 1 == 0), "byte 30 bit 0 clear");
    assert_eq!(b.r.stats.get("rx_lost").copied().unwrap_or(0), 0);
    assert_eq!(b.r.stats.get("rx_late").copied().unwrap_or(0), 0);
    let last = keyed.last().map(|x| x.1);
    b.ptt = false;
    b.hp();
    let (after, st2) = run_0145(&mut b, 100, &mut seq, &|_| true);
    assert!(!b.r.tx.keyed);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0, "running after the unkey");
    let first = after.first().expect("DDC0 resumes after the unkey").1;
    if let Some(l) = last {
        assert!(first.wrapping_sub(l) > 2, "skipped by at least one packet: {l} then {first}");
    }
    assert!(after.windows(2).all(|w| w[1].1 == w[0].1 + 1), "contiguous after the resume");
    assert!(st2.iter().all(|x| x & 1 == 0), "byte 30 bit 0 clear at the end");
}

/// 0148: the I&Q moves to at least 10 ms ahead during the transmission: the pause ends once the DUC FIFO holds 5 ms
/// again; the skip at least one packet with byte 30 bit [0] clear; reason 17 clears to running; contiguous after it.
#[test]
fn ddc0_resumes_when_the_duc_fifo_holds_5_ms_again_0148() {
    let mut b = keyed_max_48();
    let mut seq = 1;
    let (keyed, _, _, _) = low_0148(&mut b, &mut seq, 40);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 17);
    let last = keyed.last().map(|x| x.1);
    // 12 packets at once (15 ms of samples): the FIFO above 10 ms, then the nominal rate
    for _ in 0..12 {
        let mut p = vec![0u8; 1444];
        p[0..4].copy_from_slice(&seq.to_be_bytes());
        seq += 1;
        b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &p));
    }
    let (resumed, st) = run_0145(&mut b, 100, &mut seq, &|_| true);
    assert!(b.r.duc_fifo.fill() >= 5 * 192, "the FIFO still above 5 ms at the end of the run");
    assert!(b.r.tx.keyed);
    assert_eq!(b.r.read(reg::STREAM_STATUS).unwrap() & 0x7F, 0, "reason 17 cleared to running");
    assert!(resumed.len() >= 15, "DDC0 runs again: {} packets in 100 ms", resumed.len());
    let first = resumed[0].1;
    if let Some(l) = last {
        assert!(first.wrapping_sub(l) > 2, "skipped by at least one packet: {l} then {first}");
    }
    assert!(resumed.windows(2).all(|w| w[1].1 == w[0].1 + 1), "contiguous after the resume");
    assert!(st.iter().all(|x| x & 1 == 0), "byte 30 bit 0 clear");
    assert_eq!(b.r.stats.get("rx_lost").copied().unwrap_or(0), 0);
}

/// B9.2 (0004): status bytes 35-36 carry the DUC FIFO's depth in samples (big-endian) when the packet is built; 31-32
/// (the DDC depth) stay 0 in the model, which holds no DDC samples.
#[test]
fn status_bytes_35_36_carry_the_duc_fifo_depth() {
    let mut b = keyed_max_48();
    let mut seq = 1;
    run_0145(&mut b, 200, &mut seq, &|_| true);
    b.ptt = true;
    b.hp();
    let mut seen = 0;
    for _ in 0..200 {
        b.t += MS;
        let t = b.t;
        for x in b.r.tick(t) {
            if x.src_port == port::DDC_SPECIFIC && x.data.len() > 36 {
                let depth = u16::from_be_bytes([x.data[35], x.data[36]]) as usize;
                assert_eq!(depth, b.r.duc_fifo.fill(), "the fill at the build of the packet");
                assert_eq!(&x.data[31..33], &[0, 0], "no DDC depth in the model");
                seen += 1;
            }
        }
        if t % (40 * MS) == 0 {
            b.hp();
        }
        if t / MS % 5 != 0 {
            // the I&Q at the nominal rate (run_0145's feed), so the key holds
            let mut p = vec![0u8; 1444];
            p[0..4].copy_from_slice(&seq.to_be_bytes());
            seq += 1;
            b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &p));
        }
    }
    assert!(b.r.tx.keyed);
    assert!((90..=110).contains(&seen), "a status packet every 2 ms keyed beside the DUC stream (0152 (b1)): {seen}");
}

#[test]
fn rf_log_notes_the_ptt_release_before_its_unkey() {
    // gate 363 N1 (T-A3-76): the PTT bit's 1->0 as the radio saw it, so a release not acted on is told from none
    let mut b = B::new(0);
    b.ptt = true;
    b.hp();
    b.at(80 * MS);
    assert!(b.r.tx.keyed);
    b.ptt = false;
    b.hp();
    let off = b.t;
    b.at(20 * MS);
    assert_eq!(b.when("ptt_release", 1, 0), Some(off), "noted at the packet that clears the bit");
    let rf0 = b.when("rf", 0, off).expect("RF off");
    assert!(rf0 >= off && rf0 - off <= 10 * MS, "the unkey within 10 ms of the release");
    let n = b.events().iter().filter(|e| e.1 == "ptt_release").count();
    b.at(100 * MS);
    assert_eq!(b.events().iter().filter(|e| e.1 == "ptt_release").count(), n, "keepalives with the bit at 0: none");
}

#[test]
fn rf_log_notes_item_3s_refusal() {
    // T-A3-76 (27 Dec): with --relays settle a key refused by the bound of item 3 may never move T/R, so the refusal
    // is noted itself (rf.log key_refused, model only); a key within the bound notes none
    let mut b = B::new(0);
    b.r.rf.settle_first = true;
    b.r.rf.t_rf_off_us = 5_000; // bound 5 + 20 = 25 ms, shorter than the return settle and the TX settle
    let _ret = key_release_until_return(&mut b);
    b.at(2 * MS);
    let edge = b.t + MS;
    b.ptt = true;
    b.hp();
    b.at(100 * MS);
    assert_eq!(b.when("key", 1, edge), None, "refused");
    let at = b.when("key_refused", 1, edge).expect("the refusal noted");
    assert!(at > edge + 25_000 && b.when("tr", 1, edge).is_none(), "past the bound, T/R never at TX");
    let mut ok = B::new(0);
    ok.ptt = true;
    ok.hp();
    ok.at(80 * MS);
    assert!(ok.r.tx.keyed && ok.when("key_refused", 1, 0).is_none(), "a key in time notes no refusal");
}

#[test]
fn keyed_status_every_2_ms_beside_a_duc_stream() {
    // 0152 (b1): keyed by PTT with the owner's DUC I&Q feeding the DUC, the status every 2 ms
    let mut b = keyed_max_48();
    let mut seq = 1;
    run_0145(&mut b, 200, &mut seq, &|_| true);
    b.ptt = true;
    b.hp();
    let count = |b: &mut B, ms: u64, feed: bool, seq: &mut u32| -> usize {
        let mut n = 0;
        for _ in 0..ms {
            b.t += MS;
            let t = b.t;
            n += b.r.tick(t).iter().filter(|x| x.src_port == port::DDC_SPECIFIC && x.data.len() >= 60).count();
            if t % (40 * MS) == 0 {
                b.hp();
            }
            if feed && t / MS % 5 != 0 {
                let mut p = vec![0u8; 1444];
                p[0..4].copy_from_slice(&seq.to_be_bytes());
                *seq += 1;
                b.r.on_datagram(b.t, &rx(b.a, port::DUC_IQ, &p));
            }
        }
        n
    };
    count(&mut b, 60, true, &mut seq); // the key sequence over (t_settle), keyed
    assert!(b.r.tx.keyed);
    let beside = count(&mut b, 100, true, &mut seq);
    assert!((45..=55).contains(&beside), "beside the DUC stream: {beside} status packets in 100 ms");
}
