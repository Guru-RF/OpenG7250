//! Unit tests of the model core against spec statements (no network).

use std::net::{Ipv4Addr, SocketAddrV4};

use g7250_refmodel::codes::*;
use g7250_refmodel::radio::{Config, Radio, Rx, Tx, MS, S};

fn host(p: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), p)
}
fn rx<'a>(src: SocketAddrV4, port: u16, data: &'a [u8]) -> Rx<'a> {
    Rx { src, local_port: port, to_ip: None, data }
}
fn general(wd: bool, pa: bool) -> Vec<u8> {
    let mut g = vec![0u8; 60];
    g[37] = 0b1000; // phase word
    g[38] = wd as u8;
    g[58] = pa as u8;
    g
}
fn ddc(rate: u16) -> Vec<u8> {
    let mut d = vec![0u8; 1444];
    d[7] = 1;
    d[18..20].copy_from_slice(&rate.to_be_bytes());
    d
}
fn hp(run: bool, ptt: bool, duc_hz: f64) -> Vec<u8> {
    let mut h = vec![0u8; 1444];
    h[4] = run as u8 | (ptt as u8) << 1;
    let pw = (duc_hz * 4_294_967_296.0 / DSP_CLOCK_HZ as f64) as u32;
    h[329..333].copy_from_slice(&pw.to_be_bytes());
    h[345] = 255;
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
fn pairs(t: &Tx) -> Vec<(u16, u32)> {
    t.data[4..].chunks(6).map(|c| (u16::from_be_bytes([c[0], c[1]]), u32::from_be_bytes([c[2], c[3], c[4], c[5]]))).collect()
}
fn find_last(out: &[Tx], a: u16) -> Option<u32> {
    out.iter().filter(|t| t.src_port == port::REGMAP).flat_map(pairs).filter(|(x, _)| *x == a).last().map(|(_, v)| v)
}
fn find(out: &[Tx], a: u16) -> Option<u32> {
    out.iter().filter(|t| t.src_port == port::REGMAP).flat_map(pairs).find(|(x, _)| *x == a).map(|(_, v)| v)
}

/// Start a full session for host A: General, DDC-specific, run.
fn session(r: &mut Radio, a: SocketAddrV4, t: u64) -> Vec<Tx> {
    let mut out = r.on_datagram(t, &rx(a, port::DISCOVERY, &general(true, true)));
    out.extend(r.on_datagram(t, &rx(a, port::DDC_SPECIFIC, &ddc(192))));
    out.extend(r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6))));
    out
}

#[test]
fn discovery_reply_b3() {
    let mut r = Radio::new(Config::default(), 0);
    let mut q = vec![0u8; 60];
    q[4] = 2;
    let out = r.on_datagram(0, &rx(host(50000), port::DISCOVERY, &q));
    assert_eq!(out.len(), 1);
    let d = &out[0].data;
    assert_eq!((d.len(), d[4], d[11], d[12], d[20], d[21], d[22]), (60, 2, 200, 44, 1, 1, 0));
    assert_eq!(out[0].src_port, 1024);
    assert_eq!(out[0].dst, host(50000));
    // B3.2: from source port 1024: no reply
    assert!(r.on_datagram(0, &rx(host(1024), port::DISCOVERY, &q)).is_empty());
    // B3.4: running for A, discovery from B (other port) -> 0x03; from A -> 0x02
    session(&mut r, host(50000), 0);
    let out = r.on_datagram(MS, &rx(host(50001), port::DISCOVERY, &q));
    assert_eq!(out[0].data[4], 3);
    let out = r.on_datagram(2 * MS, &rx(host(50000), port::DISCOVERY, &q));
    assert_eq!(out[0].data[4], 2);
}

#[test]
fn record_on_request_b4() {
    let mut r = Radio::new(Config::default(), 0);
    let out = r.on_datagram(0, &rx(host(40000), port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)])));
    assert_eq!(out.len(), 1);
    let p = pairs(&out[0]);
    assert_eq!(p[0], (reg::CAP_REQUEST, 1));
    assert_eq!(p.len(), 1 + 208);
    assert_eq!(p[1 + 1], (1, 0x0001_0002), "record version 1.2 (0142)");
    assert_eq!(p[1 + 0xCF], (0xCF, 0), "ddc0_keyed_max 0 (0142)");
    assert_eq!(p[1], (0, 0x4737_3235));
    assert_eq!(p[1 + 0x52], (0x52, 0x1C53_0001));
    assert_eq!(p[1 + 0x20].1 & 0b1_0010, 0b10, "tx bit 1 = 1 (0036), bit 4 = 0 until calibrated");
    // B4.4 item 3: rate limit 1/s per non-owner source
    assert!(r.on_datagram(200 * MS, &rx(host(40000), port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)]))).is_empty());
    assert_eq!(r.on_datagram(1100 * MS, &rx(host(40000), port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)]))).len(), 1);
}

