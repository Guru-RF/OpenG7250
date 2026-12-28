// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! G7250-P2 session, ownership and watchdog (spec B5; A2.2-A2.4; 0007 sub-decisions 2, 3).
//!
//! C&C packets are General (port 1024, byte 4 = 0x00, at least 60 bytes), DDC-specific (1025,
//! 1444), DUC-specific (1026, 60) and High Priority (1027, 1444) (B5.6; B11.3). The session
//! starts with the run bit (High Priority byte 4 bit [0]) while none runs; the owner is the
//! source IP address and UDP port (B5.5). Memory-mapped packets are not C&C (B4.5, B5.6).

pub type Addr = ([u8; 4], u16);

/// Which C&C packet.
use g7250_safety::cw::{Clamped, DucSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CnC {
    General,
    DdcSpecific,
    DucSpecific,
    HighPriority,
}

/// The receiving port of each C&C kind, in the order of `CnC` (B2.4a): General on 1024,
/// DDC-specific on 1025, DUC-specific on 1026, High Priority on 1027. Also the index of the
/// kind's `drop_<port>` in Table M-6 (`Stats::drop_port`).
pub const CNC_PORTS: [u16; 4] = [1024, 1025, 1026, 1027];

/// B5.8: on a link below 100 Mbit/s every High Priority packet with the run bit set, and every
/// `CAP_REQUEST`, is answered with one register packet holding `LINK_STATUS` (refusal reason 1)
/// and `STREAM_STATUS` (reason 8), to the sender. The two kinds share the limits: at most once
/// per 100 ms per source IP address and port, and 10 per second in total (0020 §20; 0022 §73
/// item 7). A `CAP_REQUEST` is in addition answered with the record, under B4.4's own limits.
/// (Which reason each stream byte carries on a slow link is 0110's.)
pub struct SlowLinkAnswer {
    last: g7250_proto::ratelimit::Spaced<8>,
    total: g7250_proto::ratelimit::RateLimit<1>,
}

impl Default for SlowLinkAnswer {
    fn default() -> Self {
        Self::new()
    }
}

impl SlowLinkAnswer {
    pub const MIN_MS: u64 = 100;
    pub const PER_SECOND: u16 = 10;
    /// `STREAM_STATUS` on a slow link (0110: the radio-wide order 10, 8, 9): every stream
    /// byte reads 8, not running, whatever the run bit (Table B8-3; B5.8).
    pub const STREAM_STATUS: u32 = crate::stream::register(8, 8, 8, 8);

    pub const fn new() -> Self {
        SlowLinkAnswer { last: g7250_proto::ratelimit::Spaced::new(), total: g7250_proto::ratelimit::RateLimit::new(u16::MAX, Self::PER_SECOND) }
    }

    /// A run request or a `CAP_REQUEST` from `from` at `now` on a slow link: the pairs to send to
    /// it, or `None` when a limit holds them back.
    pub fn answer(&mut self, from: Addr, now: u64, link_status: u32) -> Option<[(u16, u32); 2]> {
        (self.last.allow(from.0, from.1, now, Self::MIN_MS) && self.total.allow([0; 4], 0, now))
            .then_some([(crate::regmap::addr::LINK_STATUS, link_status), (crate::regmap::addr::STREAM_STATUS, Self::STREAM_STATUS)])
    }
}

/// The ports B11.15 confines to the radio's own subnet, in the order of their `drop_<port>`
/// (Table M-6): the C&C ports, then DUC I&Q on 1029 and the register packets on 7250. Discovery and
/// Set IP on 1024 are not C&C packets and keep their own rules (B3.2, B3.9).
pub const SUBNET_PORTS: [u16; 6] = [1024, 1025, 1026, 1027, 1029, 7250];
/// `OwnSubnet` index of DUC I&Q (1029) and of the register packets (7250).
pub const SUBNET_1029: usize = 4;
pub const SUBNET_7250: usize = 5;

/// B11.15: a C&C, DUC I&Q or register packet whose source is outside the radio's own subnet
/// (the address and netmask in force: A1.6 C-1 static, or the DHCP lease or the link-local
/// address in use) is discarded whole (B11.1) before anything sees it: no session, no takeover,
/// no set-up kept, no register answer. The board sets the subnet at the start of every pass and
/// asks `admit` first at each of P2's entry points. Until it is set the mask is unusable and
/// nothing is taken (fail closed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnSubnet {
    ip: [u8; 4],
    mask: [u8; 4],
    /// Discarded per port, in the order of [`SUBNET_PORTS`].
    pub outside: [u64; 6],
}

impl OwnSubnet {
    pub const fn new() -> Self {
        OwnSubnet { ip: [0; 4], mask: [0; 4], outside: [0; 6] }
    }

    /// The address and netmask in force.
    pub fn set(&mut self, ip: [u8; 4], mask: [u8; 4]) {
        (self.ip, self.mask) = (ip, mask);
    }

    /// A packet from `from` on port `SUBNET_PORTS[i]`: true to go on; false to discard it, counted.
    pub fn admit(&mut self, i: usize, from: Addr) -> bool {
        let ok = g7250_proto::netcfg::own_subnet(self.ip, self.mask, from.0);
        if !ok {
            self.outside[i] += 1;
        }
        ok
    }
}

impl CnC {
    /// Minimum payload length (Table B11-1); shorter packets are discarded whole (B11.3).
    pub const fn min_len(self) -> usize {
        match self {
            CnC::General | CnC::DucSpecific => 60,
            CnC::DdcSpecific | CnC::HighPriority => 1444,
        }
    }
}

/// Bytes of a High Priority packet ([P2], 1444 bytes) that this firmware parses from its start:
/// byte 4 (run, PTT), 5 (CWX), 329-332 (DUC0 frequency, A3.9), and up to 345 (drive level,
/// B10.8, for the key sequence). Once P-RF-4 is set, byte 1443 (the step attenuator, 0101) is
/// read alone, at its offset ([`HP_TAIL`]), not the bytes between: a High Priority read then
/// costs one register access more, not 0.55 ms more (B2.3 "High Priority bursts"; 0054; the
/// tripwire of fw re-review N1, done for the emulator keying build's simulated P-RF-4). The net
/// loop zero-fills the rest. The test `byte_1443_is_read_from_the_wire_once_p_rf_4_is_set_0101`
/// checks that read.
pub const HP_BYTES_USED: usize = 346;
/// The one byte of a High Priority packet read past [`HP_BYTES_USED`]: byte 1443 once P-RF-4 is
/// set (0101), else none.
pub const HP_TAIL: Option<usize> = if crate::frontend::P_RF_4.is_some() { Some(1443) } else { None };
/// Bytes of a DDC-specific packet that this firmware parses (7, 18-19, 22; Table B6-2).
pub const DDC_BYTES_USED: usize = 64;

/// The General packet fields this firmware acts on now (Table B7-1; B5.1a item 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct General {
    /// Bytes 31-32: host port for register packets; 0 = the owner's source port (B8.1).
    pub reg_port: u16,
    /// Byte 37 bit [3]: phase word (B3.8).
    pub phase_word: bool,
    /// Byte 37 bits [0], [1]: time stamp, VITA-49 requested (B6.6); bit [2]: VNA mode (Table B7-1).
    pub timestamp: bool,
    pub vita: bool,
    pub vna: bool,
    /// Byte 38 bit [0]: hardware timer (B5.6).
    pub timer: bool,
    /// Byte 39: data format; only 0 (Big-Endian, 3-byte I&Q) is offered (B3.7).
    pub format: u8,
    /// Byte 58 bit [0]: PA enable (B10.10).
    pub pa_enable: bool,
    /// Byte 23 bit [0]: wideband enable for ADC0 (B6.10); other bits are not followed.
    pub wb_enable: bool,
    /// Bytes 24-28: wideband samples per packet (24-25), bits per sample (26), update rate in ms
    /// (27), packets per frame (28), as sent (B6.10).
    pub wb_params: [u8; 5],
    /// A G7250 local port in bytes 5-12, 15-22 or 29-30 that is neither zero nor its default:
    /// not honoured, logged, `LINK_STATUS` bit 17 (B2.3, Table B7-1; 0020 §13).
    pub foreign_port: bool,
    /// The first of those fields that asks for the management port (A1.3: never given away; the
    /// conflict is logged): its first General byte.
    pub mgmt_port_at: Option<u8>,
}

/// The log line of A1.3's conflict: a General packet asks to move a P2 port (General bytes
/// `self.0`, `self.0 + 1`) onto the management port; the management socket stays and the port
/// keeps its default. Within one log entry (72 bytes).
pub struct PortConflict(pub u8);

impl core::fmt::Display for PortConflict {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "P2 port conflict: bytes {}-{} asked for {} (mgmt port), default kept", self.0, self.0 + 1, g7250_proto::mgmt::PORT)
    }
}

/// The G7250 local port fields of the General packet and their defaults (Table B2-1, B7-1).
pub const GENERAL_PORTS: [(usize, u16); 9] =
    [(5, 1025), (7, 1026), (9, 1027), (11, 1025), (15, 1029), (17, 1035), (19, 1026), (21, 1027), (29, 7250)];

impl General {
    pub fn parse(p: &[u8]) -> Self {
        General {
            reg_port: u16::from_be_bytes([p[31], p[32]]),
            phase_word: p[37] & 0x08 != 0,
            timestamp: p[37] & 0x01 != 0,
            vita: p[37] & 0x02 != 0,
            vna: p[37] & 0x04 != 0,
            timer: p[38] & 0x01 != 0,
            format: p[39],
            pa_enable: p[58] & 0x01 != 0,
            wb_enable: p[23] & 0x01 != 0,
            wb_params: [p[24], p[25], p[26], p[27], p[28]],
            foreign_port: GENERAL_PORTS.iter().any(|&(at, def)| {
                let v = u16::from_be_bytes([p[at], p[at + 1]]);
                v != 0 && v != def
            }),
            mgmt_port_at: GENERAL_PORTS.iter().find(|&&(at, _)| u16::from_be_bytes([p[at], p[at + 1]]) == g7250_proto::mgmt::PORT).map(|&(at, _)| at as u8),
        }
    }
}

/// The frequency encoding of the owner's General packet against discovery byte 21 (B3.8): the
/// G7250 reports 1 (phase word), so byte 37 bit [3] clear is a mismatch. `Some(true)` when a
/// mismatch begins, `Some(false)` when a General packet with the matching bit ends it, `None` when
/// nothing changes; each change is logged once (A1.7; 0022 §73 item 12).
pub fn encoding_change(was_mismatch: bool, g: &General) -> Option<bool> {
    let m = !g.phase_word;
    (m != was_mismatch).then_some(m)
}

/// The DDC-specific packet fields for DDC0 (Table B6-2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ddc {
    /// Byte 7 bit [0].
    pub enable: bool,
    /// Bytes 18-19, ksps.
    pub rate_ksps: u16,
    /// Byte 22, bits per sample; 0 is read as 24.
    pub size: u8,
}

impl Ddc {
    pub fn parse(p: &[u8]) -> Self {
        Ddc { enable: p[7] & 1 != 0, rate_ksps: u16::from_be_bytes([p[18], p[19]]), size: p[22] }
    }
}

/// Why a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Run bit cleared by the owner (B5.4): counters back to 0.
    Stop,
    /// No C&C from the owner for 1 s (B5.6).
    Watchdog,
    /// C&C from another host (B5.7); the new owner is in `Event::Started`.
    Takeover,
    /// Link down or below 100 Mbit/s (B5.8).
    LinkDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A session started. `restart`: the same host as the last owner after a stop, watchdog or
    /// link loss, with its RX-side settings carried over (B5.4 item 1). `takeover`: it took the
    /// radio from a running owner (B5.7). `same_host`: the owner of the session that ended last
    /// (by any end, an address change included), so the outgoing sequence counters go on;
    /// otherwise they restart at zero (B2.7; 0022 §83 item 4, §86 item 10).
    Started { owner: Addr, restart: bool, takeover: bool, same_host: bool },
    Ended { owner: Addr, reason: EndReason },
    /// A run bit on a link below 100 Mbit/s: no session; answer with `LINK_STATUS` and
    /// `STREAM_STATUS` (B5.8).
    Refused { from: Addr },
}

