// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `GET_SENSORS_RAW` (0x0063, decision 0098): the raw ADC word of every sensor, read without
//! authentication and without a P2 session (Table A1-2, B9.5). The layout is Table M-1's: uptime
//! u32, count u8, then per entry kind u8, index u8, raw word u16, read time u32 (ms of uptime);
//! MSB first (B2.5); the length is exactly 5 + 8n. Every sensor the hardware has is listed (one PA
//! temperature entry on this board, 0098 as amended); a sensor with no reading yet is left out.
//!
//! The protocol crate (fw's, product/firmware) has no `Command` for 0x0063 yet, so the request
//! goes by its code (`Client::request_code`). Once fw adds it, this can use it.

use std::fmt;
use std::net::SocketAddr;

use crate::render;
use crate::transport::{self, Answer, Client};

/// The command code of 0098.
pub const GET_SENSORS_RAW: u16 = 0x0063;

/// One raw reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SensorRaw {
    pub kind: u8,
    pub index: u8,
    pub raw: u16,
    /// Uptime in ms when the word was read.
    pub read_ms: u32,
}

/// What the kinds mean (0098 item 2: the order of record field `telemetry`, B4.8, with exciter
/// power added). A host ignores kinds it does not know (item 5): they are shown by number.
pub fn kind_name(kind: u8) -> Option<&'static str> {
    ["forward power", "reverse power", "PA temperature", "supply voltage", "supply current", "PA current", "exciter power"].get(kind as usize).copied()
}

/// Decode a reply payload: (uptime of the reply in ms, the readings).
pub fn decode_sensors_raw(p: &[u8]) -> Result<(u32, Vec<SensorRaw>), String> {
    if p.len() < 5 {
        return Err(format!("GET_SENSORS_RAW reply of {} bytes; at least 5 (0098)", p.len()));
    }
    let n = p[4] as usize;
    if p.len() != 5 + 8 * n {
        return Err(format!("GET_SENSORS_RAW reply of {} bytes for {n} entries; it must be 5 + 8 x {n} = {} (0098)", p.len(), 5 + 8 * n));
    }
    let uptime = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
    let entries = p[5..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|e| SensorRaw { kind: e[0], index: e[1], raw: u16::from_be_bytes([e[2], e[3]]), read_ms: u32::from_be_bytes([e[4], e[5], e[6], e[7]]) })
        .collect();
    Ok((uptime, entries))
}

#[derive(Debug)]
pub enum SensorsError {
    Transport(transport::Error),
    /// The radio answered with a status other than 0.
    Status(Answer),
    Decode(SocketAddr, String),
}

impl fmt::Display for SensorsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SensorsError::Transport(e) => write!(f, "{e}"),
            SensorsError::Status(a) if a.status_code == 16 => write!(
                f,
                "{} answered GET_SENSORS_RAW with status 16: {} (this firmware has no GET_SENSORS_RAW: decision 0098 is not in it yet)",
                a.from,
                render::status_text(16)
            ),
            SensorsError::Status(a) => write!(f, "{} answered GET_SENSORS_RAW with status {}: {}", a.from, a.status_code, render::status_text(a.status_code)),
            SensorsError::Decode(from, why) => write!(f, "{from}: {why}"),
        }
    }
}

impl SensorsError {
    pub fn exit_code(&self) -> u8 {
        match self {
            SensorsError::Transport(transport::Error::NoReplyCode { .. } | transport::Error::NoReply { .. }) => crate::exit::NO_REPLY,
            SensorsError::Transport(_) | SensorsError::Decode(..) => crate::exit::ERROR,
            SensorsError::Status(_) => crate::exit::STATUS,
        }
    }
}

/// Ask for the raw words (an ordinary request: 1 + the policy's retransmissions; no secret).
pub fn get(client: &mut Client, to: SocketAddr) -> Result<(u32, Vec<SensorRaw>), SensorsError> {
    let sends = 1 + client.policy.retransmits;
    let a = client.request_code(to, GET_SENSORS_RAW, &[], None, sends).map_err(SensorsError::Transport)?;
    if a.status_code != 0 {
        return Err(SensorsError::Status(a));
    }
    decode_sensors_raw(&a.payload).map_err(|e| SensorsError::Decode(a.from, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fw-m2's example: uptime 123 456 ms, five entries read at 123 450 ms.
    fn example() -> Vec<u8> {
        let mut p = vec![0x00, 0x01, 0xE2, 0x40, 0x05];
        for (k, raw) in [(0u8, 0x0123u16), (1, 0x0045), (2, 0x0ABC), (3, 0x0DEF), (5, 0x0789)] {
            p.extend([k, 0]);
            p.extend(raw.to_be_bytes());
            p.extend(0x0001_E23Au32.to_be_bytes());
        }
        p
    }

    #[test]
    fn the_notes_example_decodes() {
        let (up, e) = decode_sensors_raw(&example()).unwrap();
        assert_eq!(up, 123_456);
        assert_eq!(e.len(), 5);
        assert_eq!(e[2], SensorRaw { kind: 2, index: 0, raw: 0x0ABC, read_ms: 123_450 });
        assert_eq!(e[4].kind, 5);
        assert_eq!(kind_name(5), Some("PA current"));
        assert_eq!(kind_name(9), None);
    }

    #[test]
    fn the_length_must_be_5_plus_8n() {
        assert_eq!(decode_sensors_raw(&[0, 0, 0, 1, 0]).unwrap(), (1, vec![]), "no reading yet");
        let mut p = example();
        p.push(0);
        assert!(decode_sensors_raw(&p).unwrap_err().contains("5 + 8 x 5"));
        p.truncate(12);
        assert!(decode_sensors_raw(&p).is_err());
        assert!(decode_sensors_raw(&[0, 0, 0]).unwrap_err().contains("at least 5"));
    }
}
