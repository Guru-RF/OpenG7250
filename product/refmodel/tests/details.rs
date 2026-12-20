//! 0073, 0074, 0075 (the log line) and 0077 against spec statements (no network).

use std::net::{Ipv4Addr, SocketAddrV4};

use g7250_refmodel::codes::mgmt::{
    st, CLEAR_LOG, END_WRITE_SESSION as END, GET_CALIBRATION, GET_CHALLENGE as CHALLENGE, GET_CONFIG, GET_STATS,
    IDENTIFY, READ_LOG, RESTART, SET_CALIBRATION, SET_CONFIG, SET_FIRST_SECRET as FIRST, UPDATE_ABORT as ABORT, UPDATE_BEGIN as BEGIN,
    UPDATE_BLOCK as BLOCK, UPDATE_STATUS as STATUS,
};
use g7250_refmodel::codes::{port, COUNTERS};
use g7250_refmodel::crypto::{crc32, hmac_sha256, sha256};
use g7250_refmodel::radio::{Config, Radio, Rx, S};

const SECRET: [u8; 32] = [7; 32];
const A: u16 = 40_000;
const B: u16 = 40_001;

struct Bench {
    r: Radio,
    t: u64,
    id: u32,
}

#[derive(Debug)]
struct Reply {
    status: u16,
    flags: u8,
    p: Vec<u8>,
}

impl Bench {
    fn new(cfg: Config) -> Bench {
        let mut b = Bench { r: Radio::new(cfg, 0), t: S, id: 1 };
        assert_eq!(b.plain(A, FIRST, &SECRET).status, st::OK);
        b
    }
    fn to(&mut self, from: u16, p: u16, data: &[u8]) -> Vec<g7250_refmodel::radio::Tx> {
        let src = SocketAddrV4::new(Ipv4Addr::LOCALHOST, from);
        self.r.on_datagram(self.t, &Rx { src, local_port: p, to_ip: None, data })
    }
    fn datagram(&mut self, cmd: u16, p: &[u8], ch: Option<&[u8]>) -> Vec<u8> {
        self.id += 1;
        let mut d = 0x4737_4D47u32.to_be_bytes().to_vec();
        d.extend_from_slice(&[1, 0, 1, ch.is_some() as u8]);
        d.extend_from_slice(&self.id.to_be_bytes());
        d.extend_from_slice(&cmd.to_be_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&(p.len() as u16).to_be_bytes());
        d.extend_from_slice(p);
        if let Some(c) = ch {
            let mut m = c.to_vec();
            m.extend_from_slice(&d);
            d.extend_from_slice(&hmac_sha256(&SECRET, &m));
        }
        d
    }
    fn send(&mut self, from: u16, d: &[u8]) -> Option<Reply> {
        self.t += S / 10;
        let out = self.to(from, port::MGMT, d);
        out.iter().find(|t| t.src_port == port::MGMT).map(|t| Reply {
            status: u16::from_be_bytes([t.data[14], t.data[15]]),
            flags: t.data[7],
            p: t.data[18..].to_vec(),
        })
    }
    fn plain(&mut self, from: u16, cmd: u16, p: &[u8]) -> Reply {
        let d = self.datagram(cmd, p, None);
        self.send(from, &d).expect("reply")
    }
    fn signed(&mut self, from: u16, cmd: u16, p: &[u8], ch: &[u8]) -> Reply {
        let d = self.datagram(cmd, p, Some(ch));
        self.send(from, &d).expect("reply")
    }
    fn req(&mut self, from: u16, cmd: u16, p: &[u8]) -> Reply {
        let c = self.plain(from, CHALLENGE, &[]).p;
        self.signed(from, cmd, p, &c)
    }
    fn stats(&mut self) -> Vec<(String, u64)> {
        let p = self.plain(B, GET_STATS, &[]).p;
        assert!(18 + p.len() <= 1400);
        let (mut v, mut i) = (Vec::new(), 0);
        while i < p.len() {
            let n = p[i] as usize;
            let name = String::from_utf8(p[i + 1..i + 1 + n].to_vec()).unwrap();
            v.push((name, u64::from_be_bytes(p[i + 1 + n..i + 9 + n].try_into().unwrap())));
            i += 9 + n;
        }
        v
    }
    fn stat(&mut self, name: &str) -> u64 {
        self.stats().iter().find(|(n, _)| n == name).expect("listed").1
    }
    fn tags(&mut self, cmd: u16) -> Vec<u8> {
        let p = self.plain(A, cmd, &[]).p;
        let (mut v, mut i) = (Vec::new(), 0);
        while i < p.len() {
            v.push(p[i]);
            i += 2 + p[i + 1] as usize;
        }
        v
    }
    fn logged(&self, s: &str) -> bool {
        self.r.log.iter().any(|e| e.2 == s)
    }
    fn begin_own(&mut self) -> u16 {
        let mut h = vec![0u8];
        h.extend_from_slice(b"G7PK");
        h.extend_from_slice(&[1, 1, 0, 0xC8, 0, 0, 9, 0, 0, 1]);
        h.extend_from_slice(&1000u32.to_be_bytes());
        h.extend_from_slice(&[0; 32]);
        h.extend_from_slice(&[0, 0, 2]);
        self.req(A, BEGIN, &h).status
    }
}

fn hp(seq: u32, run: bool) -> Vec<u8> {
    let mut d = vec![0u8; 1444];
    d[..4].copy_from_slice(&seq.to_be_bytes());
    d[4] = run as u8;
    d
}
const TX_TIME: [u8; 6] = [7, 4, 0, 1, 0, 0];

#[test]
fn table_m_6() {
    let mut b = Bench::new(Config::default());
    let s = b.stats();
    let names: Vec<&str> = s.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(names[..COUNTERS.len()], COUNTERS);
    assert!(names.iter().all(|n| n.len() <= 16 && n.is_ascii()));
    assert!(s[..45].iter().all(|x| x.1 == 0), "{s:?}");
    b.to(A, port::HIGH_PRIORITY, &hp(1, true));
    assert_eq!(b.stat("hp_rx"), 1);
    // B11.6: 1, 2, 4 is one gap; a repeat and an older number are none
    for n in [2, 4, 4, 3, 4] {
        b.to(A, port::HIGH_PRIORITY, &hp(n, true));
    }
    assert_eq!((b.stat("gap_1027"), b.stat("gap_1029")), (1, 0));
    b.to(A, port::HIGH_PRIORITY, &[0; 10]);
    b.to(A, port::HIGH_PRIORITY, &[0; 10]);
    // 1, 2, 4 engage numbered mode (B11.6a): the repeat 4, the older 3 and 4 again are stale discards, counted
    // under hp_stale and per port (B11.1; 0078), with the two short packets
    assert_eq!(b.stat("hp_stale"), 3);
    assert_eq!(b.stat("drop_1027"), 5);
    assert_eq!(b.r.log.iter().filter(|e| e.2 == "drop on port 1027: short").count(), 1); // once per second
    b.to(B, port::DUC_IQ, &[0; 1444]);
    assert_eq!((b.stat("duc_foreign"), b.stat("drop_1029")), (1, 1));
    b.to(B, port::HIGH_PRIORITY, &hp(0, true));
    assert_eq!(b.stat("takeovers"), 1);
    // a new session counts from 0 again
    b.to(B, port::HIGH_PRIORITY, &hp(1, false));
    assert_eq!(b.stat("gap_1027"), 1);
    b.to(B, port::HIGH_PRIORITY, &hp(2, true));
    assert_eq!(b.stat("gap_1027"), 0);
}

#[test]
fn counters_over_resets() {
    let mut b = Bench::new(Config::default());
    b.to(A, port::HIGH_PRIORITY, &hp(1, true));
    assert_eq!(b.req(A, RESTART, &[]).status, st::OK);
    assert_eq!((b.stat("hp_rx"), b.stat("reset_software"), b.stat("resets")), (0, 1, 1));
    b.r.reset("watchdog", None);
    assert_eq!((b.stat("reset_software"), b.stat("reset_watchdog")), (1, 1));
    b.r.next_flags = Some(vec![]);
    b.r.reset("software", None);
    assert_eq!((b.stat("reset_software"), b.stat("reset_watchdog"), b.stat("reset_unknown")), (0, 0, 0));
}