#[test]
fn locked_arm_rejected_and_atu_not_calibrated() {
    let mut r = Radio::new(Config { build_patu1: false, ..Config::default() }, 0); // the ATU half: a build without P-ATU-1 (0122)
    let a = host(50000);
    session(&mut r, a, 0);
    let out = r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
    assert_eq!(find(&out, reg::TX_MODE_CLASS), Some(1));
    let tok = r.token;
    let out = r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    let st = find(&out, reg::TX_ARM_STATE).unwrap();
    assert_eq!(st & 0xF, 0, "not armed");
    assert_eq!((st >> 8) & 0xFF, arm::NOT_CALIBRATED as u32);
    // PTT edge does not key
    let out = r.on_datagram(30 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    assert_eq!(find(&out, reg::TX_STATE).unwrap_or(0) & 1, 0);
    assert!(!r.tx.keyed && !r.hw.tx_levels);
    // ATU_TUNE = 1: NOT_CALIBRATED; = 0 accepted
    let out = r.on_datagram(40 * MS, &rx(a, port::REGMAP, &regw(&[(reg::ATU_TUNE, 1)])));
    assert_eq!(find(&out, reg::WRITE_STATUS).unwrap() & 0xFF, wr::NOT_CALIBRATED as u32);
    let out = r.on_datagram(41 * MS, &rx(a, port::REGMAP, &regw(&[(reg::ATU_TUNE, 0)])));
    assert_eq!(find(&out, reg::WRITE_STATUS), None);
}

#[test]
fn unlocked_arm_and_key() {
    // the keyed timeout with PTT and no DUC I&Q: the underrun (B10.5, on by default) would unkey first: off here
    let cfg = Config { calibrated: true, underrun: false, ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
    let tok = r.token;
    let out = r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    assert_eq!(find(&out, reg::TX_ARM_STATE).unwrap() & 0xF, 1);
    r.on_datagram(30 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    assert!(r.keying(), "the edge is accepted; RF follows the A3.9a item 4 sequence");
    let mut out = Vec::new();
    for t in 31..=60u64 {
        out.extend(r.tick(t * MS));
    }
    assert_eq!(find_last(&out, reg::TX_STATE).unwrap() & 1, 1, "keyed after T/R, settle (20 ms) and SEND");
    // keyed timeout 500 ms: no HP packet -> unkey, arm kept
    let mut t = 30 * MS;
    let mut unkeyed = None;
    while t < 700 * MS {
        t += MS;
        r.on_datagram(t, &rx(a, port::DUC_SPECIFIC, &{ let mut d = vec![0u8; 60]; d[14] = 0; d })); // feeds watchdog
        if find(&r.tick(t), reg::TX_STATE).map_or(false, |w| w & 1 == 0) {
            unkeyed = Some(t);
            break;
        }
    }
    let u = unkeyed.expect("unkeyed by keyed timeout");
    assert!(u >= 530 * MS && u <= 541 * MS, "{u}");
    assert_eq!(r.arm.state, 1);
}

#[test]
fn takeover_three_notices_a2_4() {
    let mut r = Radio::new(Config::default(), 0);
    let (a, b) = (host(50000), host(50001));
    session(&mut r, a, 0);
    let out = r.on_datagram(10 * MS, &rx(b, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
    let to_a: Vec<_> = out.iter().filter(|t| t.dst == a && t.src_port == port::REGMAP).collect();
    assert_eq!(to_a.len(), 1);
    let st = pairs(to_a[0]).iter().find(|(x, _)| *x == reg::TX_ARM_STATE).unwrap().1;
    assert_eq!((st >> 16) & 0xFF, drop::TAKEOVER as u32);
    let mut n = 1;
    for t in 11..40 {
        n += r.tick(t * MS).iter().filter(|t| t.dst == a && t.src_port == port::REGMAP).count();
    }
    assert_eq!(n, 3);
    assert_eq!(r.session.as_ref().unwrap().owner, b);
}

#[test]
fn watchdog_b5_6() {
    let mut r = Radio::new(Config::default(), 0);
    session(&mut r, host(50000), 0);
    let mut t = 0;
    while r.session.is_some() {
        t += MS;
        r.tick(t);
    }
    assert!(t > S && t <= 1100 * MS, "{t}");
}

#[test]
fn register_rejections_b8_4() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    session(&mut r, a, 0);
    let w = |r: &mut Radio, t: u64, p: &[(u16, u32)]| r.on_datagram(t, &rx(a, port::REGMAP, &regw(p)));
    let reason = |out: &[Tx]| find(out, reg::WRITE_STATUS).map(|v| v & 0xFF);
    assert_eq!(reason(&w(&mut r, MS, &[(0x0001, 5)])), Some(wr::READ_ONLY as u32));
    assert_eq!(reason(&w(&mut r, MS, &[(0x00D0, 5)])), Some(wr::UNKNOWN_ADDRESS as u32));
    assert_eq!(reason(&w(&mut r, MS, &[(0x0300, 5)])), Some(wr::READ_ONLY as u32), "group 3 present (0035)");
    assert_eq!(reason(&w(&mut r, MS, &[(0x0305, 5)])), Some(wr::UNKNOWN_ADDRESS as u32), "no separate supply current");
    // group 6 present: P-RF-4 is a board value the build holds (0101; 0094 (b), accepted 5 Dec 2026)
    assert_ne!(reason(&w(&mut r, MS, &[(0x0600, 5)])), Some(wr::UNKNOWN_ADDRESS as u32), "group 6 present");
    assert_eq!(reason(&w(&mut r, MS, &[(reg::KEYED_TIMEOUT, 99)])), Some(wr::BAD_VALUE as u32));
    assert_eq!(reason(&w(&mut r, MS, &[(reg::LIMIT_TX_TIME, 400_000)])), Some(wr::LOOSER_LIMIT as u32));
    let out = w(&mut r, MS, &[(reg::LIMIT_TX_TIME, 10_000)]);
    assert_eq!(find(&out, reg::LIMIT_TX_TIME), Some(10_000));
    let out = w(&mut r, MS, &[(reg::LIMIT_TX_TIME, 0)]);
    assert_eq!(find(&out, reg::LIMIT_TX_TIME), Some(300_000));
    // padding ignored, no answer
    assert!(w(&mut r, MS, &[(0xFFFF, 1), (0, 0)]).is_empty());
    // non-owner: NOT_OWNER, at most one per 100 ms
    let b = host(50001);
    let o = r.on_datagram(2 * MS, &rx(b, port::REGMAP, &regw(&[(reg::KEYED_TIMEOUT, 200)])));
    assert_eq!(reason(&o), Some(wr::NOT_OWNER as u32));
    assert!(r.on_datagram(3 * MS, &rx(b, port::REGMAP, &regw(&[(reg::KEYED_TIMEOUT, 200)]))).is_empty());
    // non-owner from source port 7250: nothing
    assert!(r.on_datagram(300 * MS, &rx(host(7250), port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)]))).is_empty());
}

#[test]
fn freeze_rule_annex_p() {
    // tx bit 4 = 0: arm NOT_CALIBRATED (last in the B10.2 order), DUC0 reason 14,
    // LIMIT_SWR NOT_CALIBRATED, ATU_STATE 5 (T-B10-41, T-B10-42, T-A1-64); LIMIT_SWR's refusal needs a build without
    // S2 (0094 (b), accepted: a build with P-PWR-2 holds S2 itself)
    // and ATU_STATE 5 needs a build without P-ATU-1 (0122: a board value the build holds)
    let mut r = Radio::new(Config { build_pwr2: false, build_patu1: false, ..Config::default() }, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    let tok = r.token;
    let out = r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    assert_eq!((find(&out, reg::TX_ARM_STATE).unwrap() >> 8) & 0xFF, arm::NO_MODE_CLASS as u32, "order");
    r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 2)])));
    let out = r.on_datagram(3 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    assert_eq!((find(&out, reg::TX_ARM_STATE).unwrap() >> 8) & 0xFF, arm::NOT_CALIBRATED as u32);
    let out = r.on_datagram(4 * MS, &rx(a, port::REGMAP, &regw(&[(reg::STREAM_STATUS, 0), (reg::ATU_STATE, 0)])));
    assert_eq!((find(&out, reg::STREAM_STATUS).unwrap() >> 8) & 0x7F, sr::TX_NOT_CALIBRATED as u32);
    assert_eq!(find(&out, reg::ATU_STATE), Some(5));
    let out = r.on_datagram(5 * MS, &rx(a, port::REGMAP, &regw(&[(reg::LIMIT_SWR, 2000)])));
    assert_eq!(find(&out, reg::WRITE_STATUS).unwrap() & 0xFF, wr::NOT_CALIBRATED as u32);
    // with a complete set the arm is accepted (T-B10-41, reference model)
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 2)])));
    let tok = r.token;
    let out = r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    assert_eq!(find(&out, reg::TX_ARM_STATE).unwrap() & 0xF, 1);
    assert_eq!(r.record[0x20] >> 4 & 1, 1);
}

#[test]
fn record_table_a3_0_and_groups() {
    let r = Radio::new(Config::default(), 0);
    assert_eq!(r.record[0x21], 10);
    assert_eq!((r.record[0x22], r.record[0x23]), (1_800_000, 2_000_000));
    assert_eq!((r.record[0x22 + 27], r.record[0x23 + 27]), (50_000_000, 54_000_000));
    assert_eq!(r.record[0x53], 0x7F, "groups 0 to 6: group 6 with the build's P-RF-4 (0101; 0094 (b))");
    assert_eq!(r.record[0x10], 0x07, "192 ksps maximum until P-NET-1");
    assert_eq!(r.record[0x57] & 0x1F, 0, "cal_info bits 0-4 = 0 uncalibrated");
}

