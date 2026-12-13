// SPDX-License-Identifier: GPL-3.0-or-later
//! DHCP client (A1.11, A1.11a; RFC 2131).
use g7250_proto::dhcp;
use g7250_proto::netcfg::{self, Mode, NetConfig};
use g7250_radio::dhcp_client::{Action, BORROW_MS, BORROW_TARGET_MS, Client, KEEP_STATIC_MS, Msg, RETURN_MS, State, WAIT_MS};

const MAC: [u8; 6] = [2, 0, 0, 0, 0x72, 0x50];
const SERVER: [u8; 4] = [192, 168, 1, 1];

fn reply(t: u8, xid: u32, ip: [u8; 4], lease_s: u32) -> Vec<u8> {
    let mut b = vec![0u8; 240];
    b[0] = 2;
    b[1] = 1;
    b[2] = 6;
    b[4..8].copy_from_slice(&xid.to_be_bytes());
    b[16..20].copy_from_slice(&ip);
    b[28..34].copy_from_slice(&MAC);
    b[236..240].copy_from_slice(&[99, 130, 83, 99]);
    let l = lease_s.to_be_bytes();
    b.extend_from_slice(&[53, 1, t, 1, 4, 255, 255, 255, 0, 3, 4, 192, 168, 1, 1, 51, 4, l[0], l[1], l[2], l[3], 54, 4, 192, 168, 1, 1, 255]);
    b
}

fn ll() -> NetConfig {
    netcfg::link_local(MAC, 0)
}

#[test]
fn no_server_at_power_on_keeps_trying_with_backoff_t_a1_66_t_a1_74() {
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    assert_eq!(c.poll(3_999), Action::None);
    let mut sends = vec![];
    let mut t = 0;
    while t < 200_000 {
        if let Action::Send { msg: Msg::Discover, to } = c.poll(t) {
            assert_eq!(to, [255; 4]);
            sends.push(t);
        }
        t += 20;
    }
    // 4, then the wait +8, the wait +16, the wait +32, the wait +64, the wait +64 ...
    assert_eq!(sends[0], 4_000);
    assert_eq!(sends[1], 4_000 + WAIT_MS + 8_000);
    assert_eq!(sends[2], sends[1] + WAIT_MS + 16_000);
    let gaps: Vec<u64> = sends.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().all(|&g| g <= WAIT_MS + 64_000));
    // A server appears: OFFER, REQUEST, ACK -> the lease is used.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    assert!(matches!(c.poll(4_000), Action::Send { .. }));
    assert!(c.listening());
    let x = c.xid;
    let a = c.on_reply(&reply(dhcp::OFFER, x, [192, 168, 1, 77], 3600), 4_100);
    assert_eq!(a, Action::Send { to: [255; 4], msg: Msg::Request { offered: [192, 168, 1, 77], server: SERVER } });
    let a = c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 77], 3600), 4_200);
    assert_eq!(a, Action::Use(NetConfig { mode: Mode::Dhcp, ip: [192, 168, 1, 77], mask: [255, 255, 255, 0], gateway: SERVER }));
    assert_eq!(c.state, State::Bound);
    assert!(!c.listening());
}

fn bound(lease: u32) -> Client {
    let cfg = NetConfig { mode: Mode::Dhcp, ip: [192, 168, 1, 77], mask: [255, 255, 255, 0], gateway: SERVER };
    Client::new(MAC, 5, ll(), Some((cfg, SERVER, dhcp::Timers::of(Some(lease), None, None))), 0)
}

#[test]
fn renewal_at_t1_unicast_then_rebinding_at_t2_broadcast() {
    let mut c = bound(1000);
    assert_eq!(c.poll(499_999), Action::None);
    assert_eq!(c.poll(500_000), Action::Send { to: SERVER, msg: Msg::Renew { ciaddr: [192, 168, 1, 77] } });
    // No answer: pause, then try again; at T2 a broadcast.
    assert_eq!(c.poll(500_000 + WAIT_MS), Action::None);
    assert_eq!(c.state, State::Bound);
    let mut t = 500_000 + WAIT_MS;
    let mut got = None;
    while t < 1_000_000 {
        if let Action::Send { to, .. } = c.poll(t)
            && to == [255; 4] {
                got = Some(t);
                break;
            }
            // Renewing again: no answer.
        t += 1000;
    }
    assert!(got.unwrap() >= 875_000, "rebinding only from T2");
}

