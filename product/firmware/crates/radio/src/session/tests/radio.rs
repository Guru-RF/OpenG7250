// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the M2 checklist (T-B5-13, -16, -17): what a session restart keeps. A child of
//! session.rs's `mod tests`, using its helpers (`hp`, `general`, `hp_tuned`, `A`, `B`).

use super::*;

/// A DDC-specific packet enabling DDC0 at 192 ksps, 24 bits.
fn ddc_pkt() -> std::vec::Vec<u8> {
    let mut p = std::vec![0u8; 1444];
    p[7] = 1;
    p[18..20].copy_from_slice(&192u16.to_be_bytes());
    p[22] = 24;
    p
}

#[test]
fn after_a_link_loss_nothing_restarts_until_a_run_from_the_last_owner_which_restarts_with_its_rx_settings_t_b5_13() {
    // T-B5-13 (B5.4, B5.8): the link drops below 100 Mbit/s: the session ends (LINK_DOWN). Back
    // at 100 Mbit/s nothing restarts by itself; a High Priority packet with run = 1 from the last
    // owner restarts it with its RX settings (DDC0 set-up, phase word), not its timer bit.
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
    s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0123_4567), 2, true);
    assert!(s.running());
    assert_eq!(s.tick(10, true, false), Some(Event::Ended { owner: A, reason: EndReason::LinkDown }));
    // Link back: nothing restarts by itself.
    for t in (20..2_000).step_by(100) {
        assert_eq!(s.tick(t, true, true), None);
    }
    assert!(!s.running());
    let e = s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0123_4567), 2_000, true);
    assert_eq!(e.as_slice(), &[Event::Started { owner: A, restart: true, takeover: false, same_host: true }]);
    assert_eq!(s.ddc, Some(Ddc { enable: true, rate_ksps: 192, size: 24 }), "DDC0 set-up kept");
    assert_eq!(s.general.map(|g| (g.reg_port, g.timer)), Some((7000, false)), "General kept, its timer bit not (B5.4 item 2)");
    assert_eq!(s.ddc0_word, Some(0x0123_4567));
}

#[test]
fn after_an_address_change_a_run_alone_carries_nothing_and_the_set_up_must_be_resent_t_b5_16() {
    // T-B5-16 (B5.4 item 3): after a session end by an address change, a run bit alone from the
    // same host starts a session with no DDC-specific and no General fields (DDC0 then counts as
    // not enabled, reason 1, and no arm can pass the watchdog condition); after the host resends
    // its set-up packets they are in force.
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 2, true);
    assert_eq!(s.address_changed(), Some(A));
    let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 10, true);
    assert!(matches!(e.as_slice(), [Event::Started { restart: false, same_host: true, .. }]));
    assert_eq!((s.ddc, s.general), (None, None), "nothing carried over");
    s.on_cnc(A, CnC::General, &general(true, 7000), 20, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 21, true);
    assert_eq!(s.ddc.map(|d| d.enable), Some(true));
    assert_eq!(s.general.map(|g| g.timer), Some(true));
}

#[test]
fn a_restart_after_a_watchdog_standby_needs_no_run_edge_and_keeps_the_rx_settings_but_not_the_timer_t_b5_17() {
    // T-B5-17 (B5.4 item 1, B5.6): C&C cut for 1.5 s (watchdog standby), then the High Priority
    // keepalive continues with run = 1 unchanged: its first packet restarts the session without a
    // 0->1 edge, with the DDC0 set-up kept; the timer bit is cleared until a General packet sets it.
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
    s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0765_4321), 2, true);
    assert!(matches!(s.tick(1_500, true, true), Some(Event::Ended { reason: EndReason::Watchdog, .. })));
    let e = s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0765_4321), 1_502, true);
    assert_eq!(e.as_slice(), &[Event::Started { owner: A, restart: true, takeover: false, same_host: true }], "no 0->1 edge needed");
    assert_eq!(s.ddc.map(|d| (d.enable, d.rate_ksps)), Some((true, 192)));
    assert_eq!(s.general.map(|g| g.timer), Some(false), "WATCHDOG_DISABLED until a General packet sets it");
    s.on_cnc(A, CnC::General, &general(true, 7000), 1_600, true);
    assert_eq!(s.general.map(|g| g.timer), Some(true));
}

/// DDC0's STREAM_STATUS byte from the session's state, as the board computes it (192 ksps offered,
/// DDC0 built, link up, no update).
fn ddc0_byte(s: &Session) -> u8 {
    crate::stream::ddc0(&crate::stream::DdcInputs { link_ok: true, running: s.running(), general: s.general, ddc: s.ddc, rates: 0b0100, ddc0_built: true, update: false, keyed_beside_duc: false, keyed_max_ksps: 0, setup_waits: false, duc_margin_wait: false })
}

