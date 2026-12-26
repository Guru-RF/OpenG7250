// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
//!   in between. After the closing frame 0, T/R 0 the run sends one, so that the next step's
//!   command, from another port, is not refused with 35 for 60 s (A1.10).
//!
//! The 5-byte form (decision 0127, accepted by ON8ST on 2026-12-06 as (a)): the frame, the T/R
//! state (MUST be 0, else 48), then one value each for the ATU latches PD13, PG2 and PG5, written
//! after chain A with one strobe pulse each. No safe latch value is known, so none is restored:
//! the latches keep the last value written, the build refuses every arm until the next start, and
//! the radio is powered off before any keyed step (the bench rule). A 5-byte command never ends
//! the test state, frame 0 included (spec c54361ab): the 2-byte frame 0, T/R 0 does.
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

/// The ATU latches of the 5-byte form, in its order (0127; HIS 85 "SPI1").
pub const LATCHES: [&str; 3] = ["PD13", "PG2", "PG5"];

/// One test state: the chain A frame, the T/R state, and in the 5-byte form the three latch values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestState {
    pub frame: u8,
    pub tr: u8,
    /// PD13, PG2, PG5 (0127); `None` for the 2-byte form, which writes no latch.
    pub latches: Option<[u8; 3]>,
}

impl TestState {
    /// Every output at its safe level: frame 0, T/R state 0 (ends the test state; the latches
    /// keep their last value, 0127 item 3).
    pub const SAFE: TestState = TestState { frame: 0, tr: 0, latches: None };

    /// A filter bit selected, receive levels, chain A bit 7 clear (0.7 step 1).
    pub fn filter(bit: u8) -> TestState {
        TestState { frame: 1 << bit, tr: 0, latches: None }
    }

    /// The transmit state over a filter bit: chain A bit 7 set and the T/R lines at their transmit
    /// levels (0.7 step 2, "the T/R lines and chain A bit 7").
    pub fn transmit(bit: u8) -> TestState {
        TestState { frame: 1 << bit | TR_BIT, tr: 1, latches: None }
    }

    /// The 5-byte form: `frame` with receive levels (T/R 0, as 0127 item 1 requires) and the
    /// three latch values.
    pub fn latches(frame: u8, values: [u8; 3]) -> TestState {
        TestState { frame, tr: 0, latches: Some(values) }
    }

    pub fn payload(self) -> Vec<u8> {
        let mut p = vec![self.frame, self.tr];
        p.extend(self.latches.into_iter().flatten());
        p
    }
}

impl fmt::Display for TestState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "frame 0x{:02x}, T/R {}", self.frame, if self.tr == 1 { "transmit" } else { "receive" })?;
        if let Some(l) = self.latches {
            write!(f, ", {} 0x{:02x}, {} 0x{:02x}, {} 0x{:02x}", LATCHES[0], l[0], LATCHES[1], l[1], LATCHES[2], l[2])?;
        }
        Ok(())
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
                    48 => write!(f, " (the measurement flag is set: clear it with `measure flag --clear`; or a T/R state other than 0 or 1, or other than 0 in the 5-byte form; 0125, 0127)"),
                    17 => write!(f, " (the payload is neither 2 nor 5 bytes, or the build has no 5-byte form yet; 0125, 0127)"),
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

/// Check 2's plan from check 1's bits: each pair of adjacent confirmed bands whose bits differ
/// (on their bits, receive levels; two bands on one filter bit move no relay between them), then
/// receive to transmit and back on the first confirmed band's bit. Empty when no band is
/// confirmed.
pub fn settle_plan(chain_a_bit: &[Option<u8>]) -> Vec<Change> {
    let confirmed: Vec<(usize, u8)> = chain_a_bit.iter().enumerate().filter_map(|(b, bit)| bit.map(|bit| (b, bit))).collect();
    let mut out: Vec<Change> = confirmed
        .windows(2)
        .filter(|w| w[0].1 != w[1].1)
        .map(|w| Change { from: format!("band {}", w[0].0), to: format!("band {}", w[1].0), before: TestState::filter(w[0].1), after: TestState::filter(w[1].1) })
        .collect();
    if let Some(&(_, bit)) = confirmed.first() {
        out.push(Change { from: "rx".into(), to: "tx".into(), before: TestState::filter(bit), after: TestState::transmit(bit) });
        out.push(Change { from: "tx".into(), to: "rx".into(), before: TestState::transmit(bit), after: TestState::filter(bit) });
    }
    out
}

