// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The measurement flag of a measurement build (decision 0105): `SET_MEASUREMENT_FLAG`
//! (0x0070), authenticated, known only to a measurement build; a release answers 16 (unknown
//! command). While the flag is set, an arm is accepted without the calibration set; every other
//! arm condition and limit stays (0105 item 2). The flag is in RAM only and every reset, session
//! end and fault entry clears it (item 3).
//!
//! Request payload (0105 as sharpened in spec a321d95, 5 bytes, MSB first): the forward-power cap
//! in mW PEP (u32; 0 clears the flag), then the drive cap on the P2 drive scale 0-255 (u8). Reply:
//! the power cap in force (u32), then the drive cap in force (u8). Each band gets the lower of
//! the power cap and its own maximum (`tx_band`); until the set holds P-PWR-1 the drive in force
//! is the lower of byte 345, the reduced drive of REDUCE and the drive cap. Status 17: a payload
//! of another length (a build before a321d95); 48: a first power cap above 5000 mW or above the
//! highest `tx_band` maximum, or a first drive cap above 25; 50: armed or keyed; 57: a session
//! runs (both caps change only between sessions).
//!
//! The command is the protocol crate's (fw's, product/firmware: `Command::SetMeasurementFlag`,
//! 0037), which also takes a request of another length than 5 as malformed.

use std::fmt;
use std::net::SocketAddr;

use g7250_proto::mgmt::Command;

use crate::render;
use crate::secret::Secret;
use crate::transport::{self, Answer, Client};
use crate::writes;

/// The command code of 0105.
pub const SET_MEASUREMENT_FLAG: u16 = Command::SetMeasurementFlag as u16;

/// 0105 item 4: at most 5 W PEP at the first setting after a reset.
pub const FIRST_CAP_MW: u32 = 5_000;

/// 0105 item 4: the drive cap at the first setting after a reset, 10 % of full scale.
pub const FIRST_DRIVE_CAP: u8 = 25;

/// The request payload (see the module text): power cap, then drive cap.
pub fn payload(cap_mw: u32, drive_cap: u8) -> [u8; 5] {
    let mut p = [0u8; 5];
    p[..4].copy_from_slice(&cap_mw.to_be_bytes());
    p[4] = drive_cap;
    p
}

/// The host's own checks before the flag is set or a keyed sweep runs (0105 item 4):
/// - the power cap at most 5 W and the drive cap at most 25, unless the operator raises them
///   between sessions after reading the external meter (`--raise`; the radio refuses beyond the
///   band maximum);
/// - every drive of the sweep at or below the drive cap, since the radio keys a higher one at the
///   cap.
pub fn guard(cap_mw: u32, drive_cap: u8, raise: bool, drives: &[u8]) -> Result<(), String> {
    if cap_mw > FIRST_CAP_MW && !raise {
        return Err(format!("a cap of {cap_mw} mW is above 5 W: 0105 item 4 allows that only as a raise between sessions (--raise)"));
    }
    if drive_cap > FIRST_DRIVE_CAP && !raise {
        return Err(format!("a drive cap of {drive_cap} is above 25 (10 % of full scale): 0105 item 4 allows that only as a raise between sessions, after the external meter was read at the cap in force (--raise)"));
    }
    if let Some(d) = drives.iter().find(|d| **d > drive_cap) {
        return Err(format!("drive {d} is above the drive cap {drive_cap}: the radio would key it at {drive_cap} (0105 item 4)"));
    }
    Ok(())
}

#[derive(Debug)]
pub enum FlagError {
    Transport(transport::Error),
    Other(crate::reads::Failure),
    Status(Answer),
    /// A reply with status 0 that is not the 5-byte form (power cap, drive cap).
    Decode(SocketAddr, String),
}