#[test]
fn rate_drop_is_the_excess() {
    let mut b = Bench::new(Config::default());
    let n0 = b.stat("mg_rate_drop");
    b.t += 2 * S;
    let mut answered = 0;
    for _ in 0..25 {
        let d = b.datagram(GET_CONFIG, &[], None);
        answered += b.to(A, port::MGMT, &d).len() as u64; // 25 at one time
    }
    assert_eq!(answered, 20);
    b.t += 2 * S;
    assert_eq!((b.stat("mg_rate_drop") - n0, b.stat("drop_7251") >= 5), (5, true));
}

#[test]
fn read_log_flag() {
    let mut b = Bench::new(Config::default());
    assert_eq!(b.req(A, CLEAR_LOG, &[]).status, st::OK);
    for i in 0..100 {
        b.r.logf(&format!("filler {i:03} {}", "x".repeat(40)));
    }
    let last = b.r.log.last().unwrap().0;
    let (mut from, mut pages, mut seen) = (0u32, 0, Vec::new());
    loop {
        let r = b.plain(A, READ_LOG, &from.to_be_bytes());
        let mut i = 0;
        while i < r.p.len() {
            seen.push(u32::from_be_bytes(r.p[i..i + 4].try_into().unwrap()));
            i += 9 + r.p[i + 8] as usize;
        }
        pages += 1;
        from = seen.last().unwrap() + 1;
        assert_eq!(r.flags, if from <= last { 2 } else { 0 });
        if r.flags == 0 {
            break;
        }
    }
    assert!(pages > 2 && seen.windows(2).all(|w| w[1] == w[0] + 1) && *seen.last().unwrap() == last);
    let r = b.plain(A, READ_LOG, &from.to_be_bytes());
    assert_eq!((r.flags, r.p.len()), (0, 0)); // an empty page
    assert_eq!(b.plain(A, IDENTIFY, &[]).flags, 0);
    b.r.logf("one more");
    let r = b.plain(A, READ_LOG, &from.to_be_bytes());
    assert_eq!((r.flags, r.p.ends_with(b"one more")), (0, true));
}

#[test]
fn write_session() {
    let mut b = Bench::new(Config::default());
    // none held: 0, opens none
    assert_eq!(b.req(A, END, &[]).status, st::OK);
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::OK);
    assert_eq!(b.req(A, END, &[]).status, st::BUSY);
    assert_eq!(b.req(B, END, &[]).status, st::OK);
    // a refused write opens it: 48
    assert_eq!(b.req(A, SET_CONFIG, &[7, 4, 0, 0, 0, 0]).status, st::INVALID_CONFIG);
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::BUSY);
    assert_eq!(b.req(A, END, &[]).status, st::OK);
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::OK);
}

#[test]
fn the_idle_time_does_not_run_during_the_holders_request() {
    let mut b = Bench::new(Config::default());
    assert_eq!(b.req(A, SET_CONFIG, &TX_TIME).status, st::OK);
    b.t += 50 * S;
    // the model sleeps for a stall, so it is short here; what counts is that the 60 s start at the reply
    b.r.flash_delay = (S / 2, 1);
    assert_eq!(b.req(A, SET_CONFIG, &TX_TIME).status, st::OK);
    let replied = b.r.now;
    assert!(replied >= b.t + S / 2);
    b.t = replied + 60 * S - S / 2; // 59.5 s after the reply, more than 60 s after the request came
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::BUSY);
    b.t = replied + 60 * S;
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::OK);
}

#[test]
fn abort_with_no_update_state() {
    let mut b = Bench::new(Config::default());
    b.to(A, port::HIGH_PRIORITY, &hp(1, true));
    b.r.fw.trial = Some(b.t);
    let r = b.req(A, ABORT, &[]);
    assert_eq!((r.status, r.p), (st::OK, vec![0]));
    assert!(b.r.session.is_some() && !b.r.update_in_progress && b.r.mgmt().last_update.is_none());
    assert_eq!(b.plain(A, STATUS, &[]).p[0], 0);
    assert!(b.r.log.iter().any(|e| e.2.contains("no update state")));
    b.r.tick(b.t + 11 * S);
    assert!(b.r.fw.trial.is_none() && b.logged("trial image confirmed"));
    b.r.tick(b.t + 700 * S);
    assert_eq!(b.r.resets, 0); // no 10-minute timer
    // with an update state 1, also the second time
    b.t += 701 * S;
    assert_eq!(b.begin_own(), st::OK);
    for _ in 0..2 {
        assert_eq!(b.req(A, ABORT, &[]).p, vec![1]);
    }
}

#[test]
fn limits_absent_before_the_calibration_set() {
    // tags 9 and 10 absent while neither the set nor the build holds S2 and T3 (0074; 0094 (b), accepted)
    let mut b = Bench::new(Config { rx_params: false, build_pwr2: false, ..Config::default() });
    assert!(b.tags(GET_CONFIG).iter().all(|t| *t != 9 && *t != 10));
    let p = b.plain(A, GET_CALIBRATION, &[]).p;
    assert_eq!(p, vec![0; 37]);
    assert!(b.req(A, SET_CONFIG, &TX_TIME).p.len() > 0);
    let mut b = Bench::new(Config { calibrated: true, ..Config::default() });
    let t = b.tags(GET_CONFIG);
    assert!(t.contains(&9) && t.contains(&10));
}

#[test]
fn address_change() {
    let mut b = Bench::new(Config::default());
    let net = [1, 1, 1, 2, 4, 127, 0, 0, 9, 3, 4, 255, 0, 0, 0];
    assert_eq!(b.req(A, SET_CONFIG, &TX_TIME).status, st::OK);
    let old = b.plain(A, CHALLENGE, &[]).p;
    let d = b.datagram(SET_CONFIG, &net, Some(&old));
    assert_eq!(b.send(A, &d).unwrap().status, st::OK); // answered first
    assert!(b.r.log.iter().any(|e| e.2.starts_with("address 127.0.0.1 255.0.0.0 -> 127.0.0.9 255.0.0.0")));
    assert_eq!(b.send(A, &d).unwrap().status, st::AUTH_FAILED); // no stored reply, no challenge
    assert_eq!(b.req(B, SET_CONFIG, &TX_TIME).status, st::OK); // no session
    assert_eq!(b.req(B, SET_CONFIG, &net).status, st::OK); // the same address: no change
    assert_eq!(b.req(A, SET_CONFIG, &TX_TIME).status, st::BUSY); // B's session goes on
    // Set IP is a change of the address too
    let kept = b.plain(A, CHALLENGE, &[]).p;
    let mut s = vec![0u8; 60];
    s[4] = 3;
    s[5..11].copy_from_slice(&b.r.cfg.mac.clone());
    s[11..15].copy_from_slice(&[127, 0, 0, 10]);
    b.to(A, port::DISCOVERY, &s);
    assert_eq!(b.signed(A, SET_CONFIG, &TX_TIME, &kept).status, st::AUTH_FAILED);
    assert_eq!(b.req(A, SET_CONFIG, &TX_TIME).status, st::OK);
}

/// 0073: a limit that is due acts before a request that waited through the work is handled.
#[test]
fn due_limits_before_waiting_requests() {
    let mut b = Bench::new(Config::default());
    b.r.fw.slots[1] = b.r.fw.slots[0].clone();
    b.r.fw.running = 2;
    b.r.fw.trial_net_down = true;
    b.r.fw.trial = Some(b.t);
    b.t += 61 * S; // no tick in between
    assert_eq!(b.plain(A, STATUS, &[]).status, st::OK);
    assert!(b.logged("restart: trial-unconfirmed") && b.r.fw.running == 1);
    assert_eq!(b.begin_own(), st::OK);
    b.t += 601 * S;
    assert_eq!(b.plain(A, STATUS, &[]).p[0], 0);
    assert!(b.logged("restart: update-abandoned"));
}

