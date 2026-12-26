// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The P2 fields that Tables B7-1 and B7-2 mark "ignored" have no effect at all (B7: "accepted
//! with no effect"; "A field these tables mark as ignored has no effect at all, so a change of it
//! is no RF-path change"). Each is set to every-bits-one on a packet that is otherwise the same,
//! and what the firmware takes from the packet must not change (PLAN 22: the no-effect rows that
//! had no test).

use g7250_radio::frontend::{FrontEnd, RfSteps};
use g7250_radio::session::General;
use g7250_safety::keypath::Requests;

/// A General packet with every field this firmware acts on set to a value of its own.
fn general() -> std::vec::Vec<u8> {
    let mut p = std::vec![0u8; 60];
    p[4] = 0x00; // command
    p[23] = 0x01; // wideband enable
    p[24..29].copy_from_slice(&[2, 0, 16, 10, 1]);
    p[31..33].copy_from_slice(&5000u16.to_be_bytes()); // register port
    p[37] = 0x08; // phase word
    p[38] = 0x01; // hardware timer
    p[58] = 0x01; // PA enable
    p
}

#[test]
fn ignored_general_packet_fields_change_nothing_table_b7_1() {
    let base = General::parse(&general());
    // (first byte, last byte, mask): bytes 13-14 DDC audio port, 33-36 envelope PWM, 40-55
    // reserved, 56-57 Atlas bus and 10 MHz reference, 58 bits [1]-[3] (Apollo ATU, Mercury
    // common frequency, clock source) and the rest of 58, 59 Alex enable.
    for (first, last, mask) in [(13, 14, 0xFF), (33, 36, 0xFF), (40, 55, 0xFF), (56, 57, 0xFF), (58, 58, 0xFE), (59, 59, 0xFF)] {
        let mut p = general();
        for b in &mut p[first..=last] {
            *b |= mask;
        }
        assert_eq!(General::parse(&p), base, "bytes {first}-{last} mask {mask:#04x}");
    }
    // Byte 58 bit [1], the Apollo ATU, alone: no effect (the internal ATU is ATU_TUNE's).
    let mut p = general();
    p[58] |= 0x02;
    assert_eq!(General::parse(&p), base);
}

/// A High Priority packet of 1444 bytes with PTT, CWX dot, DUC0 and drive set.
fn high_priority() -> std::vec::Vec<u8> {
    let mut p = std::vec![0u8; 1444];
    p[0..4].copy_from_slice(&7u32.to_be_bytes());
    p[4] = 0x03; // run, PTT0
    p[5] = 0x03; // CWX, dot
    p[9..13].copy_from_slice(&0x0123_4567u32.to_be_bytes()); // DDC0
    p[329..333].copy_from_slice(&0x0765_4321u32.to_be_bytes()); // DUC0
    p[345] = 200; // drive
    p[1443] = 10; // step attenuator ADC0
    p
}

#[test]
fn ignored_high_priority_fields_change_no_request_table_b7_2() {
    let base = Requests::parse(&high_priority());
    // Byte 4 bits [2]-[7] (PTT1-PTT3, reserved: never key), 6-8 CWX1-CWX3, 13-328 DDC1-DDC79,
    // 333-344 DUC1-DUC3, 346-348 DUC1-DUC3 drive, 1396-1442 (client control word, CAT port,
    // transverter, open collector, Metis, Mercury attenuator, Alex 2-7, Alex 0 and 1, step
    // attenuators 2-7, ADC1).
    for (first, last, mask) in [(4, 4, 0xFC), (6, 8, 0xFF), (13, 328, 0xFF), (333, 344, 0xFF), (346, 348, 0xFF), (1396, 1442, 0xFF)] {
        let mut p = high_priority();
        for b in &mut p[first..=last] {
            *b |= mask;
        }
        assert_eq!(Requests::parse(&p), base, "bytes {first}-{last} mask {mask:#04x}");
    }
    // PTT1-PTT3 alone never make a TX request.
    let mut p = std::vec![0u8; 1444];
    p[4] = 0x01 | 0xFC;
    assert!(!Requests::parse(&p).ptt);
}

#[test]
fn ignored_high_priority_fields_are_no_rf_path_change_table_b7_2() {
    // The step attenuators 2-7 and ADC1 and the Alex words are ignored, so a change of them
    // while keyed neither defers nor ends a CW hang delay: with a simulated P-RF-4 the front
    // end asks the key path nothing and changes nothing.
    let mut f = FrontEnd::new(Some(RfSteps { steps_db: &[0, 10, 20] }));
    let base = high_priority();
    assert!(f.on_packet_rf(&base, false, || -> Result<(), ()> { Ok(()) }));
    let state = f.state();
    let mut p = base.clone();
    for b in &mut p[1396..=1442] {
        *b = 0xFF;
    }
    let mut asked = false;
    assert!(!f.on_packet_rf(&p, true, || -> Result<(), ()> {
        asked = true;
        Ok(())
    }));
    assert!(!asked, "no RF-path change");
    assert_eq!(f.state(), state);
    assert!(!f.unkeyed(), "nothing deferred");
}

