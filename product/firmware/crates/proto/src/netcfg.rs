// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Network configuration C-1 (spec A1.6): static or DHCP; address, netmask, gateway.
//!
//! The factory default is TBD in the spec (Table A1-4 C-1, HIS-14). Until it is fixed, this
//! firmware uses DHCP at power-on (A1.11: "the DHCP exchange at power-on runs before the P2
//! sockets are opened") and, without a lease, an IPv4 link-local address (RFC 3927) derived from
//! the MAC. Spec question SQ-F2-1.

pub type Ip = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Static,
    Dhcp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetConfig {
    pub mode: Mode,
    pub ip: Ip,
    pub mask: Ip,
    pub gateway: Ip,
}

/// Where the address in use came from (logged; A1.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Static,
    Dhcp,
    LinkLocal,
    SetIp,
}

impl NetConfig {
    /// This firmware's interim factory default (see module doc).
    pub const FACTORY: NetConfig = NetConfig { mode: Mode::Dhcp, ip: [0; 4], mask: [0; 4], gateway: [0; 4] };
}

pub fn u32_of(ip: Ip) -> u32 {
    u32::from_be_bytes(ip)
}

pub fn ip_of(v: u32) -> Ip {
    v.to_be_bytes()
}

/// Directed broadcast address of the subnet (B3.2: discovery to it MUST be answered).
pub fn directed_broadcast(ip: Ip, mask: Ip) -> Ip {
    ip_of(u32_of(ip) | !u32_of(mask))
}

/// True if `other` lies in the subnet of `ip`/`mask` (B3.9 Set IP to a unicast or directed
/// broadcast address is accepted only from inside the subnet).
pub fn in_subnet(ip: Ip, mask: Ip, other: Ip) -> bool {
    let m = u32_of(mask);
    u32_of(ip) & m == u32_of(other) & m
}

/// `src` is inside the radio's own subnet, the address and netmask in use (B11.15; A1.10 S4):
/// the one test of C&C, DUC I&Q and register packets and of management requests. An unusable
/// mask holds no source (fail closed). While the radio uses an IPv4 link-local address, any source counts as
/// inside (0111, as B3.9 does for Set IP): no router forwards to or from a link-local
/// address ([RFC3927] 2.7), so every packet comes from the radio's own link.
pub fn own_subnet(ip: Ip, mask: Ip, src: Ip) -> bool {
    is_link_local(ip) || (valid_mask(mask) && in_subnet(ip, mask, src))
}

/// An IPv4 link-local address, 169.254.0.0/16 ([RFC3927]).
pub fn is_link_local(ip: Ip) -> bool {
    ip[0] == 169 && ip[1] == 254
}

/// A usable host netmask: contiguous ones from the top, not /0, /31 or /32.
#[inline(never)]
pub fn valid_mask(mask: Ip) -> bool {
    let m = u32_of(mask);
    let ones = m.leading_ones();
    (1..=30).contains(&ones) && m.count_ones() == ones
}

/// A usable unicast host address in its subnet.
pub fn valid_host(ip: Ip, mask: Ip) -> bool {
    if !valid_mask(mask) {
        return false;
    }
    let v = u32_of(ip);
    let host = v & !u32_of(mask);
    let first = ip[0];
    host != 0 && host != !u32_of(mask) && first != 0 && first != 127 && first < 224
}

/// The configuration after a Set IP to a non-zero address (B3.9, spec 56197e4; T-B3-34): keep
/// the netmask if the new address lies in the current subnet, else 255.255.255.0; keep the
/// gateway if it lies inside the resulting subnet, else clear it. (0.0.0.0 selects DHCP and is
/// handled by the caller.)
pub fn after_set_ip(current: &NetConfig, ip: Ip) -> NetConfig {
    let same_subnet = valid_mask(current.mask) && in_subnet(current.ip, current.mask, ip) && valid_host(ip, current.mask);
    let mask = if same_subnet { current.mask } else { [255, 255, 255, 0] };
    let gateway = if current.gateway != [0; 4] && in_subnet(ip, mask, current.gateway) { current.gateway } else { [0; 4] };
    NetConfig { mode: Mode::Static, ip, mask, gateway }
}

