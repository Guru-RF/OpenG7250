// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `RF_PATH_TEST` (0x0071) of a measurement build (decision 0125, accepted by ON8ST on 2026-12-06
//! as (a); spec/draft 6ea02106): the unkeyed test state that protocol 0.7 needs. Chain A is
//! latched with its output enable active and the T/R lines set, while the PA DAC is held in reset
//! (no drive, no bias) and nothing is keyed.
//!
//! - Authenticated (A1.10). A release build answers 16 (unknown command).
//! - Request payload, 2 bytes: the chain A frame (u8, bits 0-7: 0-6 the TX low-pass filters, 7 the
//!   T/R bit, HIS 85), then the T/R state (u8: 0 receive levels, 1 transmit levels).
//! - Reply: the uptime at which the outputs changed (u64, µs), to trigger or align the scope.
//! - Refused with 57 while a P2 session runs, 50 while armed or keyed, 58 during an update, 48
//!   while the measurement flag is set or for a T/R state other than 0 or 1, 17 for a payload of
//!   another length.
//! - The test state ends, every output back at its safe level: on frame 0 with T/R state 0, 2 s
//!   after the last `RF_PATH_TEST`, at any session start, fault entry or reset, and on a
//!   management request other than `RF_PATH_TEST` and the reads. So the tool sends the state again
//!   every `REFRESH` while the operator listens or sweeps, and sends no `END_WRITE_SESSION`
//!   in between.
//!
//! The protocol crate (fw's) has no `Command` for it yet, so it is sent by its code. Annex P
//! (spec 92bc86df): the state stands over `GET_CHALLENGE`, which each authenticated request needs
//! first, and the transmit state of 0.7 is the filter bit | 0x80 with T/R 1.

use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

use crate::render;
use crate::secret::Secret;
use crate::transport::{self, Answer, Client};
use crate::writes;

/// The command code (0125 as applied, spec 6ea02106).
pub const CODE: u16 = 0x0071;

/// How often the test state is sent again: well inside the radio's 2 s return to safe levels.
pub const REFRESH: Duration = Duration::from_millis(1000);

/// Chain A bit 7: the T/R bit (HIS 85).
pub const TR_BIT: u8 = 0x80;

/// One test state: the chain A frame and the T/R state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestState {
    pub frame: u8,
    pub tr: u8,
}

impl TestState {
    /// Every output at its safe level: frame 0, T/R state 0 (ends the test state).
    pub const SAFE: TestState = TestState { frame: 0, tr: 0 };

    /// A filter bit selected, receive levels, chain A bit 7 clear (0.7 step 1).
    pub fn filter(bit: u8) -> TestState {
        TestState { frame: 1 << bit, tr: 0 }
    }

    /// The transmit state over a filter bit: chain A bit 7 set and the T/R lines at their transmit
    /// levels (0.7 step 2, "the T/R lines and chain A bit 7").
    pub fn transmit(bit: u8) -> TestState {
        TestState { frame: 1 << bit | TR_BIT, tr: 1 }
    }

    pub fn payload(self) -> [u8; 2] {
        [self.frame, self.tr]
    }
}

impl fmt::Display for TestState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "frame 0x{:02x}, T/R {}", self.frame, if self.tr == 1 { "transmit" } else { "receive" })
    }
}

/// The reply: the uptime at which the outputs changed (u64, µs, MSB first).
pub fn decode_reply(p: &[u8]) -> Result<u64, String> {
    let b: [u8; 8] = p.try_into().map_err(|_| format!("RF_PATH_TEST reply of {} bytes; it is the uptime in µs, u64 (0125)", p.len()))?;
    Ok(u64::from_be_bytes(b))
}

#[derive(Debug)]
pub enum Error {
    Transport(transport::Error),
    Other(crate::reads::Failure),
    Status(Answer),
    Decode(SocketAddr, String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Transport(e) => write!(f, "{e}"),
            Error::Other(e) => write!(f, "{e}"),
            Error::Decode(from, why) => write!(f, "{from}: {why}"),
            Error::Status(a) => {
                write!(f, "{} answered RF_PATH_TEST with status {}: {}", a.from, a.status_code, render::status_text(a.status_code))?;
                match a.status_code {
                    16 => write!(f, " (not a measurement build: only a measurement build has the command; 0125 item 1)"),
                    57 => write!(f, " (a P2 session runs: the test runs only between sessions; 0125 item 3)"),
                    50 => write!(f, " (the radio is armed or keyed; 0125 item 3)"),
                    58 => write!(f, " (an update runs; 0125 item 3)"),
                    48 => write!(f, " (the measurement flag is set: clear it with `measure flag --clear`; or a T/R state other than 0 or 1; 0125)"),
                    17 => write!(f, " (the payload is not the two bytes; 0125)"),
                    _ => Ok(()),
                }
            }
        }
    }
}

