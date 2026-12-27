// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A level-1 P2 session from the host side (B5): set-up packets, run, the 100 ms keepalive,
//! receive with demultiplexing by the radio's source port, register writes and answers, the
//! arm handshake (B10.2), and stop. Reading registers without a session (B8.4a, B8.5) is here
//! too.
//!
//! Safety: the PTT bit is set only by `key_carrier`, which takes a `KeyPermit`. Only
//! `KeyPermit::grant` builds one, from the caller's explicit key flag, record `tx` bit 4 and an
//! accepted arm; or `KeyPermit::grant_measurement` (0105), from the key flag, a
//! measurement flag the host has just set, and an accepted arm. A key is capped at `MAX_KEY` (`MAX_ZERO_IQ_KEY` for all-zero samples). It ends with PTT clear and PA enable
//! clear on every path, also on an error, and dropping a `Session` unkeys and stops it.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use super::packets::{self, port, DdcPacket, HighPriority, HpStatus, Signal};
use super::regs;

/// Where the radio's ports are: port p of the radio is reached at (ip, p + offset). On a real
/// network the offset is 0; an emulator that maps every radio port to a local port at a fixed
/// distance uses that distance. Packets from the radio come from the same mapped ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radio {
    pub ip: IpAddr,
    pub offset: u16,
}

impl Radio {
    pub fn addr(&self, radio_port: u16) -> SocketAddr {
        SocketAddr::new(self.ip, radio_port.wrapping_add(self.offset))
    }

    /// The radio port a datagram came from, if it came from the radio.
    pub fn port_of(&self, from: SocketAddr) -> Option<u16> {
        (from.ip() == self.ip).then(|| from.port().wrapping_sub(self.offset))
    }
}

/// A datagram from the radio, by the port it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Incoming {
    /// From port 7250 (B8.1).
    Registers(Vec<(u16, u32)>),
    /// From port 1025 (B9.2).
    HpStatus(HpStatus),
    /// From port 1035 (B6.1).
    Ddc(DdcPacket),
    /// Anything else from the radio: the port and the length.
    Other { port: u16, len: usize },
}

fn classify(radio_port: u16, d: &[u8]) -> Incoming {
    match radio_port {
        port::REGISTERS => Incoming::Registers(packets::parse_registers(d)),
        port::HP_STATUS => match packets::parse_hp_status(d) {
            Some(s) => Incoming::HpStatus(s),
            None => Incoming::Other { port: radio_port, len: d.len() },
        },
        port::DDC0_IQ => match packets::parse_ddc(d) {
            Some(p) => Incoming::Ddc(p),
            None => Incoming::Other { port: radio_port, len: d.len() },
        },
        _ => Incoming::Other { port: radio_port, len: d.len() },
    }
}

/// Receive one datagram from the radio until `until`; datagrams from elsewhere are skipped.
fn recv_from_radio(sock: &UdpSocket, radio: Radio, until: Instant, buf: &mut [u8]) -> io::Result<Option<Incoming>> {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        sock.set_read_timeout(Some(left))?;
        match sock.recv_from(buf) {
            Ok((n, from)) => {
                if let Some(p) = radio.port_of(from) {
                    return Ok(Some(classify(p, &buf[..n])));
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::ConnectionReset) => {}
            Err(e) => return Err(e),
        }
    }
}

/// Read read-only registers without a session (B8.4a): write 0 to each; the radio answers
/// with the value in force and `READ_ONLY` or, to a non-owner, `NOT_OWNER` (B8.4, B8.5). Only
/// addresses that `regs::is_read_only` accepts are written, so nothing can change. A missing
/// answer is asked again after 150 ms, since `NOT_OWNER` answers are limited to one per
/// 100 ms (B8.5).
pub fn read_registers(sock: &UdpSocket, radio: Radio, addrs: &[u16], wait: Duration) -> io::Result<BTreeMap<u16, u32>> {
    read_registers_known(sock, radio, addrs, wait).map(|(got, _)| got)
}

/// As `read_registers`, and the addresses the radio does not have:
/// - record fields at or beyond its `cap_length` (B4.8 rule 2), not asked; the length is read
///   first when a record address is asked;
/// - addresses it answers with WRITE_STATUS UNKNOWN_ADDRESS. Its (address, 0) pair is no value.
pub fn read_registers_known(sock: &UdpSocket, radio: Radio, addrs: &[u16], wait: Duration) -> io::Result<(BTreeMap<u16, u32>, Vec<u16>)> {
    if let Some(a) = addrs.iter().find(|a| !regs::is_read_only(**a)) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("0x{a:04x} is not a read-only register; reading it would write it")));
    }
    let mut absent: Vec<u16> = Vec::new();
    let mut addrs: Vec<u16> = addrs.to_vec();
    if addrs.iter().any(|a| *a <= 0x00EE && *a != regs::CAP_LENGTH) {
        let len = read_plain(sock, radio, &[regs::CAP_LENGTH], wait)?.0.get(&regs::CAP_LENGTH).copied();
        absent.extend(addrs.iter().copied().filter(|a| regs::beyond_record(*a, len)));
        addrs.retain(|a| !regs::beyond_record(*a, len));
    }
    let (mut got, unknown) = read_plain(sock, radio, &addrs, wait)?;
    for a in unknown {
        got.remove(&a);
        absent.push(a);
    }
    absent.sort_unstable();
    absent.dedup();
    Ok((got, absent))
}

/// One read of `addrs`; the answers, and the addresses answered UNKNOWN_ADDRESS (WRITE_STATUS
/// reason 1).
fn read_plain(sock: &UdpSocket, radio: Radio, addrs: &[u16], wait: Duration) -> io::Result<(BTreeMap<u16, u32>, Vec<u16>)> {
    let mut unknown: Vec<u16> = Vec::new();
    let mut got = BTreeMap::new();
    let end = Instant::now() + wait;
    let mut buf = [0u8; 2048];
    let mut seq = 0u32;
    while Instant::now() < end {
        let missing: Vec<(u16, u32)> = addrs.iter().filter(|a| !got.contains_key(*a)).map(|a| (*a, 0)).collect();
        if missing.is_empty() {
            break;
        }
        sock.send_to(&packets::registers(seq, &missing), radio.addr(port::REGISTERS))?;
        seq = seq.wrapping_add(1);
        let round = (Instant::now() + Duration::from_millis(150)).min(end);
        while let Some(i) = recv_from_radio(sock, radio, round, &mut buf)? {
            if let Incoming::Registers(pairs) = i {
                for (a, v) in pairs {
                    if a == regs::WRITE_STATUS && v & 0xFF == 1 && addrs.contains(&((v >> 16) as u16)) {
                        unknown.push((v >> 16) as u16);
                    }
                    if addrs.contains(&a) {
                        got.insert(a, v);
                    }
                }
            }
        }
    }
    Ok((got, unknown))
}

/// What the radio answered to an owner's write of one register (B8.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriteAnswer {
    /// The value in force the answer carries; `None` when no answer came.
    pub value: Option<u32>,
    /// The reject reason of a `WRITE_STATUS` for this address after the write (Table B8-3);
    /// `None` when the write was not refused.
    pub reject: Option<u8>,
}

