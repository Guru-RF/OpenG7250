// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! DHCP client state (spec A1.11, A1.11a; RFC 2131): power-on exchange, keep trying while on a
//! link-local address, renewal at T1 (unicast to the server), rebinding at T2 (broadcast), end
//! of lease, DHCPNAK. The board executes the [`Action`]s; it borrows the management socket for
//! each exchange (A1.11) without blocking the P2 sockets.
//!
//! Timers (RFC 2131 sections 4.1, 4.4.5): retransmission of DISCOVER with an exponential back-off
//! 4, 8, 16, 32, 64 s (then every 64 s); the lease as the server gives it, never lengthened, with
//! T1 and T2 from options 58/59, or lease / 2 and lease × 7/8 ([`dhcp::Timers`]); a reply is
//! awaited for [`WAIT_MS`].

use g7250_proto::dhcp::{self, Reply, Timers};
use g7250_proto::netcfg::{Ip, Mode, NetConfig};

/// Longest borrow of the management socket by one exchange (0041: at most 2 s, since a host
/// gives up after about 2.5 s), the close of port 7251 and its reopen included (T-A1-66).
pub const BORROW_MS: u64 = 2_000;
/// What a borrow is made to last: 200 ms under [`BORROW_MS`], so that a slower clock or a slow
/// pass of the net loop does not bring it to the bound (emulator run of adb8f45: a borrow of
/// 1.98 s; openg7250, 2026-11-23).
pub const BORROW_TARGET_MS: u64 = 1_800;
/// What follows the end of the wait before 7251 is open again: the net loop polls the client
/// at most every 2 ms while it borrows the socket, then the close of 68 and the open of 7251
/// (a few CH394 commands over SPI, well under 1 ms each).
pub const RETURN_MS: u64 = 20;
/// The wait for a reply, from the first send (made right after the socket was taken): the
/// borrow ends by BORROW_TARGET_MS with RETURN_MS to spare. An exchange not finished by then is
/// abandoned and retried at the next interval.
pub const WAIT_MS: u64 = BORROW_TARGET_MS - RETURN_MS;
const BACKOFF_MS: [u64; 5] = [4_000, 8_000, 16_000, 32_000, 64_000];
/// After a DHCPDECLINE (RFC 2131 section 3.1 item 5).
pub const DECLINE_WAIT_MS: u64 = 10_000;
/// A change from a static address into DHCP mode while running: how long the static address is
/// kept with no lease, the DHCP attempts of "Bound on start-up" (A1.11; 0082).
pub const KEEP_STATIC_MS: u64 = 6_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No lease: link-local address in use; next DISCOVER at `next_ms`. `attempt` is the index of
    /// the back-off gap that follows this DISCOVER if it fails: the free gap after borrow *n* is
    /// min(4 * 2^n, 64) s, borrow 0 being the power-on exchange or the DISCOVER at once after a
    /// lease end or a DHCPNAK (A1.11; emulator rule DH-01).
    Init { attempt: u8, next_ms: u64 },
    /// DISCOVER sent, waiting for an OFFER until `until_ms`.
    Selecting { attempt: u8, until_ms: u64 },
    /// REQUEST sent for `offer`, waiting for the ACK.
    Requesting { attempt: u8, until_ms: u64, offer: Reply },
    /// Lease held.
    Bound,
    /// REQUEST unicast to the server, waiting until `until_ms`.
    Renewing { until_ms: u64 },
    /// REQUEST broadcast, waiting until `until_ms`.
    Rebinding { until_ms: u64 },
}

/// The firmware's bound for a SEND to end (SEND_OK or TIMEOUT): past it the chip is taken as
/// not responding. [HIS] HIS 40 (his/next `8de5214c`): an unanswered ARP holds a SEND about 1.8
/// to 2.0 s, from RTIME's default of 200 ms and RCN's default of 8 repeats (that RCN counts ARP
/// repeats is HIGH; whether 8 or 9 is open), so 2.5 s leaves margin over it.
///
/// The bound holds only with RTIME (0x0019) and RCN (0x001B) at their reset values: the
/// firmware writes neither, and `crates/layout/tests/forbidden.rs`
/// (`ch394_retry_time_and_count_stay_at_their_defaults`) fails if code does. A change there
/// needs this bound changed with it.
///
/// Before a borrow the wait happens with port 7251 still open. At the give-back it holds 7251
/// closed: a DHCP send still under way then (a renewal's ARP to the server) can bring the borrow
/// past [`BORROW_MS`] (HIS 40's MUST comes first; a spec point for A1.11).
pub const SEND_END_MS: u64 = 2_500;