/// What a command of 0.7 step 5 does (0127; spec c54361ab).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatchAct {
    /// The reference: all three latches 0.
    Reference,
    /// One bit set alone: the click is recorded here.
    Set { latch: usize, bit: u8 },
    /// All three back to 0, so that each command changes one bit only.
    Clear,
}

/// One command of step 5 and its 5-byte state (frame 0, T/R 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LatchStep {
    pub act: LatchAct,
    pub state: TestState,
}

/// Step 5's plan: the reference with all latches 0, then for each latch and bit that bit set
/// alone and all three back to 0. Each command changes one bit only.
pub fn atu_plan() -> Vec<LatchStep> {
    let zero = LatchStep { act: LatchAct::Reference, state: TestState::latches(0, [0; 3]) };
    let mut out = vec![zero];
    for latch in 0..LATCHES.len() {
        for bit in 0..8u8 {
            let mut v = [0u8; 3];
            v[latch] = 1 << bit;
            out.push(LatchStep { act: LatchAct::Set { latch, bit }, state: TestState::latches(0, v) });
            out.push(LatchStep { act: LatchAct::Clear, state: zero.state });
        }
    }
    out
}

/// Step 6's two states (2-byte form, no latch written): check 2's receive and transmit states on
/// the first confirmed band's bit. None when no band is confirmed.
pub fn send_plan(chain_a_bit: &[Option<u8>]) -> Option<(TestState, TestState)> {
    let bit = chain_a_bit.iter().flatten().next().copied()?;
    Some((TestState::filter(bit), TestState::transmit(bit)))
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
        // 0127: the 5-byte form, T/R 0, the latches PD13, PG2, PG5 in that order.
        let l = TestState::latches(0x02, [0x10, 0, 0x80]);
        assert_eq!(l.payload(), [0x02, 0, 0x10, 0, 0x80]);
        assert_eq!(l.to_string(), "frame 0x02, T/R receive, PD13 0x10, PG2 0x00, PG5 0x80");
        assert_eq!(TestState::SAFE.payload().len(), 2, "the end writes no latch");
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
        // Two bands on one filter bit: no change between them (refmodel dry run, 2026-12-06).
        let s = settle_plan(&[Some(2), Some(3), Some(3), Some(4)]);
        assert_eq!(s.iter().map(|c| format!("{}>{}", c.from, c.to)).collect::<Vec<_>>(), ["band 0>band 1", "band 2>band 3", "rx>tx", "tx>rx"]);
    }

    #[test]
    fn the_plans_of_0127() {
        let a = atu_plan();
        assert_eq!(a.len(), 1 + 2 * 24, "the reference, then a set and a clear per bit of 3 latches");
        assert_eq!(a[0], LatchStep { act: LatchAct::Reference, state: TestState::latches(0, [0; 3]) });
        assert_eq!(a[1], LatchStep { act: LatchAct::Set { latch: 0, bit: 0 }, state: TestState::latches(0, [0x01, 0, 0]) });
        assert_eq!(a[2].act, LatchAct::Clear);
        assert_eq!(a[2].state.payload(), [0, 0, 0, 0, 0]);
        assert_eq!(a[27].state.payload(), [0, 0, 0, 0x20, 0], "PG2 bit 5");
        assert_eq!(a[47].state.payload(), [0, 0, 0, 0, 0x80], "PG5 bit 7");
        // Each command changes one latch bit only (c54361ab).
        for w in a.windows(2) {
            let (x, y) = (w[0].state.latches.unwrap(), w[1].state.latches.unwrap());
            assert_eq!(x.iter().zip(y).map(|(p, q)| (p ^ q).count_ones()).sum::<u32>(), 1, "{w:?}");
        }
        assert!(a.iter().all(|s| s.state.frame == 0 && s.state.tr == 0), "frame 0, T/R 0 (0127 item 1)");
        assert_eq!(send_plan(&[None, Some(3)]), Some((TestState::filter(3), TestState::transmit(3))));
        assert_eq!(send_plan(&[None]), None);
    }
}