impl Event {
    /// B2.7: the session's outgoing counters (1025 status, 1035 DDC0, 7250 to the owner) restart
    /// at zero at a stop, at a takeover and at a start by a host other than the last owner; a
    /// start by the same host continues them, and other ends (watchdog, link, address change)
    /// leave them for the next start to judge. The 7250 counter for non-owners never restarts.
    pub fn restarts_counters(&self) -> bool {
        match *self {
            Event::Ended { reason, .. } => matches!(reason, EndReason::Stop | EndReason::Takeover),
            Event::Started { same_host, .. } => !same_host,
            Event::Refused { .. } => false,
        }
    }
}

/// Packets kept in the set-up phase, per source (B5.1a item 1).
#[derive(Clone, Copy, Debug)]
struct Kept {
    from: Addr,
    heard_ms: u64,
    general: Option<General>,
    ddc: Option<Ddc>,
    /// The last DUC-specific packet, and whether its hang delay was clamped (B10.6).
    duc: Option<(DucSettings, Clamped)>,
}

const KEPT: usize = 4;
/// Watchdog: standby after 1 s without C&C from the owner; tolerance 1000-1100 ms (B5.6).
pub const WATCHDOG_MS: u64 = 1000;

/// How long the High Priority socket waits for the set-up sockets while no session runs, ms
/// (`SetupFirst`).
pub const SETUP_FIRST_MS: u64 = 5;

/// Read order between the P2 receive sockets while no session runs (B5.1a). Each port has its
/// own socket buffer on the CH394, so the order in which the net loop reads the sockets is not
/// the order of arrival. A host that sends General, DDC-specific and DUC-specific packets and
/// then the run bit within a millisecond finds all four waiting in one pass; reading the High
/// Priority socket first would start the session without those set-up packets (on a restart,
/// with the carried-over General whose byte 38 bit [0] is cleared, B5.4: `WATCHDOG_STATE` 0).
/// So, while no session runs, the High Priority socket is read only once the set-up sockets
/// (1024, 1025, 1026) are empty, for at most `SETUP_FIRST_MS` from the first time it waited, so
/// that a stream of set-up packets cannot hold a start back. With a session running the order
/// stays as it is (the owner's High Priority packets come first, 0054).
#[derive(Clone, Copy, Debug, Default)]
pub struct SetupFirst {
    waiting_since: Option<u64>,
}

impl SetupFirst {
    pub const fn new() -> Self {
        SetupFirst { waiting_since: None }
    }

    /// Whether the High Priority socket may be read now. `session`: a session runs;
    /// `setup_pending`: a set-up socket (1024, 1025, 1026) holds a datagram. The board asks
    /// the chip for `setup_pending` only when no session runs.
    pub fn hp_now(&mut self, session: bool, setup_pending: bool, now: u64) -> bool {
        if session || !setup_pending {
            self.waiting_since = None;
            return true;
        }
        let since = *self.waiting_since.get_or_insert(now);
        now.wrapping_sub(since) >= SETUP_FIRST_MS
    }
}

/// Whether a High Priority packet of the running session's owner goes on to the session layer
/// ([`Session::on_cnc`]): not if the order filter of B11.6a discards it. A discarded packet has
/// no effect (B11.1): it feeds no session watchdog, run and stop alike (B5.6), stops nothing,
/// retunes nothing; it goes to the key path alone, which counts it and takes a release from it.
/// A packet too short to hold its number is left to the length check of the session layer.
pub fn hp_reaches_session(order: &g7250_safety::hp_order::HpOrder, p: &[u8]) -> bool {
    match p {
        [a, b, c, d, ..] => !order.discards(u32::from_be_bytes([*a, *b, *c, *d])),
        _ => true,
    }
}

/// The P2 receive sockets the net loop reads in its pass, besides 1024 (B2.4a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum P2Socket {
    /// 1027.
    HighPriority,
    /// 1025.
    DdcSpecific,
    /// 1026.
    DucSpecific,
    /// 1029, DUC I&Q.
    DucIq,
    /// 7250.
    Registers,
}

/// The receive buffer the net loop reads a datagram into: a whole [P2] datagram.
pub const RX_BUF: usize = 1444;
/// Bytes of a DUC I&Q datagram (port 1029) the net loop reads while TX is not armed (B10.7 "DDC0
/// beside a DUC stream" item 3; 0142): the sequence number alone, for the owner check, the gap
/// counter (B11.6) and the counts; the samples are discarded. The chip moves past the rest (board
/// p2.rs duc_header_only, net.rs duc_want).
pub const DUC_DISCARD_BYTES: usize = 4;

impl P2Socket {
    /// The most bytes one datagram of this socket costs over SPI: what the net loop reads of it.
    /// High Priority and DDC-specific: only the bytes the firmware parses (0054). The others: up
    /// to the whole receive buffer, whatever the host sent.
    pub const fn spi_bytes(self) -> usize {
        match self {
            P2Socket::HighPriority => HP_BYTES_USED,
            P2Socket::DdcSpecific => DDC_BYTES_USED,
            P2Socket::DucSpecific | P2Socket::DucIq | P2Socket::Registers => RX_BUF,
        }
    }
}

/// High Priority datagrams read per check of 1027, and DUC I&Q datagrams per pass: what each
/// 4 KB socket holds (two datagrams, Table B2-2; 0053), so that a burst is read within the time
/// two packets take to arrive (T-B5-20).
pub const HP_DUC_PER_PASS: usize = 2;

/// The safety tick (P2::tick_key, then P2::tick_limits: the keyed timeout, the TX time, the hang
/// delay, the relays, the DUC take and the limits of Table A3-2) runs from any check of 1027 once
/// its last run is this old, µs, besides the pass's own tick sites, so the keyed timeout (B10.5,
/// +10 ms) and every reaction of Table A3-2 (10 ms) hold under any load (A3.10; T-A3-81). Emu's
/// proving rerun on 9e0edb2e: keyed beside a DUC stream at 192 a pass lasted 48 to 62 ms, and the
/// tick ran once a pass. With a check at most about 2.4 ms after another, the longest gap is about
/// 5 ms (radio tests/read_bounds.rs Keyed). 2 ms since fw-m4's 1a: the limits take a new reading
/// at every safety tick (telemetry::fresh), and from a threshold crossing to its action is then one
/// tick period and the next tick_limits, at most 6990 us with every step at its maximum in emu's
/// proving job on 3683aa56 (7458 us on 2a89969e; radio tests/stop_bound.rs, refreshed at every rerun
/// on a new head, gate's O1), with margin under A3.10's 10 ms for the radio,
/// whose steps are slower than the emulator's (wait states); T-A3-81 on the radio checks it.
pub const SAFETY_TICK_DUE_US: u64 = 2_000;

/// Whether the safety tick is due at `now_us` from a check, its last run at `last_us`: once
/// [`SAFETY_TICK_DUE_US`] old, and also at a pending unkey's RF-gone time (`gone_due_us`,
/// keyseq::UnkeyRun::gone_due_us) when no tick has run since it came. So RF gone is judged within
/// a check's stretch of `t_rf_off`, not up to a tick period later, and a keyed retune's next key
/// settles inside A3.9a item 3's bound (emu's T-A3-76 on f3857a77: RF gone 0.3 to 2.9 ms past
/// t_rf_off, 304 edges refused at the bound by that much).
pub fn safety_tick_due(now_us: u64, last_us: u64, gone_due_us: Option<u64>) -> bool {
    now_us.saturating_sub(last_us) >= SAFETY_TICK_DUE_US || gone_due_us.is_some_and(|t| now_us >= t && last_us < t)
}

/// The net task's wake for a pending unkey's RF-gone time, as it goes to sleep: now, if that time
/// has passed with no safety tick since it came (it fell in the pass's tail, after its last
/// check), else the time still to come, else none. Before, a time already past was dropped and the
/// task slept to the next status packet or 2 ms tick: emu's T-A3-76 on 0b86cc4f, RF gone and the
/// relay command 1.25 to 2.36 ms past t_rf_off in 140 of 1005 unkeys, against A3.10's t_step
/// (0153 (a)).
pub fn safety_wake_us(now_us: u64, last_us: u64, gone_due_us: Option<u64>) -> Option<u64> {
    match gone_due_us {
        Some(t) if now_us >= t && last_us < t => Some(now_us),
        Some(t) if t > now_us => Some(t),
        _ => None,
    }
}

/// A net task sleep's deadline, us: `due_us` brought forward to the safety wake
/// ([`safety_wake_us`]) and to a key's settle end (`key_due_us`, no sooner than 1 ms from now, as
/// before, so a settle end already past sets no wake at once). The net task's main sleep, its
/// sleep while DHCP holds socket 7 and its receive error pause take it (a management reply's 1 ms
/// wait for its events, bounded at 1 ms, does not: open). Before, the DHCP sleep took 2 ms or the status time only: emu's T-A3-76 on
/// 987f7d80, the two longest of 211 unkeys (1.834 and 1.090 ms past t_rf_off) inside the renewal's
/// borrow of socket 7, the core in WFE at the RF-gone time.
pub fn sleep_bound_us(due_us: u64, now_us: u64, last_us: u64, gone_due_us: Option<u64>, key_due_us: Option<u64>) -> u64 {
    let due = key_due_us.map_or(due_us, |t| due_us.min(t.max(now_us + 1_000)));
    safety_wake_us(now_us, last_us, gone_due_us).map_or(due, |t| due.min(t))
}

/// How long the keyed timeout may wait for a High Priority datagram held unread in port 1027's
/// socket, ms past `KEYED_TIMEOUT` (B10.5; spec c2232be0, gate 349 N1 and gate 350 N1): the
/// timeout counts from the owner's packet's arrival, so before it acts the socket is asked (its
/// received size); a held datagram counts only once read and found to be the owner's, so the
/// timeout waits for that read, at most this long. With the tick's longest gap (about 5 ms) and
/// the stamp's lag (the check that finds the packet, under 1 ms) the unkey still comes within
/// `KEYED_TIMEOUT` + 10 ms of the owner's last arrival, whatever another sender keeps in the socket.
pub const KEYED_TIMEOUT_HELD_MS: u32 = 3;
// The wait, the tick's longest gap (5 ms), the stamp's lag (1 ms) and the ms rounding (1 ms).
const _: () = assert!(KEYED_TIMEOUT_HELD_MS as u64 + 7 <= 10);

/// The keyed timeout in force for one tick, ms: `keyed_timeout_ms`, or [`KEYED_TIMEOUT_HELD_MS`]
/// more while it would act now (keyed, `now_ms` past it from `last_hp_ms`) and port 1027 holds a
/// datagram not yet read (`held`, asked only then: one register read), up to that bound.
/// When a keyed timeout would act, µs: the first whole ms past `KEYED_TIMEOUT` (`keyed_timeout_ms`)
/// from the last acted High Priority packet (`last_hp_ms`), as KeyPath::tick judges it
/// (`now_ms - last_hp_ms > keyed_timeout_ms`). `None` unkeyed. The safety tick is due then too
/// ([`safety_tick_due`]; gate's j3 on 07d02618's T-A3-81 (a)): the decision comes within a check's
/// stretch of it, not up to a tick period later.
pub fn keyed_timeout_due_us(keyed: bool, last_hp_ms: u64, keyed_timeout_ms: u32) -> Option<u64> {
    keyed.then(|| (last_hp_ms + keyed_timeout_ms as u64 + 1) * 1000)
}

pub fn keyed_timeout_in_force(keyed_timeout_ms: u32, keyed: bool, now_ms: u64, last_hp_ms: u64, held: impl FnOnce() -> bool) -> u32 {
    let age = now_ms.saturating_sub(last_hp_ms);
    let kt = keyed_timeout_ms as u64;
    if keyed && age > kt && age <= kt + KEYED_TIMEOUT_HELD_MS as u64 && held() {
        keyed_timeout_ms + KEYED_TIMEOUT_HELD_MS
    } else {
        keyed_timeout_ms
    }
}

/// One pass of the net loop over the P2 sockets, after 1024: (socket, datagrams at most). Port
/// 1027 is checked before and after every other entry, and every other entry takes one datagram,
/// so at most one datagram (≤ 1444 bytes, about 0.75 ms over SPI) is read between two checks of
/// 1027 (B2.3 "High Priority bursts": 1027 read at least every 2 ms; 0054). DUC I&Q has two
/// entries, so the pass still empties its socket (T-B5-20).
pub const P2_PASS: [(P2Socket, usize); 11] = [
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
    (P2Socket::DdcSpecific, 1),
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
    (P2Socket::DucSpecific, 1),
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
    (P2Socket::DucIq, 1),
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
    (P2Socket::DucIq, 1),
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
    (P2Socket::Registers, 1),
    (P2Socket::HighPriority, HP_DUC_PER_PASS),
];