/// What the board does with socket 7 this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// No SEND under way: the socket may be closed and taken now.
    Now,
    /// A SEND under way: no CLOSE yet, the client is not polled; again next pass.
    Wait,
    /// A SEND under way for [`SEND_END_MS`]: the chip is not responding. No CLOSE: the board
    /// resets the chip by its software reset and counts the datagram as lost.
    ChipStuck,
}

/// The CH394 rule for socket 7 before a DHCP borrow and its give-back ([HIS] HIS 40, his/next
/// `8de5214c`, F2-Q6): never
/// CLOSE or reopen a socket after a SEND until it has ended (SEND_OK or TIMEOUT; TIMEOUT is a
/// lost datagram), and with neither within the firmware's bound, a software reset of the chip
/// instead of a CLOSE, the datagram counted as lost. `udp_send` returns before the datagram
/// leaves, so a management reply may still be under way when DHCP falls due.
///
/// The bound counts per SEND, from the SEND itself (fw-m2's B1 and B2 on fb569f9d): the board
/// notes each SEND it makes on socket 7 ([`Self::note_send`], with `Ch394::sends`), and a SEND
/// it did not note counts from the first pass that finds it under way. A new SEND (another
/// count) starts the bound again, so a chain of short SENDs, each ending, is never taken for one
/// that does not end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TakeGate {
    /// The SEND watched (its `Ch394::sends` count) and when it was made, or first found.
    since: Option<(u32, u64)>,
}

impl TakeGate {
    /// SEND number `seq` (`Ch394::sends` after it) was made on socket 7 at `now`.
    pub fn note_send(&mut self, seq: u32, now: u64) {
        self.since = Some((seq, now));
    }

    /// `send_under_way`: the last SEND on socket 7 has not ended (`Ch394::send_done` false);
    /// `seq`: `Ch394::sends` for socket 7 now.
    // Out of line (the flash budget; paired with 0152 (a) and (b1), openg7250's (a) on f3857a77).
    #[inline(never)]
    pub fn may_take(&mut self, send_under_way: bool, seq: u32, now: u64) -> Take {
        if !send_under_way {
            self.since = None;
            return Take::Now;
        }
        let at = match self.since {
            Some((s, at)) if s == seq => at,
            _ => {
                self.since = Some((seq, now));
                now
            }
        };
        if now.saturating_sub(at) >= SEND_END_MS {
            self.since = None;
            return Take::ChipStuck;
        }
        Take::Wait
    }
}

/// The bound of [`SEND_END_MS`] on every socket's SEND, not only socket 7's ([HIS] HIS 40,
/// his/next `8de5214c`, F2-Q6: a SEND that ends neither by SEND_OK nor by TIMEOUT within the
/// firmware's bound means a software reset of the chip; the MUST is per SEND). Without it a SEND
/// on socket 5 that never ends left every later DDC0 packet dropped as Busy for the rest of the
/// session (fw-m2's B1 on f56be006). One [`TakeGate`] a socket, fed once per net-loop pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendWatch {
    gates: [TakeGate; 8],
}

impl SendWatch {
    /// One pass. `under_way[n]`: socket `n`'s last SEND has not ended (`Ch394::send_done` false);
    /// `seqs`: `Ch394::sends`. Returns the lowest socket whose SEND has been under way for
    /// [`SEND_END_MS`]: the board resets the chip, and every socket's watch starts again.
    pub fn pass(&mut self, under_way: [bool; 8], seqs: [u32; 8], now: u64) -> Option<u8> {
        let mut stuck = None;
        for (n, g) in self.gates.iter_mut().enumerate() {
            if g.may_take(under_way[n], seqs[n], now) == Take::ChipStuck && stuck.is_none() {
                stuck = Some(n as u8);
            }
        }
        if stuck.is_some() {
            *self = Self::default();
        }
        stuck
    }
}

