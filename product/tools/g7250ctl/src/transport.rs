// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Request/response over the management channel (spec A1.4, Table A1-1).
//!
//! Host rules implemented here (0070 point 1.1; T-A1-93):
//! - every new request gets a new request id; the ids of one client increase by one from a
//!   random start;
//! - a retransmission is the identical datagram (same id, command and payload, the same HMAC
//!   trailer), so that the radio answers it from its stored reply and does not run it again;
//! - a retransmission follows every 500 ms without a reply: 5 times for an ordinary request,
//!   and for a request that may do flash work for at least 16 s (0069 item 4);
//! - a reply counts only if it comes from the address the request went to and echoes the
//!   request id and the command; anything else (a late copy of an earlier reply among them)
//!   is ignored, and of several copies of the reply the first is used (0069 item 4);
//! - after a status 34 no authenticated request and no `GET_CHALLENGE` goes to that address
//!   for 10 s, and the user is told why (A1.10, 0135): a request sooner would meet 34 again.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use g7250_proto::mgmt::{self, Command, Status};

/// Requests that may do flash work (0069 item 3; spec B2.3 "Flash work").
pub fn may_do_flash_work(cmd: Command) -> bool {
    matches!(
        cmd,
        Command::SetConfig
            | Command::SetFirstSecret
            | Command::ChangeSecret
            | Command::FactoryReset
            | Command::SetCalibration
            | Command::ClearCalibration
            | Command::UpdateBegin
            | Command::UpdateBlock
            | Command::UpdateActivate
            | Command::Rollback
    )
}

/// A UDP socket on `port` of every interface (0: an ephemeral port). A port in use is an
/// error that names the port.
pub fn bind(port: u16) -> io::Result<UdpSocket> {
    UdpSocket::bind(("0.0.0.0", port)).map_err(|e| if port == 0 { e } else { io::Error::new(e.kind(), format!("local port {port}: {e}")) })
}

/// Retransmission policy. The default is the one of A1.4 and 0069; tests shorten it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Time without a reply before the next send: 500 ms (A1.4).
    pub interval: Duration,
    /// Retransmissions of an ordinary request: 5 (A1.4).
    pub retransmits: u32,
    /// How long a request that may do flash work keeps being retransmitted: 16 s (0069 item 4).
    pub flash_window: Duration,
    /// Local UDP port to send from and receive on; 0 lets the system pick an ephemeral one.
    pub local_port: u16,
}

impl Default for Policy {
    fn default() -> Self {
        Policy { interval: Duration::from_millis(500), retransmits: 5, flash_window: Duration::from_secs(16), local_port: 0 }
    }
}

impl Policy {
    /// Number of times the datagram is sent in total (first send included). The window of a
    /// flash-work request is per command, as 0069 asks: its last send is at least
    /// `flash_window` after the first.
    pub fn sends(&self, cmd: Command) -> u32 {
        let ordinary = 1 + self.retransmits;
        if !may_do_flash_work(cmd) {
            return ordinary;
        }
        let i = self.interval.as_nanos().max(1);
        let n = self.flash_window.as_nanos().div_ceil(i);
        (1 + n.min(u32::MAX as u128 - 1) as u32).max(ordinary)
    }
}

/// A reply, copied out of the receive buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub from: SocketAddr,
    pub request_id: u32,
    pub command: u16,
    /// Protocol version of the replying radio (bytes 4-5); with status 18 it is the radio's own.
    pub version: (u8, u8),
    /// Raw status (bytes 14-15).
    pub status_code: u16,
    /// Header flags (byte 7; Table A1-1): bit 0 authenticated, bit 1 more blocks follow.
    pub flags: u8,
    /// The status if it is one of Table A1-3.
    pub status: Option<Status>,
    pub payload: Vec<u8>,
    /// How many times the request was sent before this reply came.
    pub sends: u32,
}