impl fmt::Display for FlagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlagError::Transport(e) => write!(f, "{e}"),
            FlagError::Other(e) => write!(f, "{e}"),
            FlagError::Decode(from, why) => write!(f, "{from}: {why}"),
            FlagError::Status(a) => {
                write!(f, "{} answered SET_MEASUREMENT_FLAG with status {}: {}", a.from, a.status_code, render::status_text(a.status_code))?;
                match a.status_code {
                    16 => write!(f, " (not a measurement build: a release does not know the command; 0105 item 3)"),
                    57 => write!(f, " (a P2 session runs: the flag is set only between sessions; 0105 item 3)"),
                    17 => write!(f, " (the payload is not the 5-byte form: a measurement build from before spec a321d95, which knows only the power cap)"),
                    48 => write!(f, " (a cap is refused: a first power cap above 5000 mW or above the highest tx_band maximum, or a first drive cap above 25; 0105 item 4)"),
                    50 => write!(f, " (the radio is armed or keyed: the flag changes only while it is not; 0105)"),
                    _ => Ok(()),
                }
            }
        }
    }
}

impl FlagError {
    pub fn exit_code(&self) -> u8 {
        match self {
            FlagError::Transport(transport::Error::NoReplyCode { .. } | transport::Error::NoReply { .. }) => crate::exit::NO_REPLY,
            FlagError::Transport(_) | FlagError::Decode(..) => crate::exit::ERROR,
            FlagError::Other(f) => f.exit_code(),
            FlagError::Status(_) => crate::exit::STATUS,
        }
    }
}

/// Set (cap > 0) or clear (cap 0) the flag: a challenge, the authenticated request, then
/// `END_WRITE_SESSION` if the radio may hold one for us (A1.10), as every authenticated write.
/// Returns the caps in force from the reply: power in mW, drive.
pub fn set(client: &mut Client, to: SocketAddr, secret: &Secret, cap_mw: u32, drive_cap: u8) -> Result<(u32, u8), FlagError> {
    let ch = writes::challenge(client, to).map_err(FlagError::Other)?;
    let r = client.request(to, Command::SetMeasurementFlag, &payload(cap_mw, drive_cap), Some((secret.bytes(), &ch)));
    let open = matches!(&r, Ok(a) if writes::may_hold_session(a.status_code));
    let end = if open { Some(writes::end_session(client, to, secret)) } else { None };
    let a = r.map_err(FlagError::Transport)?;
    if a.status_code != 0 {
        return Err(FlagError::Status(a));
    }
    if let Some(Err(e)) = end {
        return Err(FlagError::Other(e));
    }
    decode_reply(&a.payload).map_err(|e| FlagError::Decode(a.from, e))
}

/// The reply of status 0: the power cap in force (u32, mW), then the drive cap in force (u8).
pub fn decode_reply(p: &[u8]) -> Result<(u32, u8), String> {
    let b: [u8; 5] = p.try_into().map_err(|_| format!("SET_MEASUREMENT_FLAG reply of {} bytes; it is the 5-byte form, power cap then drive cap (0105, spec a321d95)", p.len()))?;
    Ok((u32::from_be_bytes([b[0], b[1], b[2], b[3]]), b[4]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_and_guards() {
        assert_eq!(payload(5_000, 25), [0, 0, 0x13, 0x88, 25]);
        assert_eq!(payload(0, 0), [0; 5], "a power cap of 0 clears the flag");
        assert_eq!(SET_MEASUREMENT_FLAG, 0x0070);
        assert!(g7250_proto::mgmt::payload::well_formed(Command::SetMeasurementFlag, &payload(5_000, 25)), "the crate takes the 5 bytes");
        assert!(!g7250_proto::mgmt::payload::well_formed(Command::SetMeasurementFlag, &payload(5_000, 25)[..4]));
        assert!(guard(5_000, 25, false, &[0, 25]).is_ok());
        assert!(guard(5_001, 25, false, &[1]).unwrap_err().contains("--raise"));
        assert!(guard(20_000, 25, true, &[1]).is_ok());
        assert!(guard(1_000, 64, false, &[1]).unwrap_err().contains("drive cap of 64 is above 25"));
        assert!(guard(1_000, 64, true, &[64]).is_ok(), "raised between sessions");
        assert!(guard(1_000, 25, false, &[26]).unwrap_err().contains("drive 26 is above the drive cap 25"));
        assert!(guard(1_000, 64, true, &[200]).is_err(), "a raise never lets a drive above the cap");
        assert_eq!(decode_reply(&[0, 0, 0x0F, 0xA0, 25]), Ok((4_000, 25)));
        assert!(decode_reply(&[0, 0, 0x0F, 0xA0]).unwrap_err().contains("5-byte"));
    }
}