/// What the board must do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// Borrow the management socket (port 68) and send this message to `to`:67; keep listening
    /// on 68 until [`Client::listening`] is false, then give the socket back to 7251.
    Send { to: Ip, msg: Msg },
    /// Use this configuration (a lease, or the link-local fall-back): an address change under
    /// A1.11a if it differs from the one in use.
    Use(NetConfig),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Discover,
    Request { offered: Ip, server: Ip },
    Renew { ciaddr: Ip },
}

impl Msg {
    pub fn encode(&self, xid: u32, mac: [u8; 6], buf: &mut [u8; dhcp::MSG_LEN]) -> usize {
        match *self {
            Msg::Discover => dhcp::discover(xid, mac, buf),
            Msg::Request { offered, server } => dhcp::request(xid, mac, offered, server, buf),
            Msg::Renew { ciaddr } => dhcp::renew(xid, mac, ciaddr, buf),
        }
    }
}

#[derive(Clone)]
pub struct Client {
    pub state: State,
    pub xid: u32,
    mac: [u8; 6],
    link_local: NetConfig,
    /// The lease in use: config, server, time it was obtained, and its timers.
    lease: Option<(NetConfig, Ip, u64, Timers)>,
    /// After a renewal without answer: no new try before this time.
    retry_at: Option<u64>,
    /// A change into DHCP mode from a static address: with no lease by this time, the client
    /// falls back to its link-local address (0082).
    keep_until: Option<u64>,
}

impl Client {
    /// After the power-on exchange: `lease` if it gave one (config, server, its timers), else
    /// the radio is on `link_local` and keeps trying.
    pub fn new(mac: [u8; 6], xid: u32, link_local: NetConfig, lease: Option<(NetConfig, Ip, Timers)>, now: u64) -> Self {
        let (state, lease) = match lease {
            Some((c, s, l)) => (State::Bound, Some((c, s, now, l))),
            // The power-on exchange was borrow 0: gap 0 now, and gap 1 after the next DISCOVER.
            None => (State::Init { attempt: 1, next_ms: now + BACKOFF_MS[0] }, None),
        };
        Client { state, xid, mac, link_local, lease, retry_at: None, keep_until: None }
    }

    /// A change into DHCP mode while running (A1.11 "Change into DHCP mode while running";
    /// 0082): no address change in itself. The first DISCOVER is due at once, and every exchange
    /// is a borrow of at most [`WAIT_MS`] (0041).
    /// - From a static address (`static_held`): it is kept for at most [`KEEP_STATIC_MS`]; with
    ///   no lease by then [`Self::poll`] gives `Use(link_local)`, the probed fall-back.
    /// - From a link-local address: `link_local` is that address, kept with no time limit and
    ///   no probe; the client is in the state "no lease held".
    pub fn start(mac: [u8; 6], xid: u32, link_local: NetConfig, static_held: bool, now: u64) -> Self {
        let keep_until = static_held.then_some(now + KEEP_STATIC_MS);
        Client { state: State::Init { attempt: 0, next_ms: now }, xid, mac, link_local, lease: None, retry_at: None, keep_until }
    }

    /// The link-local address the client falls back to (A1.11).
    pub fn link_local(&self) -> NetConfig {
        self.link_local
    }

    /// The link-local address claimed by the RFC 3927 probe (A1.11; 0049).
    pub fn set_link_local(&mut self, c: NetConfig) {
        self.link_local = c;
    }

    /// The leased address is in conflict (0049): returns the DHCPDECLINE to send (address and
    /// server), drops the lease, and starts again after 10 s (RFC 2131 section 3.1 item 5: "a
    /// minimum of ten seconds before restarting the configuration process").
    /// The first DISCOVER after it is the start of the configuration again, so the retries after
    /// it follow the back-off from its first gap of 4 s (A1.11; 0083 point 3).
    pub fn decline(&mut self, now: u64) -> Option<(Ip, Ip)> {
        let (cfg, server, _, _) = self.lease.take()?;
        self.retry_at = None;
        self.xid = self.xid.wrapping_add(1);
        self.state = State::Init { attempt: 0, next_ms: now + DECLINE_WAIT_MS };
        Some((cfg.ip, server))
    }