/// A General packet with the hardware timer, phase words and, if `pa`, PA enable.
fn general_pa(pa: bool) -> std::vec::Vec<u8> {
    let mut g = general(true, 7000);
    g[37] = 1 << 3;
    g[58] = pa as u8;
    g
}

/// A DUC-specific packet with break-in and 20 WPM.
fn duc_pkt() -> std::vec::Vec<u8> {
    let mut d = std::vec![0u8; 60];
    d[5] = 0x80;
    d[9] = 20;
    d
}

#[test]
fn after_an_address_change_the_resent_set_up_makes_ddc0_stream_pa_and_duc_in_force_t_b5_16() {
    // T-B5-16 (B5.4 item 3): after the address change's end, a run alone gives DDC0 reason 1, PA
    // disabled and no DUC set-up (Table A3-4); after the host resends General (with the phase-word
    // bit its discovery asks for) and DDC-specific, DDC0 streams and PA enable is in force.
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general_pa(true), 0, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
    s.on_cnc(A, CnC::DucSpecific, &duc_pkt(), 2, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 3, true);
    assert_eq!(ddc0_byte(&s), crate::stream::RUNNING);
    assert_eq!(s.address_changed(), Some(A));
    s.on_cnc(A, CnC::HighPriority, &hp(true), 10, true);
    assert_eq!(ddc0_byte(&s), 1, "reason 1");
    assert!(!s.general.is_some_and(|g| g.pa_enable), "PA disabled");
    assert!(s.duc_setup.is_none(), "the DUC settings of Table A3-4");
    s.on_cnc(A, CnC::General, &general_pa(true), 20, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 21, true);
    s.on_cnc(A, CnC::DucSpecific, &duc_pkt(), 22, true);
    assert_eq!(ddc0_byte(&s), crate::stream::RUNNING, "DDC0 streams");
    assert!(s.general.is_some_and(|g| g.pa_enable && g.timer), "PA enable and the timer in force");
    // The DUC-specific packet resent in the running session goes to the key path
    // (p2.rs: key.on_duc_specific), not to duc_setup, which holds only the set-up kept before a
    // start; that hand-over is the board's.
}

#[test]
fn after_a_standby_or_a_link_loss_pa_and_the_duc_set_up_read_cleared_t_b5_17() {
    // T-B5-17 (Table A3-4): PA enable and the DUC set-up (CW select among it) were set; after a
    // watchdog standby and after a link loss, the restart keeps DDC0's set-up but not them, and the
    // timer bit is clear until a General packet sets it.
    for link_loss in [false, true] {
        let mut s = Session::new();
        s.on_cnc(A, CnC::General, &general_pa(true), 0, true);
        s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
        s.on_cnc(A, CnC::DucSpecific, &duc_pkt(), 2, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 3, true);
        assert!(s.general.is_some_and(|g| g.pa_enable) && s.duc_setup.is_some(), "set before");
        if link_loss {
            assert!(matches!(s.tick(10, true, false), Some(Event::Ended { reason: EndReason::LinkDown, .. })));
        } else {
            assert!(matches!(s.tick(1_500, true, true), Some(Event::Ended { reason: EndReason::Watchdog, .. })));
        }
        s.on_cnc(A, CnC::HighPriority, &hp(true), 2_000, true);
        assert!(s.running(), "link loss {link_loss}");
        assert!(!s.general.is_some_and(|g| g.pa_enable), "link loss {link_loss}: PA enable cleared");
        assert!(s.duc_setup.is_none(), "link loss {link_loss}: DUC set-up (CW select) cleared");
        assert!(!s.general.is_some_and(|g| g.timer), "link loss {link_loss}: WATCHDOG_DISABLED until a General");
        assert_eq!(s.ddc.map(|d| d.rate_ksps), Some(192), "link loss {link_loss}: DDC0 set-up kept");
    }
}

#[test]
fn after_a_standby_another_hosts_run_alone_gets_reason_1_and_none_of_the_first_hosts_settings_t_b5_18() {
    // T-B5-18 (B5.4 item 3): A's session ends by a watchdog standby; a run bit alone from B gives
    // DDC0 reason 1 and none of A's RX settings (DDC set-up, phase word).
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general_pa(false), 0, true);
    s.on_cnc(A, CnC::DdcSpecific, &ddc_pkt(), 1, true);
    s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0123_4567), 2, true);
    assert!(matches!(s.tick(1_500, true, true), Some(Event::Ended { reason: EndReason::Watchdog, .. })));
    s.on_cnc(B, CnC::HighPriority, &hp(true), 1_600, true);
    assert_eq!(s.owner(), Some(B));
    assert_eq!(ddc0_byte(&s), 1, "reason 1");
    assert_eq!((s.ddc, s.general), (None, None), "A's settings not used for B");
    assert_ne!(s.ddc0_word, Some(0x0123_4567), "A's frequency not used for B");
}

