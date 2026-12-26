// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST

//! B10.7 "DDC0 beside a DUC stream" item 2 armed and unkeyed (spec 7a312051; openg7250's fix (4)):
//! from the arm on, port 1029 is read in full, and DDC0 still has the bus first. A model of the
//! net loop's rule (board net.rs read_hp_drained): at every check of 1027, a DDC0 packet's worth
//! waiting gets the slot (up to `DDC0_PER_SLOT_BESIDE_DUC` packets) and 1029 is left unread;
//! without one, at most one 1029 datagram is read in full. Costs from emu's load lines on the
//! timed bus (dedd9601's DUC FIFO rerun): about 780 µs a full 1029 read, the same for a DDC0
//! packet (both about 1.45 kB at 16 MHz), a check of 1027 about 40 µs.

use g7250_radio::ddc::{DDC0_PER_SLOT_BESIDE_DUC, RING_SAMPLES, SAMPLES};

const READ_US: u64 = 780;
const SEND_US: u64 = 780;
const CHECK_US: u64 = 40;
/// DUC I&Q at 192 kS/s: one 1029 datagram of 240 samples every 1250 µs.
const DUC_PERIOD_US: u64 = 1250;
/// The CH394's buffer for 1029: two datagrams (Table B2-2 row 1029 item 2).
const SOCKET_DATAGRAMS: u64 = 2;

struct Run {
    ddc0_lost: u64,
    ddc0_sent: u64,
    duc_read: u64,
    duc_dropped: u64,
    ring_max: f64,
    check_gap_max_us: u64,
}

fn run(ksps: u64, span_us: u64) -> Run {
    let per_us = ksps as f64 * 1000.0 / 1e6;
    let (mut t, mut ring) = (0u64, 0.0f64);
    let (mut socket, mut next_duc) = (0u64, 0u64);
    let mut r = Run { ddc0_lost: 0, ddc0_sent: 0, duc_read: 0, duc_dropped: 0, ring_max: 0.0, check_gap_max_us: 0 };
    let mut last_check = 0u64;
    // Time passes: DRDY fills the ring, 1029 datagrams arrive in the socket.
    let pass = |t: &mut u64, ring: &mut f64, socket: &mut u64, next_duc: &mut u64, us: u64, r: &mut Run| {
        *t += us;
        *ring += per_us * us as f64;
        if *ring > RING_SAMPLES as f64 {
            r.ddc0_lost += 1;
            *ring = RING_SAMPLES as f64;
        }
        r.ring_max = r.ring_max.max(*ring);
        while *next_duc <= *t {
            if *socket < SOCKET_DATAGRAMS {
                *socket += 1;
            } else {
                r.duc_dropped += 1;
            }
            *next_duc += DUC_PERIOD_US;
        }
    };
    while t < span_us {
        // The check of 1027.
        pass(&mut t, &mut ring, &mut socket, &mut next_duc, CHECK_US, &mut r);
        r.check_gap_max_us = r.check_gap_max_us.max(t - last_check);
        last_check = t;
        if ring >= SAMPLES as f64 {
            // DDC0 first: the slot, 1029 left unread.
            for _ in 0..DDC0_PER_SLOT_BESIDE_DUC {
                if ring < SAMPLES as f64 {
                    break;
                }
                ring -= SAMPLES as f64;
                r.ddc0_sent += 1;
                pass(&mut t, &mut ring, &mut socket, &mut next_duc, SEND_US, &mut r);
            }
        } else if socket > 0 {
            // No DDC0 packet waiting: one 1029 datagram, read in full (armed).
            socket -= 1;
            r.duc_read += 1;
            pass(&mut t, &mut ring, &mut socket, &mut next_duc, READ_US, &mut r);
        }
    }
    r
}

#[test]
fn armed_and_unkeyed_ddc0_keeps_the_bus_first_and_1029_takes_the_rest_b10_7_item_2_t_b6_09() {
    let span = 5_000_000;
    for ksps in [48u64, 96] {
        let r = run(ksps, span);
        // DDC0 lossless: the ring never fills, every packet due is sent.
        assert_eq!(r.ddc0_lost, 0, "{ksps} kS/s: no DDC0 loss (ring max {:.0} of {RING_SAMPLES})", r.ring_max);
        let due = ksps * 1000 * span / 1_000_000 / SAMPLES as u64;
        assert!(r.ddc0_sent + 1 >= due, "{ksps} kS/s: {} of {due} DDC0 packets sent", r.ddc0_sent);
        // 1027 within 10 ms beside the stream (B2.3 firmware note).
        assert!(r.check_gap_max_us <= 10_000, "{ksps} kS/s: 1027 every {} us at most", r.check_gap_max_us);
        // 1029 read as the rest allows: some read, the rest dropped by the CH394 (gap_1029 only).
        assert!(r.duc_read > 0, "{ksps} kS/s: 1029 read in the slack");
    }
    // At 48 and 96 both fit (DDC0 about 16 and 31 % of the bus, 1029 in full about 62 %): the
    // model reads every 1029 datagram too. That is the model's figure, not a promise of item 2
    // (a DUC packet dropped unkeyed is gap_1029 only); T-B6-09's armed sub-run measures it.
    for ksps in [48u64, 96] {
        assert_eq!(run(ksps, span).duc_dropped, 0, "{ksps} kS/s: 1029 has room in the model");
    }
    // 192: DDC0 (about 62 %) and 1029 in full do not fit together. DDC0 still first and within
    // the ring; 1029 takes the rest and the CH394 drops the others (gap_1029 only).
    let c = run(192, span);
    assert_eq!(c.ddc0_lost, 0, "192 kS/s: the slot first keeps the ring (max {:.0})", c.ring_max);
    assert!(c.check_gap_max_us <= 10_000);
    assert!(c.duc_read > 0 && c.duc_dropped > 0, "192 kS/s: 1029 in the slack ({} read, {} dropped)", c.duc_read, c.duc_dropped);
}