#[test]
fn stream_reason_order_0042() {
    // without P-RX-2: enable -> 2; rate 768 -> 2 (2 before 3); byte 39 little-endian -> 5
    // (General refusals before 2); no enable -> 1 (before everything but 10, 9, 8)
    let a = host(50000);
    let reason = |r: &mut Radio, t: u64| {
        let out = r.on_datagram(t, &rx(a, port::REGMAP, &regw(&[(reg::STREAM_STATUS, 0)])));
        find(&out, reg::STREAM_STATUS).unwrap() & 0xFF
    };
    let mut r = Radio::new(Config { rx_params: false, ..Config::default() }, 0);
    session(&mut r, a, 0);
    assert_eq!(reason(&mut r, MS), sr::NOT_OFFERED as u32);
    assert_eq!(r.record[0x0C] & 1, 0, "streams bit 0 = 0 before P-RX-2");
    r.on_datagram(2 * MS, &rx(a, port::DDC_SPECIFIC, &ddc(768)));
    assert_eq!(reason(&mut r, 3 * MS), sr::NOT_OFFERED as u32);
    let mut g = general(true, false);
    g[39] = 0x02;
    r.on_datagram(4 * MS, &rx(a, port::DISCOVERY, &g));
    assert_eq!(reason(&mut r, 5 * MS), sr::FORMAT as u32);
    let mut d = ddc(768);
    d[7] = 0;
    r.on_datagram(6 * MS, &rx(a, port::DDC_SPECIFIC, &d));
    assert_eq!(reason(&mut r, 7 * MS), sr::NOT_ENABLED as u32);
    // with P-RX-2 (the default model): rate 768 -> 3
    let mut r = Radio::new(Config::default(), 0);
    session(&mut r, a, 0);
    assert_eq!(reason(&mut r, MS), 0x80, "running");
    r.on_datagram(2 * MS, &rx(a, port::DDC_SPECIFIC, &ddc(768)));
    assert_eq!(reason(&mut r, 3 * MS), sr::RATE as u32);
}

#[test]
fn link_below_100_ends_the_session_b5_8() {
    // B5.8: link below 100 Mbit/s during a session: unkey, disarm LINK_DOWN (Table A3-1 event 8), session ends
    let cfg = Config { calibrated: true, ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
    let tok = r.token;
    r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    r.on_datagram(30 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    for ms in 31..=60u64 {
        r.tick(ms * MS);
    }
    assert!(r.tx.keyed);
    r.link_mbit = 10;
    r.tick(61 * MS);
    assert!(!r.tx.keyed, "unkeyed");
    assert!(r.session.is_none(), "the session ended");
    assert_eq!((r.armed(), r.arm.drop), (false, drop::LINK_DOWN));
    assert_ne!(r.token, tok, "a new token");
    // no new session while the link stays below 100 Mbit/s; at 100 the owner's run restarts it
    r.on_datagram(40 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
    assert!(r.session.is_none());
    r.link_mbit = 100;
    r.on_datagram(50 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
    assert!(r.session.is_some());
}

#[test]
fn duc_rate_or_bits_refusal_blocks_the_ptt_b10_6() {
    // B10.6 Table B10-1 bytes 14-16: rate other than 192 or bits other than 24 refused; PTT does not key
    let cfg = Config { calibrated: true, ..Config::default() };
    for (rate, bits, keys) in [(100u16, 24u8, false), (192, 16, false), (0, 0, true), (192, 24, true)] {
        let mut r = Radio::new(cfg.clone(), 0);
        let a = host(50000);
        session(&mut r, a, 0);
        let mut d = vec![0u8; 60];
        d[14..16].copy_from_slice(&rate.to_be_bytes());
        d[16] = bits;
        r.on_datagram(MS, &rx(a, port::DUC_SPECIFIC, &d));
        r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
        let tok = r.token;
        r.on_datagram(3 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
        r.on_datagram(30 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
        assert_eq!(r.keying(), keys, "rate {rate} bits {bits}");
    }
}

fn hpn(seq: u32, ptt: bool) -> Vec<u8> {
    let mut h = hp(true, ptt, 14.1e6);
    h[0..4].copy_from_slice(&seq.to_be_bytes());
    h
}
fn armed_session() -> (Radio, SocketAddrV4) {
    let cfg = Config { calibrated: true, ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
    let tok = r.token;
    r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    (r, a)
}
fn stat(r: &Radio, k: &str) -> u64 {
    r.stats.get(k).copied().unwrap_or(0) as u64
}

#[test]
fn unnumbered_test_vector_b11_6a() {
    // B11.6a test vector, relative to the arm confirmation (here at 2 ms)
    let (mut r, a) = armed_session();
    let t0 = 2 * MS;
    for (t, ptt, keyed) in [(20, true, true), (25, false, false), (28, true, false), (30, true, false), (40, false, false),
                            (42, true, true), (45, false, false), (50, true, false), (55, false, false), (60, true, true)] {
        r.on_datagram(t0 + t * MS, &rx(a, port::HIGH_PRIORITY, &hpn(0, ptt)));
        assert_eq!(r.keying(), keyed, "at {t} ms"); // B11.6a "keys": the edge accepted
    }
}

#[test]
fn numbered_mode_stale_release_resync_b11_6a() {
    let (mut r, a) = armed_session();
    let mut t = 20 * MS;
    let mut send = |r: &mut Radio, seq: u32, ptt: bool| {
        // then 30 ms of ticks: a key reaches RF after the A3.9a item 4 sequence (t_settle 20 ms)
        t += MS;
        r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &hpn(seq, ptt)));
        for _ in 0..30 {
            t += MS;
            r.tick(t);
        }
    };
    for n in 1..=3 {
        send(&mut r, n, false);
    }
    send(&mut r, 4, true);
    assert!(r.tx.keyed);
    send(&mut r, 3, false); // older, PTT 0: discarded but unkeys
    assert!(!r.tx.keyed);
    assert_eq!((stat(&r, "hp_stale"), stat(&r, "hp_release")), (1, 1));
    assert!(r.armed(), "arm kept");
    send(&mut r, 5, true); // accepted, but the bit counts as 1
    assert!(!r.tx.keyed);
    send(&mut r, 6, false);
    send(&mut r, 7, true);
    assert!(r.tx.keyed);
    send(&mut r, 8, false);
    // a restart at 1: 1-4 discarded (PTT 1 never keys), 5 resynchronises without keying
    for n in 1..=4 {
        send(&mut r, n, true);
        assert!(!r.tx.keyed);
    }
    assert_eq!(stat(&r, "hp_stale"), 5);
    send(&mut r, 5, true);
    assert_eq!(stat(&r, "hp_resync"), 1);
    assert!(!r.tx.keyed, "the 0->1 of the resynchronising packet is ignored");
    send(&mut r, 6, false);
    send(&mut r, 7, true);
    assert!(r.tx.keyed, "a later edge keys under the 10 ms rule");
}

#[test]
fn numbered_far_back_wrap_and_zero_b11_6a() {
    let (mut r, a) = armed_session();
    let mut t = 20 * MS;
    let mut send = |r: &mut Radio, seq: u32, ptt: bool| {
        // then 30 ms of ticks: a key reaches RF after the A3.9a item 4 sequence (t_settle 20 ms)
        t += MS;
        r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &hpn(seq, ptt)));
        for _ in 0..30 {
            t += MS;
            r.tick(t);
        }
    };
    for n in [0xFFFF_FFFDu32, 0xFFFF_FFFE, 0xFFFF_FFFF] {
        send(&mut r, n, false);
    }
    send(&mut r, 1, true); // newer across the wrap
    assert!(r.tx.keyed);
    send(&mut r, 0, true); // 0 is never newer
    assert_eq!(stat(&r, "hp_stale"), 1);
    send(&mut r, 2, false);
    for n in [100_000u32, 100_001, 100_002] {
        send(&mut r, n, false);
    }
    send(&mut r, 1, true); // older by more than 2^16: resynchronised at once, no key
    assert_eq!(stat(&r, "hp_resync"), 1);
    assert!(!r.tx.keyed);
}

#[test]
fn stream_status_radio_wide_reasons_first_b8_7() {
    // Table B8-3 order 10, 9, 8 (radio-wide) before 2: with no session all four bytes read 9
    let mut r = Radio::new(Config::default(), 0);
    assert_eq!(r.stream_status(), 0x0909_0909);
    let a = host(50000);
    session(&mut r, a, 0);
    assert_eq!(r.stream_status() >> 16, 0x0202, "microphone and wideband not offered in a session");
}

#[test]
fn watchdog_state_on_a_restart_by_the_run_bit_before_the_general_0039() {
    // ctl, 30 Nov: a restart by the same host whose run bit is read before its new General packet read 0 (written 0,
    // effective 0). The General carried from the ended session (B5.4, byte 38 bit 0 not carried) is no General of
    // the new session: bit 2 "no General packet yet" is set, counting as enabled.
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    session(&mut r, a, 0); // General with byte 38 bit 0 = 1
    assert_eq!(r.watchdog_state(), 0b011);
    r.on_datagram(10 * MS, &rx(a, port::HIGH_PRIORITY, &hp(false, false, 14.1e6))); // stop
    assert!(r.session.is_none());
    r.on_datagram(20 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6))); // the run bit first
    assert!(r.session.is_some());
    assert_eq!(r.watchdog_state(), 0b110, "no General packet yet in this session: in force");
    r.on_datagram(20 * MS, &rx(a, port::DISCOVERY, &general(true, true))); // then the host's General
    assert_eq!(r.watchdog_state(), 0b011);
    // a takeover by a High Priority packet alone: the new owner has sent no General yet
    r.on_datagram(30 * MS, &rx(host(50001), port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
    assert_eq!(r.watchdog_state(), 0b110);
}

#[test]
fn a_stop_set_up_and_run_read_in_one_pass_give_the_new_session_its_general() {
    // ctl, 30 Nov: stop (1027, run 0), General (1024), run (1027) pending together; the shell acts on them in
    // pass_rank order, so the General belongs to the new session (WATCHDOG_STATE 3, the record at the start)
    use g7250_refmodel::radio::pass_rank;
    let stop = hp(false, false, 14.1e6);
    let run = hp(true, false, 14.1e6);
    let g = general(true, true);
    let mut pass = vec![(port::DISCOVERY, g.clone()), (port::HIGH_PRIORITY, stop.clone())];
    pass.sort_by_key(|(p, d)| pass_rank(*p, d));
    assert_eq!(pass[0].0, port::HIGH_PRIORITY, "the stop first");
    let mut pass = vec![(port::HIGH_PRIORITY, run.clone()), (port::DISCOVERY, g.clone())];
    pass.sort_by_key(|(p, d)| pass_rank(*p, d));
    assert_eq!(pass[0].0, port::DISCOVERY, "the set-up before the run bit");
    // and the model in that order: the restarted session has its General
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    session(&mut r, a, 0);
    // 1.1 s after the first start: B4.4 item 2 leaves out an unasked record to the same destination within 1 s
    let t = 1_100 * MS;
    r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &stop));
    r.on_datagram(t, &rx(a, port::DISCOVERY, &g));
    let out = r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &run));
    assert_eq!(r.watchdog_state(), 0b011);
    assert!(out.iter().any(|t| t.src_port == port::REGMAP && t.data.len() > 200), "the unasked record at the start");
}