    /// The DHCPDECLINE has left the chip at `sent_ms`: the first DISCOVER is due 10 s after it,
    /// not after the conflict was seen (0083 point 1: "no earlier than 10 s after it"). The net
    /// loop polls on every pass, also on the first one after the link-local probe, so the
    /// DISCOVER leaves within 12 s of the DECLINE, or right after a probe that ends later
    /// (0083 point 2).
    pub fn decline_sent(&mut self, sent_ms: u64) {
        if let State::Init { attempt: 0, next_ms } = self.state {
            self.state = State::Init { attempt: 0, next_ms: next_ms.max(sent_ms + DECLINE_WAIT_MS) };
        }
    }

    /// The lease in use, if any: configuration and server.
    pub fn lease(&self) -> Option<(NetConfig, Ip)> {
        self.lease.map(|(c, s, _, _)| (c, s))
    }

    pub fn mac(&self) -> [u8; 6] {
        self.mac
    }

    /// The borrowed socket is still needed.
    pub fn listening(&self) -> bool {
        matches!(self.state, State::Selecting { .. } | State::Requesting { .. } | State::Renewing { .. } | State::Rebinding { .. })
    }

    fn t1_t2_end(&self) -> Option<(u64, u64, u64)> {
        self.lease.map(|(_, _, t0, l)| (t0.saturating_add(l.t1), t0.saturating_add(l.t2), t0.saturating_add(l.end)))
    }

    fn backoff(attempt: u8) -> u64 {
        BACKOFF_MS[(attempt as usize).min(BACKOFF_MS.len() - 1)]
    }

    /// Call often.
    /// The next time [`Self::poll`] can act (send, give up, end the lease); the net loop sleeps
    /// until then when nothing else is due. `poll` before it does nothing.
    pub fn next_due(&self) -> u64 {
        self.next_due_inner().min(self.keep_until.unwrap_or(u64::MAX))
    }

    fn next_due_inner(&self) -> u64 {
        match self.state {
            State::Init { next_ms, .. } => next_ms,
            State::Selecting { until_ms, .. } | State::Requesting { until_ms, .. } => until_ms,
            State::Bound | State::Renewing { .. } | State::Rebinding { .. } => {
                let Some((t1, _t2, end)) = self.t1_t2_end() else { return u64::MAX };
                let renew = match self.state {
                    State::Renewing { until_ms } | State::Rebinding { until_ms } => until_ms,
                    // Bound: T1 (T2 comes after it), or the end of a pause after a renewal
                    // without answer.
                    _ => self.retry_at.map_or(t1, |r| r.max(t1)),
                };
                renew.min(end)
            }
        }
    }