/// RFC 3927 link-local address 169.254.1.0-169.254.254.255 from the MAC (section 2.1: a
/// pseudo-random number generator seeded from the MAC), mask 255.255.0.0. `attempt` selects the
/// next candidate after a conflict.
pub fn link_local(mac: [u8; 6], attempt: u32) -> NetConfig {
    // FNV-1a over the MAC and the attempt number.
    let mut h: u32 = 0x811C_9DC5;
    for b in mac.iter().chain(attempt.to_le_bytes().iter()) {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let n = h % (254 * 256 - 256); // 0 .. 65023
    let v = 0xA9FE_0100 + n; // 169.254.1.0 + n, at most 169.254.254.255
    NetConfig { mode: Mode::Static, ip: ip_of(v), mask: [255, 255, 0, 0], gateway: [0; 4] }
}

/// How a stored C-1 change is applied while running, after the reply (A1.6). Socket 7 is open
/// whenever the network is up, apart from a DHCP borrow of at most 2 s (A1.2, A1.11; 0041), so
/// only a change of the address in use closes the sockets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// Nothing changes on the chip: DHCP stays the address mode and its client goes on.
    Keep,
    /// The same static address and netmask: only the gateway is set; no socket closes.
    Gateway,
    /// Another address or mode: the sockets close and the configuration comes up again.
    Reconfigure,
    /// Into DHCP mode from static mode (a static address, or its link-local fall-back after a
    /// conflict): no address change in itself; the DHCP client starts and borrows socket 7 at
    /// most 2 s per exchange (A1.11 "Change into DHCP mode while running"; 0082).
    StartDhcp,
}

/// The way to apply `want` over `current`. `dhcp_running`: the address in use is DHCP's, or
/// the link-local fall-back with the DHCP client running. A static `want` that is not a usable
/// host is brought up as DHCP, as at the start.
pub fn apply_plan(dhcp_running: bool, current: &NetConfig, want: &NetConfig) -> Apply {
    if want.mode == Mode::Static && valid_host(want.ip, want.mask) {
        if !dhcp_running && current.ip == want.ip && current.mask == want.mask {
            return if current.gateway == want.gateway { Apply::Keep } else { Apply::Gateway };
        }
        return Apply::Reconfigure;
    }
    if dhcp_running { Apply::Keep } else { Apply::StartDhcp }
}

/// The C-1 configuration of the stored items (address mode, address, netmask, gateway of Table
/// M-3), as a start brings it up: the configuration survives a restart (A1.6). `None` when they
/// are no valid configuration under the checks of `SET_CONFIG` (A1.6 C-4): a mode other than 0
/// or 1, a static mode without a usable host address, or a gateway outside its subnet.
pub fn from_items(mode: Option<u8>, ip: Option<Ip>, mask: Option<Ip>, gateway: Option<Ip>) -> Option<NetConfig> {
    match mode {
        None | Some(0) => Some(NetConfig::FACTORY),
        Some(1) => {
            let (Some(ip), Some(mask)) = (ip, mask) else { return None };
            let gateway = gateway.unwrap_or([0; 4]);
            let usable = valid_host(ip, mask) && (gateway == [0; 4] || in_subnet(ip, mask, gateway));
            usable.then_some(NetConfig { mode: Mode::Static, ip, mask, gateway })
        }
        _ => None,
    }
}

/// The C-1 configuration a start brings up (A1.6: the configuration survives a restart), and the
/// line that names it. `record` is the stored configuration record, `None` when the store holds
/// none that passed its check (an erased store, the state after a FACTORY_RESET's erase, or a
/// record that fails its check). The factory configuration unless the record decodes and its C-1
/// items are valid.
pub fn at_start(record: Option<&[u8]>) -> (NetConfig, &'static str) {
    let Some(r) = record else {
        return (NetConfig::FACTORY, "network at start: factory configuration (no stored configuration)");
    };
    let Ok(c) = crate::mgmt::payload::Config::decode(r) else {
        return (NetConfig::FACTORY, "network at start: factory configuration (stored configuration not readable)");
    };
    match from_items(c.address_mode, c.address, c.netmask, c.gateway) {
        Some(c) if c.mode == Mode::Static => (c, "network at start: stored configuration (static)"),
        Some(c) => (c, "network at start: stored configuration (DHCP)"),
        None => (NetConfig::FACTORY, "network at start: factory configuration (stored C-1 items not valid)"),
    }
}

/// What an address conflict on the address in use leads to (A1.6 C-4; A1.11 "Conflict on a
/// DHCP or static address"; 0049 point 4). Each is an address change of A1.11a.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnConflict {
    /// A leased address: DHCPDECLINE, link-local, DHCP again.
    Decline,
    /// A link-local address in use (no static address configured on it): the next candidate.
    LinkLocalAgain,
    /// A static address: back to this previous configuration, in mode and items (C-4).
    Previous(NetConfig),
    /// A static address with no usable previous configuration: link-local.
    LinkLocal,
}