/// One owner write in a session of its own: start a receive session (DDC0 disabled), write
/// `addr`, take the answer (`Session::write_answered`), then read `follow` (read-only registers
/// that show the effect, such as `ANT_STATE`) and stop. The stop is sent on every path. An
/// RX-side setting is kept at the stop for this host (B5.4) and set to its default when another
/// host starts the next session (B5.2).
pub fn write_once(s: &mut Session, addr: u16, value: u32, follow: &[u16], wait: Duration) -> io::Result<(WriteAnswer, BTreeMap<u16, u32>)> {
    let r = (|| -> io::Result<(WriteAnswer, BTreeMap<u16, u32>)> {
        s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 })?;
        let a = s.write_answered(addr, value, wait)?;
        let shown = if follow.is_empty() { BTreeMap::new() } else { s.read_ro(follow, Duration::from_millis(600))? };
        Ok((a, shown))
    })();
    let stop = s.stop();
    let r = r?;
    stop?;
    Ok(r)
}

/// The set-up of a session (B5.1, B5.1a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// General byte 38 bit 0; must be set for an arm (B5.6).
    pub hw_timer: bool,
    /// DDC0 enabled at this rate in ksps; None leaves it disabled (B5.2).
    pub ddc0_rate: Option<u16>,
    /// DDC0 frequency in Hz (High Priority bytes 9-12, B6.8).
    pub ddc0_hz: u64,
}

/// What the arm handshake ended in (B10.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmResult {
    pub armed: bool,
    /// `TX_ARM_STATE` as last pushed.
    pub state: u32,
}

impl ArmResult {
    /// \[15:8\]: the reject reason (Table B8-3).
    pub fn reject_reason(&self) -> u8 {
        (self.state >> 8) as u8
    }
}

/// The next High Priority number (B11.6a): 1 upwards, 0 skipped at the wrap (after 0xFFFFFFFF
/// comes 1, which is newer in RFC 1982 arithmetic).
pub fn next_hp_number(next: &mut u32) -> u32 {
    if *next == 0 {
        *next = 1;
    }
    let n = *next;
    *next = next.wrapping_add(1);
    n
}

/// The least time from the arm confirmation, or from the last packet with PTT 1, to a PTT 0->1
/// edge (B11.6a: an edge under 10 ms after its reference is ignored).
pub const EDGE_GAP: Duration = Duration::from_millis(30);

/// The least time between two High Priority packets this client sends (B2.3 host note, 0054):
/// the radio's port 1027 holds two packets and is read every 2 ms, so a host stays within its
/// figures with no more than two packets in 2 ms and the rest at least 1 ms apart. Keeping every
/// packet 1 ms after the one before meets both. Each packet carries the whole state, so a change
/// asked for meanwhile goes out, merged with any other, in the packet sent after the wait.
pub const HP_MIN_GAP: Duration = Duration::from_millis(1);

/// The longest single key this client makes, but for a key of all-zero samples.
pub const MAX_KEY: Duration = Duration::from_secs(2);

/// The longest key of all-zero DUC samples: protocol 4 step 1 keys 10 s per band (`measure pwr
/// --section 4.1`), within 0.2's 30 s of continuous TX. Only a carrier of amplitude 0 gets it.
pub const MAX_ZERO_IQ_KEY: Duration = Duration::from_secs(10);

/// From the PTT release to PA enable cleared: longer than the radio's longest wait for RF gone
/// after an unkey (t_rf_off at most 97.75 ms, B10.5; 0153), so that the clear never ends a key itself.
pub const PA_OFF_AFTER_UNKEY: Duration = Duration::from_millis(150);

/// Proof that keying was asked for and is allowed. Only `grant` builds one.
#[derive(Debug)]
pub struct KeyPermit(());

impl KeyPermit {
    /// Keying needs all three: the operator's explicit flag, record `tx` bit 4 (TX
    /// calibrated, A1.12, B4.8), and an accepted arm (B10.2).
    pub fn grant(key_flag: bool, tx_calibrated: bool, arm: &ArmResult) -> Result<KeyPermit, String> {
        if !key_flag {
            return Err("no key flag: dry run".into());
        }
        if !tx_calibrated {
            return Err("record tx bit 4 is 0 (TX not calibrated): no key".into());
        }
        if !arm.armed {
            return Err(format!("the arm was not accepted ({}): no key", regs::arm_reject(arm.reject_reason())));
        }
        Ok(KeyPermit(()))
    }

    /// The measurement-build path (decision 0105): instead of record `tx` bit 4, the
    /// measurement flag, which the host has just set with status 0 before this session
    /// (`measurement::set`; only a measurement build accepts it). The explicit key flag and an
    /// accepted arm stay required; the radio keeps every other arm condition and limit (0105
    /// item 2).
    pub fn grant_measurement(key_flag: bool, flag_set: bool, arm: &ArmResult) -> Result<KeyPermit, String> {
        if !key_flag {
            return Err("no key flag: dry run".into());
        }
        if !flag_set {
            return Err("the measurement flag is not set (0105 item 3): no key".into());
        }
        if !arm.armed {
            return Err(format!("the arm was not accepted ({}): no key", regs::arm_reject(arm.reject_reason())));
        }
        Ok(KeyPermit(()))
    }
}

/// A carrier to transmit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carrier {
    pub duc_hz: u64,
    pub drive: u8,
    /// I&Q amplitude as a fraction of full scale (for a two-tone signal, the peak envelope).
    pub amplitude: f64,
    pub duration: Duration,
    /// What the I&Q carries: a CW carrier, or two equal tones.
    pub signal: Signal,
}

/// TX_ARM_STATE \[23:16\]: the last drop reason TAKEOVER (Table B8-3; fw/v2 tx.rs DropReason).
pub const DROP_TAKEOVER: u8 = 4;

/// At most this many datagrams, or for this long, are taken from the socket before a due
/// keepalive goes out (recv).
pub const DRAIN_MAX: usize = 32;
pub const DRAIN_TIME: Duration = Duration::from_millis(2);

/// The radio sends no stream packet later than 100 ms after it receives the stop (B5.4, 0132);
/// 10 ms more for the way the stop and the packet take.
pub const STOP_BOUND: Duration = Duration::from_millis(110);

/// The stream packets that came after the last stop (B5.4, 0132). None of them reaches a caller
/// or a count of loss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AfterStop {
    /// Within `STOP_BOUND`: allowed, dropped without a word.
    pub quiet: u64,
    /// Later than `STOP_BOUND`: a radio fault, logged once per stop.
    pub late: u64,
    /// The first late one: its radio port and how long after the stop it was read.
    pub first_late: Option<(u16, Duration)>,
}

/// The radio port of a stream packet (B5.4, 0132: DDC0, wideband, microphone, High Priority
/// status). Register packets are not taken as one: on port 7250 a push cannot be told from an
/// answer, and A2.4's notices to an old owner come after a stop too.
fn stream_port(i: &Incoming) -> Option<u16> {
    match i {
        Incoming::Registers(_) => None,
        Incoming::HpStatus(_) => Some(port::HP_STATUS),
        Incoming::Ddc(_) => Some(port::DDC0_IQ),
        Incoming::Other { port, .. } => Some(*port),
    }
}