/// 0078: a gap is a number newer than the newest one by 2 to 2^31 - 1; port 1027 never uses 0.
#[test]
fn gaps() {
    let run = |port: u16, seqs: &[u32]| {
        let mut b = Bench::new(Config::default());
        b.to(A, port::HIGH_PRIORITY, &hp(0, true));
        for n in seqs {
            let mut d = if port == port::DUC_IQ { vec![0; 1444] } else { hp(0, true) };
            d[..4].copy_from_slice(&n.to_be_bytes());
            b.to(A, port, &d);
        }
        (b.stat("gap_1027"), b.stat("gap_1029"))
    };
    let iq = port::DUC_IQ;
    assert_eq!(run(iq, &[10, 11, 14, 13, 15]), (0, 1));
    assert_eq!(run(iq, &[u32::MAX, 0]), (0, 0));
    assert_eq!(run(iq, &[0, 2]), (0, 1));
    assert_eq!(run(iq, &[5, 5, 4, 6]), (0, 0));
    assert_eq!(run(iq, &[5, 5 + (1 << 31), 6]), (0, 0)); // not newer
    assert_eq!(run(iq, &[5, 4 + (1 << 31)]), (0, 1));
    let hp = port::HIGH_PRIORITY;
    assert_eq!(run(hp, &[u32::MAX, 1, 2]), (0, 0));
    assert_eq!(run(hp, &[u32::MAX, 2]), (1, 0));
    assert_eq!(run(hp, &[7, 0, 8, 0, 0]), (0, 0));
    assert_eq!(run(hp, &[10, 12, 11, 13]), (1, 0));
    assert_eq!(run(hp, &[0, 0, 0]), (0, 0));
}

/// 0075, 0078: a software reset is commanded only with the word and the reason line it names.
#[test]
fn unexpected_stop_line() {
    let mut b = Bench::new(Config::default());
    let line = "start: unexpected stop";
    assert_eq!(b.req(A, RESTART, &[]).status, st::OK);
    b.r.reset("watchdog", None);
    b.r.reset("power-on", None);
    assert!(!b.logged(line));
    b.r.reset("software", None); // no reason line
    assert!(b.logged(line));
    b.r.reset("power-on", None);
    b.r.log_corrupt = Some(0); // the whole ring
    b.r.reset("software", Some("restart: restart"));
    assert_eq!(b.r.log.iter().map(|e| e.2.as_str()).collect::<Vec<_>>(), ["start after software: log lost", line]);
    let stops = |b: &Bench| {
        let k = b.r.log.iter().rposition(|e| e.2.starts_with("start after ")).unwrap();
        b.r.log[k..].iter().any(|e| e.2 == line)
    };
    // the hole of 0075: the start entry lost, so that the last entry kept is the reason line before it
    for with_line in [true, false] {
        for word in [true, false] {
            b.r.reset("software", Some("restart: restart"));
            assert!(!stops(&b));
            b.r.reset("software", Some("restart: restart")); // twice in a row
            assert!(!stops(&b) && b.r.commanded.is_none());
            let start = b.r.log.iter().rev().find(|e| e.2.starts_with("start after ")).unwrap().0;
            b.r.log_corrupt = Some(start);
            if word {
                b.r.reset("software", Some("restart: restart")); // the word names an entry dropped
            } else {
                b.r.stop(if with_line { Some("restart: stop 1") } else { None });
            }
            assert!(stops(&b));
            assert!(b.r.log.iter().any(|e| e.0 == start - 1 && e.2 == "restart: restart"));
        }
    }
    // a stop that leaves no entry, with the word of an earlier reset cleared at its start
    b.r.reset("software", Some("restart: restart"));
    b.r.log_corrupt = None;
    b.r.stop(None);
    assert!(stops(&b));
    // the stop path clears a word already set
    let n = b.r.log_seq;
    b.r.logf("restart: restart");
    b.r.commanded = Some(n);
    b.r.stop(None);
    assert!(stops(&b));
    // a power loss clears the word and judges nothing
    b.r.logf("restart: restart");
    b.r.commanded = Some(b.r.log_seq - 1);
    b.r.reset("power-on", None);
    assert!(!stops(&b) && b.r.commanded.is_none());
    // a full ring
    for i in 0..600 {
        b.r.logf(&format!("entry {i}"));
        if (500..520).contains(&i) {
            b.r.reset("software", Some("restart: restart"));
            assert!(!stops(&b));
        }
    }
}

/// 0077: the write session goes on in the installer.
#[test]
fn installer_session() {
    let mut b = Bench::new(Config { f1_open: true, ..Config::default() });
    let img = vec![5u8; 2000];
    let mut h = vec![1u8];
    h.extend_from_slice(b"G7PK");
    h.extend_from_slice(&[1, 1, 0, 0xC8, 0, 0, 0, 0, 0, 0]);
    h.extend_from_slice(&2000u32.to_be_bytes());
    h.extend_from_slice(&sha256(&img));
    h.extend_from_slice(&[0, 0, 0]);
    assert_eq!(b.req(A, BEGIN, &h).status, st::OK);
    let block = |n: usize| {
        let d = &img[n * 512..img.len().min((n + 1) * 512)];
        let mut p = (n as u32).to_be_bytes().to_vec();
        p.extend_from_slice(&crc32(d).to_be_bytes());
        p.extend_from_slice(d);
        p
    };
    assert_eq!(b.plain(B, FIRST, &[1; 32]).status, st::WINDOW_CLOSED);
    assert_eq!(b.plain(B, GET_CONFIG, &[]).status, st::UPDATE_IN_PROGRESS);
    assert_eq!(b.req(A, BLOCK, &block(0)).status, st::OK);
    assert_eq!(b.req(B, BLOCK, &block(1)).status, st::BUSY);
    assert_eq!(b.req(B, END, &[]).status, st::BUSY);
    assert_eq!(b.req(A, END, &[]).status, st::OK);
    assert_eq!(b.req(B, BLOCK, &block(1)).status, st::OK);
    b.t += 60 * S; // B idle
    assert_eq!(b.req(A, BLOCK, &block(2)).status, st::OK);
    assert_eq!(b.req(A, BLOCK, &block(3)).status, st::OK); // erased
    assert_eq!(b.plain(A, STATUS, &[]).p[0], 4);
    assert_eq!(b.plain(B, FIRST, &[1; 32]).status, st::WINDOW_CLOSED);
    assert_eq!(b.req(A, BLOCK, &block(3)).status, st::OK); // the old secret still authenticates
}

fn tlvs(p: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let (mut v, mut i) = (Vec::new(), 0);
    while i + 2 <= p.len() {
        let n = p[i + 1] as usize;
        v.push((p[i], p[i + 2..i + 2 + n].to_vec()));
        i += 2 + n;
    }
    v
}

/// T-A1-28, T-A1-96 (0079): 50 MHz built in at 0 W while P-PWR-2 is pending; the `SET_CONFIG`
/// reply as `GET_CONFIG` gives it.
#[test]
fn fifty_mhz_and_the_set_config_reply() {
    // the reply without tags 9 and 10 needs neither a set nor a build that holds S2 and T3 (0094 (b), accepted)
    let mut b = Bench::new(Config { build_pwr2: false, ..Config::default() });
    assert_eq!(b.r.record[0x22 + 27 + 2], 0); // both power fields of the 50 MHz entry
    assert_eq!(b.r.record[0x22 + 2], (1000 << 16) | 250);
    let band = |p: &[u8], i: u8| tlvs(p).into_iter().find(|(t, v)| *t == 8 && v[0] == i).map(|(_, v)| u16::from_be_bytes([v[1], v[2]]));
    let g = b.plain(A, GET_CONFIG, &[]).p;
    assert_eq!((band(&g, 9), band(&g, 0)), (Some(0), Some(1000)));
    assert_eq!(b.req(A, SET_CONFIG, &[8, 3, 9, 0, 50]).status, st::NOT_ALLOWED); // 5 W at 50 MHz
    assert_eq!(b.req(A, SET_CONFIG, &[8, 3, 9, 0x01, 0xF4]).status, st::NOT_ALLOWED); // 50 W
    let r = b.req(A, SET_CONFIG, &[8, 3, 9, 0, 0]);
    assert_eq!(r.status, st::OK);
    for i in 0..9 {
        assert_eq!(b.req(A, SET_CONFIG, &[8, 3, i, 0x03, 0xE8]).status, st::OK, "band {i} at 100 W");
    }
    assert_eq!(b.req(A, SET_CONFIG, &[8, 3, 0, 0, 0]).status, st::OK); // 0 W closes a band
    let r = b.req(A, SET_CONFIG, &[8, 3, 1, 0x03, 0xE9]);
    assert_eq!(r.status, st::NOT_ALLOWED); // 100.1 W
    // no calibration set: the reply, like GET_CONFIG, holds no tag 9 or 10
    let r = b.req(A, SET_CONFIG, &[7, 4, 0, 0, 0x75, 0x30]);
    assert_eq!(r.status, st::OK);
    assert!(tlvs(&r.p).iter().all(|(t, _)| *t != 9 && *t != 10), "{:?}", tlvs(&r.p));
    assert_eq!(r.p, b.plain(A, GET_CONFIG, &[]).p);
}

