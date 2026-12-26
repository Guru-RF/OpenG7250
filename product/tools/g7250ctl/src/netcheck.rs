// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `net-check`: whether this host can open a P2 session with a radio (B11.15).
//!
//! The radio takes C&C, DUC I&Q and register packets only from its own subnet, the address and
//! netmask in use (B11.15; fw/v2 `netcfg::own_subnet`). Discovery and identification are answered
//! from anywhere. A host behind a router therefore finds and identifies the radio but cannot open
//! a session: it needs a bridged link into the radio's subnet.
//!
//! The radio's address is the one its replies come from. Its netmask comes from:
//! - static mode: `GET_CONFIG` C-1 (address and netmask), when that address is the one it answers
//!   from;
//! - a link-local address (169.254/16, A1.11): every source counts as inside the radio's subnet
//!   (B11.15 as 0111 (a) has it, accepted 2026-12-05). No router forwards to a link-local
//!   address, so a host that reaches the radio at all is on its link. A firmware from before
//!   0111 judged by 169.254.0.0/16 only, so a routable host on the cable gets a note;
//! - DHCP: not reported by the radio (Table M-3 holds the static items only), so this host's
//!   interface mask stands in for the lease's, and the result says so.
//!
//! This host's side is the source address the operating system picks toward the radio (a
//! connected UDP socket's local address) and the interface that holds it.

use std::net::Ipv4Addr;

/// One IPv4 address of this host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Iface {
    pub name: String,
    pub addr: Ipv4Addr,
    pub mask: Ipv4Addr,
}

/// Where the radio's netmask was taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskFrom {
    /// GET_CONFIG C-1, static mode.
    Static,
    /// The link-local rule: every source on the link (0111).
    LinkLocal,
    /// This host's interface mask, for a DHCP lease the radio does not report.
    HostInterface,
}

impl MaskFrom {
    pub fn text(self) -> &'static str {
        match self {
            MaskFrom::Static => "GET_CONFIG C-1, static",
            MaskFrom::LinkLocal => "link-local: every source on its link counts as inside (B11.15, 0111)",
            MaskFrom::HostInterface => "this host's interface (the radio does not report a DHCP lease's mask)",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            MaskFrom::Static => "static",
            MaskFrom::LinkLocal => "link_local",
            MaskFrom::HostInterface => "host_interface",
        }
    }
}

/// What the radio told about its address.
#[derive(Clone, Debug, Default)]
pub struct RadioSide {
    /// The address its replies came from.
    pub addr: Option<Ipv4Addr>,
    /// P2 discovery answered, and with "in use" (B3.4).
    pub discovered: bool,
    pub in_use: bool,
    /// IDENTIFY answered; tag 24 (link-local taken unprobed); tag 14 the owner.
    pub identified: bool,
    pub ll_unprobed: bool,
    pub owner: Option<([u8; 4], u16)>,
    /// GET_CONFIG C-1: mode (0 DHCP, 1 static), address and netmask, if answered.
    pub mode: Option<u8>,
    pub static_addr: Option<Ipv4Addr>,
    pub static_mask: Option<Ipv4Addr>,
}

/// The judgement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub radio: Ipv4Addr,
    pub host: Ipv4Addr,
    pub iface: Option<Iface>,
    pub link_local: bool,
    pub mask: Option<(Ipv4Addr, MaskFrom)>,
    /// The host's source address is inside the radio's subnet; None when the mask is not known.
    pub in_subnet: Option<bool>,
    /// This host's interface holds the radio on its own link (its mask covers the radio).
    pub host_on_link: Option<bool>,
    pub notes: Vec<String>,
}

/// A netmask the radio can use: contiguous ones, a prefix of 1 to 30 (fw/v2 `valid_mask`: an
/// unusable mask holds no source).
pub fn usable_mask(m: Ipv4Addr) -> bool {
    let v = u32::from(m);
    v != 0 && v.leading_ones() + v.trailing_zeros() == 32 && v.leading_ones() <= 30
}

pub fn prefix(m: Ipv4Addr) -> u32 {
    u32::from(m).leading_ones()
}

