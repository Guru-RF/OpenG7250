// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! A3.6 "Stall while keyed" (decision 0147 (b); gate's KH1 and option (4)): the safety
//! executor's backstop for a net task that stops while keyed.
//!
//! The net task stamps, as atomics only (no lock either side holds): each High Priority packet
//! the key path acted on, each limits' safety tick (P2::tick_limits), whether the key path holds
//! a transmission (the hang delay included), and KEYED_TIMEOUT in force. The TX path task, on the
//! safety executor's 5 ms tick, judges them (g7250_safety::backstop::stalled, host-tested); when
//! stalled it sets the mark, puts PB14 low (the drive and the bias at VrefL; [HIS] HIS 85 "RESET
//! and RF out (KH1)", his/next 458f9882: not shown to be RF off), and stops on A3.6's
//! unexpected-stop path without the pins (stop::stop_keyed_stall: `restart: stop keyed-stall`,
//! then the reset, at once). It makes no FPGA write, moves no relay, releases no SEND; the start
//! after the reset does each in A3.6's order and raises INTERNAL_ERROR `keyed-stall`.
//! While the mark is set no PA DAC word is latched (pa_dac.rs, the check right before LD under
//! one critical section; gate's N2 on 226), so PB14 stays low until the reset.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

static HP_MS: AtomicU32 = AtomicU32::new(0);
static TICK_MS: AtomicU32 = AtomicU32::new(0);
static KEYED: AtomicBool = AtomicBool::new(false);
static TIMEOUT_MS: AtomicU32 = AtomicU32::new(500);
/// Set once the backstop acted: no PA DAC write after it.
static STALLED: AtomicBool = AtomicBool::new(false);

/// The net task, after each High Priority packet and each safety tick: the key path's state.
pub fn stamp_key(last_hp_ms: u64, keyed: bool, keyed_timeout_ms: u32) {
    HP_MS.store(last_hp_ms as u32, Relaxed);
    TIMEOUT_MS.store(keyed_timeout_ms, Relaxed);
    KEYED.store(keyed, Relaxed);
}

/// The net task, at the end of each limits' safety tick (P2::tick_limits).
pub fn stamp_tick(now_ms: u64) {
    TICK_MS.store(now_ms as u32, Relaxed);
}

/// Whether the backstop acted (the PA DAC's write path checks it right before LD).
pub fn stalled() -> bool {
    STALLED.load(Relaxed)
}

/// The TX path task's check, at each of its ticks: when the stamps say the key path and the
/// limits stopped while keyed, the mark, PB14 low, and the stop without the pins. Never returns
/// then.
pub fn check(now_ms: u64) {
    if g7250_safety::backstop::stalled(now_ms as u32, KEYED.load(Relaxed), HP_MS.load(Relaxed), TICK_MS.load(Relaxed), TIMEOUT_MS.load(Relaxed)).is_some() {
        cortex_m::interrupt::free(|_| STALLED.store(true, Relaxed));
        g7250_board::safe::bias_safe_now();
        g7250_board::stop::stop_keyed_stall();
    }
}