const LOST: &str = "config: C-3 lost, TX closed until rewritten";

/// Every C-3 item: TX time, a power limit for each of the ten bands, and S2, T3 if wanted.
fn every_c3(tx_ms: u32, w: u16, s2_t3: Option<(u16, u16)>) -> Vec<u8> {
    let mut p = vec![7, 4];
    p.extend_from_slice(&tx_ms.to_be_bytes());
    for i in 0..10u8 {
        let w = if i == 9 { 0 } else { w }; // 50 MHz: 0 W until P-PWR-2 (0079)
        p.extend_from_slice(&[8, 3, i]);
        p.extend_from_slice(&w.to_be_bytes());
    }
    if let Some((s2, t3)) = s2_t3 {
        p.extend_from_slice(&[9, 2]);
        p.extend_from_slice(&s2.to_be_bytes());
        p.extend_from_slice(&[10, 2]);
        p.extend_from_slice(&t3.to_be_bytes());
    }
    p
}

fn lines(b: &Bench, text: &str) -> usize {
    b.r.log.iter().filter(|e| e.2 == text).count()
}

/// T-A1-87, A1.6 "Lost" (0072), with a complete simulated set: the C-3 record unreadable at a start.
#[test]
fn c3_lost() {
    let mut b = Bench::new(Config { calibrated: true, ..Config::default() });
    assert_eq!(b.req(A, SET_CONFIG, &[8, 3, 0, 0x01, 0xF4]).status, st::OK); // band 0 at 50 W
    b.r.c3_unreadable = true;
    b.r.reset("software", Some("restart: restart"));
    assert_eq!(lines(&b, LOST), 1);
    let band = |p: &[u8], i: u8| tlvs(p).into_iter().find(|(t, v)| *t == 8 && v[0] == i).map(|(_, v)| u16::from_be_bytes([v[1], v[2]]));
    let g = b.plain(A, GET_CONFIG, &[]).p;
    assert!((0..10).all(|i| band(&g, i) == Some(0)), "{:?}", tlvs(&g));
    assert!(tlvs(&g).contains(&(7, 300_000u32.to_be_bytes().to_vec()))); // the built-in TX time
    // some but not every C-3 item: 48, nothing changed; an item that is not C-3 is taken
    assert_eq!(b.req(A, SET_CONFIG, &[8, 3, 0, 0x01, 0xF4]).status, st::INVALID_CONFIG);
    assert_eq!(b.req(A, SET_CONFIG, &every_c3(200_000, 800, None)).status, st::INVALID_CONFIG);
    assert_eq!(b.req(A, SET_CONFIG, &[5, 1, 1]).status, st::OK);
    assert!((0..10).all(|i| band(&b.plain(A, GET_CONFIG, &[]).p, i) == Some(0)));
    // kept over a RESTART and a factory reset, logged once per start
    // a RESTART request: the reset comes from inside the management channel
    assert_eq!(b.req(A, RESTART, &[]).status, st::OK);
    assert_eq!(lines(&b, LOST), 2);
    assert!((0..10).all(|i| band(&b.plain(A, GET_CONFIG, &[]).p, i) == Some(0)));
    b.r.reset("software", Some("restart: factory-reset"));
    assert!(b.r.c3_lost);
    // every C-3 item ends it
    let r = b.req(A, SET_CONFIG, &every_c3(200_000, 800, Some((300, 700))));
    assert_eq!(r.status, st::OK);
    assert!(!b.r.c3_lost);
    assert_eq!((band(&r.p, 0), band(&r.p, 8), band(&r.p, 9)), (Some(800), Some(800), Some(0)));
    b.r.reset("software", Some("restart: restart"));
    assert_eq!(lines(&b, LOST), 3); // no new line at this start
    assert!(b.r.log.last().map_or(false, |e| e.2 != LOST));
}

/// T-A1-87 (0072 point G): lost with no set holding S2 and T3.
#[test]
fn c3_lost_without_a_set() {
    // without a set or a build that holds S2 and T3 (0094 (b), accepted: build_pwr2 false)
    let mut b = Bench::new(Config { build_pwr2: false, ..Config::default() });
    b.r.c3_unreadable = true;
    b.r.reset("software", Some("restart: restart"));
    assert_eq!(b.req(A, SET_CONFIG, &every_c3(200_000, 800, Some((300, 700)))).status, st::NEEDS_CALIBRATION);
    assert_eq!(b.req(A, SET_CONFIG, &every_c3(200_000, 800, None)).status, st::INVALID_CONFIG);
    assert_eq!(b.req(A, SET_CONFIG, &[9, 2, 1, 44]).status, st::INVALID_CONFIG); // 48 before 62
    assert!(b.r.c3_lost);
}

/// T-A1-99 (0080): status 32 with no secret set, whatever the trailer holds, and without a trailer.
#[test]
fn status_32() {
    let mut b = Bench { r: Radio::new(Config::default(), 0), t: S, id: 1 };
    for _ in 0..10 {
        let c = b.plain(A, CHALLENGE, &[]).p;
        assert_eq!(b.signed(A, SET_CONFIG, &TX_TIME, &c).status, st::AUTH_REQUIRED); // a trailer, no secret
        assert_eq!(b.plain(A, RESTART, &[]).status, st::AUTH_REQUIRED); // no trailer
    }
    assert_eq!(b.stat("mg_auth_required"), 20);
    assert_eq!(b.plain(A, FIRST, &SECRET).status, st::OK); // never 34, the window still open
    // with a secret: no trailer 32, a wrong HMAC 33; a 32 leaves the challenge usable
    let c = b.plain(A, CHALLENGE, &[]).p;
    assert_eq!(b.plain(A, SET_CONFIG, &TX_TIME).status, st::AUTH_REQUIRED);
    assert_eq!(b.signed(A, SET_CONFIG, &TX_TIME, &c).status, st::OK);
    let c = b.plain(A, CHALLENGE, &[]).p;
    let mut wrong = c.clone();
    wrong[0] ^= 1;
    assert_eq!(b.signed(A, SET_CONFIG, &TX_TIME, &wrong).status, st::AUTH_FAILED);
    assert_eq!(b.stat("mg_auth_required"), 21);
    // a 32 whose reply the cap of 20 per second drops is not counted
    let n0 = b.stat("mg_auth_required");
    let (mut sent, mut answered) = (0, 0);
    for _ in 0..30 {
        let d = b.datagram(END, &[], None);
        b.t += S / 100;
        sent += 1;
        answered += b.to(A, port::MGMT, &d).iter().filter(|t| t.src_port == port::MGMT).count() as u64;
    }
    assert!(answered < sent, "{answered} of {sent}");
    assert_eq!(b.stat("mg_auth_required") - n0, answered);
}

fn cal(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut p = vec![0u8; 4];
    p.push(4);
    p.extend_from_slice(b"test");
    for (k, v) in entries {
        p.push(k.len() as u8);
        p.extend_from_slice(k.as_bytes());
        p.extend_from_slice(&(v.len() as u16).to_be_bytes());
        p.extend_from_slice(v);
    }
    p
}