/// How long after this session's TX_ARM write a lone TX_ARM_STATE counts as its answer, not a
/// takeover notice.
pub const ARM_ANSWER: Duration = Duration::from_secs(1);

/// The error of a session another host took over.
pub const TAKEN_OVER: &str = "the P2 session was taken over by another host (TX_ARM_STATE drop reason 4, TAKEOVER): this session stops and does not take it back";

pub struct Session {
    sock: UdpSocket,
    radio: Radio,
    seq: HashMap<u16, u32>,
    hp: HighPriority,
    running: bool,
    keying: bool,
    hw_timer: bool,
    last_cc: Instant,
    /// When the last High Priority packet went out (HP_MIN_GAP).
    hp_sent_at: Option<Instant>,
    /// C&C keepalive period (B5.6: the host SHOULD send one every 100 ms).
    pub keepalive: Duration,
    /// Pause between the set-up packets and the run bit.
    pub setup_gap: Duration,
    /// Number the High Priority packets (B11.6a): from 1, never 0, restarting at 1 with each
    /// session, so that the radio engages numbered mode and drops stale packets. False sends 0 in
    /// every one, as plain \[P2\] does (unnumbered mode).
    pub hp_numbered: bool,
    /// The number the next High Priority packet carries when numbered.
    hp_next: u32,
    /// The TX ranges (the record's `tx_band`, start and stop in Hz). The DUC0 word for a
    /// frequency in one of them stays inside it (`packets::duc_word`; B3.8, spec 071057f).
    pub tx_ranges: Vec<(u64, u64)>,
    /// The first keyed High Priority packet of the last key and its number (for the
    /// `live-tests` feature's stale copy).
    #[cfg_attr(not(feature = "live-tests"), allow(dead_code))]
    keyed_copy: Option<(HighPriority, u32)>,
    /// When the last arm was confirmed, and when a High Priority packet with PTT 1 last went
    /// out: the two references of the 10 ms edge rule (B11.6a).
    arm_at: Option<Instant>,
    /// When the PTT edge of the latest key went out.
    ptt_edge: Option<Instant>,
    last_ptt_at: Option<Instant>,
    /// Every register value the radio pushed or answered, latest first wins.
    pub registers: BTreeMap<u16, u32>,
    /// A takeover candidate IDENTIFY showed was not one: its copies are not asked again until then.
    cleared_until: Option<Instant>,
    /// When this session last wrote TX_ARM: fw/v2 answers it with TX_ARM_STATE alone, the
    /// notice's shape, so a lone TX_ARM_STATE within ARM_ANSWER of it is the answer.
    arm_asked_at: Option<Instant>,
    /// Another host took the session over: nothing more is sent.
    taken_over: bool,
    buf: Vec<u8>,
    /// Datagrams taken before a due keepalive, handed on in order by recv.
    drained: std::collections::VecDeque<Incoming>,
    /// When the last stop went out, until the next start.
    stopped_at: Option<Instant>,
    /// The stream packets after the last stop (0132).
    pub after_stop: AfterStop,
    /// The DDC0 sequence numbers and status flags of every packet handed on since the last
    /// start, whoever reads them (B11.7, 0130): its unintended loss is what `GET_STATS` `rx_lost`
    /// counts over the session.
    pub ddc_seq: super::ddcseq::Tracker,
}

impl Session {
    pub fn new(sock: UdpSocket, radio: Radio) -> Session {
        Session {
            sock,
            radio,
            seq: HashMap::new(),
            hp: HighPriority::default(),
            running: false,
            keying: false,
            hw_timer: true,
            last_cc: Instant::now(),
            hp_sent_at: None,
            keepalive: Duration::from_millis(100),
            setup_gap: Duration::from_millis(50),
            hp_numbered: true,
            hp_next: 1,
            tx_ranges: Vec::new(),
            keyed_copy: None,
            arm_at: None,
            last_ptt_at: None,
            ptt_edge: None,
            registers: BTreeMap::new(),
            cleared_until: None,
            arm_asked_at: None,
            taken_over: false,
            buf: vec![0u8; 2048],
            drained: std::collections::VecDeque::new(),
            stopped_at: None,
            after_stop: AfterStop::default(),
            ddc_seq: super::ddcseq::Tracker::default(),
        }
    }

    /// `GET_STATS` `rx_lost` (Table M-6, 0130), read over this session's socket; `None` without
    /// an answer or the name. For before the start and after the stop: while the session runs
    /// its socket is the stream's.
    pub fn rx_lost(&self) -> Option<u64> {
        let mut c = crate::transport::Client::with_socket(self.sock.try_clone().ok()?).ok()?;
        c.policy.interval = Duration::from_millis(150);
        c.policy.retransmits = 2;
        let a = crate::reads::call(&mut c, self.radio.addr(7251), g7250_proto::mgmt::Command::GetStats, &[]).ok()?;
        super::ddcseq::rx_lost_of(&a.payload)
    }

    /// The session's unintended DDC0 loss against `rx_lost` read before the start (`before`)
    /// and now, after the stop (`ddcseq::rx_lost_line`).
    pub fn rx_lost_line(&self, before: Option<u64>) -> String {
        super::ddcseq::rx_lost_line(self.ddc_seq.unintended_lost, before, self.rx_lost())
    }

    /// A stream packet read after the stop, later than `STOP_BOUND`: a radio fault (B5.4, 0132),
    /// logged at the first of each stop, counted, and not handed on.
    fn late_after_stop(&mut self, radio_port: u16) {
        let after = self.stopped_at.map_or(Duration::ZERO, |t| t.elapsed());
        self.after_stop.late += 1;
        if self.after_stop.first_late.is_none() {
            self.after_stop.first_late = Some((radio_port, after));
            eprintln!(
                "radio fault: a stream packet from port {radio_port} came {} ms after the stop, later than the 100 ms of B5.4 (0132) and 10 ms on the way",
                after.as_millis()
            );
        }
    }

    pub fn radio(&self) -> Radio {
        self.radio
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.sock.local_addr()
    }

    /// Whether IDENTIFY (tag 14) names another owner than this session's socket: the confirmation
    /// of a takeover notice. No answer counts as another owner: sending on could take the session
    /// back. It is asked on a socket of its own, so the session's datagrams that arrive meanwhile
    /// stay in its socket for recv. No keepalive goes out while it is asked (up to about 450 ms):
    /// if the session was taken over, a keepalive could take it back; the radio's watchdog (1 s)
    /// is not reached, and while keyed the radio unkeys after 500 ms, the safe side.
    fn owned_by_another(&mut self) -> bool {
        let Ok(local) = self.sock.local_addr() else { return true };
        let Ok(sock) = UdpSocket::bind((local.ip(), 0)) else { return true };
        let Ok(mut c) = crate::transport::Client::with_socket(sock) else { return true };
        c.policy.interval = Duration::from_millis(150);
        c.policy.retransmits = 2;
        let Ok(a) = crate::reads::identify(&mut c, self.radio.addr(7251)) else { return true };
        let Ok(i) = g7250_proto::mgmt::payload::Identify::decode(&a.payload) else { return true };
        let local = self.sock.local_addr().ok();
        let (ip, port) = (std::net::Ipv4Addr::from(i.owner.0), i.owner.1);
        let us = local.is_some_and(|l| l.port() == port && (l.ip().is_unspecified() || l.ip() == std::net::IpAddr::V4(ip)));
        !us
    }