#[test]
fn a_refused_byte_39_still_counts_for_byte_38_and_another_sources_general_does_not_t_b5_14() {
    // T-B5-14 (B5.1): a General packet whose byte 39 is refused (a format not offered) still sets
    // the hardware timer of byte 38; a General with bit [0] set from another source before A's run
    // does not count for A's session.
    let mut s = Session::new();
    let mut g = general(true, 7000);
    g[39] = 0x02;
    s.on_cnc(A, CnC::General, &g, 0, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
    assert!(s.general.is_some_and(|g| g.timer), "byte 38 counts");
    assert!(!crate::stream::format_offered(0x02), "byte 39 refused");
    let mut s = Session::new();
    s.on_cnc(B, CnC::General, &general(true, 7000), 0, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
    assert_eq!(s.owner(), Some(A));
    assert!(!s.general.is_some_and(|g| g.timer), "B's General is not A's");
}

#[test]
fn host_bs_kept_set_up_is_gone_after_as_session_start_t_b5_15() {
    // T-B5-15 (B5.1a): B's set-up packets (PA enable, DUC) without a run; A then starts: none of B's
    // set-up is in A's session, and after A's session ends B's run alone carries none of it either.
    let mut s = Session::new();
    s.on_cnc(B, CnC::General, &general_pa(true), 0, true);
    s.on_cnc(B, CnC::DucSpecific, &duc_pkt(), 1, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 10, true);
    assert_eq!(s.owner(), Some(A));
    assert!(s.duc_setup.is_none() && s.general.is_none(), "B's set-up not in A's session");
    s.on_cnc(A, CnC::HighPriority, &hp(false), 20, true);
    s.on_cnc(B, CnC::HighPriority, &hp(true), 30, true);
    assert_eq!(s.owner(), Some(B));
    assert!(s.duc_setup.is_none() && !s.general.is_some_and(|g| g.pa_enable), "discarded at A's start");
}

#[test]
fn with_c_and_c_every_900_ms_the_session_stays_and_ends_within_1100_ms_of_the_last_t_b5_10() {
    // T-B5-10 (B5.6): C&C every 900 ms over ten periods keeps the session; after the last one the
    // watchdog standby comes within 1100 ms.
    let mut s = Session::new();
    s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
    s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
    let mut last = 0;
    for k in 1..=10u64 {
        for t in (last + 50..last + 900).step_by(50) {
            assert_eq!(s.tick(t, true, true), None, "at {t}");
        }
        last = 900 * k;
        s.on_cnc(A, CnC::HighPriority, &hp(true), last, true);
        assert!(s.running(), "period {k}");
    }
    let ended = (last + 1..=last + 1_100).find(|&t| s.tick(t, true, true).is_some());
    assert!(ended.is_some_and(|t| t - last <= 1_100), "standby within 1100 ms: {ended:?}");
}

#[test]
fn two_high_priority_packets_back_to_back_end_or_start_the_session_as_the_last_says_t_b5_20() {
    // T-B5-20 (B2.3 "High Priority bursts"), the session's part: run 1 then 0, and the reverse,
    // in the same millisecond, from a running and from a stopped session: both are processed, and
    // the session is as the last packet says. (Every packet at wire speed and hp_rx are the board's.)
    for running_before in [false, true] {
        for (first, last) in [(true, false), (false, true)] {
            let mut s = Session::new();
            s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
            if running_before {
                s.on_cnc(A, CnC::HighPriority, &hp(true), 5, true);
                assert!(s.running());
            }
            let e1 = s.on_cnc(A, CnC::HighPriority, &hp(first), 10, true);
            let e2 = s.on_cnc(A, CnC::HighPriority, &hp(last), 10, true);
            let case = format!("running before {running_before}: run {} then {}", first as u8, last as u8);
            // Each packet's own event: a lost first packet would leave one out.
            let started = |e: &[Event]| matches!(e, [Event::Started { owner: A, .. }]);
            let ended = |e: &[Event]| matches!(e, [Event::Ended { owner: A, .. }]);
            match (running_before, first) {
                (false, true) => assert!(started(&e1) && ended(&e2), "{case}: {e1:?} {e2:?}"),
                (true, true) => assert!(e1.is_empty() && ended(&e2), "{case}: {e1:?} {e2:?}"),
                (false, false) => assert!(e1.is_empty() && started(&e2), "{case}: {e1:?} {e2:?}"),
                (true, false) => assert!(ended(&e1) && started(&e2), "{case}: {e1:?} {e2:?}"),
            }
            assert_eq!(s.running(), last, "{case}");
        }
    }
}