#[test]
fn a_p_rx_2_that_does_not_decode_gets_48_a1_12() {
    // A1.12 item 1: a value that does not decode gets 48 and changes nothing; P-RX-2's encoding is Table P-1's (0060)
    let mut b = Bench::new(Config { rx_params: false, ..Config::default() });
    let before = b.plain(A, GET_CALIBRATION, &[]).p;
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", vec![1])])).status, st::INVALID_CONFIG);
    assert_eq!(b.plain(A, GET_CALIBRATION, &[]).p, before, "nothing changed");
    // spec d62e87bf: each offered rate (default ddc_rates 0x07: 48, 96, 192) exactly one entry, by byte 18 bits 7:6
    let v = g7250_refmodel::prx2::simulated(); // entries for rate indexes 0-3
    let mut dup = v.clone();
    dup[10 + 11] = 1 << 6; // the 384 entry names 192 too
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", dup)])).status, st::INVALID_CONFIG, "a duplicate rate");
    let missing = v[..10 + 36].to_vec(); // entries 384, 192, 96: 48 offered with none
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", missing)])).status, st::INVALID_CONFIG, "48 offered, no entry");
    assert_eq!(b.plain(A, GET_CALIBRATION, &[]).p, before, "nothing changed");
    let no_384: Vec<u8> = v[..10].iter().chain(&v[22..]).copied().collect(); // 384 not offered: no entry needed
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", no_384)])).status, st::OK, "a rate not offered needs none");
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", v)])).status, st::OK);
}


#[test]
fn the_model_s_own_simulated_sets_hold_a_p_rx_2_that_decodes_a1_12() {
    // a test that reads the start set with GET_CALIBRATION and writes it back must get 0, not 48 (T-A1-96's put-back)
    use g7250_refmodel::radio::Calibration;
    for (name, c) in [("simulated", Calibration::simulated()), ("simulated_rx", Calibration::simulated_rx())] {
        let v = &c.entries.iter().find(|(k, _)| k == "P-RX-2").expect(name).1;
        assert!(g7250_refmodel::prx2::decode(v).is_some(), "{name}: P-RX-2 does not decode");
    }
    assert_eq!(g7250_refmodel::prx2::simulated().len(), 10 + 4 * 12);
}

/// Spec d65c131 (point 7), A1.12 item 1 in its strict reading: an entry with no encoding in Annex P does not decode,
/// whatever its bytes; the whole set gets 48 and nothing is stored.
#[test]
fn an_entry_with_no_encoding_gets_48_point_7() {
    let mut b = Bench::new(Config { rx_params: false, ..Config::default() });
    let before = b.plain(A, GET_CALIBRATION, &[]).p;
    let prx2 = g7250_refmodel::prx2::simulated();
    for bytes in [vec![1u8], vec![0u8; 16]] {
        let r = b.req(A, SET_CALIBRATION, &cal(&[("P-RX-2", prx2.clone()), ("P-ATU-1", bytes)]));
        assert_eq!(r.status, st::INVALID_CONFIG, "P-ATU-1 has no encoding");
    }
    // a one-byte P-SEN-6 does not decode either (Table P-4 encodes it now)
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-SEN-6", vec![1])])).status, st::INVALID_CONFIG);
    assert_eq!(b.plain(A, GET_CALIBRATION, &[]).p, before, "nothing changed");
}

/// Spec point 7 and 0122: a set of the encoded unit values completes the rule where the build holds the board values,
/// P-ATU-1 among them since 0122 (the model's build holds it: a simulated build value); a build without P-ATU-1 stays
/// locked with the same set.
#[test]
fn a_set_of_encoded_entries_unlocks_the_model_with_p_atu_1_simulated() {
    use g7250_refmodel::radio::{FREEZE_EXTRA, FREEZE_SET, UNIT_IDS};
    let mut b = Bench::new(Config { rx_params: false, ..Config::default() });
    assert!(!b.r.tx_calibrated() && b.r.holds("P-ATU-1"), "0122: the build holds P-ATU-1, the set does not");
    let ids: Vec<&str> = FREEZE_SET.iter().chain(FREEZE_EXTRA.iter()).copied()
        .filter(|p| UNIT_IDS.contains(p)).collect();
    assert!(ids.contains(&"P-SEN-6") && !ids.contains(&"P-ATU-1"), "{ids:?}");
    let entries: Vec<(&str, Vec<u8>)> = ids.iter().map(|p| (*p, if *p == "P-RX-2" { g7250_refmodel::prx2::simulated() }
        else { g7250_refmodel::encodings::simulated(p).expect(p) })).collect();
    let r = b.req(A, SET_CALIBRATION, &cal(&entries));
    assert_eq!(r.status, st::OK);
    assert_eq!(r.p.last(), Some(&1), "complete");
    assert!(b.r.tx_calibrated() && b.r.holds("P-ATU-1"));
    // a build without P-ATU-1: the same set leaves TX locked and the ATU unknown (0122 point 4)
    let mut c = Bench::new(Config { rx_params: false, build_patu1: false, ..Config::default() });
    let r = c.req(A, SET_CALIBRATION, &cal(&entries));
    assert_eq!((r.status, r.p.last()), (st::OK, Some(&0)), "the reply's TX calibrated follows tx bit 4");
    assert!(!c.r.tx_calibrated() && !c.r.holds("P-ATU-1") && c.r.atu_state() == 5);
    // P-ATU-1 in a set: 48 as a board id (0122 point 3)
    assert_eq!(c.req(A, SET_CALIBRATION, &cal(&[("P-ATU-1", vec![1])])).status, st::INVALID_CONFIG);
}

/// 0102 point 4: TLM_PA_TEMP follows the stored P-SEN-6's law; without P-SEN-6 there is none.
#[test]
fn the_pa_temperature_follows_the_stored_p_sen_6() {
    use g7250_refmodel::encodings::Law;
    let mut b = Bench::new(Config { rx_params: false, ..Config::default() });
    assert_eq!(b.r.pa_temp_law(), None);
    // a table: raw 0 -> -40 degC, raw 4000 -> 160 degC
    let mut v = vec![1u8, 2, 0, 1, 2];
    for (raw, val) in [(0u16, -40_000i32), (4000, 160_000)] {
        v.extend_from_slice(&raw.to_be_bytes());
        v.extend_from_slice(&val.to_be_bytes());
    }
    assert_eq!(b.req(A, SET_CALIBRATION, &cal(&[("P-SEN-6", v)])).status, st::OK);
    let law = b.r.pa_temp_law().expect("a law for PA temperature 0");
    assert_eq!(law, Law::Table(vec![(0, -40_000), (4000, 160_000)]));
    assert_eq!(law.eng(2000), 60_000);
}