/// `in_use` is the address on the chip, `configured` the C-1 configuration it came from (a
/// link-local fall-back holds a link-local address under either mode), `prev` the
/// configuration before the last change. A previous configuration in DHCP mode is always
/// usable; a static one only when it is a usable host other than the address in conflict.
pub fn on_conflict(leased: bool, in_use: &NetConfig, configured: &NetConfig, prev: Option<NetConfig>) -> OnConflict {
    if leased {
        return OnConflict::Decline;
    }
    let static_in_use = configured.mode == Mode::Static && configured.ip == in_use.ip;
    if !static_in_use {
        return if in_use.ip[..2] == [169, 254] { OnConflict::LinkLocalAgain } else { OnConflict::LinkLocal };
    }
    match prev {
        Some(p) if p.mode == Mode::Dhcp => OnConflict::Previous(p),
        Some(p) if valid_host(p.ip, p.mask) && p.ip != in_use.ip => OnConflict::Previous(p),
        _ => OnConflict::LinkLocal,
    }
}

/// Whether the CH394's own MAC address can be used on the link: not all zeros, not all ones, not
/// a group address (B3.6; 0117 proposed, default (a)).
pub fn usable_mac(m: [u8; 6]) -> bool {
    m != [0; 6] && m != [0xFF; 6] && m[0] & 1 == 0
}

/// The fallback MAC address from the MCU's 96-bit unique ID (RM0468, "Unique device ID
/// register"): a locally administered unicast address (first byte 0x02), by a fixed function, so
/// the same unit gets the same address across starts and builds (0117 proposed, default (a)).
pub fn mac_from_uid(uid: [u32; 3]) -> [u8; 6] {
    let mut h: u32 = 0x811C_9DC5;
    for w in uid {
        for b in w.to_le_bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    let x = (uid[0] ^ uid[1].rotate_left(11) ^ uid[2].rotate_left(23)).to_be_bytes();
    [0x02, x[1] ^ (h >> 24) as u8, x[2], x[3], (h >> 8) as u8, h as u8]
}

/// The least time between two Set IP store writes (B3.9; 0121 (a)): 60 s.
pub const SET_IP_WRITE_MS: u64 = 60_000;

/// The time a Set IP store write ended, for [`SetIpWrites::wrote`]: the µs clock rounded up to
/// the next ms. A later `now_ms` (the clock truncated to ms) at least 60 000 above it is then at
/// least 60 s after the end of the write.
pub const fn write_end_ms(end_us: u64) -> u64 {
    end_us.div_ceil(1000)
}

/// The store write of Set IP in time (B3.9, 0121 (a)): a Set IP is applied and logged at once,
/// but written at most once per 60 s; one within 60 s of the last write waits, and the newest
/// address is written once the 60 s have passed. A reset before that starts with the address last
/// stored. A deferred write also waits while a P2 session runs: the G7250 starts no flash work of
/// its own then (B2.3 "Flash work"). Only the Set IP path; SET_CONFIG and the calibration set are
/// not capped. Whether a write equals the stored address is the store's check (compare first).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SetIpWrites {
    /// When the store last took a Set IP write, ms.
    last_ms: Option<u64>,
    /// The newest address waiting for its write.
    pending: Option<NetConfig>,
}

impl SetIpWrites {
    pub const fn new() -> Self {
        SetIpWrites { last_ms: None, pending: None }
    }

    fn due(&self, now_ms: u64) -> bool {
        self.last_ms.is_none_or(|t| now_ms.saturating_sub(t) >= SET_IP_WRITE_MS)
    }

    /// A Set IP applied at `now_ms`: `Some` to write now, `None` when it waits ([`Self::poll`]).
    /// A Set IP ends the session it arrives in, so no session runs here.
    pub fn set_ip(&mut self, now_ms: u64, want: NetConfig) -> Option<NetConfig> {
        if self.due(now_ms) {
            self.pending = None;
            Some(want)
        } else {
            self.pending = Some(want);
            None
        }
    }

    /// Every pass: the waiting address to write now, once 60 s have passed since the last write
    /// and while no P2 session runs.
    pub fn poll(&mut self, now_ms: u64, session_runs: bool) -> Option<NetConfig> {
        if self.pending.is_some() && !session_runs && self.due(now_ms) {
            self.pending.take()
        } else {
            None
        }
    }