/// The longest stretch the net loop spends between two checks of port 1027 while a session
/// runs, in µs, in two maxima by the bound in force when the stretch ends: `max_us` with no DUC
/// stream (`GET_STATS` `hp_gap_max_us`, 2 ms), `duc_max_us` beside one (`hp_gap_beside_us`,
/// 10 ms; B2.3 "Beside a DUC stream", 4358a9a0, 0143), so a 4-packet DDC0 slot beside a stream
/// (allowed) never reads as a breach of the 2 ms bound. B2.3 "High Priority bursts" (0054): with two
/// datagrams in the socket buffer, port 1027 must be read at least every 2 ms. A sleep that INT#
/// ends (an arrival on 1027 wakes the loop) and flash work (exempt, B2.3 "Flash work") restart the
/// reference without counting; every other wait counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GapMeter {
    from_us: Option<u64>,
    /// The longest stretch seen since the start with no DUC stream (the 2 ms bound).
    pub max_us: u64,
    /// The longest stretch seen since the start that ended beside a DUC stream (the 10 ms bound).
    pub duc_max_us: u64,
}

impl GapMeter {
    pub const fn new() -> Self {
        GapMeter { from_us: None, max_us: 0, duc_max_us: 0 }
    }

    /// A check of port 1027 at `now_us` (whether or not a datagram was waiting). `session`: a
    /// session runs; without one nothing is measured.
    pub fn check(&mut self, now_us: u64, session: bool) {
        self.check_beside(now_us, session, false);
    }

    /// [`GapMeter::check`], with `beside`: a DUC stream runs at this check (P2::duc_stream_running,
    /// 0143), so the stretch that ends here counts in `duc_max_us`, else in `max_us`.
    pub fn check_beside(&mut self, now_us: u64, session: bool, beside: bool) {
        if !session {
            self.from_us = None;
            return;
        }
        if let Some(f) = self.from_us {
            let gap = now_us.saturating_sub(f);
            let m = if beside { &mut self.duc_max_us } else { &mut self.max_us };
            *m = (*m).max(gap);
        }
        self.from_us = Some(now_us);
    }

    /// Back from a sleep that INT# ends, or from flash work: the stretch starts again at `now_us`.
    pub fn restart(&mut self, now_us: u64, session: bool) {
        self.from_us = session.then_some(now_us);
    }
}

/// The owner's High Priority packet `p` (whole, B11.3) while its session runs, before the session
/// layer (the board's routing, p2.rs; B11.6a, B5.6; 0108 (a)). Returns true if it goes on
/// to [`Session::on_cnc`] (and a run packet then to the key path with its fields, as always):
/// - a stop (run bit 0) takes part in the numbering through `KeyPath::stop_packet`, with PTT and
///   CWX read as 0 whatever its bits say, and none of its other fields applied; acted on, it goes
///   on (the session layer ends the session); discarded, the session runs on, and its 0s still
///   release the request the radio is keyed by;
/// - a run packet that the order filter discards goes to the key path alone, which counts it and
///   takes a release from it; it feeds no watchdog, retunes nothing.
pub fn hp_before_session(key: &mut g7250_safety::keypath::KeyPath, tx: &mut g7250_safety::tx::TxCore, ctx: &g7250_safety::tx::KeyContext, rf: &mut impl g7250_safety::keypath::Keyer, p: &[u8], now: u64) -> bool {
    let [a, b, c, d, _, ..] = p else { return true };
    let seq = u32::from_be_bytes([*a, *b, *c, *d]);
    if p[4] & 0x01 == 0 {
        return key.stop_packet(seq, now, tx, rf);
    }
    if key.order.discards(seq) {
        key.on_high_priority(g7250_safety::keypath::Requests::parse(p), now, tx, ctx, rf);
        return false;
    }
    true
}

/// High Priority bytes 9-12: the DDC0 phase word, MSB first (B6.8; [P2] High Priority packet).
fn hp_word(p: &[u8]) -> u32 {
    u32::from_be_bytes([p[9], p[10], p[11], p[12]])
}

pub struct Session {
    owner: Option<Addr>,
    last_cnc_ms: u64,
    kept: [Option<Kept>; KEPT],
    /// The last owner whose session ended by stop, watchdog or link loss, with its General
    /// fields (restart, B5.4 item 1). Cleared by a reset or a change of address.
    last_owner: Option<(Addr, Option<General>, Option<Ddc>)>,
    /// The owner of the session that ended last, by any end. Unlike `last_owner` it outlives a
    /// change of address: it decides whether the next start keeps the counters (B2.7).
    last_host: Option<Addr>,
    /// General fields in force for the current session.
    pub general: Option<General>,
    /// DDC0 fields in force for the current session; `None` = no DDC-specific packet (B5.2).
    pub ddc: Option<Ddc>,
    /// The new owner's DUC-specific packet from its set-up phase, for the key path to take at
    /// the session start (B5.1a item 2). Never carried over from an ended session (A3.6a).
    pub duc_setup: Option<(DucSettings, Clamped)>,
    /// The register destination of the session that ended last (A2.4, notice destination).
    pub ended_destination: Option<Addr>,
    /// The owner's High Priority byte 4 bit [1] (PTT) as last received (B10.2 item 3).
    pub ptt: bool,
    /// DDC0 phase word, High Priority bytes 9-12 of the last owner's packet with run set (B6.8;
    /// B3.8). An RX-side setting: kept over a session end and a takeover until the next High
    /// Priority packet of an owner (A3.6); `None` until the first one.
    pub ddc0_word: Option<u32>,
    /// Count of C&C packets discarded as short (B11.3).
    pub short_discarded: u64,
    /// The same, per receiving port ([`CNC_PORTS`]): each is a discard on its port, so it counts
    /// in that port's `drop_<port>` as well (B11.1; 0078).
    pub short_by_port: [u64; 4],
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub const fn new() -> Self {
        Session { owner: None, last_cnc_ms: 0, kept: [None; KEPT], last_owner: None, last_host: None, general: None, ddc: None, duc_setup: None, ended_destination: None, ptt: false, ddc0_word: None, short_discarded: 0, short_by_port: [0; 4] }
    }

    pub fn owner(&self) -> Option<Addr> {
        self.owner
    }

    pub fn running(&self) -> bool {
        self.owner.is_some()
    }

    /// `IDENTIFY` tag 14 (A2.5, I-4): the owner's IP address and UDP port, its source address
    /// (not the register destination), zeros if no session runs.
    pub fn identify_owner(&self) -> ([u8; 4], u16) {
        self.owner.unwrap_or(([0; 4], 0))
    }

    /// Discovery byte 4 (B3.4): 0x03 while running and the request is not from the owner.
    pub fn discovery_in_use(&self, from: Addr) -> bool {
        self.owner.is_some_and(|o| o != from)
    }

    /// B3.2-h: a discovery from the owner, its IP address and source port both, drops the arm
    /// (`REDISCOVERY`); one from the owner's IP on another port does not (T-B3-28). False with no
    /// session.
    pub fn rediscovery(&self, from: Addr) -> bool {
        self.owner == Some(from)
    }

    /// Where register packets for the owner go (B8.1): General bytes 31-32 if non-zero, else
    /// the owner's source port.
    // Out of line: about twenty callers (the pushes and the register map) each held a copy
    // (the flash budget).
    #[inline(never)]
    pub fn register_destination(&self) -> Option<Addr> {
        let o = self.owner?;
        match self.general {
            Some(g) if g.reg_port != 0 => Some((o.0, g.reg_port)),
            _ => Some(o),
        }
    }

    fn keep(&mut self, from: Addr, kind: CnC, p: &[u8], now: u64) {
        let i = self.kept.iter().position(|k| k.is_some_and(|k| k.from == from)).unwrap_or_else(|| {
            self.kept.iter().position(|k| k.is_none()).unwrap_or_else(|| {
                // Evict the least recently heard (B5.1a item 1).
                (0..KEPT).min_by_key(|&i| self.kept[i].map_or(0, |k| k.heard_ms)).unwrap()
            })
        });
        let mut k = match self.kept[i] {
            Some(k) if k.from == from => k,
            _ => Kept { from, heard_ms: now, general: None, ddc: None, duc: None },
        };
        k.heard_ms = now;
        match kind {
            CnC::General => k.general = Some(General::parse(p)),
            CnC::DdcSpecific => k.ddc = Some(Ddc::parse(p)),
            CnC::DucSpecific => k.duc = Some(DucSettings::parse(p)),
            CnC::HighPriority => {}
        }
        self.kept[i] = Some(k);
    }

    fn take_kept(&mut self, from: Addr) -> Option<Kept> {
        let k = self.kept.iter().flatten().find(|k| k.from == from).copied();
        // Kept packets of every other source are discarded when a session starts (item 3).
        self.kept = [None; KEPT];
        k
    }

    /// B11.3: a C&C packet shorter than its [P2] length is discarded whole and counted
    /// (`short_discarded`). True if `p` is such a packet. The board asks this before anything acts
    /// on the packet (p2.rs: the session, the key path, the DUC settings, the gap counter), so a
    /// short packet from the owner changes nothing; `on_cnc` asks the same.
    pub fn discard_short(&mut self, kind: CnC, p: &[u8]) -> bool {
        let short = p.len() < kind.min_len();
        if short {
            self.short_discarded += 1;
            self.short_by_port[kind as usize] += 1;
        }
        short
    }

    /// A C&C packet from `from`. `link_ok`: link up at 100 Mbit/s or more (B5.8). Returns the
    /// events in order (at most two: an end, then a start).
    pub fn on_cnc(&mut self, from: Addr, kind: CnC, p: &[u8], now: u64, link_ok: bool) -> heapless::Vec<Event, 2> {
        let mut ev = heapless::Vec::new();
        if self.discard_short(kind, p) {
            return ev;
        }
        // B5.8: no session on a link that is down or below 100 Mbit/s. A packet that arrives on
        // such a link ends the running session first, whoever sent it (not only at the next
        // tick), and is then handled as with no owner: a run request is refused, a set-up packet
        // kept; so neither the owner's packets nor a takeover act on a down link (fw-m4 on
        // 73a5ed6f: the first pass after a CH394 reset read the owner's packet before its tick).
        if !link_ok {
            self.end(EndReason::LinkDown, &mut ev);
        }
        let run = kind == CnC::HighPriority && p[4] & 0x01 != 0;
        match self.owner {
            Some(o) if o == from => {
                self.last_cnc_ms = now;
                match kind {
                    CnC::General => self.general = Some(General::parse(p)),
                    CnC::DdcSpecific => self.ddc = Some(Ddc::parse(p)),
                    CnC::HighPriority if !run => {
                        self.end(EndReason::Stop, &mut ev);
                    }
                    CnC::HighPriority => {
                        self.ptt = p[4] & 0x02 != 0;
                        self.ddc0_word = Some(hp_word(p));
                    }
                    _ => {}
                }
            }
            Some(_) => {
                // Takeover by any C&C packet of another host (B5.7); the packet counts for the
                // new session (A2.4 step 5).
                // The RX-side settings stay until the new owner writes them (A2.4 step 4): the
                // DDC0 rate and enable of the DDC-specific packet (the frequency, `ddc0_word`, is
                // kept anyway).
                let rx = self.ddc;
                self.end(EndReason::Takeover, &mut ev);
                self.ddc = rx;
                self.start(from, kind, p, now, false, true, &mut ev);
            }
            None => {
                if run {
                    if !link_ok {
                        let _ = ev.push(Event::Refused { from });
                        return ev;
                    }
                    let restart = self.last_owner.is_some_and(|(a, _, _)| a == from);
                    self.start(from, kind, p, now, restart, false, &mut ev);
                } else {
                    // Set-up phase (B5.1a).
                    self.keep(from, kind, p, now);
                }
            }
        }
        ev
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, from: Addr, kind: CnC, p: &[u8], now: u64, restart: bool, takeover: bool, ev: &mut heapless::Vec<Event, 2>) {
        let kept = self.take_kept(from);
        // Carried over from the same host's ended session (B5.4 item 1), except byte 38 bit [0]
        // and byte 58 bit [0]; then the kept set-up packets on top (B5.1a item 2).
        let mut general = None;
        // A takeover keeps the old owner's DDC0 settings (A2.4 step 4); any other start begins
        // without (B5.2), unless carried over below.
        let mut ddc = if takeover { self.ddc } else { None };
        self.duc_setup = None;
        if restart
            && let Some((_, g, d)) = self.last_owner {
                general = g.map(|g| General { timer: false, pa_enable: false, ..g });
                ddc = d;
            }
        if let Some(k) = kept {
            if let Some(g) = k.general {
                general = Some(g);
            }
            if let Some(d) = k.ddc {
                ddc = Some(d);
            }
            self.duc_setup = k.duc;
        }
        match kind {
            CnC::General => general = Some(General::parse(p)),
            CnC::DdcSpecific => ddc = Some(Ddc::parse(p)),
            _ => {}
        }
        self.general = general;
        self.ddc = ddc;
        self.ptt = kind == CnC::HighPriority && p[4] & 0x02 != 0;
        if kind == CnC::HighPriority {
            self.ddc0_word = Some(hp_word(p));
        }
        self.owner = Some(from);
        self.last_cnc_ms = now;
        let same_host = self.last_host == Some(from);
        let _ = ev.push(Event::Started { owner: from, restart, takeover, same_host });
    }