#[test]
fn before_p_pwr_2_limit_swr_and_limit_pa_temp_read_0_table_b8_2() {
    // spec d619a19: S2 and T3 have no value until the set holds P-PWR-2 (0074); the other two limits read as before.
    // Under 0094 (b), accepted, they are the build's: so "before P-PWR-2" is a build without them (build_pwr2 false)
    let r = Radio::new(Config { calibrated: false, build_pwr2: false, ..Config::default() }, 0);
    assert_eq!((r.read(reg::LIMIT_SWR), r.read(reg::LIMIT_PA_TEMP)), (Some(0), Some(0)));
    assert_ne!(r.read(reg::LIMIT_TX_TIME), Some(0));
    let c = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    assert_ne!(c.read(reg::LIMIT_SWR), Some(0), "with the set: S2 in force");
}

#[test]
fn proposed_0110_on_a_slow_link_every_stream_byte_reads_8() {
    // 0110 (a): the radio-wide order 10, 8, 9; on a link below 100 Mbit/s every byte reads 8 whatever the run bit,
    // also before any session; without the switch, today's order 10, 9, 8 gives 9 with no session
    for on in [true] { // 0110, accepted 5 Dec 2026
        let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
        r.link_mbit = 10;
        let want: u32 = if on { 8 } else { 9 };
        assert_eq!(r.stream_status(), want | want << 8 | want << 16 | want << 24, "0110 {on}: no session");
        let a = host(50000);
        r.on_datagram(MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
        assert!(r.session.is_none(), "a run bit makes no owner on a slow link");
        assert_eq!(r.stream_status(), want | want << 8 | want << 16 | want << 24, "0110 {on}: after a run bit");
        // on a fast link 8 never applies: nothing changes
        r.link_mbit = 100;
        assert_eq!(r.stream_status() >> 16 & 0x7F, 9, "0110 {on}: fast link, no session");
    }
}

/// A3.4c and 0085: L for the band in use takes the band's C-3 power limit, stored in 0.1 W (GET_CONFIG tag 8): 50 W on
/// 14 MHz caps the drive at the drive that maps to 50 W, not 100 W (the model read 0.1 W as W before, 0118's review).
#[test]
fn the_band_s_c3_limit_caps_the_drive_in_0_1_w() {
    let (mut r, a) = armed_session();
    let i14 = g7250_refmodel::cap::TX_BANDS.iter().position(|(lo, hi)| *lo <= 14_100_000 && 14_100_000 <= *hi).unwrap();
    r.mgmt_mut().conf.band_limits[i14] = 500; // 50 W
    let mut t = 20 * MS;
    r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    for _ in 0..40 {
        t += MS;
        r.tick(t);
    }
    let want = (255.0 * (50_000.0 / g7250_refmodel::pa::P_FULL_MW).sqrt()).floor() as u8;
    assert_eq!(r.drive_cap, Some(want), "L = 50 W");
}

/// B9.2: the High Priority status packet carries the PA forward and reverse power and the supply voltage as raw words,
/// always filled (bytes 14-15, 22-23, 49-50); the model's 13.8 V supply reads as its raw word, not 0 (ctl's dry run,
/// PLAN 26).
#[test]
fn status_packet_raw_words_b9_2() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    let mut out = session(&mut r, a, 0);
    out.extend(r.tick(60 * MS));
    let st = out.iter().filter(|t| t.src_port == port::DDC_SPECIFIC && t.data.len() == 60).last().expect("a status packet");
    let w = |o: usize| u16::from_be_bytes([st.data[o], st.data[o + 1]]);
    assert_eq!(w(49), g7250_refmodel::safety::raw_of("supply_mv", 13_800), "supply");
    assert_eq!((w(14), w(22)), (0, 0), "no RF");
    assert_eq!(r.raw_words()[3], w(49));
}