#[test]
fn silent_server_short_lease_renewing_rebinding_then_lease_end_dh_03() {
    // Lease 120 s: T1 60 s, T2 105 s, end 120 s; the server never answers (emulator DH-03).
    let mut c = bound(120);
    let mut sends: Vec<(u64, [u8; 4])> = vec![];
    let mut used = None;
    let mut t = 0;
    while t <= 200_000 {
        match c.poll(t) {
            Action::Send { to, .. } => sends.push((t, to)),
            Action::Use(cfg) => {
                used.get_or_insert((t, cfg));
            }
            Action::None => {}
        }
        t += 10;
    }
    // One unicast renewal at T1, a broadcast REQUEST at T2, none in between.
    assert_eq!(sends[0], (60_000, SERVER));
    assert_eq!(sends[1], (105_000, [255; 4]), "rebinding at T2: {sends:?}");
    assert!(sends.iter().filter(|s| s.0 < 120_000).all(|s| s.0 + WAIT_MS <= 120_000 || s.1 == [255; 4]));
    // Lease end: link-local, and the A1.11 retries start (a DISCOVER at once, then back-off).
    assert_eq!(used, Some((120_000, ll())));
    let d: Vec<u64> = sends.iter().filter(|s| s.0 >= 120_000).map(|s| s.0).collect();
    assert!(d[0] <= 120_010, "DISCOVER at the next poll after the lease end");
    // The DISCOVER at once is borrow 0, as the power-on exchange: free gaps 4, 8, 16 s (DH-01).
    let gaps: Vec<u64> = d.windows(2).map(|w| w[1] - w[0] - WAIT_MS).take(3).collect();
    assert_eq!(gaps, [4_000, 8_000, 16_000]);
    assert!(matches!(c.state, State::Init { .. } | State::Selecting { .. }));
    // A rebinding ACK before the end keeps or moves the address (A1.11a).
    let mut c = bound(120);
    c.poll(60_000);
    c.poll(60_000 + WAIT_MS);
    assert!(matches!(c.poll(105_000), Action::Send { to: [255, 255, 255, 255], .. }));
    let x = c.xid;
    let a = c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 91], 120), 105_100);
    assert!(matches!(a, Action::Use(cfg) if cfg.ip == [192, 168, 1, 91]));
    assert_eq!(c.state, State::Bound);
}

#[test]
fn a_renewal_timed_out_at_or_after_t2_rebinds_at_once_rfc_2131_4_4_5() {
    // Lease 120 s: T1 60 s, T2 105 s. The renewal starts at T1; the next poll comes only at T2,
    // or later (a long flash operation in between): the renewal has timed out there, and the
    // broadcast REQUEST must go at once, not after a pause toward the lease end (A1.11; RFC 2131
    // section 4.4.5: at T2 the client enters REBINDING).
    for late in [0u64, 10, 1_000] {
        let mut c = bound(120);
        assert!(matches!(c.poll(60_000), Action::Send { to: SERVER, .. }));
        let t = 105_000 + late;
        let first = c.poll(t);
        let next = c.poll(t + 10);
        let rebind = |a: &Action| matches!(a, Action::Send { to: [255, 255, 255, 255], .. });
        assert!(rebind(&first) || rebind(&next), "late {late}: no broadcast at T2 ({first:?}, then {next:?})");
    }
}

#[test]
fn renewal_that_keeps_the_address_and_one_that_moves_it() {
    let mut c = bound(1000);
    c.poll(500_000);
    let x = c.xid;
    let a = c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 77], 1000), 500_100);
    assert!(matches!(a, Action::Use(cfg) if cfg.ip == [192, 168, 1, 77]));
    // Next renewal is relative to the new lease.
    assert_eq!(c.poll(900_000), Action::None);
    assert!(matches!(c.poll(1_000_100), Action::Send { .. }));
    let x = c.xid;
    let a = c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 90], 1000), 1_000_200);
    assert!(matches!(a, Action::Use(cfg) if cfg.ip == [192, 168, 1, 90]), "address change under A1.11a");
}

