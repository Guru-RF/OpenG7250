// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Safety core of the G7250 main firmware: the RF safe state ([HIS] HIS 85) and the transmit
//! gate (spec A3; decision 0007; decision 0032 and ON8ST 2026-11-20: every TX request is
//! rejected with `NOT_CALIBRATED` until the measured values are in the spec).
#![cfg_attr(not(test), no_std)]

// 0129 (a): the emulator keying build is never a measurement build, and keeps the FPGA gate closed
// (no DUC RF): emulator-fpga-bus opens the bus parameters.
#[cfg(all(feature = "emu-keys", feature = "measurement"))]
compile_error!("emu-keys is never a measurement build (0129 (a))");
#[cfg(all(feature = "emu-keys", feature = "emulator-fpga-bus"))]
compile_error!("emu-keys keeps the FPGA gate closed (0129 (a)): not with emulator-fpga-bus");

pub mod fault;
pub mod fpga_gate;
pub mod freeze;
pub mod hp_order;
pub mod reset;
pub mod rx_frame;
pub mod counters;
pub mod cw;
pub mod drive;
pub mod facts_in_force;
/// The emulator keying build's guard (0129 (a)), and the emulator's identity, which the boot stage
/// and the update path read in every build to refuse a test-marked image without it.
pub mod emu_keys;
pub mod f1;
pub mod kept;
pub mod keypath;
pub mod keyseq;
pub mod limits;
pub mod relays;
pub mod logring;
pub mod safe_state;
pub mod supply;
pub mod timekeep;
/// The time driver's count at a late interrupt: the vendored embassy-stm32 file itself
/// (G7250 PATCH (late-interrupt)), no dependencies. timekeep's `begin` counts pending half
/// periods with it, and its tests model the driver with it.
#[path = "../../../board/vendor/embassy-stm32-0.6.0/src/time_driver/g7250_late.rs"]
mod timekeep_late;
pub mod tolerant;
pub mod tx;
pub mod txpath;