/// 0098: GET_SENSORS_RAW gives each sensor's last read on the model's own clock, a whole number of its read periods
/// into the uptime (P-SEN-2's 1 ms for PA temperature 0, else 10 ms): ages from 0 up to the period, not always 0.
#[test]
fn sensors_raw_read_times_on_the_model_s_clock() {
    let mut r = Radio::new(Config::default(), 0);
    assert_eq!(r.read_period_us(2, 0), MS, "the build's P-SEN-2 for PA temperature 0");
    assert_eq!(r.read_period_us(3, 0), 10 * MS);
    let t = 12 * S + 345 * MS + 678;
    r.tick(t);
    let mut q = 0x4737_4D47u32.to_be_bytes().to_vec();
    q.extend_from_slice(&[1, 0, 1, 0]);
    q.extend_from_slice(&7u32.to_be_bytes());
    q.extend_from_slice(&mgmt::GET_SENSORS_RAW.to_be_bytes());
    q.extend_from_slice(&[0, 0, 0, 0]);
    let out = r.on_datagram(t, &rx(host(40000), port::MGMT, &q));
    let p = &out.iter().find(|x| x.src_port == port::MGMT).expect("a reply").data[18..];
    let up = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
    let mut ages = Vec::new();
    for e in p[5..].chunks(8) {
        let read = u32::from_be_bytes([e[4], e[5], e[6], e[7]]);
        let period_ms = (r.read_period_us(e[0], e[1]) / MS) as u32;
        assert!(read <= up && up - read < period_ms.max(1), "kind {}: read {read}, up {up}", e[0]);
        ages.push(up - read);
    }
    assert!(ages.iter().any(|a| *a > 0), "{ages:?}");
}

/// B11.10 (T-B11-09): an ICMP port unreachable for the owner's port is logged and counted (icmp_unreach) and does not
/// end the session; one for another destination is not counted.
#[test]
fn icmp_unreach_logged_and_the_session_kept_b11_10() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.icmp_unreach(*a.ip(), 50001);
    assert_eq!(stat(&r, "icmp_unreach"), 0, "not the owner's port");
    r.icmp_unreach(*a.ip(), a.port());
    assert_eq!(stat(&r, "icmp_unreach"), 1);
    assert_eq!(r.session.as_ref().map(|s| s.owner), Some(a), "the session kept");
    assert!(r.log.iter().any(|e| e.2.starts_with("ICMP port unreachable for the owner")));
}

/// T-B10-04 (B10.2 item 4) with --arm-confirm-delay-ms: a PTT bit set after the arm write but before its
/// confirmation is already 1 at confirmation and does not key; a later 0->1 edge does.
#[test]
fn a_ptt_crossing_the_arm_confirmation_b10_04() {
    let cfg = Config { calibrated: true, underrun: false, arm_confirm_delay_us: 20 * MS, ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
    let tok = r.token;
    let out = r.on_datagram(2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    assert_eq!(find(&out, reg::TX_ARM_STATE).map(|v| v & 0xF), Some(0), "accepted, not yet confirmed");
    r.on_datagram(5 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6))); // PTT 1 crosses the confirmation
    let mut out = Vec::new();
    for t in 6..60 {
        out.extend(r.tick(t * MS));
    }
    assert_eq!(find_last(&out, reg::TX_ARM_STATE).map(|v| v & 0xF), Some(1), "confirmed and pushed");
    assert!(!r.keying(), "a PTT bit already 1 at confirmation does not key");
    r.on_datagram(70 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
    r.on_datagram(90 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    assert!(r.keying(), "a later 0->1 edge keys");
}

fn duc_iq(seq: u32) -> Vec<u8> {
    let mut d = vec![0u8; 1444];
    d[0..4].copy_from_slice(&seq.to_be_bytes());
    d
}

/// 0124: in a measurement build with the flag set the owner's DUC I&Q is accepted as under tx bit 4 (which stays 0);
/// the provisional P-TIM-2 sets the underrun time to the KEYED_TIMEOUT in force and the keyed FIFO to 4800 samples;
/// when the flag clears, DUC I&Q is discarded again and the FIFO emptied.
#[test]
fn duc_iq_under_the_measurement_flag_0124() {
    let cfg = Config { measurement_build: true, ..Config::default() };
    let mut r = Radio::new(cfg, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.on_datagram(MS, &rx(a, port::DUC_IQ, &duc_iq(1)));
    assert_eq!(stat(&r, "duc_not_tx"), 1, "no flag: discarded and counted");
    r.meas_cap_mw = 5_000;
    r.meas_set_since_reset = true;
    r.on_datagram(2 * MS, &rx(a, port::DUC_IQ, &duc_iq(2)));
    assert_eq!(stat(&r, "duc_not_tx"), 1, "under the flag: accepted");
    assert!(!r.tx_calibrated(), "tx bit 4 stays 0");
    assert!(r.duc_fifo.fill() > 0);
    // KEYED_TIMEOUT 300 ms; armed and keyed with no DUC I&Q: the underrun unkeys after 300 ms, not the 75 ms default
    r.on_datagram(3 * MS, &rx(a, port::REGMAP, &regw(&[(reg::KEYED_TIMEOUT, 300), (reg::TX_MODE_CLASS, 1)])));
    let tok = r.token;
    r.on_datagram(4 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
    r.duc_fifo.clear();
    r.on_datagram(30 * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, true, 14.1e6)));
    let mut t = 30 * MS;
    let mut keyed_at_200 = false;
    while t < 600 * MS {
        t += MS;
        r.tick(t);
        if t == 230 * MS {
            keyed_at_200 = r.keying();
        }
    }
    assert!(keyed_at_200, "still keyed 200 ms in: the underrun time is the KEYED_TIMEOUT in force, 300 ms");
    assert!(!r.keying(), "unkeyed by the underrun");
    // the keyed capacity: the unkeyed depth, 4800 samples
    r.on_datagram(t, &rx(a, port::DUC_IQ, &duc_iq(3)));
    assert_eq!(r.duc_fifo.capacity_keyed, g7250_refmodel::duc::DEPTH_UNKEYED);
    // the flag cleared: discarded again, the FIFO emptied
    r.meas_clear("test");
    assert_eq!(r.duc_fifo.fill(), 0, "the FIFO emptied");
    let n = stat(&r, "duc_not_tx");
    r.on_datagram(t + MS, &rx(a, port::DUC_IQ, &duc_iq(4)));
    assert_eq!(stat(&r, "duc_not_tx"), n + 1, "discarded again");
}

/// 0127: after a 5-byte RF_PATH_TEST wrote the ATU latches, every arm is rejected with NOT_CALIBRATED until the next
/// start, also under the measurement flag (where the arm is otherwise accepted, 0105); a session start does not end it.
#[test]
fn no_arm_after_the_latches_were_written_0127() {
    let cfg = Config { measurement_build: true, ..Config::default() };
    let arm_under_flag = |r: &mut Radio, t: u64| {
        let a = host(50000);
        session(r, a, t);
        r.meas_cap_mw = 5_000;
        r.meas_set_since_reset = true;
        r.on_datagram(t + MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_MODE_CLASS, 1)])));
        let tok = r.token;
        r.on_datagram(t + 2 * MS, &rx(a, port::REGMAP, &regw(&[(reg::TX_ARM, tok ^ ARM_MAGIC)])));
        r.tick(t + 10 * MS);
        (r.armed(), (r.arm.word() >> 8) & 0xFF)
    };
    let mut ok = Radio::new(cfg.clone(), 0);
    assert!(arm_under_flag(&mut ok, 0).0, "under the flag the arm is accepted");
    let mut r = Radio::new(cfg, 0);
    r.rf_latches_written = true;
    assert_eq!(arm_under_flag(&mut r, 0), (false, arm::NOT_CALIBRATED as u32));
    assert_eq!(r.atu_state(), 5);
}