    /// Another host took this session over (TX_ARM_STATE drop reason 4).
    pub fn taken_over(&self) -> bool {
        self.taken_over
    }

    pub fn running(&self) -> bool {
        self.running
    }

    fn next_seq(&mut self, radio_port: u16) -> u32 {
        // [P2] gives the host's sequence number as 0 in the General, DDC-specific and
        // DUC-specific packets (B2.7). Register and DUC I&Q packets count per port; High Priority
        // packets are numbered by B11.6a (send_hp).
        if matches!(radio_port, port::GENERAL | port::DDC_SPECIFIC | port::DUC_SPECIFIC) {
            return 0;
        }
        let s = self.seq.entry(radio_port).or_insert(0);
        let v = *s;
        *s = s.wrapping_add(1);
        v
    }

    fn send(&mut self, radio_port: u16, build: impl FnOnce(u32) -> Vec<u8>) -> io::Result<()> {
        // A session another host took over sends nothing more: any packet would take it back.
        if self.taken_over {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, TAKEN_OVER));
        }
        let seq = self.next_seq(radio_port);
        let p = build(seq);
        self.sock.send_to(&p, self.radio.addr(radio_port))?;
        Ok(())
    }

    fn send_hp(&mut self) -> io::Result<()> {
        let n = if self.hp_numbered { next_hp_number(&mut self.hp_next) } else { 0 };
        self.send_hp_numbered(n)
    }

    fn send_hp_numbered(&mut self, n: u32) -> io::Result<()> {
        if self.taken_over {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, TAKEN_OVER));
        }
        let hp = self.hp;
        debug_assert!(!hp.ptt || self.keying, "PTT only inside key_carrier");
        // Every High Priority packet (keepalive, key edge, set_tx, stop, a test's copy) goes out
        // here, at least HP_MIN_GAP after the one before (B2.3 host note).
        if let Some(left) = self.hp_sent_at.and_then(|t| (t + HP_MIN_GAP).checked_duration_since(Instant::now())) {
            std::thread::sleep(left);
        }
        self.sock.send_to(&packets::high_priority(n, &hp), self.radio.addr(port::HIGH_PRIORITY))?;
        self.last_cc = Instant::now();
        self.hp_sent_at = Some(self.last_cc);
        if hp.ptt {
            self.last_ptt_at = Some(self.last_cc);
        }
        Ok(())
    }

    /// The number the last numbered High Priority packet carried (0 before the first).
    pub fn hp_last_number(&self) -> u32 {
        match self.hp_next {
            1 => 0,
            n => n.wrapping_sub(1),
        }
    }

    /// For tests of B11.6a on a live target: send the High Priority packet in force again under
    /// the number `n`, as a reordered or duplicated copy would arrive. It carries the state in
    /// force, PTT included, so it can never make a TX request that the session has not made.
    pub fn resend_hp_as(&mut self, n: u32) -> io::Result<()> {
        self.send_hp_numbered(n)
    }

    /// Set-up phase and run (B5.1 steps 3 to 5): General, DDC-specific, DUC-specific, then the
    /// High Priority packet with run set.
    pub fn start(&mut self, setup: Setup) -> io::Result<()> {
        self.hw_timer = setup.hw_timer;
        // A new session numbers its High Priority packets from 1 again (B11.6a).
        self.hp_next = 1;
        self.cleared_until = None;
        // What came after the last stop's bound and is still in the socket: a stream packet there
        // is late (0132) and not the new session's; register packets there are the old session's.
        if self.stopped_at.is_some() {
            for _ in 0..1024 {
                let Some(i) = self.waiting()? else { break };
                if let Some(p) = stream_port(&i) {
                    self.late_after_stop(p);
                }
            }
            self.stopped_at = None;
        }
        self.drained.clear();
        self.ddc_seq = super::ddcseq::Tracker::default();
        // The registers of an earlier session are not this one's: its TX_ARM_TOKEN is void (the
        // radio issues a new one at every session end; an arm with the old one gets BAD_TOKEN).
        self.registers.clear();
        self.send(port::GENERAL, |s| packets::general(s, setup.hw_timer, false))?;
        self.send(port::DDC_SPECIFIC, |s| packets::ddc_specific(s, setup.ddc0_rate.is_some(), setup.ddc0_rate.unwrap_or(48)))?;
        self.send(port::DUC_SPECIFIC, packets::duc_specific)?;
        // [P2] orders nothing between ports (B8.4): give the set-up packets time to be taken
        // before the run bit, so that they count for the session (B5.1a).
        std::thread::sleep(self.setup_gap);
        // The attenuator asked before the start goes with the run bit (set_att0).
        self.hp = HighPriority { run: true, ptt: false, ddc0: packets::phase_word(setup.ddc0_hz), duc0: 0, drive: 0, att0: self.hp.att0 };
        self.running = true;
        self.send_hp()
    }

    /// Change the DDC0 rate (a DDC-specific packet, B6.5) or disable DDC0 with None.
    pub fn set_ddc0_rate(&mut self, rate: Option<u16>) -> io::Result<()> {
        self.send(port::DDC_SPECIFIC, |s| packets::ddc_specific(s, rate.is_some(), rate.unwrap_or(48)))
    }

    /// Tune DDC0 (High Priority bytes 9-12, B6.8).
    pub fn set_ddc0_hz(&mut self, hz: u64) -> io::Result<()> {
        self.hp.ddc0 = packets::phase_word(hz);
        self.send_hp()
    }

    /// Stop the session (B5.4): run clear. The stop packet carries the state in force (DDC0 and
    /// DUC0 words, drive, attenuator) with PTT clear, never defaults, and takes the next High
    /// Priority number (B11.6a). The radio applies none of its other fields (0108); sending the
    /// state in force keeps the packet honest for any reader of it, and a radio from before 0108
    /// still finds the state this host ran with at a restart.
    ///
    /// The radio may go on sending stream packets for up to 100 ms after it receives the stop,
    /// and they take up to 10 ms on the way (B5.4, 0132). `stop` reads them until `STOP_BOUND`
    /// after the stop and drops them without a word (`after_stop.quiet`): no error, nothing
    /// handed on, nothing counted as lost. Register packets read meanwhile are kept for `recv`.
    /// A stream packet read later (by `recv`, or still waiting at the next `start`) is a radio
    /// fault (`after_stop.late`, logged).
    pub fn stop(&mut self) -> io::Result<()> {
        // Taken over: the session is the other host's now, and a run-clear packet would take it.
        if self.taken_over {
            return Ok(());
        }
        self.hp.run = false;
        self.hp.ptt = false;
        self.keying = false;
        self.running = false;
        self.send_hp()?;
        self.stopped_at = Some(self.last_cc);
        self.after_stop = AfterStop::default();
        let until = self.last_cc + STOP_BOUND;
        let mut buf = std::mem::take(&mut self.buf);
        let r = loop {
            match recv_from_radio(&self.sock, self.radio, until, &mut buf) {
                Ok(Some(i)) if stream_port(&i).is_some() => self.after_stop.quiet += 1,
                Ok(Some(i)) => match self.take(i) {
                    Ok(i) => self.drained.push_back(i),
                    Err(e) => break Err(e),
                },
                Ok(None) => break Ok(()),
                Err(e) => break Err(e),
            }
        };
        self.buf = buf;
        r
    }

    /// Step attenuator ADC0 in dB (High Priority byte 1443; 0101): sent at once while
    /// running, else with the run bit of `start`.
    pub fn set_att0(&mut self, db: u8) -> io::Result<()> {
        self.hp.att0 = db;
        if self.running { self.send_hp() } else { Ok(()) }
    }

    /// Set the DUC0 frequency and drive level (High Priority bytes 329-332 and 345). This
    /// keys nothing (B10.1).
    pub fn set_tx(&mut self, duc_hz: u64, drive: u8) -> io::Result<()> {
        self.hp.duc0 = packets::duc_word(duc_hz, &self.tx_ranges);
        self.hp.drive = drive;
        self.send_hp()
    }

    /// End a key: PTT clear at once, then PA enable clear (General byte 58, B10.10).
    fn unkey(&mut self) -> io::Result<()> {
        self.hp.ptt = false;
        let r = self.send_hp();
        self.keying = false;
        // PA enable is cleared only once the PTT release has surely taken effect: the radio's
        // unkey waits up to t_rf_off (at most 97.75 ms, B10.5; 0153) for RF gone, and PA enable
        // cleared while it still counts as keyed is an unkey of its own (reason 7, B10.10),
        // which would read as the radio ending the key. The release goes out again first, as
        // the two packets travel on different ports and may arrive in either order.
        std::thread::sleep(PA_OFF_AFTER_UNKEY);
        let r = r.and(self.send_hp());
        let hw = self.hw_timer;
        let g = self.send(port::GENERAL, |s| packets::general(s, hw, false));
        r.and(g)
    }

    /// Transmit a carrier for `c.duration` (capped at `MAX_KEY`, or `MAX_ZERO_IQ_KEY` for
    /// amplitude 0): PA enable, the I&Q stream
    /// started before the PTT edge (B10.5, B10.7), PTT, the stream paced at 1.25 ms a packet
    /// with a High Priority packet every `keepalive`, then the unkey. `each` sees every
    /// datagram from the radio meanwhile. Returns how long PTT was set.
    pub fn key_carrier(&mut self, _permit: &KeyPermit, c: &Carrier, each: &mut dyn FnMut(&Incoming)) -> io::Result<Duration> {
        let duration = c.duration.min(if c.amplitude == 0.0 { MAX_ZERO_IQ_KEY } else { MAX_KEY });
        let amp = (c.amplitude.clamp(0.0, 1.0) * 8_388_607.0) as i32;
        self.hp.duc0 = packets::duc_word(c.duc_hz, &self.tx_ranges);
        self.hp.drive = c.drive;
        self.keying = true;
        let r = self.key_inner(duration, amp, c.signal, each);
        let u = self.release(each);
        let keyed = r?;
        u?;
        Ok(keyed)
    }

    /// When the PTT edge of the latest key went out: the key's status words are timed from it.
    pub fn ptt_edge(&self) -> Option<Instant> {
        self.ptt_edge
    }

    /// The unkey of `key_carrier`: PTT released, the session kept going (keepalives, which
    /// repeat the release, and every datagram to `each`) for `PA_OFF_AFTER_UNKEY`, then PA
    /// enable cleared (see `unkey`).
    fn release(&mut self, each: &mut dyn FnMut(&Incoming)) -> io::Result<()> {
        self.hp.ptt = false;
        let r = self.send_hp();
        self.keying = false;
        let r = r.and_then(|_| self.pump(Instant::now() + PA_OFF_AFTER_UNKEY, each));
        let hw = self.hw_timer;
        let g = self.send(port::GENERAL, |s| packets::general(s, hw, false));
        r.and(g)
    }

    fn key_inner(&mut self, duration: Duration, amp: i32, signal: Signal, each: &mut dyn FnMut(&Incoming)) -> io::Result<Duration> {
        // The sample count of the key, so that a two-tone signal is continuous across packets.
        let mut n: u64 = 0;
        let block = |n: &mut u64| {
            let v = packets::signal_samples(signal, amp, *n, packets::DUC_SAMPLES);
            *n += packets::DUC_SAMPLES as u64;
            v
        };
        // B11.6a, unnumbered mode and before numbered mode engages: a 0->1 edge less than 10 ms
        // after the arm confirmation, or after the last packet with PTT 1, is ignored and not
        // latched, so the whole key would be lost. Keep the session alive until EDGE_GAP past
        // both (tb's bench waits 30 ms; the radio accepts 11 ms or more).
        if let Some(t) = self.arm_at.into_iter().chain(self.last_ptt_at).max() {
            self.pump(t + EDGE_GAP, each)?;
        }
        let hw = self.hw_timer;
        self.send(port::GENERAL, |s| packets::general(s, hw, true))?;
        // Prime the FIFO with 10 ms of I&Q, then the edge (B10.5: start with or before PTT).
        for _ in 0..8 {
            let b = block(&mut n);
            self.send(port::DUC_IQ, |s| packets::duc_iq_samples(s, &b))?;
        }
        self.hp.ptt = true;
        self.send_hp()?;
        self.keyed_copy = Some((self.hp, if self.hp_numbered { self.hp_last_number() } else { 0 }));
        let t0 = Instant::now();
        self.ptt_edge = Some(t0);
        let period = Duration::from_micros(1_250);
        let mut next = t0;
        let mut buf = std::mem::take(&mut self.buf);
        let r = (|| {
            while t0.elapsed() < duration {
                if Instant::now() >= next {
                    let b = block(&mut n);
                    self.send(port::DUC_IQ, |s| packets::duc_iq_samples(s, &b))?;
                    next += period;
                }
                if Instant::now() >= self.last_cc + self.keepalive {
                    self.send_hp()?;
                }
                if let Some(i) = recv_from_radio(&self.sock, self.radio, next.max(Instant::now() + Duration::from_micros(200)), &mut buf)? {
                    if let Incoming::Registers(pairs) = &i {
                        self.registers.extend(pairs.iter().copied());
                    }
                    each(&i);
                }
            }
            Ok(t0.elapsed())
        })();
        self.buf = buf;
        r
    }

    /// Write registers as the owner (B8.4). The answers come in through `recv`.
    pub fn write_registers(&mut self, pairs: &[(u16, u32)]) -> io::Result<()> {
        self.send(port::REGISTERS, |s| packets::registers(s, pairs))
    }

    /// Next datagram from the radio until `until`, sending the keepalive while running.
    /// Register values are also kept in `registers`. When the keepalive falls due, what is already
    /// waiting is taken first, bounded (`DRAIN_MAX` datagrams or `DRAIN_TIME`): a takeover notice
    /// among them is seen before ctl sends again, or the keepalive would take the session back
    /// once. Then the keepalive goes out in any case: with DDC0 streaming the socket is never
    /// empty, and waiting for that would let the radio's 1 s watchdog end the session (B5.6).
    pub fn recv(&mut self, until: Instant) -> io::Result<Option<Incoming>> {
        loop {
            let now = Instant::now();
            if self.running && now >= self.last_cc + self.keepalive {
                let end = now + DRAIN_TIME;
                for _ in 0..DRAIN_MAX {
                    let Some(i) = self.waiting()? else { break };
                    let i = self.take(i)?;
                    self.drained.push_back(i);
                    if Instant::now() >= end {
                        break;
                    }
                }
                self.send_hp()?;
            }
            if let Some(i) = self.drained.pop_front() {
                return Ok(Some(i));
            }
            if now >= until {
                return Ok(None);
            }
            let step = if self.running { (self.last_cc + self.keepalive).min(until) } else { until };
            let mut buf = std::mem::take(&mut self.buf);
            let r = recv_from_radio(&self.sock, self.radio, step, &mut buf);
            self.buf = buf;
            if let Some(i) = r? {
                // After the stop's bound, a stream packet is a radio fault (0132), not data.
                if !self.running
                    && self.stopped_at.is_some()
                    && let Some(p) = stream_port(&i)
                {
                    self.late_after_stop(p);
                    continue;
                }
                return self.take(i).map(Some);
            }
        }
    }

    /// A datagram from the radio already in the socket, without waiting.
    fn waiting(&mut self) -> io::Result<Option<Incoming>> {
        self.sock.set_nonblocking(true)?;
        let mut buf = std::mem::take(&mut self.buf);
        let r = loop {
            match self.sock.recv_from(&mut buf) {
                Ok((n, from)) => match self.radio.port_of(from) {
                    Some(p) => break Ok(Some(classify(p, &buf[..n]))),
                    None => continue,
                },
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break Ok(None),
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
                Err(e) => break Err(e),
            }
        };
        self.buf = buf;
        self.sock.set_nonblocking(false)?;
        r
    }

    /// What every datagram goes through: register values kept, the takeover check, and the DDC0
    /// sequence and status flags counted (`ddc_seq`).
    fn take(&mut self, i: Incoming) -> io::Result<Incoming> {
        match &i {
            Incoming::Ddc(d) => {
                self.ddc_seq.ddc(d.seq);
            }
            Incoming::HpStatus(h) => self.ddc_seq.status(h),
            _ => {}
        }
        if let Incoming::Registers(pairs) = &i {
            self.registers.extend(pairs.iter().copied());
            // fw/v2's notice to the old owner: TX_ARM_STATE alone, drop reason 4. Its value need
            // not change (the generation changes only on an arm), so the notice itself is the
            // candidate; IDENTIFY confirms it.
            if let [(regs::TX_ARM_STATE, v)] = pairs[..]
                && self.running
                && (v >> 16) as u8 == DROP_TAKEOVER
                && self.cleared_until.is_none_or(|t| Instant::now() >= t)
                && self.arm_asked_at.is_none_or(|t| t.elapsed() >= ARM_ANSWER)
            {
                if self.owned_by_another() {
                    // Stop sending, or the keepalive would take the session back.
                    self.running = false;
                    self.keying = false;
                    self.taken_over = true;
                    return Err(io::Error::new(io::ErrorKind::ConnectionAborted, TAKEN_OVER));
                }
                // Still ours: the copies of the same notice are not asked again.
                self.cleared_until = Some(Instant::now() + Duration::from_secs(1));
            }
        }
        Ok(i)
    }

    /// Keep the session going until `until`, handing every datagram to `each`.
    pub fn pump(&mut self, until: Instant, each: &mut dyn FnMut(&Incoming)) -> io::Result<()> {
        while let Some(i) = self.recv(until)? {
            each(&i);
        }
        Ok(())
    }

    /// Wait until `addr` has a value for which `done` holds, or `until` passes.
    pub fn wait_register(&mut self, addr: u16, until: Instant, done: &dyn Fn(u32) -> bool) -> io::Result<Option<u32>> {
        if let Some(v) = self.registers.get(&addr).copied().filter(|v| done(*v)) {
            return Ok(Some(v));
        }
        while let Some(i) = self.recv(until)? {
            if let Incoming::Registers(pairs) = i
                && let Some(v) = pairs.iter().rev().find(|(a, _)| *a == addr).map(|p| p.1)
                && done(v)
            {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }

    /// The arm handshake (B10.2): declare the TX mode class, take the token pushed at session
    /// start, write `token XOR ARM_MAGIC` to `TX_ARM`, and wait for `TX_ARM_STATE`. An arm
    /// alone keys nothing (B10.2 item 4).
    pub fn arm(&mut self, mode_class: u32, wait: Duration) -> io::Result<ArmResult> {
        let end = Instant::now() + wait;
        // The session is up once the radio pushes TX_ARM_TOKEN (B10.2 item 1). A register write
        // before that can overtake the run bit on its way (another port, nothing orders them)
        // and be refused as NOT_OWNER (B8.5), so the writes wait for the token.
        let Some(token) = self.wait_register(regs::TX_ARM_TOKEN, end, &|t| t != 0)? else {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "no TX_ARM_TOKEN from the radio (B10.2 item 1)"));
        };
        // The class must be in force before the arm (B10.2 item 3: else NO_MODE_CLASS). A value
        // is in force when its answer is sent, and a host that needs it so waits for that answer;
        // a write without an answer may be repeated after 100 ms (B8.4).
        self.registers.remove(&regs::TX_MODE_CLASS);
        let mut confirmed = false;
        while !confirmed && Instant::now() < end {
            self.write_registers(&[(regs::TX_MODE_CLASS, mode_class)])?;
            let round = (Instant::now() + Duration::from_millis(150)).min(end);
            confirmed = self.wait_register(regs::TX_MODE_CLASS, round, &|v| v == mode_class)?.is_some();
        }
        if !confirmed {
            return Err(io::Error::new(io::ErrorKind::TimedOut, format!("TX_MODE_CLASS {mode_class} not confirmed by the radio (B8.4)")));
        }
        let generation = self.registers.get(&regs::TX_ARM_STATE).map(|s| s >> 24);
        self.arm_asked_at = Some(Instant::now());
        self.write_registers(&[(regs::TX_ARM, token ^ regs::ARM_MAGIC)])?;
        // The arm took effect when TX_ARM_STATE reads armed with a new generation (B10.2 item
        // 4). Any other TX_ARM_STATE may be a push that was already on its way (session start,
        // another change), so it is only taken once no newer one follows within SETTLE; the
        // answer to the write comes within 5 ms (B8.4).
        const SETTLE: Duration = Duration::from_millis(200);
        let new_arm = |v: u32| v & 0xF == 1 && generation != Some(v >> 24);
        let mut last = None;
        let mut until = end;
        while let Some(i) = self.recv(until)? {
            let Incoming::Registers(pairs) = i else { continue };
            for &(_, v) in pairs.iter().filter(|p| p.0 == regs::TX_ARM_STATE) {
                if new_arm(v) {
                    self.arm_at = Some(Instant::now());
                    return Ok(ArmResult { armed: true, state: v });
                }
                last = Some(v);
                until = (Instant::now() + SETTLE).min(end);
            }
        }
        match last {
            Some(state) => Ok(ArmResult { armed: false, state }),
            None => Err(io::Error::new(io::ErrorKind::TimedOut, "no TX_ARM_STATE after the arm write (B8.4)")),
        }
    }

    /// Read read-only registers inside the session (B8.4a): write them and take the answers,
    /// keeping the session alive meanwhile. Writable registers are refused. A record field at or
    /// beyond the record's `cap_length` (register 2, once the session holds it) counts as absent
    /// (B4.8): it is not asked, and not in the answer.
    pub fn read_ro(&mut self, addrs: &[u16], wait: Duration) -> io::Result<BTreeMap<u16, u32>> {
        if let Some(a) = addrs.iter().find(|a| !regs::is_read_only(**a)) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("0x{a:04x} is not a read-only register; reading it would write it")));
        }
        let len = self.registers.get(&regs::CAP_LENGTH).copied();
        let addrs: Vec<u16> = addrs.iter().copied().filter(|a| !regs::beyond_record(*a, len)).collect();
        if addrs.is_empty() {
            return Ok(BTreeMap::new());
        }
        let addrs = &addrs[..];
        let end = Instant::now() + wait;
        let mut got = BTreeMap::new();
        while Instant::now() < end {
            let missing: Vec<(u16, u32)> = addrs.iter().filter(|a| !got.contains_key(*a)).map(|a| (*a, 0)).collect();
            if missing.is_empty() {
                break;
            }
            self.write_registers(&missing)?;
            let round = (Instant::now() + Duration::from_millis(150)).min(end);
            while let Some(i) = self.recv(round)? {
                if let Incoming::Registers(pairs) = i {
                    got.extend(pairs.into_iter().filter(|(a, _)| addrs.contains(a)));
                }
            }
        }
        Ok(got)
    }

    /// Write one writable register as the owner and wait for its answer (B8.4): the value in
    /// force, and the reject reason if a `WRITE_STATUS` for this address follows. The write waits
    /// for the `TX_ARM_TOKEN` push first, so that it cannot overtake the run bit and be refused as
    /// `NOT_OWNER` (as `arm`). A write without an answer or a refusal is repeated every 150 ms
    /// (B8.4 allows it after 100 ms). Read-only registers are refused: use `read_ro`.
    pub fn write_answered(&mut self, addr: u16, value: u32, wait: Duration) -> io::Result<WriteAnswer> {
        if regs::is_read_only(addr) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("0x{addr:04x} is read-only")));
        }
        let end = Instant::now() + wait;
        if self.wait_register(regs::TX_ARM_TOKEN, end, &|t| t != 0)?.is_none() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "no TX_ARM_TOKEN from the radio: the session is not up (B10.2 item 1)"));
        }
        let mut answer = WriteAnswer::default();
        while answer.value.is_none() && answer.reject.is_none() && Instant::now() < end {
            self.write_registers(&[(addr, value)])?;
            let round = (Instant::now() + Duration::from_millis(150)).min(end);
            // The answer and a WRITE_STATUS may come in one packet or in two (B8.4): after the
            // answer, wait a little for the status.
            let mut until = round;
            while let Some(i) = self.recv(until)? {
                let Incoming::Registers(pairs) = i else { continue };
                for (a, v) in pairs {
                    if a == addr && answer.value.is_none() {
                        answer.value = Some(v);
                        until = (Instant::now() + Duration::from_millis(50)).min(end);
                    } else if a == regs::WRITE_STATUS && (v >> 16) as u16 == addr {
                        // A refusal may come without the pair (UNKNOWN_ADDRESS): it ends the wait
                        // too, after a little more for the pair.
                        answer.reject = Some(v as u8);
                        until = until.min((Instant::now() + Duration::from_millis(50)).min(end));
                    }
                }
            }
        }
        Ok(answer)
    }

    /// Disarm (B10.2 item 2: 0 disarms).
    pub fn disarm(&mut self) -> io::Result<()> {
        self.arm_asked_at = Some(Instant::now());
        self.write_registers(&[(regs::TX_ARM, 0)])
    }
}

