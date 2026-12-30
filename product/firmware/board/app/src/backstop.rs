// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A3.6 "Stall while keyed" (decision 0147 (b); gate's KH1 and option (4)): the safety
//! executor's backstop for a net task that stops while keyed.
//!
//! The net task stamps, as atomics only (no lock either side holds), on the backstop's own 1 ms
//! counter: each High Priority packet the key path acted on, each limits' safety tick
//! (P2::tick_limits), whether the key path holds or starts a transmission (the hang delay
//! included), and KEYED_TIMEOUT in force. TIM6's interrupt, at priority 0 above every network, DUC
//! and FPGA bus interrupt, DRDY's included (spec ba97dbad; gate's review 232), steps the counter
//! and judges them (g7250_safety::backstop::stalled, host-tested); when
//! stalled it sets the mark, puts PB14 low (the drive and the bias at VrefL; [HIS] HIS 85 "RESET
//! and RF out (KH1)", his/next 458f9882: not shown to be RF off), and stops on A3.6's
//! unexpected-stop path without the pins (stop::stop_keyed_stall: `restart: stop keyed-stall`,
//! then the reset, at once). It makes no FPGA write, moves no relay, releases no SEND; the start
//! after the reset does each in A3.6's order and raises INTERNAL_ERROR `keyed-stall`.
//! While the mark is set no PA DAC word is latched (pa_dac.rs, the check right before LD under
//! one critical section; gate's N2 on 226), so PB14 stays low until the reset.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// The backstop's own clock: 1 ms ticks, incremented only in its timer interrupt (gate's condition
/// on 232: embassy's time driver runs on its own interrupts, which a DRDY livelock holds off, so
/// stamps on it would never age in the stall this is for).
static COUNTER: AtomicU32 = AtomicU32::new(0);
/// The last High Priority packet acted on and the last limits' tick, as [`COUNTER`] values.
static HP: AtomicU32 = AtomicU32::new(0);
static TICK: AtomicU32 = AtomicU32::new(0);
/// The key path's last_hp_ms as last seen, to stamp a packet only when one was acted on.
static LAST_HP_MS: AtomicU32 = AtomicU32::new(0);
static KEYED: AtomicBool = AtomicBool::new(false);
static TIMEOUT_MS: AtomicU32 = AtomicU32::new(500);
/// Set once the backstop acted: no PA DAC write after it.
static STALLED: AtomicBool = AtomicBool::new(false);

/// The net task, after each High Priority packet and each tick_key: the key path's state.
/// `keyed`: from the key sequence's first step to the unkey (KeyPath::keyed_or_keying; gate's N1
/// on 231). A packet is stamped (the counter's value now) only when the key path's last_hp_ms
/// changed, i.e. one was acted on since the last call.
// Out of line: called from three places in p2.rs (the flash budget).
#[inline(never)]
pub fn stamp_key(last_hp_ms: u64, keyed: bool, keyed_timeout_ms: u32) {
    if LAST_HP_MS.swap(last_hp_ms as u32, Relaxed) != last_hp_ms as u32 {
        HP.store(COUNTER.load(Relaxed), Relaxed);
    }
    TIMEOUT_MS.store(keyed_timeout_ms, Relaxed);
    KEYED.store(keyed, Relaxed);
}

/// The net task, at the end of each limits' safety tick (P2::tick_limits).
pub fn stamp_tick() {
    TICK.store(COUNTER.load(Relaxed), Relaxed);
}

/// The backstop's counter, its 1 ms slices (DL1: the DRDY service's budget per slice; rx.rs).
#[inline(always)]
pub fn counter() -> u32 {
    COUNTER.load(Relaxed)
}