    /// The store took a write (it wrote a record: the address differed from the stored one).
    /// `end_ms`: when the write ended, rounded up ([`write_end_ms`]), so that the next write
    /// starts no earlier than 60 s after every part of this one, whatever the ms truncation of
    /// the clock and however long the write took (B3.9 "at most once per 60 s"; 0121; emu ek30
    /// on 5a33f2a7, T-B3-36: two writes 59.999416 s apart).
    pub fn wrote(&mut self, end_ms: u64) {
        self.last_ms = Some(end_ms);
    }

    pub fn pending(&self) -> Option<&NetConfig> {
        self.pending.as_ref()
    }

    /// A newer network configuration took over (a SET_CONFIG change, or the C-4 fall-back after an
    /// address conflict): the waiting Set IP address is not written.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// When the waiting write falls due, ms (for the loop's sleep); `None` with nothing waiting.
    pub fn due_at(&self) -> Option<u64> {
        self.pending.map(|_| self.last_ms.map_or(0, |t| t + SET_IP_WRITE_MS))
    }
}

/// The A1.7 log line of the netmask and gateway a Set IP applied (B3.9 "Netmask and gateway after
/// Set IP"; gap map row B3.9-m). With DHCP selected (address 0.0.0.0) they come from the lease.
/// The board logs this text after the "Set IP ... from ..." line (net.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetIpApplied {
    pub mask: Ip,
    pub gateway: Ip,
    pub dhcp: bool,
}

impl core::fmt::Display for SetIpApplied {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.dhcp {
            return f.write_str("Set IP: DHCP selected; netmask and gateway from the lease");
        }
        let ([a, b, c, d], [e, g, h, i]) = (self.mask, self.gateway);
        write!(f, "Set IP: netmask {a}.{b}.{c}.{d} gateway {e}.{g}.{h}.{i} applied")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_ip_store_writes_at_most_once_per_60_s_the_newest_after_and_none_during_a_session_0121_t_b3_36() {
        let a = NetConfig { mode: Mode::Static, ip: [192, 168, 1, 10], mask: [255, 255, 255, 0], gateway: [0; 4] };
        let b = NetConfig { ip: [192, 168, 1, 11], ..a };
        let mut w = SetIpWrites::new();
        // T-B3-36: 20 Set IPs alternating within 1 s: the first is written, the rest wait.
        let mut writes = std::vec::Vec::new();
        for k in 0..20u64 {
            let want = if k % 2 == 0 { a } else { b };
            if let Some(x) = w.set_ip(1_000 + 50 * k, want) {
                writes.push((1_000 + 50 * k, x));
                w.wrote(1_000 + 50 * k);
            }
        }
        assert_eq!(writes, [(1_000, a)]);
        assert_eq!(w.pending(), Some(&b), "the newest waits");
        // Not before 60 s after the write; at 60 s, the newest; then nothing more.
        assert_eq!(w.poll(60_999, false), None);
        assert_eq!(w.poll(61_000, false), Some(b));
        w.wrote(61_000);
        assert_eq!(w.poll(200_000, false), None);
        // A Set IP 60 s or more after the last write is written at once.
        assert_eq!(w.set_ip(121_000, a), Some(a));
        // One within 60 s waits; while a P2 session runs the wait goes on past 60 s (B2.3).
        w.wrote(121_000);
        assert_eq!(w.set_ip(130_000, b), None);
        assert_eq!(w.poll(181_000, true), None, "a session runs: no flash work of its own");
        assert_eq!(w.poll(190_000, false), Some(b));
        // The time it falls due, and a cancel by a newer configuration.
        let mut w = SetIpWrites::new();
        w.set_ip(0, a);
        w.wrote(0);
        assert_eq!((w.set_ip(5_000, b), w.due_at()), (None, Some(60_000)));
        w.cancel();
        assert_eq!((w.due_at(), w.poll(70_000, false)), (None, None), "cancelled: never written");
        // A write the store skipped (the same address) does not start a new 60 s.
        let mut w = SetIpWrites::new();
        assert_eq!(w.set_ip(0, a), Some(a));
        assert_eq!(w.set_ip(10, b), Some(b), "no write was taken, so none to wait for");
    }