/// T-A3-78 (0118): with C-3 at 50 W on 14 MHz and 100 W on every other band, LIMIT_FWD_POWER = 80 000 mW is accepted;
/// with DUC0 at 14.2 MHz the answer is 50 000 mW, at 7.1 MHz 80 000 mW; 120 000 mW gets LOOSER_LIMIT. A write of 0
/// answers the band's persistent value, outside every TX range the loosest band's (T-B8-20, 0118 point 3).
#[test]
fn limit_fwd_power_against_the_loosest_band_0118() {
    use g7250_refmodel::cap::TX_BANDS;
    use g7250_refmodel::codes::{reg, wr, DSP_CLOCK_HZ};
    let mut b = Bench::new(Config::default());
    let i14 = TX_BANDS.iter().position(|(lo, hi)| *lo <= 14_200_000 && 14_200_000 <= *hi).unwrap() as u8;
    // C-3: 14 MHz at 50 W (tag 8: band, 0.1 W)
    let mut p = vec![8u8, 3, i14];
    p.extend_from_slice(&500u16.to_be_bytes());
    assert_eq!(b.req(A, SET_CONFIG, &p).status, st::OK);
    let h = 50_000u16;
    let hp = |hz: f64| {
        let mut v = vec![0u8; 1444];
        v[4] = 1;
        v[329..333].copy_from_slice(&((hz * 4_294_967_296.0 / DSP_CLOCK_HZ as f64) as u32).to_be_bytes());
        v[345] = 255;
        v
    };
    let mut g = vec![0u8; 60];
    g[37] = 0b1000;
    g[38] = 1;
    b.to(h, port::DISCOVERY, &g);
    b.to(h, port::HIGH_PRIORITY, &hp(14.2e6));
    let mut w = |b: &mut Bench, v: u32| -> (Option<u32>, Option<u32>) {
        let mut d = vec![0u8; 4];
        d.extend_from_slice(&reg::LIMIT_FWD_POWER.to_be_bytes());
        d.extend_from_slice(&v.to_be_bytes());
        b.t += S / 100;
        let out = b.to(h, port::REGMAP, &d);
        let prs: Vec<(u16, u32)> = out.iter().filter(|t| t.src_port == port::REGMAP)
            .flat_map(|t| t.data[4..].chunks(6).map(|c| (u16::from_be_bytes([c[0], c[1]]),
                                                         u32::from_be_bytes([c[2], c[3], c[4], c[5]]))).collect::<Vec<_>>())
            .collect();
        let val = prs.iter().filter(|(a, _)| *a == reg::LIMIT_FWD_POWER).map(|(_, v)| *v).last();
        let why = prs.iter().filter(|(a, _)| *a == reg::WRITE_STATUS).map(|(_, v)| v & 0xFF).last();
        (val, why)
    };
    assert_eq!(w(&mut b, 80_000), (Some(50_000), None), "accepted; on 14.2 MHz the band's 50 W is in force");
    b.to(h, port::HIGH_PRIORITY, &hp(7.1e6));
    assert_eq!(w(&mut b, 80_000), (Some(80_000), None), "on 7.1 MHz the session's 80 W");
    assert_eq!(w(&mut b, 120_000).1, Some(wr::LOOSER_LIMIT as u32), "above the loosest band's 100 W");
    assert_eq!(w(&mut b, 0).0, Some(100_000), "0 on 7.1 MHz: the band's persistent value");
    b.to(h, port::HIGH_PRIORITY, &hp(14.2e6));
    assert_eq!(w(&mut b, 0).0, Some(50_000), "0 on 14.2 MHz: the band's persistent value");
    b.to(h, port::HIGH_PRIORITY, &hp(15.0e6));
    assert_eq!(w(&mut b, 0).0, Some(100_000), "0 outside every TX range: the loosest band's");
}

fn encoded_set(sen3_mw: u32, sen6: Option<Vec<u8>>) -> Vec<u8> {
    use g7250_refmodel::radio::{FREEZE_EXTRA, FREEZE_SET, UNIT_IDS};
    let mut e: Vec<(&str, Vec<u8>)> = FREEZE_SET.iter().chain(FREEZE_EXTRA.iter()).copied()
        .filter(|p| UNIT_IDS.contains(p))
        .map(|p| (p, if p == "P-RX-2" { g7250_refmodel::prx2::simulated() } else { g7250_refmodel::encodings::simulated(p).unwrap() }))
        .collect();
    for (k, v) in e.iter_mut() {
        if *k == "P-SEN-3" {
            v[0..4].copy_from_slice(&sen3_mw.to_be_bytes());
        }
        if *k == "P-SEN-6" {
            if let Some(s) = &sen6 {
                *v = s.clone();
            }
        }
    }
    cal(&e)
}

/// T-A1-107 (0119): with the build's P-RF-3 in mode 0 (P_rf_off 500 mW), P-SEN-3's threshold above it gets 48 and
/// changes nothing, at or below it is accepted; a stored set with 600 mW from a build without P-RF-3 counts P-SEN-3
/// as not held at the next start, so tx bit 4 stays 0; in mode 1 there is no such bound.
#[test]
fn p_sen_3_against_the_build_s_p_rf_3_0119() {
    let mut b = Bench::new(Config { rx_params: false, build_prf3: Some((0, 500)), ..Config::default() });
    let before = b.plain(A, GET_CALIBRATION, &[]).p;
    assert_eq!(b.req(A, SET_CALIBRATION, &encoded_set(600, None)).status, st::INVALID_CONFIG);
    assert_eq!(b.plain(A, GET_CALIBRATION, &[]).p, before, "nothing changed");
    assert_eq!(b.req(A, SET_CALIBRATION, &encoded_set(400, None)).status, st::OK);
    assert!(b.r.tx_calibrated());
    // a set from a build without P-RF-3, planted as stored: at the start P-SEN-3 is not held
    b.r.cal = g7250_refmodel::mgmt::parse_cal(&encoded_set(600, None), true);
    b.r.reset("power-on", None);
    assert_eq!(b.r.cal_unheld, vec!["P-SEN-3".to_string()]);
    assert!(!b.r.tx_calibrated() && !b.r.has_param("P-SEN-3"));
    assert_eq!(b.r.log.iter().filter(|e| e.2.contains("stored P-SEN-3 not accepted")).count(), 1);
    // mode 1: no bound
    b.r.cfg.build_prf3 = Some((1, 0));
    b.r.reset("power-on", None);
    assert!(b.r.cal_unheld.is_empty() && b.r.tx_calibrated());
}

/// T-A1-108 (0120): a stored set with a valid P-RX-2 and a P-SEN-6 this build refuses (a linear scale of 0): after
/// the start DDC0 is offered by P-RX-2, PA temperature has no law, tx bit 4 is 0, GET_CALIBRATION returns the set
/// unchanged, and the log names P-SEN-6 once per start.
#[test]
fn a_stored_entry_this_build_refuses_is_not_held_0120() {
    let mut b = Bench::new(Config { rx_params: false, ..Config::default() });
    let bad6 = [vec![1u8, 2, 0, 0], 5i32.to_be_bytes().to_vec(), 0i32.to_be_bytes().to_vec()].concat();
    let p = encoded_set(500, Some(bad6));
    b.r.cal = g7250_refmodel::mgmt::parse_cal(&p, true);
    let stored = b.plain(A, GET_CALIBRATION, &[]).p;
    for n in 1..=2 {
        b.r.reset("software", None);
        assert_eq!(b.r.cal_unheld, vec!["P-SEN-6".to_string()]);
        assert!(b.r.has_param("P-RX-2") && b.r.record[0x0C] & 1 == 1, "DDC0 offered by P-RX-2");
        assert_eq!(b.r.pa_temp_law(), None);
        assert!(!b.r.tx_calibrated());
        assert_eq!(b.plain(A, GET_CALIBRATION, &[]).p, stored, "the set as stored");
        assert_eq!(b.r.log.iter().filter(|e| e.2.contains("stored P-SEN-6 not accepted")).count(), n, "once per start");
    }
}