impl Answer {
    pub fn ok(&self) -> bool {
        self.status_code == 0
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The request does not fit the 1000-byte request limit (A1.4).
    TooLarge,
    /// No matching reply after every send of the policy.
    NoReply { to: SocketAddr, command: Command, sends: u32 },
    /// The same, for a command sent by its code (`Client::request_code`).
    NoReplyCode { to: SocketAddr, code: u16, sends: u32 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "network error: {e}"),
            Error::TooLarge => write!(f, "request larger than 1000 bytes (A1.4)"),
            Error::NoReply { to, command, sends } => {
                write!(f, "no reply from {to} to {command:?} after {sends} sends")
            }
            Error::NoReplyCode { to, code, sends } => {
                write!(f, "no reply from {to} to command 0x{code:04x} after {sends} sends")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// One request as it went out, for a caller that reports what it sent (`bench`, T-A1-93).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    pub code: u16,
    pub id: u32,
    /// How many times the datagram was sent: 1 + its retransmissions.
    pub sends: u32,
    /// The reply's status, or `None` when no reply came.
    pub status: Option<u16>,
}

/// A management client: one UDP socket and the request-id counter.
pub struct Client {
    sock: UdpSocket,
    next_id: u32,
    pub policy: Policy,
    /// When `Some`, every request is appended here as it ends (off by default).
    pub record: Option<Vec<Sent>>,
    /// The least time between two sends of this client: the radio answers at most 20 requests
    /// per second per source, a P2 owner's included (A1.10, B11.14); faster requests are dropped
    /// and counted (`mg_rate_drop`) and cost a retransmission each.
    pub min_gap: Duration,
    last_send: Option<Instant>,
    /// How long an address that answered status 34 is left alone: no authenticated request and
    /// no `GET_CHALLENGE` goes to it before this time has passed (A1.10, 0135).
    pub auth_hold: Duration,
    /// The addresses that answered status 34, each with the time its hold ends.
    held: Vec<(IpAddr, Instant)>,
}

/// `Client::min_gap` by default: 20 requests per second.
pub const MIN_GAP: Duration = Duration::from_millis(50);

/// `Client::auth_hold` by default. The radio answers status 34 until 10 s pass without an
/// authentication failure from this address (A1.10, 0135); a request sooner meets 34 again.
pub const AUTH_HOLD: Duration = Duration::from_secs(10);

/// Whether a request datagram is one the authentication-failure limit refuses with status 34:
/// an authenticated request or a `GET_CHALLENGE` (A1.10).
fn under_auth_limit(code: u16, dgram: &[u8]) -> bool {
    code == Command::GetChallenge as u16 || dgram.get(7).is_some_and(|f| f & mgmt::FLAG_AUTH != 0)
}

fn random_u32() -> u32 {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(Instant::now().elapsed().as_nanos());
    h.write_u32(std::process::id());
    h.finish() as u32
}

impl Client {
    /// Bind an ephemeral port on every interface.
    pub fn new() -> io::Result<Client> {
        Self::on_port(0)
    }

    /// Bind `port` on every interface (0: an ephemeral port), with the default policy.
    pub fn on_port(port: u16) -> io::Result<Client> {
        Self::with_socket(bind(port)?)
    }

    pub fn with_socket(sock: UdpSocket) -> io::Result<Client> {
        sock.set_broadcast(true)?;
        Ok(Client { sock, next_id: random_u32(), policy: Policy::default(), record: None, min_gap: MIN_GAP, last_send: None, auth_hold: AUTH_HOLD, held: Vec::new() })
    }

    /// How long authenticated requests and challenges to `ip` still wait after its status 34.
    pub fn auth_hold_left(&self, ip: IpAddr) -> Option<Duration> {
        let now = Instant::now();
        self.held.iter().find(|(a, _)| *a == ip).and_then(|(_, end)| end.checked_duration_since(now)).filter(|d| !d.is_zero())
    }

    /// Wait out a hold on `to` before an authenticated request or challenge, and say so.
    fn wait_auth_hold(&mut self, to: SocketAddr) {
        if let Some(left) = self.auth_hold_left(to.ip()) {
            eprintln!(
                "waiting {:.1} s before the next authenticated request to {}: it answered status 34 (too many authentication failures, A1.10)",
                left.as_secs_f64(),
                to.ip()
            );
            std::thread::sleep(left);
        }
        self.held.retain(|(_, end)| *end > Instant::now());
    }

    /// A status 34 from `to`: hold its authenticated requests and challenges for `auth_hold`.
    fn note_status_34(&mut self, to: SocketAddr) {
        let end = Instant::now() + self.auth_hold;
        self.held.retain(|(a, _)| *a != to.ip());
        self.held.push((to.ip(), end));
        eprintln!(
            "{} answered status 34: too many authentication failures from this host (A1.10); no authenticated request or challenge goes to it for {} s",
            to.ip(),
            self.auth_hold.as_secs()
        );
    }

    pub fn socket(&self) -> &UdpSocket {
        &self.sock
    }

    /// The id the next new request will carry.
    pub fn peek_id(&self) -> u32 {
        self.next_id
    }

    /// Take a fresh request id.
    pub fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// Build a request datagram with a fresh id.
    pub fn build(&mut self, cmd: Command, payload: &[u8], auth: Option<(&[u8; 32], &[u8; 16])>) -> Result<(u32, Vec<u8>), Error> {
        let id = self.new_id();
        let mut buf = vec![0u8; mgmt::MAX_REQUEST];
        let n = mgmt::build_request(&mut buf, id, cmd, payload, auth).map_err(|_| Error::TooLarge)?;
        buf.truncate(n);
        Ok((id, buf))
    }

    /// Send one request and wait for its reply, retransmitting by the policy.
    pub fn request(&mut self, to: SocketAddr, cmd: Command, payload: &[u8], auth: Option<(&[u8; 32], &[u8; 16])>) -> Result<Answer, Error> {
        let (id, dgram) = self.build(cmd, payload, auth)?;
        self.exchange(to, cmd, id, &dgram)
    }

    /// Build a request for a command the protocol crate has no `Command` for yet (one fw has not
    /// added since its decision), from the crate's own header and HMAC trailer (Table A1-1, Annex M).
    pub fn build_code(&mut self, code: u16, payload: &[u8], auth: Option<(&[u8; 32], &[u8; 16])>) -> Result<(u32, Vec<u8>), Error> {
        let len = mgmt::HEADER_LEN + payload.len() + if auth.is_some() { mgmt::TRAILER_LEN } else { 0 };
        if len > mgmt::MAX_REQUEST {
            return Err(Error::TooLarge);
        }
        let id = self.new_id();
        let mut buf = vec![0u8; len];
        mgmt::Header {
            major: mgmt::VERSION_MAJOR,
            minor: mgmt::VERSION_MINOR,
            msg_type: mgmt::TYPE_REQUEST,
            flags: if auth.is_some() { mgmt::FLAG_AUTH } else { 0 },
            request_id: id,
            command: code,
            status: 0,
            payload_len: payload.len() as u16,
        }
        .write(&mut buf);
        buf[mgmt::HEADER_LEN..mgmt::HEADER_LEN + payload.len()].copy_from_slice(payload);
        if let Some((secret, challenge)) = auth {
            let end = mgmt::HEADER_LEN + payload.len();
            let mac = mgmt::auth::trailer(secret, challenge, &buf[..end]);
            buf[end..].copy_from_slice(&mac);
        }
        Ok((id, buf))
    }

    /// Send a request by its command code, `sends` times at most (an ordinary request: 1 +
    /// the policy's retransmissions; one that may do flash work: its window, 0069).
    pub fn request_code(&mut self, to: SocketAddr, code: u16, payload: &[u8], auth: Option<(&[u8; 32], &[u8; 16])>, sends: u32) -> Result<Answer, Error> {
        let (id, dgram) = self.build_code(code, payload, auth)?;
        self.exchange_code(to, code, id, &dgram, sends)?.ok_or(Error::NoReplyCode { to, code, sends })
    }

    /// Send a built datagram and wait for the reply that matches it.
    pub fn exchange(&mut self, to: SocketAddr, cmd: Command, id: u32, dgram: &[u8]) -> Result<Answer, Error> {
        let sends = self.policy.sends(cmd);
        self.exchange_code(to, cmd as u16, id, dgram, sends)?.ok_or(Error::NoReply { to, command: cmd, sends })
    }

    fn exchange_code(&mut self, to: SocketAddr, code: u16, id: u32, dgram: &[u8], sends: u32) -> Result<Option<Answer>, Error> {
        let r = self.exchange_loop(to, code, id, dgram, sends);
        if let (Some(rec), Ok(a)) = (self.record.as_mut(), &r) {
            let (sends, status) = a.as_ref().map_or((sends, None), |a| (a.sends, Some(a.status_code)));
            rec.push(Sent { code, id, sends, status });
        }
        r
    }

    fn exchange_loop(&mut self, to: SocketAddr, code: u16, id: u32, dgram: &[u8], sends: u32) -> Result<Option<Answer>, Error> {
        let mut buf = [0u8; 2048];
        let limited = under_auth_limit(code, dgram);
        for n in 1..=sends {
            if limited {
                self.wait_auth_hold(to);
            }
            if let Some(left) = self.last_send.and_then(|t| (t + self.min_gap).checked_duration_since(Instant::now())) {
                std::thread::sleep(left);
            }
            self.sock.send_to(dgram, to)?;
            self.last_send = Some(Instant::now());
            let deadline = Instant::now() + self.policy.interval;
            while let Some(left) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                self.sock.set_read_timeout(Some(left))?;
                let (len, from) = match self.sock.recv_from(&mut buf) {
                    Ok(x) => x,
                    Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => break,
                    // Windows reports an ICMP port unreachable from an earlier send this way.
                    Err(e) if e.kind() == io::ErrorKind::ConnectionReset => continue,
                    Err(e) => return Err(e.into()),
                };
                if from != to {
                    continue;
                }
                if let Some(a) = matching_code(&buf[..len], from, id, code, n) {
                    if a.status_code == Status::RateLimited as u16 {
                        self.note_status_34(to);
                    }
                    return Ok(Some(a));
                }
            }
        }
        Ok(None)
    }

    /// Receive one datagram within `timeout` (for discovery, which collects several replies).
    pub fn recv(&self, buf: &mut [u8], timeout: Duration) -> io::Result<Option<(usize, SocketAddr)>> {
        if timeout.is_zero() {
            return Ok(None);
        }
        self.sock.set_read_timeout(Some(timeout))?;
        match self.sock.recv_from(buf) {
            Ok(x) => Ok(Some(x)),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::ConnectionReset) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The reply to request `id` / `cmd`, or `None` for any other datagram.
pub fn matching(d: &[u8], from: SocketAddr, id: u32, cmd: Command, sends: u32) -> Option<Answer> {
    matching_code(d, from, id, cmd as u16, sends)
}

/// As [`matching`], by command code.
pub fn matching_code(d: &[u8], from: SocketAddr, id: u32, code: u16, sends: u32) -> Option<Answer> {
    let r = mgmt::parse_reply(d)?;
    if r.header.request_id != id || r.header.command != code {
        return None;
    }
    Some(Answer {
        from,
        request_id: id,
        command: r.header.command,
        version: (r.header.major, r.header.minor),
        status_code: r.header.status,
        flags: r.header.flags,
        status: r.status,
        payload: r.payload.to_vec(),
        sends,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_counts() {
        let p = Policy::default();
        // A1.4: first send plus 5 retransmissions.
        assert_eq!(p.sends(Command::Identify), 6);
        assert_eq!(p.sends(Command::GetStats), 6);
        assert_eq!(p.sends(Command::UpdateStatus), 6);
        // 0069: every 500 ms for at least 16 s: sends at 0, 0.5, ..., 16.0 s.
        for c in [Command::SetConfig, Command::UpdateBlock, Command::FactoryReset, Command::Rollback] {
            assert_eq!(p.sends(c), 33, "{c:?}");
        }
        let short = Policy { interval: Duration::from_millis(20), retransmits: 5, flash_window: Duration::from_millis(50), local_port: 0 };
        assert_eq!(short.sends(Command::UpdateBlock), 6, "never fewer than an ordinary request");
    }

    /// A1.10, B11.14 (r1.0 host notes): the 20 replies per second per source hold for a P2 owner
    /// too, so a client never sends two requests less than 50 ms apart, even when the radio
    /// answers at once.
    #[test]
    fn requests_keep_to_20_per_second() {
        let radio = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = radio.local_addr().unwrap();
        let answers = std::thread::spawn(move || {
            let mut b = [0u8; 2048];
            let mut at = Vec::new();
            for _ in 0..4 {
                let (n, from) = radio.recv_from(&mut b).unwrap();
                at.push(Instant::now());
                let id = u32::from_be_bytes(b[8..12].try_into().unwrap());
                let mut out = [0u8; 64];
                let len = g7250_proto::mgmt::build_reply(&mut out, id, u16::from_be_bytes([b[12], b[13]]), g7250_proto::mgmt::Status::Ok, &[]).unwrap();
                assert!(n >= 18);
                radio.send_to(&out[..len], from).unwrap();
            }
            at
        });
        let mut c = Client::on_port(0).unwrap();
        for _ in 0..4 {
            c.request(to, Command::GetStats, &[], None).unwrap();
        }
        let at = answers.join().unwrap();
        for w in at.windows(2) {
            assert!(w[1] - w[0] >= MIN_GAP - Duration::from_millis(2), "{:?}", w[1] - w[0]);
        }
    }

    /// A1.10, 0135: after a status 34 the next challenge or authenticated request to that radio
    /// waits the hold out (10 s by default), and the client says so; a plain request does not wait.
    #[test]
    fn status_34_holds_authenticated_requests_and_challenges() {
        assert_eq!(AUTH_HOLD, Duration::from_secs(10));
        let radio = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = radio.local_addr().unwrap();
        let answers = std::thread::spawn(move || {
            let mut b = [0u8; 2048];
            let mut at = Vec::new();
            for i in 0..3 {
                let (_, from) = radio.recv_from(&mut b).unwrap();
                let code = u16::from_be_bytes([b[12], b[13]]);
                at.push((Instant::now(), code));
                let id = u32::from_be_bytes(b[8..12].try_into().unwrap());
                let status = if i == 0 { Status::RateLimited } else { Status::Ok };
                let mut out = [0u8; 64];
                let len = mgmt::build_reply(&mut out, id, code, status, &[]).unwrap();
                radio.send_to(&out[..len], from).unwrap();
            }
            at
        });
        let mut c = Client::on_port(0).unwrap();
        c.auth_hold = Duration::from_millis(400);
        let a = c.request(to, Command::GetChallenge, &[], None).unwrap();
        assert_eq!(a.status_code, 34);
        assert!(c.auth_hold_left(to.ip()).is_some_and(|d| d > Duration::from_millis(300)));
        c.request(to, Command::GetStats, &[], None).unwrap();
        c.request(to, Command::GetChallenge, &[], None).unwrap();
        let at = answers.join().unwrap();
        assert_eq!(at.iter().map(|x| x.1).collect::<Vec<_>>(), [Command::GetChallenge as u16, Command::GetStats as u16, Command::GetChallenge as u16]);
        assert!(at[1].0 - at[0].0 < Duration::from_millis(300), "a plain request is not held: {:?}", at[1].0 - at[0].0);
        assert!(at[2].0 - at[0].0 >= Duration::from_millis(398), "the challenge waits the hold out: {:?}", at[2].0 - at[0].0);
        assert_eq!(c.auth_hold_left(to.ip()), None);

        // Which requests the hold covers: a challenge and any authenticated request.
        let (_, plain) = c.build(Command::GetStats, &[], None).unwrap();
        let (_, signed) = c.build_code(Command::SetConfig as u16, &[], Some((&[7; 32], &[9; 16]))).unwrap();
        let (_, challenge) = c.build(Command::GetChallenge, &[], None).unwrap();
        assert!(!under_auth_limit(Command::GetStats as u16, &plain));
        assert!(under_auth_limit(Command::SetConfig as u16, &signed));
        assert!(under_auth_limit(Command::GetChallenge as u16, &challenge));
    }

    #[test]
    fn flash_work_list_is_0069_item_3() {
        let flash: Vec<_> = Command::ALL.iter().copied().filter(|c| may_do_flash_work(*c)).collect();
        assert_eq!(flash.len(), 10);
        assert!(!may_do_flash_work(Command::Restart));
        assert!(!may_do_flash_work(Command::UpdateVerify));
    }
}