#[test]
fn nak_to_renewal_and_end_of_lease_go_back_to_link_local() {
    let mut c = bound(1000);
    c.poll(500_000);
    let x = c.xid;
    assert_eq!(c.on_reply(&reply(dhcp::NAK, x, [0; 4], 0), 500_100), Action::Use(ll()));
    assert!(matches!(c.state, State::Init { .. }));
    // Keeps trying at once.
    assert!(matches!(c.poll(500_100), Action::Send { msg: Msg::Discover, .. }));
    let mut c = bound(1000);
    assert_eq!(c.poll(1_000_000), Action::Use(ll()));
    assert!(matches!(c.state, State::Init { .. }));
}

#[test]
fn foreign_replies_are_ignored() {
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    c.poll(4_000);
    let x = c.xid;
    assert_eq!(c.on_reply(&reply(dhcp::OFFER, x.wrapping_add(9), [192, 168, 1, 77], 3600), 4_100), Action::None);
    assert_eq!(c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 77], 3600), 4_100), Action::None, "ACK while selecting");
}

#[test]
fn one_borrow_lasts_at_most_2_s_decision_0041() {
    // OFFER late in the window: the REQUEST does not get a new 2 s.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    assert!(matches!(c.poll(4_000), Action::Send { .. }));
    let x = c.xid;
    assert!(matches!(c.on_reply(&reply(dhcp::OFFER, x, [192, 168, 1, 77], 3600), 5_700), Action::Send { .. }));
    assert!(c.listening());
    assert_eq!(c.poll(4_000 + WAIT_MS), Action::None);
    assert!(!c.listening(), "abandoned 1.78 s after the first send");
    assert!(matches!(c.state, State::Init { .. }), "retried at the next interval");
    assert_eq!(WAIT_MS + RETURN_MS, BORROW_TARGET_MS);
    const { assert!(BORROW_TARGET_MS + 200 <= BORROW_MS, "200 ms under the bound of 0041") };
}

#[test]
fn the_whole_borrow_close_and_reopen_included_is_at_most_2_s_t_a1_66() {
    // T-A1-66 (a), 0041: the net loop takes socket 7 at `t0` and sends at once; it polls the
    // client every 2 ms while it borrows (the borrowed path's sleep) and gives the socket back
    // at the first poll that finds the client no longer listening; the reopen then takes at
    // most a few ms of CH394 commands.
    const LOOP_MS: u64 = 2;
    const REOPEN_MAX_MS: u64 = 5;
    for t0 in [4_000u64, 4_001] {
        let mut c = Client::new(MAC, 100, ll(), None, 0);
        assert!(matches!(c.poll(t0), Action::Send { .. }));
        let mut t = t0;
        while c.listening() {
            t += LOOP_MS;
            c.poll(t);
        }
        let end = t + REOPEN_MAX_MS;
        assert!(end - t0 <= BORROW_TARGET_MS && BORROW_TARGET_MS < BORROW_MS, "borrow {} ms", end - t0);
        assert!(end - t0 > BORROW_TARGET_MS - 50, "not much shorter either: {} ms", end - t0);
    }
}

#[test]
fn the_management_socket_is_free_at_least_4_s_between_borrows() {
    // No server: every borrow (first send until the client stops listening) is at most 2 s,
    // and the channel is free for at least 4 s before each one, also right after `new` (the
    // board starts the client after the power-on exchange: emulator run of dffed29, where the
    // first retry fell due at once and every management test met a borrow).
    let mut c = Client::new(MAC, 100, ll(), None, 10_000);
    let (mut borrowed_at, mut free_since) = (None::<u64>, 10_000u64);
    let mut t = 10_000;
    while t < 400_000 {
        if let Action::Send { .. } = c.poll(t)
            && borrowed_at.is_none() {
                assert!(t - free_since >= 4_000, "borrow at {} only {} ms after the last", t, t - free_since);
                borrowed_at = Some(t);
            }
        if let Some(b) = borrowed_at
            && !c.listening() {
                assert!(t - b <= WAIT_MS, "borrow from {} to {}", b, t);
                borrowed_at = None;
                free_since = t;
            }
        t += 10;
    }
}

#[test]
fn a_conflict_on_the_leased_address_declines_and_starts_again_after_10_s_0049() {
    let mut c = bound(3600);
    assert_eq!(c.decline(1_000), Some(([192, 168, 1, 77], SERVER)));
    assert!(c.lease().is_none());
    assert_eq!(c.poll(10_999), Action::None);
    assert!(matches!(c.poll(11_000), Action::Send { msg: Msg::Discover, .. }));
    // No lease: nothing to decline.
    let mut c = Client::new(MAC, 1, ll(), None, 0);
    assert_eq!(c.decline(5), None);
}