    fn end(&mut self, reason: EndReason, ev: &mut heapless::Vec<Event, 2>) {
        // The register destination of the ending session: the old owner's notice goes there
        // (A2.4, "Notice destination"; carried-over General bytes 31-32 included).
        self.ended_destination = self.register_destination();
        if let Some(o) = self.owner.take() {
            self.last_host = Some(o);
            self.last_owner = match reason {
                EndReason::Stop | EndReason::Watchdog | EndReason::LinkDown => Some((o, self.general, self.ddc)),
                EndReason::Takeover => None,
            };
            self.general = None;
            self.ddc = None;
            self.ptt = false;
            let _ = ev.push(Event::Ended { owner: o, reason });
        }
    }

    /// B5.8: the link is down or below 100 Mbit/s: the running session ends with `LinkDown` now
    /// (as [`Session::tick`] would). For the caller that acts on a packet before
    /// [`Session::on_cnc`] (the High Priority order filter), so nothing acts with a session on a
    /// down link.
    pub fn end_on_link_down(&mut self) -> Option<Event> {
        let mut ev = heapless::Vec::<Event, 2>::new();
        self.end(EndReason::LinkDown, &mut ev);
        ev.first().copied()
    }

    /// Call often (every few ms). `timer_effective`: General byte 38 bit [0] OR armed, enabled
    /// before any General packet (B5.6).
    pub fn tick(&mut self, now: u64, timer_effective: bool, link_ok: bool) -> Option<Event> {
        let mut ev = heapless::Vec::<Event, 2>::new();
        if self.owner.is_some() && !link_ok {
            self.end(EndReason::LinkDown, &mut ev);
        } else if self.owner.is_some() && timer_effective && now.saturating_sub(self.last_cnc_ms) >= WATCHDOG_MS {
            self.end(EndReason::Watchdog, &mut ev);
        }
        ev.first().copied()
    }

    /// The radio's address changed, or any other reason that makes the network session not the
    /// same (B5.4 item 3): nothing is carried over.
    /// The radio's address changed: the session ends and nothing of it is carried over, not even
    /// to a restart (B3.9; A1.6), but the host it belonged to is still the last owner, whose next
    /// start continues the sequence counters (B2.7: an address change keeps them). Returns the
    /// owner of the session that ended, if one ran.
    pub fn address_changed(&mut self) -> Option<Addr> {
        let owner = self.owner;
        let host = owner.or(self.last_host);
        *self = Session::new();
        self.last_host = host;
        owner
    }

    pub fn forget(&mut self) {
        self.last_owner = None;
        self.kept = [None; KEPT];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The host tests of the M2 checklist (T-B5-13, -16, -17), with these helpers: session/tests/radio.rs.
    mod radio;

    #[test]
    fn the_gap_meter_takes_a_step_back_in_time_as_no_gap() {
        // T-A1-85's panic: a time that steps back gives a gap of 0, not an overflow.
        let mut g = GapMeter::new();
        g.check(1_000, true);
        g.check(500, true);
        assert_eq!(g.max_us, 0);
        g.check(800, true);
        assert_eq!(g.max_us, 300);
    }

    #[test]
    fn a_stretch_beside_a_duc_stream_counts_apart_from_the_2_ms_ones_0143() {
        // openg7250's (A): hp_gap_max_us holds only stretches with no DUC stream (2 ms bound),
        // hp_gap_duc_max_us those that end beside one (10 ms; a 4-packet DDC0 slot is allowed).
        let mut g = GapMeter::new();
        g.check_beside(0, true, false);
        g.check_beside(1_500, true, false);
        g.check_beside(5_000, true, true);
        g.check_beside(6_000, true, true);
        assert_eq!((g.max_us, g.duc_max_us), (1_500, 3_500));
        g.check_beside(7_900, true, false);
        assert_eq!((g.max_us, g.duc_max_us), (1_900, 3_500));
        // No session: nothing counts, and the next stretch starts at the next check.
        g.check_beside(20_000, false, true);
        g.check_beside(30_000, true, true);
        g.check_beside(30_100, true, true);
        assert_eq!((g.max_us, g.duc_max_us), (1_900, 3_500));
        // check() is the no-stream case.
        g.check(32_100, true);
        assert_eq!(g.max_us, 2_000);
    }

    #[test]
    fn the_slow_link_answer_reads_8_in_every_stream_byte_as_the_stream_rules_give_0110() {
        // 0110: the answer's STREAM_STATUS is what the stream rules give on a slow link
        // before any run bit, every byte 8 (DDC0, DUC0, microphone, wideband).
        assert_eq!(SlowLinkAnswer::STREAM_STATUS, 0x0808_0808);
        assert_eq!(crate::stream::microphone(false, false, false), 8);
        assert_eq!(SlowLinkAnswer::STREAM_STATUS & 0xFF, 8, "DDC0");
        assert_eq!(SlowLinkAnswer::STREAM_STATUS >> 16 & 0xFF, crate::stream::microphone(false, false, false) as u32, "microphone");
    }

    #[test]
    fn on_a_slow_link_run_requests_and_cap_requests_share_one_answer_limit_b5_8_t_b5_12() {
        // T-B5-12: each run request and each CAP_REQUEST gets LINK_STATUS and STREAM_STATUS (8),
        // at most once per 100 ms per source, 10 per second in total.
        let mut s = SlowLinkAnswer::new();
        let a = ([192, 168, 1, 5], 50000);
        let ls = 10 | 1 << 24; // 10 Mbit/s, refusal reason 1
        let want = Some([(crate::regmap::addr::LINK_STATUS, ls), (crate::regmap::addr::STREAM_STATUS, SlowLinkAnswer::STREAM_STATUS)]);
        assert_eq!(s.answer(a, 0, ls), want, "a run request");
        assert_eq!(s.answer(a, 50, ls), None, "a CAP_REQUEST 50 ms later: the same source's limit");
        assert_eq!(s.answer(a, 100, ls), None, "exactly 100 ms is not more than 100 ms (ratelimit::apart)");
        assert_eq!(s.answer(a, 101, ls), want);
        // Another source has its own 100 ms, under the total of 10 per second.
        let mut s = SlowLinkAnswer::new();
        let got = (0..12u16).filter(|&i| s.answer(([192, 168, 1, 10], 40000 + i), 5 * i as u64, ls).is_some()).count();
        assert_eq!(got, 10, "10 per second in total");
    }

    #[test]
    fn a_source_outside_the_subnet_is_discarded_on_every_p2_port_and_counted_there_b11_15() {
        // T-B11-12: the image took 10.99.0.20 on a static 192.168.1.20/24. Per port of B11.15:
        // a source inside is taken, one outside is discarded and counted on that port only.
        let inside = ([192, 168, 1, 7], 50000);
        let outside = ([10, 99, 0, 20], 50000);
        for i in 0..SUBNET_PORTS.len() {
            let mut f = OwnSubnet::new();
            assert!(!f.admit(i, inside), "port {}: nothing is taken before the subnet is set", SUBNET_PORTS[i]);
            f = OwnSubnet::new();
            f.set([192, 168, 1, 20], [255, 255, 255, 0]);
            assert!(f.admit(i, inside), "port {}", SUBNET_PORTS[i]);
            assert!(!f.admit(i, outside), "port {}", SUBNET_PORTS[i]);
            assert!(!f.admit(i, ([192, 168, 2, 7], 1024)), "port {}: behind a router", SUBNET_PORTS[i]);
            let mut want = [0u64; 6];
            want[i] = 2;
            assert_eq!(f.outside, want, "counted on port {} only", SUBNET_PORTS[i]);
        }
        assert_eq!((&SUBNET_PORTS[..4], SUBNET_PORTS[SUBNET_1029], SUBNET_PORTS[SUBNET_7250]), (&CNC_PORTS[..], 1029, 7250));
        assert_eq!(CnC::General as usize, 0);
        assert_eq!(CnC::HighPriority as usize, 3, "a CnC kind is its SUBNET_PORTS index");
    }

    #[test]
    fn the_subnet_in_force_follows_an_address_change_at_once_b11_15() {
        // A DHCP lease, a SET_CONFIG or a link-local fall-back changes the address: the next pass
        // sets it, and from then on the old subnet is outside.
        let mut f = OwnSubnet::new();
        f.set([192, 168, 1, 20], [255, 255, 255, 0]);
        assert!(f.admit(3, ([192, 168, 1, 7], 1)));
        f.set([10, 0, 0, 5], [255, 255, 255, 0]);
        assert!(!f.admit(3, ([192, 168, 1, 7], 1)), "the old subnet");
        assert!(f.admit(3, ([10, 0, 0, 7], 1)), "the new one");
        // 0111: while link-local any source is inside, the old subnet's hosts included.
        f.set([169, 254, 7, 9], [255, 255, 0, 0]);
        assert!(f.admit(3, ([169, 254, 200, 1], 1)), "the link-local /16");
        assert!(f.admit(3, ([192, 168, 1, 7], 1)), "any source while link-local (0111)");
        f.set([192, 168, 1, 20], [0, 0, 0, 0]);
        assert!(!f.admit(3, ([192, 168, 1, 7], 1)), "an unusable mask takes nothing");
    }

    #[test]
    fn an_outside_host_neither_starts_a_session_nor_takes_one_over_when_admit_comes_first_b11_15() {
        // The board's order (p2.rs): admit, then the session. An outside host's run bit starts
        // nothing, and against a running owner takes nothing over; its General packet is kept
        // nowhere for a later start (B5.1a).
        let mut f = OwnSubnet::new();
        f.set([192, 168, 1, 20], [255, 255, 255, 0]);
        let mut s = Session::new();
        let mut hp = [0u8; 1444];
        hp[4] = 0x01;
        let general = [0u8; 60];
        let outside = ([10, 99, 0, 20], 50000);
        let feed = |s: &mut Session, f: &mut OwnSubnet, from: Addr, kind: CnC, p: &[u8], now: u64| {
            if f.admit(kind as usize, from) {
                s.on_cnc(from, kind, p, now, true)
            } else {
                heapless::Vec::new()
            }
        };
        assert!(feed(&mut s, &mut f, outside, CnC::General, &general, 0).is_empty());
        assert!(feed(&mut s, &mut f, outside, CnC::HighPriority, &hp, 1).is_empty());
        assert_eq!(s.owner(), None, "no session from outside");
        let owner = ([192, 168, 1, 7], 50000);
        assert!(!feed(&mut s, &mut f, owner, CnC::HighPriority, &hp, 2).is_empty());
        assert!(feed(&mut s, &mut f, outside, CnC::HighPriority, &hp, 3).is_empty());
        assert_eq!(s.owner(), Some(owner), "no takeover from outside");
        assert_eq!(f.outside, [1, 0, 0, 2, 0, 0]);
    }

    const A: Addr = ([192, 168, 1, 5], 50000);
    const B: Addr = ([192, 168, 1, 6], 50001);

    fn hp(run: bool) -> std::vec::Vec<u8> {
        let mut p = std::vec![0u8; 1444];
        p[4] = run as u8;
        p
    }
    fn general(timer: bool, reg_port: u16) -> std::vec::Vec<u8> {
        let mut p = std::vec![0u8; 60];
        p[38] = timer as u8;
        p[31..33].copy_from_slice(&reg_port.to_be_bytes());
        p
    }

    fn hp_tuned(run: bool, word: u32) -> std::vec::Vec<u8> {
        let mut p = hp(run);
        p[9..13].copy_from_slice(&word.to_be_bytes());
        p
    }

    #[test]
    fn the_timer_pa_enable_and_ptt_bits_read_as_set_only_when_set_sweep_10_dec() {
        // The logic sweep of 10 Dec: | for & in these bit reads survived every test (each bit then
        // read as always set: Rust's & binds before !=), and && for || in start's PTT. Each bit
        // here is read clear with every other bit of its byte set, then set.
        // General byte 38 bit 0 (the hardware timer, B5.6) and byte 58 bit 0 (PA enable, B10.10).
        let mut p = std::vec![0u8; 60];
        p[38] = 0xFE;
        p[58] = 0xFE;
        let g = General::parse(&p);
        assert!(!g.timer && !g.pa_enable, "bit 0 clear: neither");
        p[38] = 0x01;
        p[58] = 0x01;
        let g = General::parse(&p);
        assert!(g.timer && g.pa_enable, "bit 0 set: both");
        // High Priority byte 4 bit 1 (PTT), bit 0 run: the start packet (Session::start) and the
        // owner's later packets (on_cnc) read PTT only when its bit is set.
        let mut run_no_ptt = hp(true);
        run_no_ptt[4] = 0xFD;
        let mut run_ptt = hp(true);
        run_ptt[4] = 0x03;
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &run_no_ptt, 0, true);
        assert!(s.running() && !s.ptt, "the start packet without PTT");
        s.on_cnc(A, CnC::HighPriority, &run_no_ptt, 5, true);
        assert!(!s.ptt, "the owner's packet without PTT");
        s.on_cnc(A, CnC::HighPriority, &run_ptt, 10, true);
        assert!(s.ptt, "with PTT");
        s.on_cnc(A, CnC::HighPriority, &run_no_ptt, 15, true);
        assert!(!s.ptt, "and without again");
        // A takeover by another host's General packet starts a session with no PTT: only a High
        // Priority packet carries it, whatever the General packet's byte 4 holds.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &run_ptt, 0, true);
        assert!(s.ptt);
        let mut g = general(false, 0);
        g[4] = 0x02;
        s.on_cnc(B, CnC::General, &g, 5, true);
        assert_eq!(s.owner(), Some(B), "taken over");
        assert!(!s.ptt, "a General packet's byte 4 is no PTT");
    }

