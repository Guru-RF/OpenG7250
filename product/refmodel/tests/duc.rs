//! The DUC FIFO of B10.7 and B11.7 (duc.rs). MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
use g7250_refmodel::duc::*;

const PKT_US: u64 = 1250; // 240 samples at 192 ksps

#[test]
fn unkeyed_streaming_keeps_the_latest_25_ms_at_most_4800_samples() {
    let mut f = DucFifo::default();
    let mut dropped = 0;
    for i in 0..8000u64 {
        // 10 s at the nominal rate
        let (acc, d) = f.push(i * PKT_US, i as u32 + 1, false);
        assert!(acc);
        dropped += d;
        assert!(f.fill() <= DEPTH_UNKEYED, "{}", f.fill());
    }
    assert!(f.max_unkeyed <= DEPTH_UNKEYED);
    assert_eq!(dropped, f.dropped);
    assert!(dropped > 0);
    let now = 7999 * PKT_US + 100;
    f.on_key(now);
    let (age, _) = f.first.unwrap();
    assert!(age <= AGE_UNKEYED_US, "first sample {age} us old");
}

#[test]
fn unkeyed_samples_older_than_25_ms_go_also_without_new_packets() {
    let mut f = DucFifo::default();
    for i in 0..4u64 {
        f.push(i * PKT_US, i as u32 + 1, false);
    }
    assert_eq!(f.fill(), 4 * SAMPLES_PER_PACKET);
    f.tick_unkeyed(3 * PKT_US + AGE_UNKEYED_US);
    assert_eq!(f.fill(), 0);
    assert_eq!(f.dropped, 4 * SAMPLES_PER_PACKET as u64);
}

#[test]
fn keyed_faster_than_192_ksps_loses_whole_packets_only() {
    let mut f = DucFifo::default();
    f.rf_on(0);
    let n = 4000u64;
    for i in 0..n {
        // twice the rate: a packet every 625 us
        f.push(i * PKT_US / 2, i as u32 + 1, true);
        assert!(f.fill() <= CAPACITY_KEYED);
    }
    f.drain(n * PKT_US / 2);
    assert!(f.discarded > 0);
    assert_eq!(f.accepted + f.discarded, n);
    // every sample of every accepted packet is sent or still in the FIFO: no partial loss
    assert_eq!(f.accepted * SAMPLES_PER_PACKET as u64, f.sent + f.fill() as u64);
    assert_eq!(f.dropped, 0);
}

#[test]
fn emptied_at_an_unkey_so_the_next_key_sends_only_later_packets() {
    let mut f = DucFifo::default();
    for i in 0..10u64 {
        f.push(i * PKT_US, i as u32 + 1, false);
    }
    f.clear();
    assert_eq!(f.fill(), 0);
    f.push(20 * PKT_US, 100, false);
    f.on_key(21 * PKT_US);
    assert_eq!(f.first.map(|x| x.1), Some(100));
    f.clear();
    f.on_key(30 * PKT_US);
    assert_eq!(f.first, None, "an empty FIFO at the key");
}

#[test]
fn the_age_rule_holds_at_the_key_itself() {
    // T-A3-26 found it: a head 25.04 ms old at the key, the age rule having last run at the tick before
    let mut f = DucFifo::default();
    f.push(0, 1, false);
    f.push(PKT_US, 2, false);
    f.on_key(AGE_UNKEYED_US + 39); // packet 1 is 25.039 ms old: dropped before the key takes the head
    let (age, seq) = f.first.unwrap();
    assert_eq!(seq, 2);
    assert!(age < AGE_UNKEYED_US, "{age}");
}