#[test]
fn dhcp_again_after_a_decline_t_a1_73_0083() {
    // The conflict is seen at 1 000, the DECLINE leaves at 1 030 (address change, the send).
    let mut c = bound(3600);
    assert!(c.decline(1_000).is_some());
    c.decline_sent(1_030);
    // Point 1: no earlier than 10 s after the DECLINE, and at once then (well within 12 s).
    assert_eq!(c.next_due(), 11_030);
    assert_eq!(c.poll(11_029), Action::None);
    assert_eq!(c.poll(11_030), Action::Send { to: [255; 4], msg: Msg::Discover });
    // Point 3: no answer, then the back-off of A1.11 from 4 s: 4, 8, 16 s after each wait.
    let mut sends = vec![11_030];
    let mut t = 11_031;
    while sends.len() < 4 {
        if let Action::Send { msg: Msg::Discover, .. } = c.poll(t) {
            sends.push(t);
        }
        t += 1;
    }
    assert_eq!(sends[1] - sends[0], WAIT_MS + 4_000);
    assert_eq!(sends[2] - sends[1], WAIT_MS + 8_000);
    assert_eq!(sends[3] - sends[2], WAIT_MS + 16_000);
    // Point 2: a probe that ends late (rate limit after 10 conflicts): the net loop's first
    // poll after it sends the DISCOVER.
    let mut c = bound(3600);
    assert!(c.decline(1_000).is_some());
    c.decline_sent(1_030);
    assert!(matches!(c.poll(61_500), Action::Send { msg: Msg::Discover, .. }));
    // A decline_sent that comes before the 10 s of decline() moves nothing earlier.
    let mut c = bound(3600);
    assert!(c.decline(1_000).is_some());
    c.decline_sent(900);
    assert_eq!(c.next_due(), 11_000);
}

/// The actions of a client polled every millisecond, and of the same client polled only at its
/// `next_due` (the net loop's idle sleep): the same actions at the same times.
fn run_both(mut fine: Client, end_ms: u64, start: u64) {
    let mut coarse = fine.clone();
    let mut a = vec![];
    for t in start..end_ms {
        let act = fine.poll(t);
        if act != Action::None {
            a.push((t, act));
        }
    }
    let mut b = vec![];
    let mut t = start;
    while t < end_ms {
        let act = coarse.poll(t);
        if act != Action::None {
            b.push((t, act));
        }
        let due = coarse.next_due();
        assert!(due >= t, "next_due {due} before now {t}");
        t = if due == t { t + 1 } else { due };
    }
    assert_eq!(a, b);
    assert!(!a.is_empty());
}

#[test]
fn next_due_is_when_poll_acts() {
    // No server: DISCOVER and the back-off gaps (free gaps 4, 8, 16, 32 s; T-A1-66).
    run_both(Client::new(MAC, 100, ll(), None, 0), 200_000, 0);
    // A silent server and a short lease: renewal at T1, rebinding at T2, the pauses, the end.
    run_both(bound(120), 200_000, 0);
}

#[test]
fn a_change_into_dhcp_mode_from_a_static_address_t_a1_100() {
    // A1.11 (0082): the static address is kept for at most 6 s of attempts, each exchange a
    // borrow within the bound (0041); no lease by then: the link-local fall-back (the board
    // probes it), and DHCP goes on trying.
    let mut c = Client::start(MAC, 7, ll(), true, 50_000);
    assert_eq!(c.next_due(), 50_000);
    assert!(matches!(c.poll(50_000), Action::Send { msg: Msg::Discover, .. }));
    let mut t = 50_000;
    let mut borrow_start = Some(50_000);
    let mut used = None;
    while t < 70_000 {
        t += 10;
        let listening = c.listening();
        match c.poll(t) {
            Action::Use(u) => {
                used = Some((u, t));
                break;
            }
            Action::Send { msg: Msg::Discover, .. } => borrow_start = Some(t),
            _ => {}
        }
        if listening && !c.listening() {
            let b = borrow_start.take().unwrap();
            assert!(t - b <= BORROW_TARGET_MS - RETURN_MS, "borrow {} ms", t - b);
        }
    }
    assert_eq!(used, Some((ll(), 50_000 + KEEP_STATIC_MS)), "link-local after 6 s with no lease");
    assert!(!c.listening(), "an exchange still running is abandoned");
    // DHCP keeps trying after the probe.
    assert!(matches!(c.poll(56_000 + 4_000), Action::Send { msg: Msg::Discover, .. }));
    // A lease within the 6 s: used, and no fall-back after it.
    let mut c = Client::start(MAC, 7, ll(), true, 0);
    assert!(matches!(c.poll(0), Action::Send { .. }));
    let x = c.xid;
    assert!(matches!(c.on_reply(&reply(dhcp::OFFER, x, [192, 168, 1, 77], 3600), 100), Action::Send { .. }));
    let a = c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 77], 3600), 200);
    assert_eq!(a, Action::Use(NetConfig { mode: Mode::Dhcp, ip: [192, 168, 1, 77], mask: [255, 255, 255, 0], gateway: SERVER }));
    assert_eq!(c.poll(KEEP_STATIC_MS + 10), Action::None);
}