    #[test]
    fn the_next_set_ip_write_starts_a_full_60_s_after_the_end_of_the_last_whatever_the_ms_truncation_0121_t_b3_36_emu_ek30() {
        let a = NetConfig { mode: Mode::Static, ip: [192, 168, 1, 10], mask: [255, 255, 255, 0], gateway: [0; 4] };
        let b = NetConfig { ip: [192, 168, 1, 11], ..a };
        assert_eq!((write_end_ms(10_000_000), write_end_ms(10_000_001), write_end_ms(10_000_999)), (10_000, 10_001, 10_001));
        // emu ek30: a write that ended at 10.000584 s on the µs clock, then a Set IP waiting. With
        // the end truncated (10_000 ms) it fell due at a now_ms of 70_000, which a clock at
        // 70.000000 s gives: 59.999416 s after the write. Rounded up, never before 70.000584 s.
        let end_us = 10_000_584;
        let mut w = SetIpWrites::new();
        assert_eq!(w.set_ip(10_000, a), Some(a));
        w.wrote(write_end_ms(end_us));
        assert_eq!(w.set_ip(10_500, b), None);
        for now_us in [70_000_000u64, 70_000_584, 70_000_999] {
            assert_eq!(w.poll(now_us / 1000, false), None, "{now_us} µs: under 60 s after the end");
        }
        let now_us = 70_001_000;
        assert!(now_us - end_us >= SET_IP_WRITE_MS * 1000);
        assert_eq!(w.poll(now_us / 1000, false), Some(b));
        assert_eq!(w.due_at(), None);
        // For every end in a ms and every first poll that falls due, the gap is 60 s or more.
        for end_us in [5_000_000u64, 5_000_001, 5_000_500, 5_000_999] {
            let mut w = SetIpWrites::new();
            w.set_ip(0, a);
            w.wrote(write_end_ms(end_us));
            w.set_ip(1, b);
            assert_eq!(w.clone().poll(end_us / 1000 + 59_999, false), None);
            let first = (end_us + 59_998_000..end_us + 60_002_000).find(|t| w.clone().poll(t / 1000, false).is_some()).unwrap();
            assert!(first - end_us >= 60_000_000 && first - end_us < 60_001_000, "{end_us}: {first}");
        }
    }

    #[test]
    fn the_fallback_mac_is_a_fixed_locally_administered_unicast_function_of_the_unique_id_0117_t_b3_35() {
        // Pinned: a change of the function would give a unit another address after an update.
        assert_eq!(mac_from_uid([0x0012_3456, 0x789A_BCDE, 0xF012_3456]), [0x02, 0xCF, 0xCE, 0x88, 0x88, 0x0D]);
        for uid in [[0u32; 3], [u32::MAX; 3], [1, 2, 3], [0x0012_3456, 0x789A_BCDE, 0xF012_3457]] {
            let m = mac_from_uid(uid);
            assert_eq!(m[0], 0x02, "locally administered, unicast");
            assert!(usable_mac(m));
            assert_eq!(m, mac_from_uid(uid), "the same every time");
        }
        assert_ne!(mac_from_uid([1, 2, 3]), mac_from_uid([1, 2, 4]));
        // What the CH394 may hold: all zeros, all ones and a group address are not used.
        assert!(!usable_mac([0; 6]) && !usable_mac([0xFF; 6]) && !usable_mac([0x01, 0, 0, 0, 0, 1]));
        assert!(usable_mac([0x00, 0x11, 0x22, 0x33, 0x44, 0x55]));
    }

    #[test]
    fn own_subnet_is_the_address_and_mask_in_use_b11_15() {
        let (ip, mask) = ([192, 168, 1, 20], [255, 255, 255, 0]);
        assert!(own_subnet(ip, mask, [192, 168, 1, 7]));
        assert!(own_subnet(ip, mask, [192, 168, 1, 0]) && own_subnet(ip, mask, [192, 168, 1, 255]), "the subnet's edges are inside it");
        assert!(!own_subnet(ip, mask, [192, 168, 0, 255]) && !own_subnet(ip, mask, [192, 168, 2, 0]), "one past each edge: outside");
        assert!(!own_subnet(ip, mask, [10, 99, 0, 20]), "T-B11-12's source");
        // A /30 and a /8: the mask in use, not a fixed /24.
        assert!(own_subnet([10, 0, 0, 1], [255, 255, 255, 252], [10, 0, 0, 3]) && !own_subnet([10, 0, 0, 1], [255, 255, 255, 252], [10, 0, 0, 4]));
        assert!(own_subnet([10, 1, 2, 3], [255, 0, 0, 0], [10, 200, 0, 1]) && !own_subnet([10, 1, 2, 3], [255, 0, 0, 0], [11, 0, 0, 1]));
        // An unusable mask holds no source: nothing is taken (fail closed).
        for bad in [[0, 0, 0, 0], [255, 255, 255, 255], [255, 255, 255, 254], [255, 0, 255, 0]] {
            assert!(!own_subnet(ip, bad, [192, 168, 1, 7]), "{bad:?}");
        }
    }