/// T-B3-36 (0121): 20 Set IPs alternating between two addresses within 1 s: each applied and logged; at most one
/// store write in any 60 s, and 60 s after the last the store holds the last address; a RESTART inside the 60 s
/// starts with the address stored before; a P2 session holds the write back until it ends.
#[test]
fn set_ip_store_writes_at_most_once_per_60_s_0121() {
    use std::net::Ipv4Addr;
    let mut b = Bench::new(Config::default());
    let set_ip = |b: &mut Bench, last: u8| {
        let mut d = vec![0u8; 60];
        d[4] = 3;
        d[5..11].copy_from_slice(&b.r.cfg.mac);
        d[11..15].copy_from_slice(&[127, 0, 0, last]);
        b.t += S / 25;
        b.to(A, port::DISCOVERY, &d)
    };
    let drops0 = b.r.stats.get("disc_rate_drop").copied().unwrap_or(0);
    let mut replies = 0;
    for n in 0..20u8 {
        let out = set_ip(&mut b, 70 + n % 2);
        replies += out.iter().filter(|t| t.src_port == port::DISCOVERY).count();
        assert_eq!(b.r.addr.0, Ipv4Addr::new(127, 0, 0, 70 + n % 2), "applied at once, answered or not");
    }
    // B3.9: the reply is limited as any discovery reply (B3.2, B11.14: 10 per second per source); above it the
    // Set IP is still applied and only its reply dropped and counted
    assert_eq!(replies, 10, "the replies within the rate limit");
    assert_eq!(b.r.stats.get("disc_rate_drop").copied().unwrap_or(0) - drops0, 10, "the dropped replies counted");
    assert_eq!(b.r.log.iter().filter(|e| e.2.starts_with("Set IP 127.0.0.7")).count(), 20, "each logged");
    assert_eq!(b.r.mgmt().setip_writes.len(), 1, "one store write in the first second");
    assert_eq!(b.r.mgmt().setip_stored.unwrap().0, Ipv4Addr::new(127, 0, 0, 70));
    // 60 s after the first write: the last address (.71) written, the second write
    for _ in 0..61 {
        b.t += S;
        b.r.tick(b.t);
    }
    let w = b.r.mgmt().setip_writes.clone();
    assert_eq!(w.len(), 2);
    assert!(w[1] - w[0] >= 60 * S);
    assert_eq!(b.r.mgmt().setip_stored.unwrap().0, Ipv4Addr::new(127, 0, 0, 71));
    // a Set IP inside the 60 s, then a RESTART: the start uses the stored .71
    set_ip(&mut b, 72);
    assert_eq!(b.r.addr.0, Ipv4Addr::new(127, 0, 0, 72));
    b.r.reset("software", Some("restart: restart"));
    assert_eq!(b.r.addr.0, Ipv4Addr::new(127, 0, 0, 71), "the address stored before");
    assert_eq!(b.r.mgmt().setip_writes.len(), 2);
    // the same by a RESTART request: the reset comes from inside the management channel
    set_ip(&mut b, 73);
    assert_eq!(b.r.addr.0, Ipv4Addr::new(127, 0, 0, 73));
    assert_eq!(b.req(A, RESTART, &[]).status, st::OK);
    for _ in 0..5 {
        b.t += S / 10;
        b.r.tick(b.t);
    }
    assert_eq!(b.r.addr.0, Ipv4Addr::new(127, 0, 0, 71), "a RESTART request: the address stored before");
}

/// T-B3-35 (0117): a CH394 address of all zeros, all ones or a group address gives the locally administered unicast
/// fallback, the same at every start, logged once per start with the rejected value; a usable one is used as it is.
#[test]
fn the_mac_fallback_0117() {
    let mut b = Bench::new(Config::default());
    let start = b.r.cfg.mac;
    let fb = g7250_refmodel::radio::fallback_mac();
    assert_eq!((fb[0] & 2, fb[0] & 1), (2, 0), "locally administered unicast");
    for bad in [[0u8; 6], [0xFF; 6], [0x01, 0x00, 0x5E, 0x00, 0x00, 0x01]] {
        b.r.ch394_mac = bad;
        for n in 1..=2 {
            b.r.reset("software", Some("restart: restart"));
            assert_eq!(b.r.cfg.mac, fb, "start {n}: the fallback");
        }
        let hex: Vec<String> = bad.iter().map(|x| format!("{x:02x}")).collect();
        let line = format!("network: CH394 MAC {} not usable", hex.join(":"));
        assert_eq!(b.r.log.iter().filter(|e| e.2.starts_with(&line)).count(), 2, "once per start");
    }
    b.r.ch394_mac = start;
    b.r.reset("software", None);
    assert_eq!(b.r.cfg.mac, start, "a usable address as it is");
}

/// T-A1-109 (0125): RF_PATH_TEST. A release build answers 16. A measurement build accepts it with the flag cleared and
/// no session, replying with the uptime (u64, us); the test state shows the T/R lines and the chain A frame with PA10
/// enabled, PB14 low; it ends 2 s after the last command, at frame 0 with T/R 0, and at a session start. 57 in a
/// session, 48 under the flag or with a T/R state above 1, 17 for a wrong length; GET_CHALLENGE keeps the state,
/// END_WRITE_SESSION ends it.
#[test]
fn rf_path_test_0125() {
    use g7250_refmodel::codes::mgmt::{RF_PATH_TEST, SET_MEASUREMENT_FLAG};
    let mut rel = Bench::new(Config::default());
    assert_eq!(rel.req(A, RF_PATH_TEST, &[0x01, 1]).status, st::UNKNOWN_COMMAND, "a release build: 16");
    let mut b = Bench::new(Config { measurement_build: true, ..Config::default() });
    let r = b.req(A, RF_PATH_TEST, &[0x41, 1]);
    assert_eq!(r.status, st::OK);
    assert_eq!(r.p.len(), 8, "the uptime, u64 us");
    assert_eq!(b.r.rf_test.map(|(f, t, _)| (f, t)), Some((0x41, 1)));
    assert!(b.r.log.iter().any(|e| e.2.starts_with("rf-path test: frame 0x41 tr 1 source ")), "A1.7's line (c54361a)");
    // GET_CHALLENGE keeps it; 2 s after the last command it ends
    b.plain(A, CHALLENGE, &[]);
    assert!(b.r.rf_test.is_some(), "GET_CHALLENGE keeps the test state");
    b.t += 2 * S + S / 10;
    b.r.tick(b.t);
    assert!(b.r.rf_test.is_none(), "2 s after the last RF_PATH_TEST");
    // frame 0 with T/R 0 ends it; END_WRITE_SESSION ends it
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x02, 0]).status, st::OK);
    assert_eq!(b.req(A, RF_PATH_TEST, &[0, 0]).status, st::OK);
    assert!(b.r.rf_test.is_none(), "frame 0, T/R 0");
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x02, 0]).status, st::OK);
    b.req(A, END, &[]);
    assert!(b.r.rf_test.is_none(), "END_WRITE_SESSION ends it");
    // refusals: 17 wrong length, 48 T/R above 1, 48 under the flag
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x02]).status, st::MALFORMED);
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x02, 2]).status, st::INVALID_CONFIG);
    let mut flag = 5_000u32.to_be_bytes().to_vec();
    flag.push(25);
    assert_eq!(b.req(A, SET_MEASUREMENT_FLAG, &flag).status, st::OK);
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x02, 1]).status, st::INVALID_CONFIG, "under the flag");
}

#[test]
fn set_config_while_armed_with_no_item_that_drops_the_arm_0126() {
    use g7250_refmodel::codes::drop;
    let mut b = Bench::new(Config::default());
    b.r.arm.state = 1; // armed (the P2 path is judged in core.rs; here the management side)
    let conf = b.plain(A, GET_CONFIG, &[]).p;
    let n = b.r.log.len();
    // C-2 alone, a gateway alone, a C-7 list (no level-2 connection to close), a change into DHCP mode or into
    // static mode with the address and netmask in use (A1.9, 6bf06bc): 50, nothing written, arm kept
    let tag = |t: u8| tlvs(&conf).into_iter().find(|(x, _)| *x == t).expect("in GET_CONFIG").1;
    let mut same = vec![1, 1, 1, 2, 4];
    same.extend_from_slice(&tag(2));
    same.extend_from_slice(&[3, 4]);
    same.extend_from_slice(&tag(3));
    for p in [vec![5, 1, 1], vec![4, 4, 10, 0, 0, 1], vec![11, 5, 10, 0, 0, 0, 8], vec![1, 1, 0], same] {
        assert_eq!(b.req(A, SET_CONFIG, &p).status, st::ARMED, "{p:?}");
        assert!(b.r.armed(), "{p:?}: the arm kept");
    }
    assert_eq!(b.plain(A, GET_CONFIG, &[]).p, conf, "GET_CONFIG unchanged");
    assert!(!b.r.log[n..].iter().any(|e| e.2.starts_with("configuration changed")), "no write");
    // an address change drops the arm itself: not refused (A1.9)
    assert_ne!(b.req(A, SET_CONFIG, &[2, 4, 10, 9, 9, 9]).status, st::ARMED);
    b.r.arm.state = 1;
    assert_eq!(b.req(A, SET_CONFIG, &[2, 4, 10, 9, 9, 9]).status, st::ARMED, "the address now in use: no change");
    // C-2 with a C-3 item: the arm drops with MAINTENANCE, then both are written, status 0
    let tx = b.r.cfg.builtin_tx_time_ms - 1000;
    let mut p = vec![5, 1, 1, 7, 4];
    p.extend_from_slice(&tx.to_be_bytes());
    let r = b.req(A, SET_CONFIG, &p);
    assert_eq!(r.status, st::OK);
    assert_eq!((b.r.armed(), b.r.arm.drop), (false, drop::MAINTENANCE));
    assert_eq!(b.r.persistent_limits[0], tx);
    let t = tlvs(&b.plain(A, GET_CONFIG, &[]).p);
    assert!(t.contains(&(5, vec![1])) && t.contains(&(7, tx.to_be_bytes().to_vec())), "{t:?}");
    // unarmed: C-2 alone is written as before
    assert_eq!(b.req(A, SET_CONFIG, &[5, 1, 1]).status, st::OK);
    assert!(b.r.log.iter().last().unwrap().2.starts_with("configuration changed"));
}