#[test]
fn a_change_into_dhcp_mode_from_a_link_local_address_keeps_it_t_a1_100() {
    // A1.11 (0082): from a link-local address (the fall-back of a static one after a
    // conflict): kept with no time limit and no probe; DHCP by borrows with the back-off.
    let held = netcfg::link_local(MAC, 3);
    let mut c = Client::start(MAC, 7, held, false, 0);
    let mut sends = 0;
    for t in (0..120_000).step_by(10) {
        match c.poll(t) {
            Action::Use(_) => panic!("no address change without a lease"),
            Action::Send { .. } => sends += 1,
            _ => {}
        }
    }
    assert!(sends >= 3, "DHCP keeps trying ({sends})");
    assert_eq!(c.link_local(), held);
}

#[test]
fn nak_to_the_request_starts_over_with_the_backoff_and_keeps_link_local() {
    // RFC 2131 section 3.1 item 4: a DHCPNAK in REQUESTING restarts the configuration. No
    // address was in use from this exchange, so nothing changes until the next DISCOVER.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    assert!(matches!(c.poll(4_000), Action::Send { msg: Msg::Discover, .. }));
    let x = c.xid;
    assert!(matches!(c.on_reply(&reply(dhcp::OFFER, x, [192, 168, 1, 77], 3600), 4_100), Action::Send { msg: Msg::Request { .. }, .. }));
    assert_eq!(c.on_reply(&reply(dhcp::NAK, x, [0; 4], 0), 4_200), Action::None);
    // The power-on exchange was attempt 1 (Client::new with no lease); the NAK counts it.
    assert!(matches!(c.state, State::Init { attempt: 2, .. }), "{:?}", c.state);
    assert_eq!(c.lease(), None);
    assert!(!c.listening(), "the socket is given back");
    // The next DISCOVER after the back-off of attempt 1 (8 s after the NAK), not before.
    assert_eq!(c.poll(12_199), Action::None);
    assert!(matches!(c.poll(12_200), Action::Send { msg: Msg::Discover, .. }));
}

#[test]
fn an_ack_whose_address_is_no_host_address_is_ignored() {
    // A1.11: only a valid host address is used; the exchange runs on to its deadline.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    c.poll(4_000);
    let x = c.xid;
    c.on_reply(&reply(dhcp::OFFER, x, [192, 168, 1, 255], 3600), 4_100);
    assert_eq!(c.on_reply(&reply(dhcp::ACK, x, [192, 168, 1, 255], 3600), 4_200), Action::None, "broadcast address");
    assert_eq!(c.lease(), None);
    assert!(c.listening());
}

/// An ACK as the T-A1-98 bench server sends it: lease 16 s, T1 8 s (option 58), T2 14 s (59).
fn short_ack(t: u8, xid: u32) -> Vec<u8> {
    let mut b = reply(t, xid, [192, 168, 73, 10], 16);
    b.pop();
    b.extend_from_slice(&[58, 4, 0, 0, 0, 8, 59, 4, 0, 0, 0, 14, 255]);
    b
}