/// rx.signal counter (T-B11-17; B11.7, 4211d99): n at the 384 ksps base rate, so at 192 ksps each sample steps by 2;
/// I = n, Q = 2^24 - 1 - I; a retune keeps every sample; a rate change to 96 ksps falls on a packet boundary (the
/// next packet steps by 4 from one old step after the last sample) and no packet holds two rates.
#[test]
fn rx_signal_counter_b11_7() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50001);
    session(&mut r, a, 0);
    r.rx_counter = Some(0);
    let mut pk = Vec::new();
    for i in 1..=60u64 {
        if i == 20 {
            r.on_datagram(i * MS, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 7.1e6)));
        }
        if i == 40 {
            r.on_datagram(i * MS, &rx(a, port::DDC_SPECIFIC, &ddc(96)));
        }
        pk.extend(r.tick(i * MS).into_iter().filter(|t| t.src_port == port::DDC0_IQ));
    }
    assert!(pk.len() > 20, "{} DDC0 packets", pk.len());
    let m = (1u32 << 24) - 1;
    let word = |d: &[u8], o: usize| u32::from_be_bytes([0, d[o], d[o + 1], d[o + 2]]);
    let (mut last, mut seq_prev, mut steps_seen) = (None::<(u32, u32)>, None, Vec::new());
    for t in &pk {
        let seq = u32::from_be_bytes([t.data[0], t.data[1], t.data[2], t.data[3]]);
        if let Some(s) = seq_prev {
            assert_eq!(seq, s + 1, "consecutive numbers");
        }
        seq_prev = Some(seq);
        let ns: Vec<u32> = (0..238).map(|k| word(&t.data, 16 + 6 * k)).collect();
        for k in 0..238 {
            assert_eq!(word(&t.data, 19 + 6 * k), m - ns[k]);
        }
        let step = ns[1].wrapping_sub(ns[0]) & m;
        assert!(ns.windows(2).all(|w| w[1].wrapping_sub(w[0]) & m == step), "one rate per packet");
        if let Some((l, old)) = last {
            assert_eq!(ns[0].wrapping_sub(l) & m, old, "contiguous: one old step after the last sample");
        }
        last = Some((ns[237], step));
        if steps_seen.last() != Some(&step) {
            steps_seen.push(step);
        }
    }
    assert_eq!(steps_seen, vec![2, 4], "192 ksps, then 96 ksps");
}

/// Table B8-2: TX_STATE is pushed on every change; PA enable (General byte 58 bit [0]) is its bit 4, so setting and
/// clearing it while unkeyed pushes TX_STATE (T-B8-01).
#[test]
fn tx_state_pushed_on_pa_enable_b8_2() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50002);
    let mut out = r.on_datagram(0, &rx(a, port::DISCOVERY, &general(true, false)));
    out.extend(r.on_datagram(0, &rx(a, port::DDC_SPECIFIC, &ddc(192))));
    out.extend(r.on_datagram(0, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6))));
    let on = r.on_datagram(10 * MS, &rx(a, port::DISCOVERY, &general(true, true)));
    assert_eq!(find(&on, reg::TX_STATE).map(|w| w >> 4 & 1), Some(0), "PA enable set: TX_STATE pushed, bit 4 = 0");
    let off = r.on_datagram(20 * MS, &rx(a, port::DISCOVERY, &general(true, false)));
    assert_eq!(find(&off, reg::TX_STATE).map(|w| w >> 4 & 1), Some(1), "PA enable cleared: TX_STATE pushed, bit 4 = 1");
    let same = r.on_datagram(30 * MS, &rx(a, port::DISCOVERY, &general(true, false)));
    assert_eq!(find(&same, reg::TX_STATE), None, "no change, no push");
}

/// B9.4: High Priority status every 50 ms unkeyed, on the radio's own schedule: a host loop that ticks every 1.3 ms
/// does not stretch the period (each send within one tick of its 50 ms multiple; T-B9-01).
#[test]
fn status_period_does_not_drift_b9_4() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50003);
    session(&mut r, a, 0);
    let mut sends = Vec::new();
    let mut t = 0u64;
    while t < 2 * S {
        t += 1_300; // 1.3 ms in us
        if t % (100 * MS) < 1_300 {
            r.on_datagram(t, &rx(a, port::HIGH_PRIORITY, &hp(true, false, 14.1e6))); // C&C every 100 ms (B5.6)
        }
        if r.tick(t).iter().any(|x| x.src_port == port::DDC_SPECIFIC) {
            sends.push(t);
        }
    }
    assert!(sends.len() >= 39, "{} status packets in 2 s", sends.len());
    // the session's first send is due at its start (0): send k is due at k x 50 ms and goes at the first tick after
    for (k, s) in sends.iter().enumerate() {
        let due = k as u64 * 50 * MS;
        assert!(*s >= due && *s <= due + 1_300, "send {k} at {s}, due {due}");
    }
}

/// net.log (format v1.6) on the model: each entry keeps time, direction, port, peer, length and the first 16 bytes;
/// above the cap entries are counted as dropped.
#[test]
fn netlog_entries_and_cap() {
    use g7250_refmodel::radio::{NetLog, NETLOG_CAP};
    let mut l = NetLog::default();
    let peer = host(50004);
    l.add(5, true, port::HIGH_PRIORITY, peer, &[7u8; 1444]);
    l.add(9, false, port::REGMAP, peer, &[1, 2, 3]);
    assert_eq!(l.entries[0].0, 5);
    assert!(l.entries[0].1);
    assert_eq!((l.entries[0].4, l.entries[0].5.len()), (1444, 16));
    assert_eq!((l.entries[1].2, l.entries[1].4, l.entries[1].5.clone()), (port::REGMAP, 3, vec![1, 2, 3]));
    l.entries.resize(NETLOG_CAP, (0, true, 0, peer, 0, vec![]));
    l.add(10, true, 1, peer, &[0]);
    assert_eq!((l.entries.len(), l.dropped), (NETLOG_CAP, 1));
}