fn same_net(a: Ipv4Addr, b: Ipv4Addr, m: Ipv4Addr) -> bool {
    u32::from(a) & u32::from(m) == u32::from(b) & u32::from(m)
}

pub fn is_link_local(a: Ipv4Addr) -> bool {
    a.octets()[..2] == [169, 254]
}

/// Judge from the radio's side, this host's source address and the interface that holds it.
pub fn judge(r: &RadioSide, radio: Ipv4Addr, host: Ipv4Addr, iface: Option<Iface>) -> Verdict {
    let mut notes = Vec::new();
    let link_local = is_link_local(radio);
    let mask = if link_local {
        Some((Ipv4Addr::new(255, 255, 0, 0), MaskFrom::LinkLocal))
    } else if r.mode == Some(1) && r.static_addr == Some(radio) && r.static_mask.is_some() {
        r.static_mask.map(|m| (m, MaskFrom::Static))
    } else {
        if r.mode == Some(1) && r.static_addr.is_some_and(|a| a != radio) {
            notes.push(format!(
                "the radio is set to the static address {} but answers from {radio}: it uses another address (a fallback, A1.6 C-4), whose mask it does not report",
                r.static_addr.unwrap()
            ));
        }
        if r.mode.is_none() {
            notes.push("GET_CONFIG was not answered: the radio's address mode is not known".into());
        }
        iface.as_ref().map(|i| (i.mask, MaskFrom::HostInterface))
    };
    // While link-local, every source on the link is inside (0111 (a)), and reaching the radio at
    // all shows this host is on the link.
    let in_subnet = if link_local { Some(true) } else { mask.map(|(m, _)| usable_mask(m) && same_net(radio, host, m)) };
    if let Some((m, MaskFrom::Static)) = mask
        && !usable_mask(m)
    {
        notes.push(format!("the radio's netmask {m} is not usable: it takes P2 packets from no source (fail closed)"));
    }
    let host_on_link = iface.as_ref().map(|i| usable_mask(i.mask) && same_net(i.addr, radio, i.mask));
    if host_on_link == Some(true) && in_subnet == Some(false) && !link_local {
        notes.push(format!("this host's interface mask holds the radio, but the radio's own mask does not hold this host: the masks differ (radio /{}, host /{})", mask.map(|(m, _)| prefix(m)).unwrap_or(0), iface.as_ref().map(|i| prefix(i.mask)).unwrap_or(0)));
    }
    if link_local {
        notes.push(if r.ll_unprobed { "the radio is on a link-local address it took without a complete probe (IDENTIFY tag 24; A1.11): another device may hold it too".into() } else { "the radio is on a link-local address (no DHCP server answered it; A1.11)".to_string() });
        if !is_link_local(host) {
            notes.push("this host reaches it from a routable address: a firmware with 0111 takes that (every source on the link counts while link-local), one from before 0111 takes only 169.254.0.0/16 sources; if the session is refused, give the interface on that link a 169.254.x.x address".into());
        }
    }
    if r.in_use {
        notes.push(match r.owner.filter(|o| o.0 != [0; 4]) {
            Some((ip, port)) => format!("the radio is in use: {}:{port} holds its P2 session (IDENTIFY tag 14)", Ipv4Addr::from(ip)),
            None => "the radio is in use by another P2 host (discovery status 0x03)".into(),
        });
    }
    Verdict { radio, host, iface, link_local, mask, in_subnet, host_on_link, notes }
}

impl Verdict {
    /// The one-line answer.
    pub fn summary(&self) -> String {
        let on = self.iface.as_ref().map(|i| format!(" on {}", i.name)).unwrap_or_default();
        let net = self.mask.map(|(m, _)| format!("{}/{}", Ipv4Addr::from(u32::from(self.radio) & u32::from(m)), prefix(m))).unwrap_or_else(|| "not known".into());
        match self.in_subnet {
            Some(true) if self.link_local => format!("this host ({}{on}) reaches the link-local radio on its link, where every source counts as inside (0111): it can open a P2 session", self.host),
            Some(true) => format!("this host ({}{on}) is in the radio's subnet {net}: it can open a P2 session", self.host),
            Some(false) => format!(
                "this host ({}{on}) is outside the radio's subnet {net}{}: discovery and identification only, no P2 session (B11.15); it needs a bridged link into that subnet",
                self.host,
                if self.host_on_link == Some(false) && !self.link_local { ", behind a router" } else { "" }
            ),
            None => format!("the radio's subnet is not known (no netmask from the radio and no interface found for {}): whether a P2 session opens cannot be told", self.host),
        }
    }