    #[test]
    fn the_ddc0_phase_word_follows_the_owner_and_is_kept_as_an_rx_setting() {
        let mut s = Session::new();
        assert_eq!(s.ddc0_word, None);
        // Set-up phase packets of a host that does not own the radio do not tune it.
        s.on_cnc(A, CnC::General, &general(false, 0), 0, true);
        assert_eq!(s.ddc0_word, None);
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x0ECB_1C2A), 10, true);
        assert_eq!(s.ddc0_word, Some(0x0ECB_1C2A), "the start packet tunes DDC0");
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x1000_0000), 20, true);
        assert_eq!(s.ddc0_word, Some(0x1000_0000));
        // A stop is not a retune: the stop packet's bytes 9-12 are not taken (A3.6: RX side kept).
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(false, 0x2000_0000), 30, true);
        assert!(!s.running());
        assert_eq!(s.ddc0_word, Some(0x1000_0000));
        // A host that is not the owner does not tune while A runs, until it takes over.
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 0x1000_0000), 40, true);
        s.on_cnc(B, CnC::General, &general(false, 0), 50, true);
        assert_eq!(s.owner(), Some(B), "takeover by a General packet");
        assert_eq!(s.ddc0_word, Some(0x1000_0000), "a takeover keeps the RX side (A3.6)");
        s.on_cnc(B, CnC::HighPriority, &hp_tuned(true, 0x0300_0000), 60, true);
        assert_eq!(s.ddc0_word, Some(0x0300_0000));
    }

    #[test]
    fn set_up_duc_specific_and_pa_enable_reach_the_start_and_are_never_carried_over() {
        let mut s = Session::new();
        let mut d = std::vec![0u8; 60];
        d[5] = 0x80;
        d[9] = 20;
        let mut g = general(true, 0);
        g[58] = 1;
        s.on_cnc(A, CnC::DucSpecific, &d, 0, true);
        s.on_cnc(A, CnC::General, &g, 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 10, true);
        let (duc, clamped) = s.duc_setup.unwrap();
        assert!(duc.break_in && duc.speed_wpm == 20 && !clamped.any());
        assert!(s.general.unwrap().pa_enable, "set-up General of the new owner applies (B5.1a)");
        // Stop and restart by the same host: General carried over without PA enable, no DUC.
        s.on_cnc(A, CnC::HighPriority, &hp(false), 20, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 30, true);
        assert!(s.duc_setup.is_none());
        assert!(!s.general.unwrap().pa_enable);
        // Another host starts with a High Priority packet alone: no General, so PA enable stays
        // cleared (A3.6a); a takeover takes the same path through start().
        s.on_cnc(A, CnC::HighPriority, &hp(false), 40, true);
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 50, true);
        assert!(matches!(e.as_slice(), [Event::Started { owner: B, .. }]));
        assert!(s.general.is_none_or(|g| !g.pa_enable) && s.duc_setup.is_none());
    }

    #[test]
    fn a_non_default_radio_port_is_flagged_zero_and_the_default_are_not() {
        // Zero everywhere, then every field at its default: honoured.
        let mut p = general(false, 0);
        assert!(!General::parse(&p).foreign_port);
        for &(at, def) in GENERAL_PORTS.iter() {
            p[at..at + 2].copy_from_slice(&def.to_be_bytes());
        }
        assert!(!General::parse(&p).foreign_port);
        // Any one field moved: not honoured (B2.3; T-B7-03), the management port included.
        for &(at, _) in GENERAL_PORTS.iter() {
            for port in [1030u16, 7251] {
                let mut q = general(false, 0);
                q[at..at + 2].copy_from_slice(&port.to_be_bytes());
                assert!(General::parse(&q).foreign_port, "byte {at} port {port}");
            }
        }
        // Bytes 13-14 (DDC audio, ignored) and 31-32 (host destination port) are not radio ports.
        let mut q = general(false, 50002);
        q[13..15].copy_from_slice(&1234u16.to_be_bytes());
        assert!(!General::parse(&q).foreign_port);
    }

    #[test]
    fn a_port_moved_onto_the_management_port_is_named_in_its_own_line_t_a1_11() {
        // A1.3: the conflict is logged as such, naming the field and 7251; any other foreign port
        // is no conflict.
        for &(at, _) in GENERAL_PORTS.iter() {
            let mut q = general(false, 0);
            q[at..at + 2].copy_from_slice(&7251u16.to_be_bytes());
            assert_eq!(General::parse(&q).mgmt_port_at, Some(at as u8), "byte {at}");
            q[at..at + 2].copy_from_slice(&7252u16.to_be_bytes());
            assert_eq!(General::parse(&q).mgmt_port_at, None, "byte {at}");
        }
        // Two fields asking for it: the first is named. Bytes 31-32 (the host's own port) are not
        // a radio port: 7251 there is no conflict.
        let mut q = general(false, 7251);
        assert_eq!(General::parse(&q).mgmt_port_at, None);
        q[21..23].copy_from_slice(&7251u16.to_be_bytes());
        q[17..19].copy_from_slice(&7251u16.to_be_bytes());
        assert_eq!(General::parse(&q).mgmt_port_at, Some(17));
        assert_eq!(
            std::format!("{}", PortConflict(17)),
            "P2 port conflict: bytes 17-18 asked for 7251 (mgmt port), default kept"
        );
        // The line tb's T-A1-11 looks for names the port, and fits a log entry.
        let l = std::format!("{}", PortConflict(29));
        assert!(l.contains("7251") && l.contains("conflict") && l.len() <= g7250_safety::logring::TEXT, "{l}");
    }

    #[test]
    fn the_wideband_and_byte_37_fields_are_parsed_from_the_wire_b6_10_b6_6() {
        // Byte 23: only bit [0] (ADC0) is the enable; other ADCs' bits are not followed (B6.10).
        let mut p = general(false, 0);
        for (b23, on) in [(0x00u8, false), (0x01, true), (0x02, false), (0xFE, false), (0xFF, true)] {
            p[23] = b23;
            assert_eq!(General::parse(&p).wb_enable, on, "byte 23 = {b23:#04x}");
        }
        // Bytes 24-28 as sent, in order (B6.10; X1 D14 reads them).
        p[24..29].copy_from_slice(&[0x02, 0x00, 16, 50, 8]);
        assert_eq!(General::parse(&p).wb_params, [0x02, 0x00, 16, 50, 8]);
        // Byte 37: bit [0] time stamp, [1] VITA-49, [2] VNA, [3] phase word, each alone (B6.6, B3.8).
        for (bit, want) in [(0u8, (true, false, false, false)), (1, (false, true, false, false)), (2, (false, false, true, false)), (3, (false, false, false, true))] {
            let mut q = general(false, 0);
            q[37] = 1 << bit;
            let g = General::parse(&q);
            assert_eq!((g.timestamp, g.vita, g.vna, g.phase_word), want, "byte 37 bit {bit}");
        }
    }

    #[test]
    fn a_phase_word_mismatch_is_logged_once_when_it_begins_and_once_when_a_matching_general_ends_it_b3_8() {
        let mut p = general(false, 0);
        let g = |p: &[u8]| General::parse(p);
        // Bit 3 clear: a mismatch begins; the same again changes nothing.
        assert_eq!(encoding_change(false, &g(&p)), Some(true));
        assert_eq!(encoding_change(true, &g(&p)), None);
        // Bit 3 set: the mismatch ends; again, nothing.
        p[37] = 0x08;
        assert_eq!(encoding_change(true, &g(&p)), Some(false));
        assert_eq!(encoding_change(false, &g(&p)), None);
        // The other bits of byte 37 do not count.
        p[37] = 0x07;
        assert_eq!(encoding_change(false, &g(&p)), Some(true));
        p[37] = 0x0F;
        assert_eq!(encoding_change(true, &g(&p)), Some(false));
    }

    #[test]
    fn during_a_phase_word_mismatch_high_priority_frequencies_are_still_read_as_phase_words_b3_8() {
        // B3.8: on a byte 37 bit [3] mismatch the radio keeps reading High Priority frequencies in
        // the encoding of discovery byte 21 (1, the phase word): bytes 9-12 taken as they are, not
        // as Hz, before and after the mismatch begins and ends.
        let mut s = Session::new();
        let word = 0x1D9F_4A56; // about 14.2 MHz at 122.88 MHz; read as Hz it would be 497 MHz
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, word), 0, true);
        assert_eq!(s.ddc0_word, Some(word));
        let mut g = general(false, 0);
        s.on_cnc(A, CnC::General, &g, 10, true);
        assert!(!s.general.unwrap().phase_word, "a mismatch stands");
        for (i, w) in [word, 14_200_000, 0xFFFF_FFFF].into_iter().enumerate() {
            s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, w), 20 + i as u64, true);
            assert_eq!(s.ddc0_word, Some(w), "bytes 9-12 as they are during the mismatch");
        }
        g[37] = 0x08;
        s.on_cnc(A, CnC::General, &g, 50, true);
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, 14_200_000), 60, true);
        assert_eq!(s.ddc0_word, Some(14_200_000), "the same reading after it ends");
    }

    #[test]
    fn the_ddc_specific_packet_reads_only_byte_7_bit_0_bytes_18_19_and_22_b6_5() {
        // Every other byte of 0-63 and byte 7 bits [1]-[7] (DDC1 and up) change nothing (B6.5).
        let mut base = std::vec![0u8; 1444];
        base[7] = 1;
        base[18..20].copy_from_slice(&192u16.to_be_bytes());
        base[22] = 24;
        let want = Ddc { enable: true, rate_ksps: 192, size: 24 };
        assert_eq!(Ddc::parse(&base), want);
        for at in (0..DDC_BYTES_USED).filter(|a| ![7, 18, 19, 22].contains(a)) {
            let mut q = base.clone();
            q[at] = 0xFF;
            assert_eq!(Ddc::parse(&q), want, "byte {at}");
        }
        let mut q = base.clone();
        q[7] = 0xFE;
        assert_eq!(Ddc::parse(&q), Ddc { enable: false, ..want }, "bits 1-7 without bit 0: DDC0 off");
        q[7] = 0xFF;
        assert_eq!(Ddc::parse(&q), want);
    }

    #[test]
    fn nothing_beyond_the_bytes_read_is_parsed() {
        // The net loop reads HP_BYTES_USED and DDC_BYTES_USED and zero-fills the rest (0054).
        let mut full = std::vec![0xA5u8; 1444];
        full[4] = 0x03;
        full[5] = 0x07;
        let mut cut = full.clone();
        cut[HP_BYTES_USED..].fill(0);
        if let Some(t) = HP_TAIL {
            cut[t] = full[t];
        }
        let r = |p: &[u8]| g7250_safety::keypath::Requests::parse(p);
        assert_eq!(r(&full), r(&cut));
        let mut s1 = Session::new();
        let mut s2 = Session::new();
        assert_eq!(s1.on_cnc(A, CnC::HighPriority, &full, 0, true), s2.on_cnc(A, CnC::HighPriority, &cut, 0, true));
        assert_eq!(s1.ptt, s2.ptt);
        let mut d = std::vec![0x5Au8; 1444];
        d[7] = 1;
        let mut dc = d.clone();
        dc[DDC_BYTES_USED..].fill(0);
        assert_eq!(Ddc::parse(&d), Ddc::parse(&dc));
    }

    #[test]
    // This build's own board values (none, or none yet): not the emulator keying build's
    // simulated ones (0129 (a); emu_keys checks those in calset's tests).
    #[cfg(not(feature = "emu-keys"))]
    fn the_p2_pass_reads_at_most_one_datagram_between_two_checks_of_1027() {
        // 0054: between two checks of 1027 at most one datagram, whatever its socket.
        let mut since = 0;
        for (s, n) in P2_PASS {
            if s == P2Socket::HighPriority {
                assert_eq!(n, HP_DUC_PER_PASS, "each check empties the socket");
                since = 0;
            } else {
                since += n * s.spi_bytes();
                assert!(since <= RX_BUF, "{since} bytes between two checks of 1027 at {s:?}");
            }
        }
        assert_eq!((P2_PASS[0].0, P2_PASS[P2_PASS.len() - 1].0), (P2Socket::HighPriority, P2Socket::HighPriority), "1027 first and last");
        // Every other socket once per pass at least; DUC I&Q twice (T-B5-20).
        let count = |s: P2Socket| P2_PASS.iter().filter(|e| e.0 == s).map(|e| e.1).sum::<usize>();
        assert_eq!(count(P2Socket::DucIq), HP_DUC_PER_PASS);
        for s in [P2Socket::DdcSpecific, P2Socket::DucSpecific, P2Socket::Registers] {
            assert_eq!(count(s), 1, "{s:?}");
        }
        // One full datagram is the worst between two checks: about 0.72 ms at 16 MHz SPI, under
        // the 2 ms with the two High Priority reads (2 x 346 bytes) around it.
        let worst_us = (RX_BUF + 2 * HP_BYTES_USED) * 8 * 1_000_000 / 16_000_000;
        assert!(worst_us < 2_000, "{worst_us}");
    }

    #[test]
    fn the_gap_meter_counts_busy_stretches_between_1027_checks_only_in_a_session() {
        let mut g = GapMeter::new();
        // No session: nothing measured.
        g.check(0, false);
        g.check(5_000, false);
        assert_eq!(g.max_us, 0);
        // A session: the stretches between checks.
        g.check(10_000, true);
        g.check(10_400, true);
        g.check(11_900, true);
        assert_eq!(g.max_us, 1_500);
        // A sleep that INT# ends (or flash work): the time before the restart does not count.
        g.restart(20_000, true);
        g.check(20_300, true);
        assert_eq!(g.max_us, 1_500);
        // A wait that is not ended by INT# (no restart) counts in full.
        g.check(22_600, true);
        assert_eq!(g.max_us, 2_300);
        // The session ends: the next one starts afresh, the maximum stays.
        g.check(23_000, false);
        g.check(90_000, true);
        g.check(90_100, true);
        assert_eq!(g.max_us, 2_300);
        g.restart(95_000, false);
        g.check(99_000, true);
        assert_eq!(g.max_us, 2_300, "a restart without a session sets no reference");
    }

    #[test]
    fn discard_short_counts_each_short_packet_once_and_passes_full_ones() {
        let mut s = Session::new();
        for (kind, len) in [(CnC::General, 60), (CnC::DucSpecific, 60), (CnC::DdcSpecific, 1444), (CnC::HighPriority, 1444)] {
            for short in [0, 1, 5, len - 1] {
                assert!(s.discard_short(kind, &std::vec![0u8; short]), "{kind:?} {short}");
            }
            assert!(!s.discard_short(kind, &std::vec![0u8; len]), "{kind:?} full");
            assert!(!s.discard_short(kind, &std::vec![0u8; len + 8]), "{kind:?} longer");
        }
        assert_eq!(s.short_discarded, 16);
        assert_eq!(s.short_by_port, [4; 4], "four short ones of each kind, each on its own port");
        assert_eq!(CNC_PORTS[CnC::DucSpecific as usize], 1026);
    }

    #[test]
    fn the_session_counters_restart_as_b2_7_says_b2_7_b_e() {
        // B2.7: a stop and a takeover restart them; a watchdog or link end does not (the next
        // start judges); a start by another host restarts them, by the same host continues.
        let end = |reason| Event::Ended { owner: A, reason };
        assert!(end(EndReason::Stop).restarts_counters());
        assert!(end(EndReason::Takeover).restarts_counters());
        assert!(!end(EndReason::Watchdog).restarts_counters());
        assert!(!end(EndReason::LinkDown).restarts_counters());
        let start = |same_host| Event::Started { owner: B, restart: false, takeover: false, same_host };
        assert!(start(false).restarts_counters());
        assert!(!start(true).restarts_counters());
        assert!(!Event::Refused { from: A }.restarts_counters());
        // The 7250 counters (B2.7-e): the owner's restarts, the non-owners' does not; a takeover
        // notice takes the old owner's counter before the reset.
        let mut c = crate::regmap::Port7250Seq::default();
        c.next_owner();
        c.next_owner();
        c.next_other();
        let for_notice = c.owner;
        if end(EndReason::Takeover).restarts_counters() {
            c.session_reset();
        }
        assert_eq!((for_notice, c.owner, c.other), (2, 0, 1));
        // A watchdog end then a start by the same host: the counter goes on.
        c.next_owner();
        for e in [end(EndReason::Watchdog), start(true)] {
            if e.restarts_counters() {
                c.session_reset();
            }
        }
        assert_eq!(c.next_owner(), 1);
    }

    #[test]
    fn run_starts_stop_ends_and_short_packets_are_discarded_t_b3_08_t_b3_28() {
        let mut s = Session::new();
        assert!(s.on_cnc(A, CnC::HighPriority, &hp(true)[..1443], 0, true).is_empty());
        assert_eq!(s.short_discarded, 1);
        assert!(!s.running());
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(e.as_slice(), &[Event::Started { owner: A, restart: false, takeover: false, same_host: false }]);
        assert!(!s.discovery_in_use(A));
        assert!(s.discovery_in_use(B));
        assert!(s.discovery_in_use((A.0, 1234))); // same IP, other port
        // B3.2-h, T-B3-28: only the owner's exact IP and port is a rediscovery (drops the arm).
        assert!(s.rediscovery(A));
        assert!(!s.rediscovery(B));
        assert!(!s.rediscovery((A.0, 1234)), "the owner's IP on another port does not drop the arm");
        let e = s.on_cnc(A, CnC::HighPriority, &hp(false), 10, true);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::Stop }]);
        assert!(!s.running());
        assert!(!s.rediscovery(A), "no session: no rediscovery");
    }

    #[test]
    fn setup_phase_counts_for_its_own_host_only() {
        let mut s = Session::new();
        s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
        s.on_cnc(B, CnC::General, &general(false, 9000), 0, true);
        assert!(!s.running());
        s.on_cnc(A, CnC::HighPriority, &hp(true), 5, true);
        assert_eq!(s.general.unwrap().reg_port, 7000);
        assert!(s.general.unwrap().timer);
        assert_eq!(s.register_destination(), Some((A.0, 7000)));
    }

    #[test]
    fn identify_names_the_owner_by_its_source_address_and_zeros_without_a_session_t_a2_01() {
        // A2.5 (T-A2-01): IDENTIFY tag 14 is the owner's IP and port, zeros if none (I-4); the
        // source address, also when General bytes 31-32 name another register port.
        let mut s = Session::new();
        assert_eq!(s.identify_owner(), ([0; 4], 0), "before any session");
        s.on_cnc(A, CnC::General, &general(false, 7000), 0, true);
        assert_eq!(s.identify_owner(), ([0; 4], 0), "a set-up phase is no session");
        s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
        assert_eq!(s.register_destination(), Some((A.0, 7000)));
        assert_eq!(s.identify_owner(), A, "the source address, not the register destination");
        s.on_cnc(B, CnC::HighPriority, &hp(true), 10, true);
        assert_eq!(s.identify_owner(), B, "the new owner after a takeover");
        s.on_cnc(B, CnC::HighPriority, &hp(false), 20, true);
        assert_eq!(s.identify_owner(), ([0; 4], 0), "after the end");
    }

    #[test]
    fn after_a_takeover_the_watchdog_runs_from_the_new_owners_packets_t_a2_07() {
        // T-A2-07 (A2.2): B becomes the owner at once and B's watchdog runs: from B's last C&C
        // packet, not A's; A's later packets would take the radio back, so none is sent here.
        let mut s = Session::new();
        s.on_cnc(A, CnC::General, &general(true, 0), 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 100, true);
        assert!(matches!(e.as_slice(), [Event::Ended { owner: A, reason: EndReason::Takeover }, Event::Started { owner: B, takeover: true, .. }]), "{e:?}");
        assert_eq!(s.owner(), Some(B), "at once");
        s.on_cnc(B, CnC::HighPriority, &hp(true), 300, true);
        assert_eq!(s.tick(300 + WATCHDOG_MS - 1, true, true), None, "B's last packet at 300 feeds it");
        assert!(matches!(s.tick(300 + WATCHDOG_MS, true, true), Some(Event::Ended { owner: B, reason: EndReason::Watchdog })));
    }

    #[test]
    fn takeover_by_any_cnc_from_another_host() {
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(B, CnC::DucSpecific, &[0u8; 60], 10, true);
        assert_eq!(
            e.as_slice(),
            &[Event::Ended { owner: A, reason: EndReason::Takeover }, Event::Started { owner: B, restart: false, takeover: true, same_host: false }]
        );
        assert_eq!(s.owner(), Some(B));
        // The owner's IP on a new port is a takeover too (0007 Resolved 4).
        let e = s.on_cnc((B.0, 1), CnC::General, &general(true, 0), 20, true);
        assert_eq!(e.len(), 2);
    }

    #[test]
    fn the_old_owners_notice_goes_to_its_register_destination_at_a_takeover_t_a2_13_t_a2_17() {
        // A2.4 "Notice destination": the three copies and the repeated notice go to the old
        // session's register destination, General bytes 31-32 if non-zero, else its source port;
        // a General carried over at a restart by the run bit counts (0022 §87 item 2). The board
        // hands `ended_destination` to `Notices::start` (p2.rs).
        let a: Addr = (A.0, 40000);
        let take = |s: &mut Session, now: u64| {
            let e = s.on_cnc(B, CnC::HighPriority, &hp(true), now, true);
            assert!(matches!(e.as_slice(), [Event::Ended { reason: EndReason::Takeover, .. }, Event::Started { owner: B, takeover: true, .. }]), "{e:?}");
            s.ended_destination
        };
        // T-A2-13: bytes 31-32 = 50000: A's address on port 50000; with 0: A's source port.
        for (reg_port, want) in [(50000u16, (A.0, 50000)), (0, a)] {
            let mut s = Session::new();
            s.on_cnc(a, CnC::General, &general(false, reg_port), 0, true);
            s.on_cnc(a, CnC::HighPriority, &hp(true), 1, true);
            assert_eq!(take(&mut s, 10), Some(want), "bytes 31-32 = {reg_port}");
        }
        // T-A2-17: A sent no General (no register map either): its source port.
        let mut s = Session::new();
        s.on_cnc(a, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(take(&mut s, 10), Some(a));
        // T-A2-17: a session carried over at a restart by the run bit with General 6000: port 6000.
        let mut s = Session::new();
        s.on_cnc(a, CnC::General, &general(false, 6000), 0, true);
        s.on_cnc(a, CnC::HighPriority, &hp(true), 1, true);
        s.on_cnc(a, CnC::HighPriority, &hp(false), 10, true);
        let e = s.on_cnc(a, CnC::HighPriority, &hp(true), 20, true);
        assert!(matches!(e.as_slice(), [Event::Started { restart: true, .. }]), "{e:?}");
        assert_eq!(take(&mut s, 30), Some((A.0, 6000)));
    }

    #[test]
    fn a_takeover_keeps_the_ddc0_settings_until_the_new_owner_writes_them() {
        let mut ddc = std::vec![0u8; 1444];
        ddc[7] = 1; // DDC0 enable
        ddc[18..20].copy_from_slice(&192u16.to_be_bytes());
        ddc[22] = 24;
        let mut s = Session::new();
        s.on_cnc(A, CnC::DdcSpecific, &ddc, 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
        let a = s.ddc;
        assert_eq!(a, Some(Ddc { enable: true, rate_ksps: 192, size: 24 }));
        // B takes over with a High Priority packet alone: DDC0 goes on at A's rate (A2.4 step 4).
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 10, true);
        assert!(matches!(e.as_slice(), [Event::Ended { reason: EndReason::Takeover, .. }, Event::Started { owner: B, takeover: true, .. }]));
        assert_eq!(s.ddc, a);
        assert_eq!(s.general, None, "the General packet is not an RX-side setting kept here");
        // B's own DDC-specific packet replaces it.
        let mut d2 = ddc.clone();
        d2[18..20].copy_from_slice(&48u16.to_be_bytes());
        s.on_cnc(B, CnC::DdcSpecific, &d2, 20, true);
        assert_eq!(s.ddc.map(|d| d.rate_ksps), Some(48));
        // A takeover by a DDC-specific packet uses that packet.
        let mut d3 = ddc.clone();
        d3[7] = 0;
        s.on_cnc(A, CnC::DdcSpecific, &d3, 30, true);
        assert_eq!(s.owner(), Some(A));
        assert_eq!(s.ddc.map(|d| d.enable), Some(false));
        // A start that is not a takeover begins without them (B5.2): stop, then another host.
        s.on_cnc(A, CnC::HighPriority, &hp(false), 40, true);
        s.on_cnc(B, CnC::HighPriority, &hp(true), 50, true);
        assert_eq!(s.ddc, None);
    }

    #[test]
    fn watchdog_1s_only_when_effective() {
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(s.tick(999, true, true), None);
        s.on_cnc(A, CnC::General, &general(true, 0), 500, true); // feeds
        assert_eq!(s.tick(1499, true, true), None);
        assert_eq!(s.tick(1500, true, true), Some(Event::Ended { owner: A, reason: EndReason::Watchdog }));
        // Timer disabled by the host (not armed): no watchdog standby.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(s.tick(5000, false, true), None);
        // Packets of other hosts never feed it: they take over instead.
    }

    #[test]
    fn another_port_of_the_owner_ip_is_another_host() {
        // B3.4 and T-B8-06/11: the host is IP and port; the owner's IP from another port is
        // another host while the session runs.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert!(!s.discovery_in_use(A));
        assert!(s.discovery_in_use((A.0, A.1 + 1)));
        // Still running 999 ms after the last C&C with the timer on; ended at 1000 ms.
        assert!(s.tick(999, true, true).is_none());
        assert!(s.discovery_in_use((A.0, A.1 + 1)));
        assert!(s.tick(1000, true, true).is_some());
        assert!(!s.discovery_in_use((A.0, A.1 + 1)));
    }

    #[test]
    fn restart_by_the_same_host_carries_rx_settings_not_the_timer() {
        let mut s = Session::new();
        s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
        s.tick(2000, true, true); // watchdog standby
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 3000, true);
        assert_eq!(e.as_slice(), &[Event::Started { owner: A, restart: true, takeover: false, same_host: true }]);
        let g = s.general.unwrap();
        assert_eq!(g.reg_port, 7000);
        assert!(!g.timer, "byte 38 bit 0 is not carried over (B5.4 item 2)");
        // Another host after that end gets nothing carried over.
        s.on_cnc(A, CnC::HighPriority, &hp(false), 3100, true);
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 3200, true);
        assert_eq!(e.as_slice(), &[Event::Started { owner: B, restart: false, takeover: false, same_host: false }]);
        assert_eq!(s.general, None);
    }

    #[test]
    fn an_address_change_ends_the_session_but_the_same_host_keeps_its_counters() {
        let mut s = Session::new();
        s.on_cnc(A, CnC::General, &general(true, 7000), 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp(true), 1, true);
        assert_eq!(s.address_changed(), Some(A));
        assert!(!s.running());
        assert_eq!(s.general, None);
        // Not a restart (B5.4 lists stop, watchdog and link loss): nothing is carried over, but
        // the same host continues the counters (B2.7: an address change keeps them).
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 10, true);
        assert_eq!(e.as_slice(), &[Event::Started { owner: A, restart: false, takeover: false, same_host: true }]);
        assert_eq!(s.general, None);
        // A second change with no session in between keeps the last host.
        s.on_cnc(A, CnC::HighPriority, &hp(false), 20, true);
        assert_eq!(s.address_changed(), None);
        assert_eq!(s.address_changed(), None);
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 30, true);
        assert!(matches!(e.as_slice(), [Event::Started { same_host: true, .. }]));
        // Another host starts at zero.
        s.address_changed();
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 40, true);
        assert!(matches!(e.as_slice(), [Event::Started { same_host: false, .. }]));
    }

    #[test]
    fn the_owner_s_packets_act_in_arrival_order_whatever_their_sequence_numbers_b2_7() {
        // B2.7: the receive side SHOULD NOT reject or reorder by sequence number (numbered High
        // Priority packets aside, B11.6a: the order filter before the session, hp_before_session).
        // A stale, a repeated and a wrapped number each act and feed the watchdog.
        let seq = |mut p: std::vec::Vec<u8>, n: u32| {
            p[0..4].copy_from_slice(&n.to_be_bytes());
            p
        };
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &seq(hp_tuned(true, 0x100), 5), 0, true);
        assert_eq!(s.owner(), Some(A));
        for (i, (n, port)) in [(9u32, 1031u16), (3, 1032), (3, 1033), (u32::MAX, 1034), (0, 1035), (7, 1036)].into_iter().enumerate() {
            let now = 10 * (i as u64 + 1);
            assert!(s.on_cnc(A, CnC::General, &seq(general(false, port), n), now, true).is_empty(), "General {n}: no event");
            assert_eq!(s.register_destination(), Some((A.0, port)), "General {n} acted");
            assert_eq!(s.last_cnc_ms, now, "General {n} fed the watchdog");
        }
        for (i, (n, word)) in [(4u32, 0x200u32), (4, 0x300), (1, 0x400)].into_iter().enumerate() {
            let now = 100 + 10 * i as u64;
            s.on_cnc(A, CnC::HighPriority, &seq(hp_tuned(true, word), n), now, true);
            assert_eq!((s.ddc0_word, s.last_cnc_ms), (Some(word), now), "High Priority {n} acted");
        }
        // A stop with a stale number stops.
        let e = s.on_cnc(A, CnC::HighPriority, &seq(hp(false), 0), 200, true);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::Stop }]);
    }

    #[test]
    fn slow_link_refuses_and_link_loss_ends() {
        let mut s = Session::new();
        assert_eq!(s.on_cnc(A, CnC::HighPriority, &hp(true), 0, false).as_slice(), &[Event::Refused { from: A }]);
        assert!(!s.running());
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(s.tick(10, true, false), Some(Event::Ended { owner: A, reason: EndReason::LinkDown }));
    }

    #[test]
    fn a_packet_on_a_down_link_ends_the_session_before_it_acts_b5_8() {
        // fw-m4 on 73a5ed6f: after a CH394 reset the link counts as down, and the first pass may
        // read the owner's packet before its tick. The packet ends the session (LinkDown) and
        // acts as with no owner; nothing of it is applied to a session.
        // The owner's run packet: ended, then refused (no new start on a down link).
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 5, false);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::LinkDown }, Event::Refused { from: A }]);
        assert!(!s.running());
        assert_eq!(s.last_cnc_ms, 0, "the packet fed no watchdog");
        // The owner's General packet: ended, then kept as set-up (B5.1a), not applied to a session.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(A, CnC::General, &general(false, 1031), 5, false);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::LinkDown }]);
        assert!(!s.running() && s.general.is_none(), "nothing applied to a session");
        // Another host's run packet on a down link: no takeover, the session ends, the start is
        // refused.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(B, CnC::HighPriority, &hp(true), 5, false);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::LinkDown }, Event::Refused { from: B }]);
        assert_eq!(s.owner(), None);
        // The owner's stop on a down link: one end, LinkDown (the link went first).
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        let e = s.on_cnc(A, CnC::HighPriority, &hp(false), 5, false);
        assert_eq!(e.as_slice(), &[Event::Ended { owner: A, reason: EndReason::LinkDown }]);
        // end_on_link_down, the board's call before the High Priority filter: once, then nothing.
        let mut s = Session::new();
        s.on_cnc(A, CnC::HighPriority, &hp(true), 0, true);
        assert_eq!(s.end_on_link_down(), Some(Event::Ended { owner: A, reason: EndReason::LinkDown }));
        assert_eq!(s.end_on_link_down(), None);
        assert_eq!(s.tick(10, true, false), None, "the tick finds no session to end");
        // With the link up again a run packet starts as after any LinkDown end (B5.4 restart).
        let e = s.on_cnc(A, CnC::HighPriority, &hp(true), 20, true);
        assert!(matches!(e.as_slice(), [Event::Started { owner: A, restart: true, .. }]), "{e:?}");
    }

    #[test]
    fn a_stale_high_priority_packet_feeds_no_watchdog_stops_nothing_and_retunes_nothing_b5_6() {
        // The board's routing (p2.rs): an owner's High Priority packet reaches the session layer
        // only if the order filter would not discard it; the key path's filter sees every one.
        use g7250_safety::hp_order::HpOrder;
        let numbered = |run: bool, seq: u32, word: u32| {
            let mut p = hp_tuned(run, word);
            p[..4].copy_from_slice(&seq.to_be_bytes());
            p
        };
        let route = |s: &mut Session, o: &mut HpOrder, p: &[u8], now: u64| {
            let reaches = hp_reaches_session(o, p);
            if reaches {
                s.on_cnc(A, CnC::HighPriority, p, now, true);
            }
            o.on_packet(u32::from_be_bytes([p[0], p[1], p[2], p[3]]), now, false, false, None);
            reaches
        };
        let mut s = Session::new();
        let mut o = HpOrder::new();
        for n in 1..=4u32 {
            assert!(route(&mut s, &mut o, &numbered(true, n, 0x1000_0000), n as u64 * 10));
        }
        assert!(o.numbered() && s.running());
        // From 40 ms on, only stale copies (run 1, a stop, again run 1), one every 300 ms: none
        // reaches the session, so none feeds the watchdog, none stops it, none retunes DDC0.
        for (i, run) in [true, false, true].into_iter().enumerate() {
            let t = 340 + 300 * i as u64;
            assert!(!route(&mut s, &mut o, &numbered(run, 3, 0x2000_0000), t), "stale");
            assert!(s.running(), "a stale stop stops nothing");
        }
        assert_eq!(s.ddc0_word, Some(0x1000_0000), "a stale packet retunes nothing");
        assert_eq!(o.stale, 3);
        // The watchdog counts from the last packet acted on (40 ms): it ends the session at 1040.
        assert_eq!(s.tick(1_039, true, true), None);
        assert_eq!(s.tick(1_040, true, true), Some(Event::Ended { owner: A, reason: EndReason::Watchdog }));
        // A packet too short for its number is left to the session layer's own length check.
        assert!(hp_reaches_session(&o, &[0, 0]));
    }

    #[test]
    fn a_restart_by_the_same_host_uses_the_receive_state_before_the_stop_0108() {
        // 0108's test: host A runs on 14.2 MHz, stops with a packet carrying DDC0 7.1 MHz; the
        // stop's fields are not applied, so DDC0 stays on 14.2 MHz through the stop, and a
        // restart that carries A's state keeps it (a host wanting another state sends it with,
        // or before, the restarting packet: B5.1a).
        let w = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        let mut s = Session::new();
        s.on_cnc(A, CnC::DdcSpecific, &[0u8; 1444], 0, true);
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, w(14_200_000)), 10, true);
        assert_eq!(s.ddc0_word, Some(w(14_200_000)));
        s.on_cnc(A, CnC::HighPriority, &hp_tuned(false, w(7_100_000)), 20, true);
        assert!(!s.running());
        assert_eq!(s.ddc0_word, Some(w(14_200_000)), "the stop packet does not retune");
        let e = s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, w(14_200_000)), 30, true);
        assert!(matches!(e.as_slice(), [Event::Started { restart: true, .. }]));
        assert_eq!(s.ddc0_word, Some(w(14_200_000)));
        assert!(s.ddc.is_some(), "the DDC-specific settings carried over");
    }

    #[test]
    fn a_receive_frequency_outside_the_range_is_tuned_as_sent_without_refusal_or_clamp_b6_8() {
        // rx_range is 0.5-30 MHz and 50-54 MHz (B4.8); outside it DDC0 is tuned as requested
        // (B6.8; B11.8), so the word goes unchanged into the set-up DDC0 runs with (ddc::want),
        // which rx_frame::config_frame writes as it is.
        let w = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        let d = Ddc { enable: true, rate_ksps: 192, size: 24 };
        for word in [0, w(100_000), w(499_999), w(30_000_001), w(40_000_000), w(54_000_001), w(61_440_000), u32::MAX] {
            let mut s = Session::new();
            s.on_cnc(A, CnC::HighPriority, &hp_tuned(true, word), 0, true);
            assert_eq!(s.ddc0_word, Some(word), "{word:#010x}");
            assert_eq!(crate::ddc::want(crate::stream::RUNNING, Some(d), s.ddc0_word), Some(crate::ddc::Setup { ksps: 192, word }));
        }
    }

    #[test]
    fn the_board_routing_of_stops_and_stale_packets_0108_and_b5_6() {
        // fw review L3: the routing p2.rs uses (hp_before_session), with a key path that keys.
        use g7250_safety::keypath::{KeyPath, Keyer, Requests, UnkeyReason};
        use g7250_safety::tx::{ARM_MAGIC, ArmContext, KeyContext, KeyPermit, Measured, RfActuator, Source, TxCore};
        struct Rf;
        impl RfActuator for Rf {
            fn unkey(&mut self) {}
        }
        impl Keyer for Rf {
            fn key(&mut self, _p: &KeyPermit<'_>) -> bool {
                true
            }
            fn cw_element(&mut self, _on: bool) {}
            fn atu_step(&mut self, _now: u64) -> Option<bool> {
                None
            }
        }
        let m = Measured { bias_words: Some([0; 3]), drive_map: Some(()), power_detector: Some(()), swr_limits: Some(()), temperature: Some(()), supply: Some(()), rf_off: Some(()), tr_timing: Some(()), underrun_ms: Some(50), reset_ram_kept: Some(()), atu: None };
        let mut tx = TxCore::new(1, &m);
        let v = tx.token() ^ ARM_MAGIC;
        tx.write_tx_arm(v, &ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, ..Default::default() }, &mut Rf);
        let ctx = KeyContext { freq_in_range: true, rf_path_ready: true, pa_enabled: true, mode_class_declared: true, ..Default::default() };
        let mut k = KeyPath::new();
        // Open, as the board sets them at start (0084's and 0085's fail-closed defaults).
        k.set_closed_bands(0);
        k.set_band_limits([u32::MAX; g7250_safety::keypath::TX_RANGES.len()]);
        k.pa_enable(true, &mut tx, &mut Rf);
        let w = |hz: u64| ((hz << 32) / 122_880_000) as u32;
        // A High Priority packet: number, run, PTT, DUC0.
        let pkt = |seq: u32, run: bool, ptt: bool, hz: u64| {
            let mut p = std::vec![0u8; 1444];
            p[..4].copy_from_slice(&seq.to_be_bytes());
            p[4] = run as u8 | (ptt as u8) << 1;
            p[329..333].copy_from_slice(&w(hz).to_be_bytes());
            p
        };
        // As p2.rs: a packet that goes on reaches the key path with its fields.
        let send = |k: &mut KeyPath, tx: &mut TxCore, p: &[u8], now: u64| {
            let on = hp_before_session(k, tx, &ctx, &mut Rf, p, now);
            if on && p[4] & 1 == 1 {
                k.on_high_priority(Requests::parse(p), now, tx, &ctx, &mut Rf);
            }
            on
        };
        for n in 1..=3 {
            assert!(send(&mut k, &mut tx, &pkt(n, true, false, 14_100_000), n as u64 * 10));
        }
        assert!(k.order.numbered());
        assert!(send(&mut k, &mut tx, &pkt(10, true, true, 14_100_000), 100));
        assert_eq!(k.keyed(), Some(Source::Ptt));
        // A stale run packet: the key path alone, counted; still keyed (its PTT is 1).
        assert!(!send(&mut k, &mut tx, &pkt(9, true, true, 21_200_000), 110));
        assert_eq!((k.keyed(), k.order.stale), (Some(Source::Ptt), 1));
        // A stale stop whose PTT bit says 1: read as 0 (0108 (a); spec on 7a7a501), so it
        // releases the key (reason 1); the session runs on (it does not go on).
        assert!(!send(&mut k, &mut tx, &pkt(9, false, true, 14_100_000), 120));
        assert_eq!((k.keyed(), k.tx_state() >> 16 & 0xFF), (None, UnkeyReason::Released as u32));
        assert_eq!(k.order.stale, 2);
        // Keyed again; a newer stop that carries DUC0 in another range: it goes on (the session
        // layer ends the session), and its DUC0 is not applied: no retune unkey (reason 6).
        assert!(send(&mut k, &mut tx, &pkt(11, true, false, 14_100_000), 130));
        assert!(send(&mut k, &mut tx, &pkt(12, true, true, 14_100_000), 150));
        assert_eq!(k.keyed(), Some(Source::Ptt));
        assert!(send(&mut k, &mut tx, &pkt(13, false, true, 21_200_000), 160));
        assert_eq!(k.keyed(), Some(Source::Ptt), "no retune from the stop's DUC0");
    }

    /// B10.5 (spec c2232be0; gate 349 N1, gate 350 N1; T-A3-81): before the keyed timeout acts,
    /// port 1027 is asked; a held datagram defers it to its read, at most KEYED_TIMEOUT_HELD_MS,
    /// whoever sent it. The socket is asked only when the timeout would act.
    #[test]
    fn the_keyed_timeout_waits_for_a_held_high_priority_datagram_at_most_3_ms_gate_349_350() {
        let asked = core::cell::Cell::new(0);
        let held = |h: bool| {
            let a = &asked;
            move || {
                a.set(a.get() + 1);
                h
            }
        };
        assert_eq!(KEYED_TIMEOUT_HELD_MS, 3);
        // Not due (age 500 of 500): the timeout as set, the socket not asked.
        assert_eq!(keyed_timeout_in_force(500, true, 1_500, 1_000, held(true)), 500);
        // Unkeyed: never asked.
        assert_eq!(keyed_timeout_in_force(500, false, 1_501, 1_000, held(true)), 500);
        assert_eq!(asked.get(), 0, "asked only when the timeout would act");
        // Due, a datagram held: it waits, up to 3 ms past the timeout.
        for age in 501..=503 {
            assert_eq!(keyed_timeout_in_force(500, true, 1_000 + age, 1_000, held(true)), 503, "age {age}");
        }
        assert_eq!(asked.get(), 3);
        // Past the bound: it acts, held or not (another sender cannot hold it off).
        assert_eq!(keyed_timeout_in_force(500, true, 1_504, 1_000, held(true)), 500);
        assert_eq!(asked.get(), 3, "not asked past the bound");
        // Due, the socket empty: it acts at once.
        assert_eq!(keyed_timeout_in_force(500, true, 1_501, 1_000, held(false)), 500);
        // The bound with the tick's longest gap and the stamp's lag stays within B10.5's 10 ms.
        assert!(KEYED_TIMEOUT_HELD_MS as u64 + 7 <= 10, "the wait, 5 ms of tick gap, 1 ms of lag and 1 of rounding");
        assert_eq!(SAFETY_TICK_DUE_US, 2_000);
    }

    /// T-A3-76: the safety tick from a check once 2 ms old, and at a pending unkey's RF-gone time
    /// once, when no tick ran since it came.
    #[test]
    fn the_safety_tick_is_due_every_2_ms_and_at_a_pending_unkey_s_rf_gone_time_t_a3_76() {
        assert!(!safety_tick_due(1_999, 0, None));
        assert!(safety_tick_due(2_000, 0, None));
        // RF gone due at 1 500: due there, not before, and not again once a tick ran past it.
        assert!(!safety_tick_due(1_499, 0, Some(1_500)));
        assert!(safety_tick_due(1_500, 0, Some(1_500)));
        assert!(!safety_tick_due(1_600, 1_500, Some(1_500)), "the tick at RF gone ran");
        assert!(safety_tick_due(3_500, 1_500, Some(1_500)), "and the 2 ms rule goes on");
        // A due time already behind the last tick changes nothing.
        assert!(!safety_tick_due(1_000, 900, Some(800)));
    }

    /// emu's T-A3-76 on 0b86cc4f (140 of 1005 unkeys 1.25 to 2.36 ms past t_rf_off): the RF-gone
    /// time fell in a pass's tail, after its last check, and the sleep dropped it as past. Going to
    /// sleep with it past and no tick since, the task wakes at once; a time to come wakes it then;
    /// one a tick has judged, or none, sets no wake.
    #[test]
    fn going_to_sleep_with_the_rf_gone_time_past_and_unjudged_the_net_task_wakes_at_once_t_a3_76() {
        assert_eq!(safety_wake_us(1_600, 1_000, Some(1_500)), Some(1_600), "past and unjudged: at once, not dropped");
        assert_eq!(safety_wake_us(1_500, 1_000, Some(1_500)), Some(1_500), "at the time itself");
        assert_eq!(safety_wake_us(1_400, 1_000, Some(1_500)), Some(1_500), "to come: then");
        assert_eq!(safety_wake_us(1_600, 1_550, Some(1_500)), None, "a tick judged it");
        assert_eq!(safety_wake_us(1_600, 1_000, None), None, "no unkey pending");
        // Every wake it gives is a time the tick is due at (the check after the wake runs it).
        for now in [1_400u64, 1_500, 1_600, 3_000] {
            if let Some(w) = safety_wake_us(now, 1_000, Some(1_500)) {
                assert!(safety_tick_due(w.max(now), 1_000, Some(1_500)), "due at the wake {w} (now {now})");
            }
        }
    }

    /// emu's T-A3-76 on 987f7d80: the two longest unkeys fell in the DHCP renewal's borrow of
    /// socket 7, whose sleep (2 ms, or the status time) took no RF-gone wake. The loop's sleeps'
    /// deadlines now take [`sleep_bound_us`]: whatever the sleep's own length (the DHCP 2 ms,
    /// the receive error's 1 or 100 ms, the main sleep's up to IDLE_MAX_MS) and
    /// wherever the sleep starts before the RF-gone time, it ends at that time at the latest; one
    /// starting after it, unjudged, ends at once; the tick is due at the end in both.
    #[test]
    fn every_net_task_sleep_ends_by_the_rf_gone_time_whatever_its_own_length_t_a3_76() {
        let (last, gone) = (10_000u64, 28_070_000u64);
        for len in [1_000u64, 2_000, 100_000, 1_000_000] {
            for start in (gone - 3_000..gone + 3_000).step_by(7) {
                let end = sleep_bound_us(start + len, start, last, Some(gone), None);
                assert!(end <= gone.max(start), "a sleep of {len} us from {start} ends at {end}");
                assert!(end >= start, "never before its start");
                assert!(safety_tick_due(end.max(start), last, Some(gone)), "the tick is due at its end ({start}, {len})");
            }
        }
        // Judged, or none pending: the sleep keeps its own deadline.
        assert_eq!(sleep_bound_us(30_000, 28_200, 28_100, Some(28_070), None), 30_000);
        assert_eq!(sleep_bound_us(30_000, 28_000, 0, None, None), 30_000);
        // A key's settle end: then, and never sooner than 1 ms from now (no wake at once on it).
        assert_eq!(sleep_bound_us(30_000, 28_000, 0, None, Some(29_250)), 29_250);
        assert_eq!(sleep_bound_us(30_000, 28_500, 0, None, Some(20_000)), 29_500);
        assert_eq!(sleep_bound_us(30_000, 28_000, 0, None, Some(40_000)), 30_000);
        // Both: the sooner.
        assert_eq!(sleep_bound_us(30_000, 28_000, 0, Some(28_300), Some(29_000)), 28_300);
    }
}