/// 0112, Annex P "Measurement build" (T-A1-106): while keyed the bias channels carry P-PWR-5 from the stored set, also an
/// incomplete one; 0 with no P-PWR-5 in it; 0 unkeyed.
#[test]
fn bias_codes_from_p_pwr_5_t_a1_106() {
    use g7250_refmodel::radio::Calibration;
    let mut r = Radio::new(Config::default(), 0);
    let set = |e: Vec<(String, Vec<u8>)>| Some(Calibration { id: [0; 32], date: 0, source: String::new(), entries: e });
    r.cal = set(vec![("P-PWR-5".into(), vec![0, 1, 0, 2, 0, 3])]);
    assert_eq!(r.bias_codes(), [0, 0, 0], "unkeyed: 0");
    r.tx.keyed = true;
    assert_eq!(r.bias_codes(), [1, 2, 3], "keyed: P-PWR-5's codes");
    r.cal = set(vec![("P-SEN-1".into(), vec![0; 4])]);
    assert_eq!(r.bias_codes(), [0, 0, 0], "keyed without P-PWR-5: 0");
}

/// B3.8: a General packet with byte 37 bit [3] = 0 (the frequency word) is logged once when the mismatch begins; a
/// matching one ends it (T-B7-06).
#[test]
fn phase_word_mismatch_logged_b3_8() {
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50005);
    session(&mut r, a, 0);
    let n0 = r.log.len();
    let mut g = general(true, true);
    g[37] = 0;
    r.on_datagram(10 * MS, &rx(a, port::DISCOVERY, &g));
    r.on_datagram(20 * MS, &rx(a, port::DISCOVERY, &g));
    assert_eq!(r.log.len() - n0, 1, "logged once");
    r.on_datagram(30 * MS, &rx(a, port::DISCOVERY, &general(true, true)));
    r.on_datagram(40 * MS, &rx(a, port::DISCOVERY, &g));
    assert_eq!(r.log.len() - n0, 2, "a new mismatch logged again");
}

/// B5.8 on a slow link: each CAP_REQUEST gets LINK_STATUS and STREAM_STATUS at most once per 100 ms per source, under
/// a limit of its own; the record keeps its 1 s (B4.4): a request every 20 ms for 1 s gives 10 status answers, 1 record
/// (T-B4-16).
#[test]
fn slow_link_status_answers_own_limit_b5_8() {
    let mut r = Radio::new(Config::default(), 0);
    r.link_mbit = 10;
    let b = host(50006);
    let (mut status, mut records) = (0, 0);
    for k in 0..50u64 {
        let out = r.on_datagram(k * 20 * MS, &rx(b, port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)])));
        for t in out.iter().filter(|t| t.src_port == port::REGMAP) {
            let p = pairs(t);
            status += p.iter().any(|(a, _)| *a == reg::LINK_STATUS) as u32;
            records += p.iter().any(|(a, _)| *a == 0) as u32;
        }
    }
    assert_eq!((status, records), (10, 1), "status every 100 ms, the record once a second");
}

/// B5.8's total: from 20 sources, each requesting every 20 ms, at most 10 slow-link status answers per second in all.
#[test]
fn slow_link_status_answers_total_b5_8() {
    let mut r = Radio::new(Config::default(), 0);
    r.link_mbit = 10;
    let mut times = Vec::new();
    for k in 0..50u64 {
        for i in 0..20u16 {
            let t = k * 20 * MS + i as u64;
            let out = r.on_datagram(t, &rx(host(51000 + i), port::REGMAP, &regw(&[(reg::CAP_REQUEST, 1)])));
            if out.iter().any(|x| x.src_port == port::REGMAP && pairs(x).iter().any(|(a, _)| *a == reg::LINK_STATUS)) {
                times.push(t);
            }
        }
    }
    let most = (0..times.len()).map(|j| times.iter().filter(|&&t| t >= times[j] && t < times[j] + S).count()).max().unwrap_or(0);
    assert!(most <= 10 && times.len() >= 9, "{} answers, {most} in the busiest second", times.len());
}

/// flash.log on the model (format v1.8; T-A1-56): a flash event is logged with its address and length where the log
/// runs, a reset logs the boot counter's program in the store (sector 6), and nothing before the start.
#[test]
fn flashlog_events_t_a1_56() {
    use g7250_refmodel::radio::{FlashLog, STORE_BASE};
    let mut r = Radio::new(Config::default(), 0);
    r.flash_event("program", 0x0804_0000, 512); // not logged: the log has not started
    r.flashlog = Some(FlashLog::default());
    r.flash_event("erase", 0x0804_0000, 128 * 1024);
    r.flash_event("program", 0x0804_0000, 512);
    r.reset("software", Some("restart: restart"));
    let l = r.flashlog.as_ref().unwrap();
    let ops: Vec<(&str, u32)> = l.entries.iter().map(|e| (e.1, e.2)).collect();
    assert_eq!(&ops[..2], &[("erase", 0x0804_0000), ("program", 0x0804_0000)]);
    assert!(ops[2..].iter().any(|(op, a)| *op == "program" && *a == STORE_BASE), "{ops:?}");
    assert!(ops.iter().all(|(_, a)| *a >= 0x0802_0000), "nothing in sector 0 or 1");
}

/// net.log keeps the management datagrams whole (port 7251; T-A1-93 judges a retransmission's payload), other ports
/// their first 16 bytes.
#[test]
fn netlog_keeps_management_datagrams_whole() {
    use g7250_refmodel::radio::NetLog;
    let mut l = NetLog::default();
    l.add(1, true, port::MGMT, host(50007), &[9u8; 40]);
    l.add(2, true, port::HIGH_PRIORITY, host(50007), &[9u8; 1444]);
    assert_eq!((l.entries[0].5.len(), l.entries[1].5.len()), (40, 16));
}


#[test]
fn vendor_install_keeps_the_bench_observers() {
    // T-A1-54 and -55 on the model ended as a skip: vendor.install's fresh radio dropped flash.log, so the run-wide
    // flash rules got "flash.log not started"; the observers are the test's and go on
    let mut r = Radio::new(Config::default(), 0);
    r.flashlog = Some(Default::default());
    r.netlog = Some(Default::default());
    r.net_drop = Some((7251, 0x0024, 3));
    r.resets = 5;
    r.vendor_install(1_000);
    assert!(r.flashlog.is_some() && r.netlog.is_some());
    assert_eq!(r.net_drop, Some((7251, 0x0024, 3)));
    assert_eq!(r.resets, 0); // the radio itself is fresh
}

#[test]
fn ping_pong_takeovers_all_counted_logged_once_per_second_per_pair_a2_4() {
    // T-A2-09: two hosts alternating C&C every 50 ms for 2.5 s: every takeover counted, at most one log entry per
    // second for the pair (with the count of those not logged), the new owner unarmed each time
    let mut r = Radio::new(Config::default(), 0);
    let (a, b) = (host(50000), host(50001));
    session(&mut r, a, 0);
    let t0 = stat(&r, "takeovers");
    let l0 = r.log.len();
    let mut n = 0u64;
    for k in 1..=50u64 {
        let who = if k % 2 == 1 { b } else { a };
        r.on_datagram(k * 50 * MS, &rx(who, port::HIGH_PRIORITY, &hp(true, false, 14.1e6)));
        n += 1;
        assert_eq!(r.arm.state, 0, "the new owner starts unarmed");
    }
    assert_eq!(stat(&r, "takeovers") - t0, n, "every takeover counted");
    let entries: Vec<_> = r.log[l0..].iter().filter(|e| e.2.starts_with("takeover")).collect();
    assert_eq!(entries.len(), 3, "one entry per second of the pair: at 0.05, 1.05 and 2.05 s: {entries:?}");
    assert!(entries[1].2.contains("+19 more"), "{:?}", entries[1]);
}