/// Test-only (cargo feature `live-tests`, debug builds, never the binary): stale copies of a
/// keyed packet, to show on a loopback target that a reorder does not key (B11.6a).
#[cfg(feature = "live-tests")]
impl Session {
    /// Send again, after the unkey, the first keyed High Priority packet of the last key under
    /// its own number: a reordered copy carrying PTT 1. It is refused unless all of these hold:
    /// - the target is a loopback address (a reference model or emulator, never a radio);
    /// - the session numbers its packets, and the copy's number is older than the last one
    ///   sent, so a conforming radio in numbered mode must discard it;
    /// - the key has ended.
    ///
    /// Returns the number the copy carried.
    pub fn send_stale_keyed_copy(&mut self) -> io::Result<u32> {
        let refuse = |why: &str| Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("stale keyed copy refused: {why}")));
        if !self.radio.ip.is_loopback() {
            return refuse("the target is not a loopback address");
        }
        if !self.hp_numbered {
            return refuse("the session sends unnumbered packets");
        }
        if self.keying {
            return refuse("the key has not ended");
        }
        let Some((hp, n)) = self.keyed_copy else {
            return refuse("no key in this session");
        };
        let behind = self.hp_last_number().wrapping_sub(n);
        if n == 0 || behind == 0 || behind >= 1 << 31 {
            return refuse("its number is not older than the last one sent");
        }
        self.sock.send_to(&packets::high_priority(n, &hp), self.radio.addr(port::HIGH_PRIORITY))?;
        Ok(n)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.keying {
            let _ = self.unkey();
        }
        if self.running {
            let _ = self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_priority_numbers_start_at_1_and_skip_0_at_the_wrap() {
        let mut next = 1;
        assert_eq!((next_hp_number(&mut next), next_hp_number(&mut next)), (1, 2));
        let mut next = 0xFFFF_FFFE;
        let seq: Vec<u32> = (0..4).map(|_| next_hp_number(&mut next)).collect();
        assert_eq!(seq, vec![0xFFFF_FFFE, 0xFFFF_FFFF, 1, 2], "after 0xFFFFFFFF comes 1 (B11.6a)");
    }

    /// A radio on loopback: its DDC0 port, and its High Priority port at the same offset, which
    /// takes the stop.
    fn radio_ports() -> (Radio, UdpSocket, UdpSocket) {
        for _ in 0..100 {
            let ddc = UdpSocket::bind("127.0.0.1:0").unwrap();
            let offset = ddc.local_addr().unwrap().port().wrapping_sub(port::DDC0_IQ);
            if let Ok(hp) = UdpSocket::bind(("127.0.0.1", port::HIGH_PRIORITY.wrapping_add(offset))) {
                return (Radio { ip: IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), offset }, ddc, hp);
            }
        }
        panic!("no free port pair");
    }

    /// A DDC0 packet with no samples (B6.4): number, 24 bits, count 0.
    fn ddc0(seq: u32) -> Vec<u8> {
        let mut p = vec![0u8; 16];
        p[0..4].copy_from_slice(&seq.to_be_bytes());
        p[12..14].copy_from_slice(&24u16.to_be_bytes());
        p
    }

    /// The radio side: wait for the stop on the High Priority port, then send one DDC0 packet
    /// at each of `after` (from the stop's receipt).
    fn stream_after_stop(hp: UdpSocket, ddc: UdpSocket, to: SocketAddr, after: &'static [u64]) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            hp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut b = [0u8; 2048];
            let (n, _) = hp.recv_from(&mut b).unwrap();
            assert_eq!(b[4] & 1, 0, "the stop: run clear ({n} bytes)");
            let t0 = Instant::now();
            for (i, ms) in after.iter().enumerate() {
                if let Some(d) = (t0 + Duration::from_millis(*ms)).checked_duration_since(Instant::now()) {
                    std::thread::sleep(d);
                }
                ddc.send_to(&ddc0(1000 + i as u32), to).unwrap();
            }
        })
    }

    /// 0132: a stream packet 50 ms after the stop is within the bound (100 ms, 10 ms on the way)
    /// and dropped without a word; one 150 ms after it is a radio fault, logged and counted.
    /// Neither is handed on, so neither can count as a loss or a gap, and neither is an error.
    #[test]
    fn stream_packets_after_the_stop_50_ms_quiet_150_ms_a_radio_fault() {
        let (radio, ddc, hp) = radio_ports();
        let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), radio);
        let radio_side = stream_after_stop(hp, ddc, s.local_addr().unwrap(), &[50, 150]);
        let t = Instant::now();
        s.stop().expect("the stop and the packet 50 ms after it: no error");
        assert!(t.elapsed() >= STOP_BOUND, "stop reads until the bound");
        assert_eq!(s.after_stop, AfterStop { quiet: 1, late: 0, first_late: None });
        assert!(s.drained.is_empty(), "nothing handed on");

        assert_eq!(s.recv(Instant::now() + Duration::from_millis(300)).unwrap(), None, "the late packet is not data");
        radio_side.join().unwrap();
        assert_eq!((s.after_stop.quiet, s.after_stop.late), (1, 1));
        let (p, after) = s.after_stop.first_late.unwrap();
        assert_eq!(p, port::DDC0_IQ);
        assert!(after > STOP_BOUND, "logged as late: {after:?}");
    }

    /// Radio ports on loopback at one offset, bound in the order asked.
    fn bind_ports(ports: &[u16]) -> (Radio, Vec<UdpSocket>) {
        'next: for _ in 0..100 {
            let first = UdpSocket::bind("127.0.0.1:0").unwrap();
            let offset = first.local_addr().unwrap().port().wrapping_sub(ports[0]);
            let mut socks = vec![first];
            for p in &ports[1..] {
                match UdpSocket::bind(("127.0.0.1", p.wrapping_add(offset))) {
                    Ok(s) => socks.push(s),
                    Err(_) => continue 'next,
                }
            }
            return (Radio { ip: IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), offset }, socks);
        }
        panic!("no free port set");
    }

    /// A High Priority status packet (B9.2) with byte 30 as given.
    fn hp_status(seq: u32, fifo_flags: u8) -> Vec<u8> {
        let mut p = vec![0u8; 60];
        p[0..4].copy_from_slice(&seq.to_be_bytes());
        p[30] = fifo_flags;
        p
    }

    /// measure rx, rxlevel and p2 session (0130): the session counts every DDC0 packet and
    /// status flag it hands on, and puts its unintended loss beside `GET_STATS` `rx_lost` read
    /// before the start and after the stop.
    #[test]
    fn the_sessions_unintended_loss_against_rx_lost() {
        let (radio, socks) = bind_ports(&[port::DDC0_IQ, port::HP_STATUS, port::HIGH_PRIORITY, 7251]);
        let [ddc, status, _hp, mgmt]: [UdpSocket; 4] = socks.try_into().unwrap();
        // The management port: GET_STATS answers rx_lost 10, then 13.
        let answers = std::thread::spawn(move || {
            mgmt.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut b = [0u8; 2048];
            for rx_lost in [10u64, 13] {
                let (_, from) = mgmt.recv_from(&mut b).unwrap();
                let id = u32::from_be_bytes(b[8..12].try_into().unwrap());
                let command = u16::from_be_bytes(b[12..14].try_into().unwrap());
                let mut stats = [0u8; 64];
                let n = g7250_proto::mgmt::payload::stat(&mut stats, 0, b"rx_lost", rx_lost).unwrap();
                let mut out = [0u8; 256];
                let len = g7250_proto::mgmt::build_reply(&mut out, id, command, g7250_proto::mgmt::Status::Ok, &stats[..n]).unwrap();
                mgmt.send_to(&out[..len], from).unwrap();
            }
        });
        let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), radio);
        s.setup_gap = Duration::ZERO;
        let before = s.rx_lost();
        assert_eq!(before, Some(10));
        s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 7_100_000 }).unwrap();
        let to = s.local_addr().unwrap();
        // Packets 0 and 1, a retune skip of 2 (status clear), then 3 packets lost with bit 0.
        ddc.send_to(&ddc0(0), to).unwrap();
        ddc.send_to(&ddc0(1), to).unwrap();
        ddc.send_to(&ddc0(4), to).unwrap();
        status.send_to(&hp_status(0, 0), to).unwrap();
        ddc.send_to(&ddc0(8), to).unwrap();
        status.send_to(&hp_status(1, 1), to).unwrap();
        ddc.send_to(&ddc0(9), to).unwrap();
        status.send_to(&hp_status(2, 0), to).unwrap();
        s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {}).unwrap();
        s.stop().unwrap();
        assert_eq!((s.ddc_seq.planned_gaps, s.ddc_seq.planned_skipped), (1, 2));
        assert_eq!((s.ddc_seq.unintended_gaps, s.ddc_seq.unintended_lost), (1, 3));
        assert_eq!(s.rx_lost_line(before), "unintended DDC0 loss: 3 packets here, GET_STATS rx_lost +3 on the radio: agree");
        answers.join().unwrap();
    }

    /// A late stream packet still in the socket at the next start is the old session's: counted
    /// as a radio fault there, and never handed to the new session.
    #[test]
    fn a_late_stream_packet_waiting_at_the_next_start_is_not_the_new_sessions() {
        let (radio, ddc, hp) = radio_ports();
        let mut s = Session::new(UdpSocket::bind("127.0.0.1:0").unwrap(), radio);
        s.setup_gap = Duration::ZERO;
        let radio_side = stream_after_stop(hp, ddc, s.local_addr().unwrap(), &[150]);
        s.stop().unwrap();
        radio_side.join().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        s.start(Setup { hw_timer: true, ddc0_rate: Some(48), ddc0_hz: 7_100_000 }).unwrap();
        assert_eq!((s.after_stop.quiet, s.after_stop.late), (0, 1));
        assert_eq!(s.after_stop.first_late.map(|l| l.0), Some(port::DDC0_IQ));
        assert!(s.drained.is_empty() && s.stopped_at.is_none());
        s.running = false;
    }
}