impl Error {
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Transport(transport::Error::NoReplyCode { .. } | transport::Error::NoReply { .. }) => crate::exit::NO_REPLY,
            Error::Transport(_) | Error::Decode(..) => crate::exit::ERROR,
            Error::Other(f) => f.exit_code(),
            Error::Status(_) => crate::exit::STATUS,
        }
    }
}

/// Send one test state: a fresh challenge, then the authenticated request. No
/// `END_WRITE_SESSION` after it: any other management request ends the test state (0125 item
/// 4). Returns the uptime in µs at which the outputs changed.
pub fn send(client: &mut Client, to: SocketAddr, secret: &Secret, s: TestState) -> Result<u64, Error> {
    let ch = writes::challenge(client, to).map_err(Error::Other)?;
    let sends = 1 + client.policy.retransmits;
    let a = client.request_code(to, CODE, &s.payload(), Some((secret.bytes(), &ch)), sends).map_err(Error::Transport)?;
    if a.status_code != 0 {
        return Err(Error::Status(a));
    }
    decode_reply(&a.payload).map_err(|e| Error::Decode(a.from, e))
}

/// One step of check 1: band, bit, and the state that selects the bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterStep {
    pub band: usize,
    pub bit: u8,
    pub state: TestState,
}

/// Check 1's plan: for each band asked (all when `only` is empty), each bit 0-6.
pub fn filter_plan(bands: usize, only: &[usize]) -> Vec<FilterStep> {
    (0..bands).filter(|b| only.is_empty() || only.contains(b)).flat_map(|band| (0..7u8).map(move |bit| FilterStep { band, bit, state: TestState::filter(bit) })).collect()
}

/// One change of check 2: the rows' names and the two states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub from: String,
    pub to: String,
    pub before: TestState,
    pub after: TestState,
}

/// Check 2's plan from check 1's bits: each pair of adjacent confirmed bands (on their bits,
/// receive levels), then receive to transmit and back on the first confirmed band's bit. Empty
/// when no band is confirmed.
pub fn settle_plan(chain_a_bit: &[Option<u8>]) -> Vec<Change> {
    let confirmed: Vec<(usize, u8)> = chain_a_bit.iter().enumerate().filter_map(|(b, bit)| bit.map(|bit| (b, bit))).collect();
    let mut out: Vec<Change> = confirmed
        .windows(2)
        .map(|w| Change { from: format!("band {}", w[0].0), to: format!("band {}", w[1].0), before: TestState::filter(w[0].1), after: TestState::filter(w[1].1) })
        .collect();
    if let Some(&(_, bit)) = confirmed.first() {
        out.push(Change { from: "rx".into(), to: "tx".into(), before: TestState::filter(bit), after: TestState::transmit(bit) });
        out.push(Change { from: "tx".into(), to: "rx".into(), before: TestState::transmit(bit), after: TestState::filter(bit) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_payloads() {
        assert_eq!(TestState::filter(0).payload(), [0x01, 0]);
        assert_eq!(TestState::filter(6).payload(), [0x40, 0]);
        assert_eq!(TestState::transmit(2).payload(), [0x84, 1]);
        assert_eq!(TestState::SAFE.payload(), [0, 0], "frame 0 with T/R 0 ends the test (0125 item 4)");
        assert_eq!(TestState::transmit(2).to_string(), "frame 0x84, T/R transmit");
    }

    #[test]
    fn the_reply() {
        assert_eq!(decode_reply(&[0, 0, 0, 1, 0, 0, 0, 0]), Ok(1 << 32));
        assert!(decode_reply(&[0, 0, 1, 0]).unwrap_err().contains("4 bytes"), "u64 only");
        assert_eq!(CODE, 0x0071);
    }

    #[test]
    fn the_plans() {
        let p = filter_plan(3, &[]);
        assert_eq!(p.len(), 21);
        assert_eq!(p[8], FilterStep { band: 1, bit: 1, state: TestState::filter(1) });
        assert_eq!(filter_plan(3, &[2]).iter().map(|s| s.band).collect::<Vec<_>>(), [2; 7]);
        // Band 1 not confirmed: the band change goes 0 to 2, the adjacent confirmed ones.
        let s = settle_plan(&[Some(1), None, Some(6)]);
        assert_eq!(s.iter().map(|c| format!("{}>{}", c.from, c.to)).collect::<Vec<_>>(), ["band 0>band 2", "rx>tx", "tx>rx"]);
        assert_eq!((s[0].before, s[0].after), (TestState::filter(1), TestState::filter(6)));
        assert_eq!((s[1].before, s[1].after), (TestState::filter(1), TestState::transmit(1)));
        assert!(settle_plan(&[None, None]).is_empty());
    }
}