#[test]
fn status_sequence_rolls_over_after_0xffffffff_b2_7() {
    // T-B6-07's model fixture seq.set (Radio::set_seq): the next status packet carries the value set, then the counter
    // rolls over to 0 and goes on by one
    let mut r = Radio::new(Config::default(), 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.set_seq(port::DDC_SPECIFIC, 0xFFFF_FFFE);
    let mut seqs = vec![];
    for t in 1..=40u64 {
        for p in r.tick(t * 10 * MS) {
            if p.src_port == port::DDC_SPECIFIC && p.dst == a {
                seqs.push(u32::from_be_bytes([p.data[0], p.data[1], p.data[2], p.data[3]]));
            }
        }
    }
    assert!(seqs.len() >= 4, "{seqs:?}");
    assert_eq!(seqs[..4], [0xFFFF_FFFE, 0xFFFF_FFFF, 0, 1], "{seqs:?}");
}

#[test]
fn forced_token_values_b10_2_item_5() {
    // T-B8-17's model fixture token.set (Radio::set_token_counters): a) the 16-bit part of the boot counter wraps at the
    // start, b) the whole counter wraps, c) the candidate 0xFFFFFFFF and d) ARM_MAGIC are skipped; the first token after
    // a reset differs from the last before
    use g7250_refmodel::codes::ARM_MAGIC;
    let mut r = Radio::new(Config::default(), 0);
    for (bc, n, before) in [(0xFFFFu32, 0u32, 0xFFFF_0001u32), (0xFFFF_FFFF, 0, 0xFFFF_0001)] {
        r.set_token_counters(Some(bc), Some(n));
        r.new_token();
        assert_eq!(r.token, before);
        r.reset("software", Some("restart: restart"));
        assert_eq!(r.cfg.boot_counter, bc.wrapping_add(1));
        assert_eq!(r.token, 0x0000_0001);
        assert_ne!(r.token, before);
    }
    r.set_token_counters(Some(0xFFFF), Some(0xFFFE));
    r.new_token();
    assert_eq!(r.token, 0xFFFF_0000, "0xFFFFFFFF skipped");
    r.set_token_counters(Some(0x4737), Some(0x5457));
    r.new_token();
    assert_eq!(r.token, ARM_MAGIC + 1, "ARM_MAGIC skipped");
    assert_ne!(r.token, ARM_MAGIC);
}

#[test]
fn limit_swr_1_to_999_bad_value_1000_accepted_7e4b018c() {
    // spec 7e4b018c (T-B8-18): 1 to 999 are no SWR (below 1.0): BAD_VALUE, nothing changes; 1000 (SWR 1.0) is accepted
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    let s2 = r.read(reg::LIMIT_SWR).unwrap();
    for (i, v) in [1u32, 999].iter().enumerate() {
        let out = r.on_datagram((i as u64 + 1) * MS, &rx(a, port::REGMAP, &regw(&[(reg::LIMIT_SWR, *v)])));
        assert_eq!(find(&out, reg::WRITE_STATUS).unwrap() & 0xFF, wr::BAD_VALUE as u32, "{v}");
        assert_eq!(r.read(reg::LIMIT_SWR), Some(s2), "{v}: nothing changed");
    }
    let out = r.on_datagram(5 * MS, &rx(a, port::REGMAP, &regw(&[(reg::LIMIT_SWR, 1000)])));
    assert_eq!(find(&out, reg::WRITE_STATUS), None);
    assert_eq!(find(&out, reg::LIMIT_SWR), Some(1000));
    // before the build holds S2 the order of B8.4 still gives BAD_VALUE first
    let mut r = Radio::new(Config { build_pwr2: false, ..Config::default() }, 0);
    session(&mut r, a, 0);
    let out = r.on_datagram(MS, &rx(a, port::REGMAP, &regw(&[(reg::LIMIT_SWR, 500)])));
    assert_eq!(find(&out, reg::WRITE_STATUS).unwrap() & 0xFF, wr::BAD_VALUE as u32);
}

fn frame_lines(r: &Radio) -> Vec<String> {
    r.log.iter().map(|(_, _, m)| m.clone()).filter(|m| m.starts_with("fpga: 0x01")).collect()
}

#[test]
fn p_rx_2_byte0_as_stored_in_the_frame_bit2_found_before_the_write_faults_0146() {
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    let a = host(50000);
    // the stored P-RX-2 with RX enable (bit 0) in the 192 ksps entry (rate index 1): taken as captured
    let c = r.cal.as_mut().unwrap();
    let v = &mut c.entries.iter_mut().find(|(k, _)| k == "P-RX-2").unwrap().1;
    v[10 + 12 + 1] = 0b001;
    session(&mut r, a, 0);
    r.tick(MS);
    assert_eq!(frame_lines(&r), vec!["fpga: 0x01 frame written: rate index 1 byte 0 0x01".to_string()]);
    assert_eq!(r.faults.code, 0);
    // a fault sets bit 2 after the check at the write: the frame is not written, INTERNAL_ERROR (class 2)
    r.frame_fault = true;
    r.on_datagram(10 * MS, &rx(a, port::DDC_SPECIFIC, &ddc(96)));
    r.tick(11 * MS);
    let l = frame_lines(&r);
    assert_eq!(l.len(), 2);
    assert!(l[1].contains("bit 2 set not written"), "{l:?}");
    assert_eq!((r.faults.code, r.faults.class()), (19, 2));
    assert!(!r.frame_fault, "one frame only");
}

#[test]
fn a_stored_p_rx_2_with_byte0_bit2_is_not_held_at_start_and_writes_no_frame_0146() {
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    let c = r.cal.as_mut().unwrap();
    let v = &mut c.entries.iter_mut().find(|(k, _)| k == "P-RX-2").unwrap().1;
    v[10 + 1] = 0b100; // the first rate's byte 0: TX enable
    r.check_stored_set();
    assert_eq!(r.cal_unheld, vec!["P-RX-2".to_string()]);
    assert!(!r.has_param("P-RX-2"));
    session(&mut r, host(50000), 0);
    r.tick(MS);
    assert!(frame_lines(&r).is_empty());
    assert_eq!(r.faults.code, 0);
}

#[test]
fn a_new_calibration_set_writes_the_frame_again_at_the_same_set_up() {
    let mut r = Radio::new(Config { calibrated: true, ..Config::default() }, 0);
    let a = host(50000);
    session(&mut r, a, 0);
    r.tick(MS);
    assert_eq!(frame_lines(&r).len(), 1);
    r.on_datagram(2 * MS, &rx(a, port::DDC_SPECIFIC, &ddc(192))); // the same set-up: the FPGA keeps its frame
    r.tick(3 * MS);
    assert_eq!(frame_lines(&r).len(), 1);
    r.frame_stale(); // SET_CALIBRATION or CLEAR_CALIBRATION accepted
    r.tick(4 * MS);
    assert_eq!(frame_lines(&r).len(), 2, "written again from the new set");
}