    pub fn human(&self) -> String {
        let mut s = format!("{}\n", self.summary());
        s.push_str(&format!("  radio         {}{}\n", self.radio, if self.link_local { " (link-local)" } else { "" }));
        if let Some((m, from)) = self.mask {
            s.push_str(&format!("  radio mask    {m} (/{}), from {}\n", prefix(m), from.text()));
        }
        s.push_str(&format!("  this host     {}\n", self.host));
        match &self.iface {
            Some(i) => s.push_str(&format!("  interface     {} {}/{}\n", i.name, i.addr, prefix(i.mask))),
            None => s.push_str("  interface     not listed (not on this system, or no interface holds that address)\n"),
        }
        for n in &self.notes {
            s.push_str(&format!("  note: {n}\n"));
        }
        s
    }

    pub fn json(&self) -> String {
        use crate::render::Json;
        let opt_bool = |b: Option<bool>| b.map(|b| b.to_string()).unwrap_or_else(|| "null".into());
        let mut j = Json::obj().s("radio", &self.radio.to_string()).raw("link_local", self.link_local).s("host", &self.host.to_string());
        j = match &self.iface {
            Some(i) => j.s("interface", &i.name).s("interface_mask", &i.mask.to_string()),
            None => j.raw("interface", "null"),
        };
        j = match self.mask {
            Some((m, from)) => j.s("radio_mask", &m.to_string()).s("radio_mask_from", from.key()),
            None => j.raw("radio_mask", "null"),
        };
        let notes = Json::array(self.notes.iter().map(|n| Json::str(n)));
        j.raw("in_subnet", opt_bool(self.in_subnet)).raw("p2_session", opt_bool(self.in_subnet)).raw("host_on_link", opt_bool(self.host_on_link)).s("summary", &self.summary()).raw("notes", notes).end()
    }
}

/// This host's IPv4 addresses, with their interfaces and masks. Empty where the system is not
/// covered (anything but Unix).
pub fn interfaces() -> Vec<Iface> {
    #[cfg(unix)]
    {
        unix::interfaces()
    }
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}

#[cfg(unix)]
mod unix {
    //! getifaddrs(3), declared here: the C library has it on every Unix this tool builds for, and
    //! the layout of `struct ifaddrs` up to `ifa_netmask` is the same on Linux and macOS.
    use super::Iface;
    use std::ffi::{c_char, c_uint, c_void, CStr};
    use std::net::Ipv4Addr;

    #[repr(C)]
    struct IfAddrs {
        next: *mut IfAddrs,
        name: *const c_char,
        flags: c_uint,
        addr: *const u8,
        netmask: *const u8,
        dstaddr: *const c_void,
        data: *const c_void,
    }

    unsafe extern "C" {
        fn getifaddrs(out: *mut *mut IfAddrs) -> i32;
        fn freeifaddrs(list: *mut IfAddrs);
    }