/// The backstop's clock in us (wrapping u32, 71.6 min): COUNTER's ms and TIM6's us inside the ms,
/// TIM6 read again if the ms stepped between the two reads. TIM6's interrupt is at priority 0, so the
/// DRDY load cannot hold it off, and it does not use the DWT counter (the limits-gap measure,
/// telemetry.rs). Inside a masked section the ms does not step and the reading can lag by up to
/// that section; limits_step runs unmasked.
pub fn now_us() -> u32 {
    let ms = COUNTER.load(Relaxed);
    let us = tim6_us();
    let wrapped = embassy_stm32::pac::TIM6.sr().read().uif();
    let again = COUNTER.load(Relaxed);
    // The ms stepped between the reads: TIM6 is read again inside the new ms (no loop: backstop.rs
    // holds none; a second step within the few cycles of a read cannot come).
    if again != ms {
        return again.wrapping_mul(1_000).wrapping_add(tim6_us().min(999));
    }
    // TIM6 wrapped but its interrupt has not stepped COUNTER yet (the cycles to its entry, or a
    // masked section around the read): its update flag is still set. A low count read with the
    // flag set is in the next ms (gate 602 N1: else up to 1 ms early); a high one was read
    // before the wrap.
    let ms = if wrapped && us < 500 { ms.wrapping_add(1) } else { ms };
    ms.wrapping_mul(1_000).wrapping_add(us.min(999))
}

/// TIM6's counter, us inside the current millisecond (0 to 999; DL1).
#[inline(always)]
pub fn tim6_us() -> u32 {
    u32::from(embassy_stm32::pac::TIM6.cnt().read().cnt())
}

/// Whether the backstop acted (the PA DAC's write path checks it right before LD).
pub fn stalled() -> bool {
    STALLED.load(Relaxed)
}

/// TIM6 as the backstop's 1 ms timer (spec ba97dbad, A3.6: its own timer interrupt above every
/// network, DUC and FPGA bus interrupt, DRDY's included): peripheral set-up only (its RCC enable,
/// prescaler and reload; no clock tree change, openg7250's (b)). The kernel clock is APB1's timer
/// clock, HSI 64 MHz with no prescaler (clock_config): 64 MHz / 64 = 1 MHz, / 1000 = 1 kHz. Its
/// interrupt at priority 0, the only one there (main.rs sets every other one to 1 or lower).
pub fn start() {
    use embassy_stm32::pac;
    pac::RCC.apb1lenr().modify(|w| w.set_tim6en(true));
    let t = pac::TIM6;
    t.cr1().modify(|w| w.set_cen(false));
    t.psc().write_value(63);
    t.arr().write(|w| w.set_arr(999));
    // The new prescaler and reload loaded now; the update this makes is cleared before the
    // interrupt is enabled.
    t.egr().write(|w| w.set_ug(true));
    t.sr().write(|w| w.set_uif(false));
    t.dier().modify(|w| w.set_uie(true));
    t.cr1().modify(|w| w.set_cen(true));
    use embassy_stm32::interrupt::InterruptExt;
    embassy_stm32::interrupt::TIM6_DAC.set_priority(embassy_stm32::interrupt::Priority::P0);
    // SAFETY: the handler below is this interrupt's; it touches only this module's atomics, PB14
    // and the stop path.
    unsafe { embassy_stm32::interrupt::TIM6_DAC.enable() };
}

/// The backstop's interrupt, every 1 ms: the counter's step, then the judgement on it; on a trip
/// the mark, PB14 low (the drive and the bias at VrefL), and the stop without the pins. Bounded:
/// the flag's clear, the step, four atomic reads, the compare; no loop.
pub fn on_tick() {
    embassy_stm32::pac::TIM6.sr().write(|w| w.set_uif(false));
    let now = COUNTER.load(Relaxed).wrapping_add(1);
    COUNTER.store(now, Relaxed);
    if g7250_safety::backstop::stalled(now, KEYED.load(Relaxed), HP.load(Relaxed), TICK.load(Relaxed), TIMEOUT_MS.load(Relaxed)).is_some() {
        STALLED.store(true, Relaxed);
        g7250_board::safe::bias_safe_now();
        g7250_board::stop::stop_keyed_stall();
    }
}