    #[test]
    fn while_link_local_any_source_is_inside_the_own_subnet_0111() {
        // 0111 item 1: while link-local, C&C, DUC I&Q, register packets and management
        // (item 3) are taken from any source, as Set IP is (B3.9): a host on the link with a
        // routable address, as on a direct cable ([RFC3927] 2.11; the emulator's 10.99.0.20).
        let ll = ([169, 254, 7, 9], [255, 255, 0, 0]);
        for src in [[169, 254, 1, 1], [10, 99, 0, 20], [192, 168, 1, 7], [8, 8, 8, 8]] {
            assert!(own_subnet(ll.0, ll.1, src), "{src:?}");
        }
        assert!(is_link_local([169, 254, 0, 1]) && !is_link_local([169, 253, 0, 1]) && !is_link_local([10, 169, 254, 1]));
        // Item 2: a leased or static address keeps its subnet.
        assert!(!own_subnet([192, 168, 1, 20], [255, 255, 255, 0], [10, 99, 0, 20]));
        assert!(!own_subnet([10, 99, 0, 5], [255, 255, 255, 0], [169, 254, 1, 1]), "a link-local source to a leased radio stays outside");
    }

    #[test]
    fn a_c1_change_closes_the_sockets_only_for_another_address_t_a1_86_t_a1_100() {
        let st = NetConfig { mode: Mode::Static, ip: [192, 168, 1, 20], mask: [255, 255, 255, 0], gateway: [192, 168, 1, 1] };
        let ll = link_local([2, 0, 0, 0, 0x72, 0x50], 0);
        // DHCP (or its link-local fall-back) in use, the stored mode still DHCP: a gateway
        // item, or any other C-1 item that leaves the mode, changes nothing on the chip.
        assert_eq!(apply_plan(true, &ll, &NetConfig::FACTORY), Apply::Keep);
        assert_eq!(apply_plan(true, &ll, &NetConfig { mode: Mode::Static, ip: [0; 4], ..NetConfig::FACTORY }), Apply::Keep, "not a usable host: DHCP");
        // The same static address: the gateway in place, or nothing.
        assert_eq!(apply_plan(false, &st, &NetConfig { gateway: [192, 168, 1, 254], ..st }), Apply::Gateway);
        assert_eq!(apply_plan(false, &st, &st), Apply::Keep);
        // Another address, netmask or mode: brought up again.
        assert_eq!(apply_plan(false, &st, &NetConfig { ip: [192, 168, 1, 21], ..st }), Apply::Reconfigure);
        assert_eq!(apply_plan(false, &st, &NetConfig { mask: [255, 255, 0, 0], ..st }), Apply::Reconfigure);
        assert_eq!(apply_plan(false, &st, &NetConfig::FACTORY), Apply::StartDhcp, "static to DHCP");
        assert_eq!(apply_plan(false, &st, &NetConfig { mode: Mode::Static, ip: [0; 4], ..st }), Apply::StartDhcp, "not a usable host: DHCP");
        assert_eq!(apply_plan(true, &ll, &st), Apply::Reconfigure, "DHCP to static");
    }

    #[test]
    fn a_start_brings_up_the_stored_c1_items_a1_6() {
        let (ip, mask, gw) = ([192, 168, 1, 20], [255, 255, 255, 0], [192, 168, 1, 1]);
        assert_eq!(from_items(Some(1), Some(ip), Some(mask), Some(gw)), Some(NetConfig { mode: Mode::Static, ip, mask, gateway: gw }));
        assert_eq!(from_items(Some(1), Some(ip), Some(mask), None), Some(NetConfig { mode: Mode::Static, ip, mask, gateway: [0; 4] }));
        let ll = [169, 254, 77, 77];
        assert_eq!(from_items(Some(1), Some(ll), Some([255, 255, 0, 0]), Some([0; 4])).map(|c| c.ip), Some(ll), "a static link-local address");
        // DHCP mode, whatever address items it holds.
        assert_eq!(from_items(Some(0), Some(ip), Some(mask), Some(gw)), Some(NetConfig::FACTORY));
        assert_eq!(from_items(None, None, None, None), Some(NetConfig::FACTORY));
        // Invalid items: the caller falls back to the factory configuration and logs it.
        assert_eq!(from_items(Some(2), Some(ip), Some(mask), None), None, "unknown mode");
        assert_eq!(from_items(Some(1), None, Some(mask), None), None, "no address");
        assert_eq!(from_items(Some(1), Some(ip), None, None), None, "no netmask");
        assert_eq!(from_items(Some(1), Some([192, 168, 1, 255]), Some(mask), None), None, "not a host");
        assert_eq!(from_items(Some(1), Some(ip), Some([255, 0, 255, 0]), None), None, "bad netmask");
        assert_eq!(from_items(Some(1), Some(ip), Some(mask), Some([10, 0, 0, 1])), None, "gateway outside the subnet");
    }