    /// AF_INET is 2 on Linux and macOS. On macOS (and the BSDs) a sockaddr starts with its
    /// length, then a one-byte family; on Linux the family is a u16 in host order.
    unsafe fn v4(sa: *const u8) -> Option<Ipv4Addr> {
        if sa.is_null() {
            return None;
        }
        // SAFETY: a non-null sockaddr from getifaddrs is at least a sockaddr (16 bytes); for
        // AF_INET it is a sockaddr_in, with the address at bytes 4 to 7.
        let b = unsafe { std::slice::from_raw_parts(sa, 8) };
        let inet = if cfg!(any(target_os = "macos", target_os = "ios", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd")) { b[1] == 2 } else { u16::from_ne_bytes([b[0], b[1]]) == 2 };
        inet.then(|| Ipv4Addr::new(b[4], b[5], b[6], b[7]))
    }

    pub fn interfaces() -> Vec<Iface> {
        let mut out = Vec::new();
        let mut list: *mut IfAddrs = std::ptr::null_mut();
        // SAFETY: getifaddrs fills `list` with a linked list that stays valid until
        // freeifaddrs, which is called once below; nothing of it is kept beyond that.
        unsafe {
            if getifaddrs(&mut list) != 0 {
                return out;
            }
            let mut p = list;
            while !p.is_null() {
                let e = &*p;
                if let (Some(addr), Some(mask)) = (v4(e.addr), v4(e.netmask))
                    && !e.name.is_null()
                {
                    out.push(Iface { name: CStr::from_ptr(e.name).to_string_lossy().into_owned(), addr, mask });
                }
                p = e.next;
            }
            freeifaddrs(list);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }
    fn eth(addr: &str, mask: &str) -> Option<Iface> {
        Some(Iface { name: "en0".into(), addr: ip(addr), mask: ip(mask) })
    }
    fn static_radio(addr: &str, mask: &str) -> RadioSide {
        RadioSide { addr: Some(ip(addr)), discovered: true, identified: true, mode: Some(1), static_addr: Some(ip(addr)), static_mask: Some(ip(mask)), ..Default::default() }
    }

    #[test]
    fn a_static_radio_in_this_hosts_subnet() {
        let v = judge(&static_radio("192.168.1.20", "255.255.255.0"), ip("192.168.1.20"), ip("192.168.1.7"), eth("192.168.1.7", "255.255.255.0"));
        assert_eq!((v.in_subnet, v.host_on_link, v.mask), (Some(true), Some(true), Some((ip("255.255.255.0"), MaskFrom::Static))));
        assert!(v.summary().contains("(192.168.1.7 on en0) is in the radio's subnet 192.168.1.0/24: it can open a P2 session"), "{}", v.summary());
        assert!(v.notes.is_empty(), "{:?}", v.notes);
        assert!(crate::json::parse(&v.json()).is_ok(), "{}", v.json());
    }

    #[test]
    fn a_host_behind_a_router() {
        let v = judge(&static_radio("192.168.1.20", "255.255.255.0"), ip("192.168.1.20"), ip("10.99.0.20"), eth("10.99.0.20", "255.255.255.0"));
        assert_eq!((v.in_subnet, v.host_on_link), (Some(false), Some(false)));
        let s = v.summary();
        assert!(s.contains("outside the radio's subnet 192.168.1.0/24, behind a router: discovery and identification only, no P2 session (B11.15)") && s.contains("bridged link"), "{s}");
        let j = crate::json::parse(&v.json()).unwrap();
        assert_eq!(j.get("p2_session").map(|v| v.write()), Some("false".into()));
    }

    #[test]
    fn the_radios_mask_decides_not_this_hosts() {
        // The host's /16 holds the radio, the radio's /24 does not hold the host.
        let v = judge(&static_radio("192.168.1.20", "255.255.255.0"), ip("192.168.1.20"), ip("192.168.2.7"), eth("192.168.2.7", "255.255.0.0"));
        assert_eq!((v.in_subnet, v.host_on_link), (Some(false), Some(true)));
        assert!(!v.summary().contains("behind a router"), "{}", v.summary());
        assert!(v.notes.iter().any(|n| n.contains("the masks differ (radio /24, host /16)")), "{:?}", v.notes);
        // An edge: the subnet's own broadcast address is inside it (fw/v2's test).
        let v = judge(&static_radio("192.168.1.20", "255.255.255.0"), ip("192.168.1.20"), ip("192.168.1.255"), None);
        assert_eq!(v.in_subnet, Some(true));
    }

    #[test]
    fn an_unusable_static_mask_holds_no_host() {
        for m in ["255.255.255.255", "255.255.255.254", "255.0.255.0", "0.0.0.0"] {
            let v = judge(&static_radio("192.168.1.20", m), ip("192.168.1.20"), ip("192.168.1.20"), None);
            assert_eq!(v.in_subnet, Some(false), "{m}");
            assert!(v.notes.iter().any(|n| n.contains("not usable")), "{m}: {:?}", v.notes);
        }
        assert!(usable_mask(ip("255.255.255.252")) && usable_mask(ip("128.0.0.0")));
    }

    #[test]
    fn dhcp_takes_the_host_interface_mask_and_says_so() {
        let r = RadioSide { addr: Some(ip("10.0.0.50")), discovered: true, mode: Some(0), ..Default::default() };
        let v = judge(&r, ip("10.0.0.50"), ip("10.0.0.9"), eth("10.0.0.9", "255.255.255.0"));
        assert_eq!((v.in_subnet, v.mask.map(|m| m.1)), (Some(true), Some(MaskFrom::HostInterface)));
        assert!(v.human().contains("from this host's interface (the radio does not report a DHCP lease's mask)"), "{}", v.human());
        // No interface listed (Windows): not known.
        let v = judge(&r, ip("10.0.0.50"), ip("10.0.0.9"), None);
        assert_eq!(v.in_subnet, None);
        assert!(v.summary().contains("cannot be told"), "{}", v.summary());
        let j = crate::json::parse(&v.json()).unwrap();
        assert_eq!(j.get("p2_session").map(|v| v.write()), Some("null".into()));
    }

    #[test]
    fn a_static_radio_answering_from_another_address() {
        let r = static_radio("192.168.1.20", "255.255.255.0");
        let v = judge(&r, ip("192.168.5.5"), ip("192.168.5.9"), eth("192.168.5.9", "255.255.255.0"));
        assert!(v.notes.iter().any(|n| n.contains("set to the static address 192.168.1.20 but answers from 192.168.5.5")), "{:?}", v.notes);
        assert_eq!(v.mask.map(|m| m.1), Some(MaskFrom::HostInterface));
    }

    #[test]
    fn a_link_local_radio() {
        let r = RadioSide { addr: Some(ip("169.254.7.7")), discovered: true, identified: true, ll_unprobed: true, mode: Some(0), ..Default::default() };
        // A host on the same cable with a link-local address of its own: inside.
        let v = judge(&r, ip("169.254.7.7"), ip("169.254.200.1"), eth("169.254.200.1", "255.255.0.0"));
        assert_eq!((v.link_local, v.in_subnet), (true, Some(true)));
        assert!(v.notes.iter().any(|n| n.contains("without a complete probe (IDENTIFY tag 24")), "{:?}", v.notes);
        assert!(!v.notes.iter().any(|n| n.contains("routable")), "{:?}", v.notes);
        // A host with a static routable address on that cable: inside too under 0111 (a), with a
        // note for a firmware from before 0111.
        let v = judge(&r, ip("169.254.7.7"), ip("192.168.1.7"), eth("192.168.1.7", "255.255.255.0"));
        assert_eq!(v.in_subnet, Some(true));
        assert!(v.summary().contains("it can open a P2 session"), "{}", v.summary());
        assert!(v.notes.iter().any(|n| n.contains("routable address") && n.contains("before 0111") && n.contains("169.254.x.x")), "{:?}", v.notes);
        assert!(v.human().contains("every source on its link counts as inside (B11.15, 0111)"), "{}", v.human());
    }

    #[test]
    fn in_use_names_the_owner() {
        let mut r = static_radio("192.168.1.20", "255.255.255.0");
        r.in_use = true;
        r.owner = Some(([192, 168, 1, 30], 50000));
        let v = judge(&r, ip("192.168.1.20"), ip("192.168.1.7"), None);
        assert!(v.notes.iter().any(|n| n.contains("192.168.1.30:50000 holds its P2 session")), "{:?}", v.notes);
    }

    #[cfg(unix)]
    #[test]
    fn the_loopback_interface_is_listed() {
        let l = interfaces();
        assert!(l.iter().any(|i| i.addr == Ipv4Addr::LOCALHOST && prefix(i.mask) == 8), "{l:?}");
    }
}
