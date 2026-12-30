// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Safety core of the G7250 main firmware: the RF safe state ([HIS] HIS 85) and the transmit
//! gate (spec A3; decision 0007; decision 0032 and ON8ST 2026-11-20: every TX request is
//! rejected with `NOT_CALIBRATED` until the measured values are in the spec).
#![cfg_attr(not(test), no_std)]

// 0129 (a): the emulator keying build is never a measurement build. With emulator-fpga-bus only as
// the emulator keying and DDC0 build (0142 Annex P addendum): the app refuses the two without its
// feature emu-keys-ddc0 (board/app/src/main.rs).
#[cfg(all(feature = "emu-keys", feature = "measurement"))]
compile_error!("emu-keys is never a measurement build (0129 (a))");
// 0134 (a): the emulator DDC0 build (app feature emu-ddc0, which sets emulator-fpga-bus) is never a
// measurement build either.
#[cfg(all(feature = "emulator-fpga-bus", feature = "measurement"))]
compile_error!("emulator-fpga-bus is never a measurement build (0134 (a))");

pub mod fault;
pub mod flash_wait;
pub mod fpga_gate;
pub mod freeze;
pub mod hp_order;
pub mod reset;
pub mod rx_frame;
pub mod backstop;
pub mod console_ring;
pub mod counters;
pub mod cw;
pub mod cw_timer;
pub mod drive;
pub mod facts_in_force;
/// The emulator keying build's guard (0129 (a)), and the emulator's identity, which the boot stage
/// and the update path read in every build to refuse a test-marked image without it. The emulator
/// DDC0 build (0134 (a)) reads the same identity in the bus path (fpga_gate::permit).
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
pub mod wdg_gap;