    #[test]
    fn a_start_on_an_erased_store_or_a_bad_record_brings_up_the_factory_configuration() {
        use crate::mgmt::payload::{Config, MAX_CONFIG};
        let enc = |c: &Config| {
            let mut b = [0u8; MAX_CONFIG];
            let n = c.encode(&mut b).unwrap();
            b[..n].to_vec()
        };
        // An erased store (a new radio, a FACTORY_RESET's erase), or a record that fails its
        // check (the store returns none).
        assert_eq!(at_start(None), (NetConfig::FACTORY, "network at start: factory configuration (no stored configuration)"));
        // A record that does not decode: erased flash content, a cut TLV.
        for r in [&[0xFF; 16][..], &[1, 0, 4, 192, 168][..]] {
            assert_eq!(at_start(Some(r)), (NetConfig::FACTORY, "network at start: factory configuration (stored configuration not readable)"));
        }
        // An empty record, and the factory record: DHCP.
        assert_eq!(at_start(Some(&[])).0, NetConfig::FACTORY);
        assert_eq!(at_start(Some(&enc(&Config::factory()))), (NetConfig::FACTORY, "network at start: stored configuration (DHCP)"));
        // C-1 items that are not valid.
        let bad = Config { address_mode: Some(1), address: None, ..Config::factory() };
        assert_eq!(at_start(Some(&enc(&bad))), (NetConfig::FACTORY, "network at start: factory configuration (stored C-1 items not valid)"));
        // A valid static record.
        let (ip, mask) = ([192, 168, 1, 20], [255, 255, 255, 0]);
        let st = Config { address_mode: Some(1), address: Some(ip), netmask: Some(mask), gateway: None, ..Config::factory() };
        assert_eq!(at_start(Some(&enc(&st))), (NetConfig { mode: Mode::Static, ip, mask, gateway: [0; 4] }, "network at start: stored configuration (static)"));
    }

    #[test]
    fn a_conflict_on_a_static_address_goes_back_to_the_previous_mode_t_a1_73() {
        let ll = link_local([2, 0, 0, 0, 0x72, 0x50], 0);
        // T-A1-73 part 2: DHCP mode on its link-local fall-back, then static 169.254.77.77.
        let st = NetConfig { mode: Mode::Static, ip: [169, 254, 77, 77], mask: [255, 255, 0, 0], gateway: [0; 4] };
        assert_eq!(on_conflict(false, &st, &st, Some(NetConfig::FACTORY)), OnConflict::Previous(NetConfig::FACTORY));
        // The same while a lease was held before.
        let lease = NetConfig { mode: Mode::Dhcp, ip: [192, 168, 1, 20], mask: [255, 255, 255, 0], gateway: [192, 168, 1, 1] };
        assert_eq!(on_conflict(false, &st, &st, Some(lease)), OnConflict::Previous(lease));
        // Static before static: the previous one, unless it is the address in conflict.
        let a = NetConfig { mode: Mode::Static, ip: [192, 168, 1, 30], mask: [255, 255, 255, 0], gateway: [0; 4] };
        let b = NetConfig { ip: [192, 168, 1, 31], ..a };
        assert_eq!(on_conflict(false, &b, &b, Some(a)), OnConflict::Previous(a));
        assert_eq!(on_conflict(false, &b, &b, Some(b)), OnConflict::LinkLocal);
        assert_eq!(on_conflict(false, &b, &b, None), OnConflict::LinkLocal);
        // Not a static address in use: a lease, or a link-local address under either mode.
        assert_eq!(on_conflict(true, &lease, &NetConfig::FACTORY, Some(a)), OnConflict::Decline);
        assert_eq!(on_conflict(false, &ll, &NetConfig::FACTORY, Some(a)), OnConflict::LinkLocalAgain);
        assert_eq!(on_conflict(false, &ll, &b, Some(a)), OnConflict::LinkLocalAgain, "static mode on its link-local fall-back");
    }

    #[test]
    fn broadcast_and_subnet() {
        assert_eq!(directed_broadcast([192, 168, 1, 20], [255, 255, 255, 0]), [192, 168, 1, 255]);
        assert!(in_subnet([192, 168, 1, 20], [255, 255, 255, 0], [192, 168, 1, 7]));
        assert!(!in_subnet([192, 168, 1, 20], [255, 255, 255, 0], [192, 168, 2, 7]));
    }