    pub fn poll(&mut self, now: u64) -> Action {
        // A static address kept for a change into DHCP mode, with no lease in time: the
        // link-local address, an address change with the probe; an exchange still running is
        // abandoned, and DHCP goes on trying (0082).
        if let Some(t) = self.keep_until
            && self.lease.is_none() && now >= t {
                self.keep_until = None;
                self.state = State::Init { attempt: 1, next_ms: now + BACKOFF_MS[0] };
                return Action::Use(self.link_local);
            }
        match self.state {
            State::Init { attempt, next_ms } if now >= next_ms => {
                self.xid = self.xid.wrapping_add(1);
                self.state = State::Selecting { attempt, until_ms: now + WAIT_MS };
                Action::Send { to: [255; 4], msg: Msg::Discover }
            }
            State::Selecting { attempt, until_ms } | State::Requesting { attempt, until_ms, .. } if now >= until_ms => {
                self.state = State::Init { attempt: attempt.saturating_add(1), next_ms: now + Self::backoff(attempt) };
                Action::None
            }
            State::Bound | State::Renewing { .. } | State::Rebinding { .. } => {
                let Some((t1, t2, end)) = self.t1_t2_end() else { return Action::None };
                let (cfg, server, _, _) = self.lease.unwrap();
                if now >= end {
                    // Lease ended without a new one: stop using the address (A1.11a), back to
                    // link-local, keep trying.
                    self.lease = None;
                    self.state = State::Init { attempt: 0, next_ms: now };
                    return Action::Use(self.link_local);
                }
                let paused = self.retry_at.is_some_and(|t| now < t);
                match self.state {
                    State::Bound if paused => Action::None,
                    State::Bound if now >= t2 => {
                        self.xid = self.xid.wrapping_add(1);
                        self.state = State::Rebinding { until_ms: now + WAIT_MS };
                        Action::Send { to: [255; 4], msg: Msg::Renew { ciaddr: cfg.ip } }
                    }
                    State::Bound if now >= t1 => {
                        self.xid = self.xid.wrapping_add(1);
                        self.state = State::Renewing { until_ms: now + WAIT_MS };
                        Action::Send { to: server, msg: Msg::Renew { ciaddr: cfg.ip } }
                    }
                    State::Renewing { until_ms } | State::Rebinding { until_ms } if now >= until_ms => {
                        // No answer: back to Bound and try again after a pause (RFC 2131
                        // section 4.4.5): half the time remaining until T2 while renewing, until
                        // the lease end while rebinding, at least 60 s, but never past that
                        // point, so that T2 always gives the broadcast REQUEST (DH-03). A renewal
                        // whose time-out is seen at or after T2 gets no pause at all: the next
                        // poll rebinds at once (RFC 2131 section 4.4.5).
                        let limit = if matches!(self.state, State::Renewing { .. }) { t2 } else { end };
                        let remaining = limit.saturating_sub(now);
                        let pause = (remaining / 2).max(60_000).min(remaining);
                        self.state = State::Bound;
                        self.retry_at = Some(now + pause);
                        Action::None
                    }
                    _ => Action::None,
                }
            }
            _ => Action::None,
        }
    }

    /// A DHCP reply on the borrowed socket.
    pub fn on_reply(&mut self, b: &[u8], now: u64) -> Action {
        let Some(r) = dhcp::parse(b, self.xid, self.mac) else { return Action::None };
        match self.state {
            State::Selecting { attempt, until_ms } if r.msg_type == dhcp::OFFER => {
                // Same deadline: the whole DISCOVER-OFFER-REQUEST-ACK exchange is one borrow.
                let _ = now;
                self.state = State::Requesting { attempt, until_ms, offer: r };
                Action::Send { to: [255; 4], msg: Msg::Request { offered: r.yiaddr, server: r.server } }
            }
            State::Requesting { .. } | State::Renewing { .. } | State::Rebinding { .. } if r.msg_type == dhcp::ACK => {
                let mask = r.mask.or(match self.state {
                    State::Requesting { offer, .. } => offer.mask,
                    _ => self.lease.map(|l| l.0.mask),
                });
                let mask = mask.unwrap_or([255, 255, 255, 0]);
                let gw = r.router.or(self.lease.map(|l| l.0.gateway)).unwrap_or([0; 4]);
                if !g7250_proto::netcfg::valid_host(r.yiaddr, mask) {
                    return Action::None;
                }
                let server = if r.server == [0; 4] { self.lease.map_or([0; 4], |l| l.1) } else { r.server };
                let cfg = NetConfig { mode: Mode::Dhcp, ip: r.yiaddr, mask, gateway: gw };
                self.lease = Some((cfg, server, now, r.timers()));
                self.keep_until = None;
                self.state = State::Bound;
                self.retry_at = None;
                // A renewal that keeps address and netmask changes nothing (A1.11a); the board
                // compares with the configuration in use.
                Action::Use(cfg)
            }
            State::Requesting { attempt, .. } if r.msg_type == dhcp::NAK => {
                self.state = State::Init { attempt: attempt.saturating_add(1), next_ms: now + Self::backoff(attempt) };
                Action::None
            }
            State::Renewing { .. } | State::Rebinding { .. } if r.msg_type == dhcp::NAK => {
                // DHCPNAK to a renewal: stop using the address (A1.11a), link-local, start over.
                self.lease = None;
                self.state = State::Init { attempt: 0, next_ms: now };
                Action::Use(self.link_local)
            }
            _ => Action::None,
        }
    }
}
