// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the M5 checklist (T-A1-72): a conflict on a claimed link-local address. A
//! child of ipv4ll.rs's `mod tests`, using its helpers (`run`, `MAC`, `OTHER`).

use super::*;

#[test]
fn a_conflict_on_the_claimed_address_gives_it_up_without_defending_and_claims_another_within_10_s_t_a1_72() {
    // A1.11, 0049; RFC 3927 2.5 option (a), 2.2.1, 9 (T-A1-72): while running on a link-local
    // address, a conflict (the chip's IP_CONFLI) gives the address up at once with no defending
    // ARP and probes a new one; claiming it takes at most 10 s.
    let mut c = Claim::new(MAC, 0);
    let (_, claimed) = run(&mut c, 0, 20_000, |_, _| None);
    let (t, n) = claimed.expect("claimed");
    // Claimed: another host's ARP for the address gets no answer from the claim (no defence).
    c.on_frame(&arp_request(OTHER, n.ip, n.ip), t + 1);
    assert_eq!(c.poll(t + 2), Action::None, "no defending ARP");
    // IP_CONFLI: given up at once, a new candidate, the conflict counted.
    c.conflict(t + 10);
    assert_ne!(c.candidate().ip, n.ip);
    assert_eq!(c.conflicts(), 1);
    let (sent, again) = run(&mut c, t + 10, t + 30_000, |_, _| None);
    assert_eq!(arp_parse(&sent[0].1), Some((MAC, [0; 4], c.candidate().ip)), "a probe, sender 0.0.0.0");
    assert!(sent[0].0 < t + 10 + PROBE_WAIT_MS, "the first probe within PROBE_WAIT");
    let (t2, n2) = again.expect("a new address claimed");
    assert!(t2 - (t + 10) <= 10_000, "discovery and management closed at most 10 s: {} ms", t2 - (t + 10));
    assert_eq!(n2.ip, c.candidate().ip);
}

#[test]
fn after_ten_conflicts_the_next_probe_waits_60_s_t_a1_72() {
    // RFC 3927 9 (MAX_CONFLICTS, RATE_LIMIT_INTERVAL): after 10 conflicts, the next probe comes
    // no earlier than 60 s after the last one.
    let mut c = Claim::new(MAC, 0);
    let mut t = 0;
    for _ in 0..MAX_CONFLICTS {
        t += 100;
        c.conflict(t);
    }
    assert_eq!(c.conflicts(), MAX_CONFLICTS);
    let (sent, _) = run(&mut c, t, t + RATE_LIMIT_INTERVAL_MS + 3_000, |_, _| None);
    assert!(sent[0].0 >= t + RATE_LIMIT_INTERVAL_MS, "first probe at {} ms, last conflict at {t} ms", sent[0].0);
}