#[test]
fn a_16_s_lease_is_renewed_at_8_s_and_again_after_each_ack_t_a1_98() {
    // The bench's server (T-A1-98): the radio must renew at T1 = 8 s, not hold the address past
    // the lease end; each ACK starts the timers again, so renewals come every 8 s.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    c.poll(4_000);
    let x = c.xid;
    c.on_reply(&short_ack(dhcp::OFFER, x), 4_100);
    assert!(matches!(c.on_reply(&short_ack(dhcp::ACK, x), 4_200), Action::Use(cfg) if cfg.ip == [192, 168, 73, 10]));
    let mut renewals = vec![];
    let mut t = 4_200;
    while t < 30_000 {
        if let Action::Send { msg: Msg::Renew { ciaddr }, to } = c.poll(t) {
            assert_eq!((ciaddr, to), ([192, 168, 73, 10], SERVER), "unicast to the server at T1");
            renewals.push(t);
            let x = c.xid;
            // The same address again: nothing in use changes (A1.11a).
            assert!(matches!(c.on_reply(&short_ack(dhcp::ACK, x), t + 50), Action::Use(cfg) if cfg.ip == [192, 168, 73, 10]));
        }
        t += 10;
    }
    assert_eq!(renewals, [12_200, 20_250, 28_300], "T1 after the ACK, then 8 s after each renewal's ACK");
}

#[test]
fn a_16_s_lease_without_answers_ends_at_16_s_not_later() {
    // No floor: with no answer to the renewals the address is given up at the lease end.
    let mut c = Client::new(MAC, 100, ll(), None, 0);
    c.poll(4_000);
    let x = c.xid;
    c.on_reply(&short_ack(dhcp::OFFER, x), 4_100);
    c.on_reply(&short_ack(dhcp::ACK, x), 4_200);
    let mut ended = None;
    let mut t = 4_200;
    while t < 40_000 && ended.is_none() {
        if c.poll(t) == Action::Use(ll()) {
            ended = Some(t);
        }
        t += 10;
    }
    assert_eq!(ended, Some(20_200), "4.2 s + 16 s");
}

#[test]
fn socket_7_is_not_closed_while_a_send_is_under_way_and_past_send_end_ms_the_chip_is_reset_his_40() {
    use g7250_radio::dhcp_client::{SEND_END_MS, Take, TakeGate};
    // [HIS] HIS 40 (8de5214c): no CLOSE or re-open after a SEND until SEND_OK or TIMEOUT; with
    // neither within the firmware's bound, the software reset instead of a CLOSE.
    // No send under way: the socket may be taken at once.
    let mut g = TakeGate::default();
    assert_eq!(g.may_take(false, 0, 1_000), Take::Now);
    // SEND 1 found under way, not noted: wait, pass after pass, up to SEND_END_MS from the first
    // look; an unanswered ARP (about 1.8 to 2.0 s, HIS 40) is still waited out.
    assert_eq!(g.may_take(true, 1, 2_000), Take::Wait);
    assert_eq!(g.may_take(true, 1, 2_002), Take::Wait);
    assert_eq!(g.may_take(true, 1, 2_000 + 2_000), Take::Wait, "an ARP of 2.0 s ends before the bound");
    assert_eq!(g.may_take(true, 1, 2_000 + SEND_END_MS - 1), Take::Wait);
    // It ends: taken now, and the next wait starts from nothing.
    assert_eq!(g.may_take(false, 1, 2_000 + SEND_END_MS - 1), Take::Now);
    assert_eq!(g.may_take(true, 2, 9_000), Take::Wait);
    assert_eq!(g.may_take(false, 2, 9_003), Take::Now);
    // A SEND that never ends (no SEND_OK, no TIMEOUT): the chip is not responding at SEND_END_MS,
    // never a CLOSE; the next wait starts fresh.
    assert_eq!(g.may_take(true, 3, 20_000), Take::Wait);
    assert_eq!(g.may_take(true, 3, 20_000 + SEND_END_MS - 1), Take::Wait);
    assert_eq!(g.may_take(true, 3, 20_000 + SEND_END_MS), Take::ChipStuck);
    assert_eq!(g.may_take(true, 3, 20_001 + SEND_END_MS), Take::Wait);
    // Pass after pass with one SEND under way: Wait until exactly SEND_END_MS, never Now.
    let mut g = TakeGate::default();
    let mut t = 40_000;
    let end = loop {
        match g.may_take(true, 7, t) {
            Take::Wait => t += 2,
            other => break other,
        }
    };
    assert_eq!((end, t), (Take::ChipStuck, 40_000 + SEND_END_MS));

    // fw-m2's B1 on fb569f9d: a SEND the board notes counts from the SEND, not from the first
    // look. A DHCP REQUEST at 100 000, the give-back first tried when the client stops listening
    // (WAIT_MS later): stuck at SEND_END_MS from the REQUEST, not WAIT_MS + SEND_END_MS.
    let mut g = TakeGate::default();
    g.note_send(11, 100_000);
    assert_eq!(g.may_take(true, 11, 100_000 + WAIT_MS), Take::Wait);
    assert_eq!(g.may_take(true, 11, 100_000 + SEND_END_MS - 1), Take::Wait);
    assert_eq!(g.may_take(true, 11, 100_000 + SEND_END_MS), Take::ChipStuck);
    // A noted SEND that ends is taken at once.
    let mut g = TakeGate::default();
    g.note_send(12, 200_000);
    assert_eq!(g.may_take(false, 12, 200_000 + WAIT_MS), Take::Now);

    // fw-m2's B2: a chain of SENDs, each ending before the next, while every look finds one
    // under way (management replies faster than passes): never stuck, however long it lasts.
    let mut g = TakeGate::default();
    let mut seq = 100u32;
    let mut t = 300_000u64;
    while t < 300_000 + 4 * SEND_END_MS {
        seq += 1;
        g.note_send(seq, t);
        assert_eq!(g.may_take(true, seq, t + 1), Take::Wait, "at {t}");
        t += 50;
    }
    // A SEND not noted but counted (another seq) restarts the bound at the first look too.
    let mut g = TakeGate::default();
    assert_eq!(g.may_take(true, 1, 500_000), Take::Wait);
    assert_eq!(g.may_take(true, 2, 500_000 + SEND_END_MS - 1), Take::Wait, "a new SEND: from here");
    assert_eq!(g.may_take(true, 2, 500_000 + SEND_END_MS), Take::Wait);
    assert_eq!(g.may_take(true, 2, 500_000 + 2 * SEND_END_MS - 1), Take::ChipStuck);
    // The bound lies above the longest unanswered ARP of HIS 40 (about 2.0 s).
    #[allow(clippy::assertions_on_constants)]
    const _: () = assert!(SEND_END_MS > 2_000);
}

