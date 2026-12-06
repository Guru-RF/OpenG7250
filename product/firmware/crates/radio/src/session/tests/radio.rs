// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