#[test]
fn ignored_duc_specific_fields_change_nothing_table_b10_1_t_b7_01() {
    // T-B7-01, the Table B10-1 part: byte 4 (number of DACs), byte 5 bit [4] (sidetone), 6-8
    // (sidetone level, frequency), 18-49 and 52-56 (reserved), 50-51 (line in, mic), 57-59 (RX
    // step attenuators during TX: 59 until P-RF-4, 57-58 with one ADC) leave the settings as they
    // are.
    use g7250_safety::cw::DucSettings;
    let mut base = std::vec![0u8; 60];
    base[5] = 0x80 | 0x08 | 0x02; // break-in, iambic, CW select
    base[9] = 20; // wpm
    base[10] = 50; // weight
    base[11..13].copy_from_slice(&300u16.to_be_bytes()); // hang
    base[13] = 10; // RF delay
    base[14..16].copy_from_slice(&192u16.to_be_bytes());
    base[16] = 24;
    base[17] = 8; // ramp
    let want = DucSettings::parse(&base);
    for (first, last, mask) in [(4usize, 4usize, 0xFFu8), (5, 5, 0x10), (6, 8, 0xFF), (18, 49, 0xFF), (50, 51, 0xFF), (52, 56, 0xFF), (57, 59, 0xFF)] {
        let mut p = base.clone();
        for b in &mut p[first..=last] {
            *b |= mask;
        }
        assert_eq!(DucSettings::parse(&p), want, "bytes {first}-{last} mask {mask:#04x}");
    }
}

#[test]
fn vna_mode_stops_ddc0_with_reason_11_also_before_p_rx_2_t_b7_04() {
    // T-B7-04 (Table B7-1 byte 37 [2]; Table B8-3 order; 0042): General byte 37 bit [2] set gives
    // DDC0 reason 11, also before P-RX-2, where an enable otherwise gets reason 2.
    use g7250_radio::session::Ddc;
    use g7250_radio::stream::{ddc0, DdcInputs};
    let mut g = general();
    let ok = General::parse(&g);
    g[37] |= 0x04;
    let vna = General::parse(&g);
    let ddc = Ddc { enable: true, rate_ksps: 192, size: 24 };
    for built in [false, true] {
        let i = |general| DdcInputs { link_ok: true, running: true, general: Some(general), ddc: Some(ddc), rates: 0x07, ddc0_built: built, update: false, keyed_beside_duc: false, keyed_max_ksps: 0, setup_waits: false, duc_margin_wait: false };
        assert_eq!(ddc0(&i(vna)), 11, "built {built}");
        assert_eq!(ddc0(&i(ok)), if built { 0x80 } else { 2 }, "without VNA: running, or 2 before P-RX-2 (built {built})");
    }
}

#[test]
fn ignored_high_priority_fields_change_nothing_the_session_takes_table_b7_2_t_b7_01_t_b7_02() {
    // T-B7-01, T-B7-02 (Table B7-2): byte 4 bits [2]-[7] and bytes 13-328 (DDC1-DDC79) leave
    // what the session takes from a High Priority packet as it was: the run bit (start, keep
    // running, stop), PTT, and the DDC0 phase word (bytes 9-12). Two sessions get the same
    // packets, one with those fields at every-bits-one.
    use g7250_radio::session::{CnC, Session};
    const A: ([u8; 4], u16) = ([192, 168, 1, 5], 50000);
    let hp = |run: bool, ptt: bool, word: u32| {
        let mut p = std::vec![0u8; 1444];
        p[4] = run as u8 | (ptt as u8) << 1;
        p[9..13].copy_from_slice(&word.to_be_bytes());
        p
    };
    let noisy = |mut p: std::vec::Vec<u8>| {
        p[4] |= 0xFC;
        for b in &mut p[13..=328] {
            *b = 0xFF;
        }
        p
    };
    let steps = [(true, false, 0x0ECB_1C2A), (true, true, 0x0ECB_1C2A), (true, false, 0x1000_0000), (true, true, 0x1000_0000), (false, false, 0x2000_0000), (true, false, 0x0ECB_1C2A), (false, true, 0)];
    let (mut s, mut n) = (Session::new(), Session::new());
    for (i, (run, ptt, word)) in steps.into_iter().enumerate() {
        let now = 10 * i as u64;
        let p = hp(run, ptt, word);
        let es = s.on_cnc(A, CnC::HighPriority, &p, now, true);
        let en = n.on_cnc(A, CnC::HighPriority, &noisy(p), now, true);
        assert_eq!(es.len(), en.len(), "step {i}: the same events");
        assert_eq!((s.running(), s.owner(), s.ptt, s.ddc0_word), (n.running(), n.owner(), n.ptt, n.ddc0_word), "step {i}");
        // Against the step's own inputs (fw-m2's C1): a Session that dropped them fails here.
        assert_eq!(n.running(), run, "step {i}: the run bit");
        if run {
            assert_eq!((n.ptt, n.ddc0_word), (ptt, Some(word)), "step {i}: PTT and the DDC0 word taken");
        }
    }
    // Bits [2]-[7] alone are no run bit: a packet with byte 4 = 0xFC starts nothing, and stops a
    // running session as byte 4 = 0 does.
    let mut s = Session::new();
    s.on_cnc(A, CnC::HighPriority, &noisy(hp(false, false, 1)), 0, true);
    assert!(!s.running(), "0xFC starts nothing");
    s.on_cnc(A, CnC::HighPriority, &hp(true, false, 1), 10, true);
    assert!(s.running());
    s.on_cnc(A, CnC::HighPriority, &noisy(hp(false, false, 1)), 20, true);
    assert!(!s.running(), "0xFC stops");
}