    #[test]
    fn masks_and_hosts() {
        assert!(valid_mask([255, 255, 255, 0]));
        assert!(!valid_mask([255, 0, 255, 0]));
        assert!(!valid_mask([255, 255, 255, 255]));
        assert!(valid_host([192, 168, 1, 20], [255, 255, 255, 0]));
        assert!(!valid_host([192, 168, 1, 0], [255, 255, 255, 0]));
        assert!(!valid_host([192, 168, 1, 255], [255, 255, 255, 0]));
        assert!(!valid_host([127, 0, 0, 1], [255, 0, 0, 0]));
    }

    #[test]
    fn the_netmask_and_gateway_a_set_ip_applied_are_logged_b3_9_m() {
        // B3.9 "Netmask and gateway after Set IP", logged (A1.7): the text the board logs.
        let line = |mask, gateway, dhcp| std::format!("{}", SetIpApplied { mask, gateway, dhcp });
        assert_eq!(line([255, 255, 255, 0], [192, 168, 1, 1], false), "Set IP: netmask 255.255.255.0 gateway 192.168.1.1 applied");
        assert_eq!(line([255, 255, 0, 0], [0, 0, 0, 0], false), "Set IP: netmask 255.255.0.0 gateway 0.0.0.0 applied", "no gateway");
        assert_eq!(line([0; 4], [0; 4], true), "Set IP: DHCP selected; netmask and gateway from the lease");
        assert_eq!(line([255, 255, 255, 0], [10, 0, 0, 1], true), "Set IP: DHCP selected; netmask and gateway from the lease", "DHCP: the lease's, whatever was given");
    }

    #[test]
    fn set_ip_netmask_and_gateway_b3_9_t_b3_34() {
        let cur = NetConfig { mode: Mode::Dhcp, ip: [192, 168, 1, 20], mask: [255, 255, 255, 0], gateway: [192, 168, 1, 1] };
        // Same subnet: netmask and gateway kept.
        let c = after_set_ip(&cur, [192, 168, 1, 50]);
        assert_eq!((c.mode, c.mask, c.gateway), (Mode::Static, [255, 255, 255, 0], [192, 168, 1, 1]));
        // Other subnet: /24 kept as fall-back mask, gateway outside it cleared.
        let c = after_set_ip(&cur, [10, 0, 0, 5]);
        assert_eq!((c.mask, c.gateway), ([255, 255, 255, 0], [0; 4]));
        // From link-local /16 to an address outside 169.254/16: /24, no gateway.
        let ll = link_local([2, 1, 2, 3, 4, 5], 0);
        let c = after_set_ip(&ll, [192, 168, 7, 9]);
        assert_eq!((c.mask, c.gateway), ([255, 255, 255, 0], [0; 4]));
        // T-B3-34 (fw's B2-B6 pass): inside a subnet that is not /24 the netmask is kept as it is
        // (a code that always set /24 would pass the cases above), and so is a gateway inside it.
        let wide = NetConfig { mode: Mode::Static, ip: [10, 1, 2, 3], mask: [255, 255, 0, 0], gateway: [10, 1, 0, 1] };
        let c = after_set_ip(&wide, [10, 1, 200, 7]);
        assert_eq!((c.ip, c.mask, c.gateway), ([10, 1, 200, 7], [255, 255, 0, 0], [10, 1, 0, 1]));
        let c = after_set_ip(&ll, [169, 254, 77, 5]);
        assert_eq!(c.mask, [255, 255, 0, 0], "link-local /16 kept inside 169.254/16");
        // Outside the /16: /24, and the gateway outside the new subnet cleared.
        let c = after_set_ip(&wide, [10, 2, 0, 9]);
        assert_eq!((c.mask, c.gateway), ([255, 255, 255, 0], [0; 4]));
    }

    #[test]
    fn link_local_range() {
        for a in 0..2000 {
            let c = link_local([0x02, 1, 2, 3, 4, 5], a);
            assert_eq!(&c.ip[..2], &[169, 254]);
            assert!(c.ip[2] >= 1 && c.ip[2] <= 254, "{:?}", c.ip);
            assert!(valid_host(c.ip, c.mask));
        }
        assert_ne!(link_local([2, 1, 2, 3, 4, 5], 0).ip, link_local([2, 1, 2, 3, 4, 6], 0).ip);
    }
}
