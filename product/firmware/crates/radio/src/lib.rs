// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Radio-side state of the G7250 main firmware, host-testable. The management server lives
//! here, not in the shared protocol crate: only the radio end keeps challenges, the repeat cache
//! and the limits (0037: the protocol crate is shared with g7250ctl).
#![cfg_attr(not(test), no_std)]

pub mod ddc;
pub mod dhcp_client;
pub mod duc_fifo;
pub mod fwd_window;
pub mod frontend;
pub mod gaps;
pub mod calset;
pub mod mgmt;
pub mod notice;
pub mod pushed;
// 0123 (a): the provisional RF-path values of a measurement build; never in a release.
#[cfg(feature = "measurement")]
pub mod provisional_rf;
// 0125 (a): RF_PATH_TEST, a measurement build only.
#[cfg(feature = "measurement")]
pub mod rf_path_test;
pub mod record;
pub mod reggate;
pub mod regport;
pub mod regmap;
pub mod session;
pub mod stream;
pub mod telemetry;
pub mod unasked;
pub mod wideband;
pub mod udiv;