#[test]
fn every_socket_s_send_that_does_not_end_within_send_end_ms_resets_the_chip_fw_m2_b1() {
    // fw-m2's B1 on f56be006: HIS 40's bound is per SEND, on every socket (DDC0 on 5, the
    // register answers on 1025), not only socket 7's.
    use g7250_radio::dhcp_client::{SEND_END_MS, SendWatch};
    for n in 0..8usize {
        let mut w = SendWatch::default();
        let mut under = [false; 8];
        let mut seqs = [0u32; 8];
        under[n] = true;
        seqs[n] = 1;
        assert_eq!(w.pass(under, seqs, 1_000), None, "socket {n}: found under way");
        assert_eq!(w.pass(under, seqs, 1_000 + SEND_END_MS - 1), None, "socket {n}: inside the bound");
        assert_eq!(w.pass(under, seqs, 1_000 + SEND_END_MS), Some(n as u8), "socket {n}: past the bound");
        // Every watch starts again after the reset.
        assert_eq!(w.pass(under, seqs, 1_000 + SEND_END_MS + 1), None, "socket {n}: watched afresh");
    }
    // A chain of SENDs that each end is never one that does not: a new count starts the bound
    // again, and an ended SEND clears it.
    let mut w = SendWatch::default();
    let mut seqs = [0u32; 8];
    let mut under = [false; 8];
    under[5] = true;
    for k in 0..10u64 {
        seqs[5] = k as u32;
        assert_eq!(w.pass(under, seqs, k * (SEND_END_MS - 1)), None);
    }
    under[5] = false;
    assert_eq!(w.pass(under, seqs, 100 * SEND_END_MS), None);
    under[5] = true;
    assert_eq!(w.pass(under, seqs, 100 * SEND_END_MS + 1), None, "found under way again: a new start");
    // Two stuck at once: the lowest is named, one reset covers both.
    let mut w = SendWatch::default();
    let under = [false, true, false, false, false, true, false, false];
    let seqs = [0; 8];
    assert_eq!(w.pass(under, seqs, 0), None);
    assert_eq!(w.pass(under, seqs, SEND_END_MS), Some(1));
}