/// 0127: the 5-byte RF_PATH_TEST of a measurement build (T/R 0 only) writes the ATU latches PD13, PG2, PG5, one strobe
/// pulse each, is always a test state (frame 0 included) and is logged with the three values; T/R 1 gets 48, 3 or 4
/// bytes 17. After it ATU_STATE reads 5 and an arm under the flag gets NOT_CALIBRATED until the next start; a 2-byte
/// command writes no latch.
#[test]
fn rf_path_test_latches_0127() {
    use g7250_refmodel::codes::mgmt::RF_PATH_TEST;
    let mut b = Bench::new(Config { measurement_build: true, ..Config::default() });
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x41, 1]).status, st::OK);
    assert_eq!(b.r.hw.atu_strobes, [0, 0, 0], "a 2-byte command writes no latch");
    assert!(!b.r.rf_latches_written);
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x41, 1, 1, 2, 3]).status, st::INVALID_CONFIG, "T/R 1 in the 5-byte form");
    for p in [&[0x41u8, 0, 1][..], &[0x41, 0, 1, 2][..]] {
        assert_eq!(b.req(A, RF_PATH_TEST, p).status, st::MALFORMED, "{} bytes", p.len());
    }
    assert_eq!(b.r.hw.atu_strobes, [0, 0, 0], "refused: nothing written");
    let r = b.req(A, RF_PATH_TEST, &[0, 0, 0x5A, 0xA5, 0x0F]);
    assert_eq!((r.status, r.p.len()), (st::OK, 8));
    assert!(b.r.rf_test.is_some(), "frame 0 in the 5-byte form is a test state");
    assert_eq!((b.r.hw.atu_strobes, b.r.hw.atu_latches), ([1, 1, 1], [0x5A, 0xA5, 0x0F]));
    // 6e087db: the latch values as the next entry
    let i = b.r.log.iter().position(|e| e.2.starts_with("rf-path test: frame 0x00 tr 0 source ")).expect("logged");
    assert_eq!(b.r.log[i + 1].2, "rf-path test latches 0x5a 0xa5 0x0f");
    b.t += 2 * S + S / 10;
    b.r.tick(b.t);
    assert!(b.r.rf_test.is_none(), "ended 2 s after the last command");
    assert_eq!(b.r.atu_state(), 5);
    assert_eq!(b.r.hw.atu_latches, [0x5A, 0xA5, 0x0F], "no safe value restored");
    assert!(b.r.rf_latches_written, "until the next start");
    assert_eq!(b.req(A, RESTART, &[]).status, st::OK);
    b.t += 3 * S;
    b.r.tick(b.t);
    assert!(!b.r.rf_latches_written, "a start clears it");
    assert_eq!(b.r.hw.atu_latches, [0x5A, 0xA5, 0x0F], "kept over a reset without power loss");
}

/// 6e087db: RF_PATH_TEST gets 48 while SAFETY_STATE is 1 (fault) and drives nothing: a fault entry ends the test
/// state, and none starts while the fault holds.
#[test]
fn rf_path_test_in_a_fault_6e087db() {
    use g7250_refmodel::codes::mgmt::RF_PATH_TEST;
    let mut b = Bench::new(Config { measurement_build: true, ..Config::default() });
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x42, 0, 1, 2, 3]).status, st::OK);
    let mut out = Vec::new();
    b.r.enter_fault(g7250_refmodel::safety::code::WDT_RESET_AT_START, &mut out);
    assert!(b.r.rf_test.is_none(), "a fault entry ends the test state");
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x41, 1]).status, st::INVALID_CONFIG, "48 while SAFETY_STATE is 1");
    assert_eq!(b.req(A, RF_PATH_TEST, &[0, 0, 7, 7, 7]).status, st::INVALID_CONFIG);
    assert!(b.r.rf_test.is_none() && b.r.hw.atu_strobes == [1, 1, 1], "nothing driven");
}

/// 311fc28: a test state is logged at its start and at each change of frame, T/R state or latch values, not at a
/// renewal with the same bytes; every 5-byte command still writes the latches.
#[test]
fn rf_path_test_logged_at_a_start_or_change_311fc28() {
    use g7250_refmodel::codes::mgmt::RF_PATH_TEST;
    let mut b = Bench::new(Config { measurement_build: true, ..Config::default() });
    let lines = |b: &Bench| b.r.log.iter().filter(|e| e.2.starts_with("rf-path test")).count();
    for (p, n, what) in [
        (&[0x41u8, 1][..], 1, "the start"),
        (&[0x41, 1][..], 1, "a renewal with the same bytes"),
        (&[0x42, 1][..], 2, "a change of frame"),
        (&[0x42, 0, 1, 2, 3][..], 4, "a change of T/R state, with the latch entry"),
        (&[0x42, 0, 1, 2, 3][..], 4, "a 5-byte renewal with the same bytes"),
        (&[0x42, 0, 1, 2, 4][..], 6, "a change of the latch values"),
    ] {
        assert_eq!(b.req(A, RF_PATH_TEST, p).status, st::OK, "{what}");
        assert_eq!(lines(&b), n, "{what}");
    }
    assert_eq!(b.r.hw.atu_strobes, [3, 3, 3], "every 5-byte command writes the latches");
    // after the end, the same bytes start a new test state: logged again
    assert_eq!(b.req(A, RF_PATH_TEST, &[0, 0]).status, st::OK);
    let n = lines(&b);
    assert_eq!(b.req(A, RF_PATH_TEST, &[0x42, 1]).status, st::OK);
    assert_eq!(lines(&b), n + 1, "a new start");
}

/// The preloaded sets carry the id the spec gives a set (GET_CALIBRATION: the SHA-256 of the set), the one
/// SET_CALIBRATION computes from the same content: a restore of what GET_CALIBRATION returned keeps the id (ctl's
/// rehearsal, 6 Dec 2026: the placeholder 5252...52 read as "not confirmed").
#[test]
fn preloaded_calibration_sets_carry_their_content_id() {
    use g7250_refmodel::mgmt::parse_cal;
    use g7250_refmodel::radio::Calibration;
    for c in [Calibration::simulated(), Calibration::simulated_rx()] {
        let p = c.payload();
        assert_eq!(c.id, sha256(&p), "{}", c.source);
        let back = parse_cal(&p, true).expect("its payload parses as a SET_CALIBRATION");
        assert_eq!((back.id, back.entries.clone()), (c.id, c.entries.clone()), "{}", c.source);
        assert_ne!(c.id, [0x52; 32]);
        assert_ne!(c.id, [0x5A; 32]);
    }
}

#[test]
fn set_config_tag_9_below_100_is_48_7e4b018c() {
    // spec 7e4b018c (Table M-3 tag 9): S2 x 100 below 100 is no SWR (below 1.0): 48, and nothing changes
    let mut b = Bench::new(Config { calibrated: true, ..Config::default() });
    for x in [1u16, 99] {
        let mut p = vec![9u8, 2];
        p.extend_from_slice(&x.to_be_bytes());
        assert_eq!(b.req(A, SET_CONFIG, &p).status, st::INVALID_CONFIG, "{x}");
        assert_eq!(b.req(A, END, &[]).status, st::OK);
    }
    let mut p = vec![9u8, 2];
    p.extend_from_slice(&200u16.to_be_bytes());
    assert_eq!(b.req(A, SET_CONFIG, &p).status, st::OK, "S2 2.0, stricter than the built-in: accepted");
}
