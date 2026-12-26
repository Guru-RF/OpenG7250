// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Measurement tools for the pending hardware parameters of Annex P, on the P2 client. Each
//! writes what it measured; fitting and deciding values is done offline, and a value goes into
//! the calibration set (A1.12) only after its own confirmation.

pub mod capture;
pub mod check;
pub mod datafile;
pub mod prf3;
pub mod psen1;
pub mod psen2;
pub mod psen3;
pub mod pwr;
pub mod pwr1;
pub mod pwr2;
pub mod pwr5;
pub mod rate;
pub mod rfpath;
pub mod rx;
pub mod rx1;
pub mod rxlevel;
pub mod sen;
pub mod sensorlog;
pub mod spectrum;
