// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The CW keyer on a timer: TIM7 one-shot, its interrupt at priority 2 (g7250_safety::cw_timer,
//! host-tested; spec's reading of 21 Dec, item (2): B10.5a item 6's tolerance for every mark and
//! space; gate's terms, and its (B) on the review of the async task's size).
//!
//! The one keyer lives in [`CW`]. The key path, in the net task, gives it its inputs and reads it
//! back as its mirror ([`sync`], through Keyer::cw_sync); a change pends TIM7's interrupt. TIM7's
//! interrupt ([`on_tick`]) steps the keyer at the actual microsecond, drives the element output
//! (in the emulator keying build the element word, emu_keys::element; in every other build
//! nothing: the DUC CW ramp needs its own design and review, gate), and programs TIM7 for the
//! keyer's next edge. It never keys, arms or unkeys, and touches no pin, DAC, FPGA bus, DUC lock
//! or SPI6; the board's unkey forces its output off ([`force_off`]).
//!
//! Priority 2: below the backstop's TIM6 (0) and DRDY's EXTI15_10 (1), above the safety executor
//! (CEC, 6) and thread mode (main.rs; its read-back asserts the layout). The keyer's clock is
//! embassy's microsecond clock, the one the key path's times come from, so the mark's end and
//! the hang delay are on one clock (gate's (5)); TIM7 only paces the wake.
//!
//! The lock is a critical section (PRIMASK: it holds off TIM6 and DRDY too), held only to copy
//! the cell in or out and, on a change, to write the output: no loop inside it (gate's (3)).

use core::cell::RefCell;
use g7250_safety::cw::{CwKeyer, DucSettings};
use g7250_safety::cw_timer::CwShared;

/// The keyer and its inputs.
static CW: cortex_m::interrupt::Mutex<RefCell<CwShared>> = cortex_m::interrupt::Mutex::new(RefCell::new(CwShared::new()));

/// The longest wait TIM7 is programmed for, us; a later edge is reached by steps of it (gate's
/// (1): one fixed step per interrupt, never a waiting loop).
const MAX_WAIT_US: u64 = 65_000;

/// The element output (gate: the emu-keys mark only).
fn output(on: bool) {
    #[cfg(feature = "emu-keys")]
    crate::emu_keys::element(on);
    #[cfg(not(feature = "emu-keys"))]
    let _ = on;
}

/// TIM7 as the keyer's one-shot timer (peripheral set-up only, as TIM6's; openg7250's (b)):
/// 64 MHz / 64 = 1 us steps, one pulse, its update interrupt at priority 2, not started.
pub fn start() {
    use embassy_stm32::pac;
    pac::RCC.apb1lenr().modify(|w| w.set_tim7en(true));
    let t = pac::TIM7;
    t.cr1().modify(|w| {
        w.set_cen(false);
        w.set_opm(true);
        w.set_urs(embassy_stm32::pac::timer::vals::Urs::COUNTER_ONLY);
    });
    t.psc().write_value(63);
    t.egr().write(|w| w.set_ug(true));
    t.sr().write(|w| w.set_uif(false));
    t.dier().modify(|w| w.set_uie(true));
    use embassy_stm32::interrupt::InterruptExt;
    embassy_stm32::interrupt::TIM7.set_priority(embassy_stm32::interrupt::Priority::P2);
    // SAFETY: the handler is this module's on_tick, which touches only the keyer cell, TIM7 and
    // the element output.
    unsafe { embassy_stm32::interrupt::TIM7.enable() };
}

/// The key path's inputs and its mirror (Keyer::cw_sync). One lock: the mirror is the keyer as
/// the timer last left it; on a change TIM7's interrupt is pended and steps at once.
pub fn sync(cw: &mut CwKeyer, active: bool, dot: bool, dash: bool, duc: &DucSettings, duc_generation: u32) {
    // Gate's optional N1 on 294: the pend-then-read below holds only below TIM7's priority; the
    // build check pins thread mode, this asserts it in a debug build (none in a release).
    debug_assert!(cortex_m::peripheral::SCB::vect_active() == cortex_m::peripheral::scb::VectActive::ThreadMode, "cw_timer::sync outside thread mode");
    // Gate's 242 N1: a change to inactive writes the output off here, under the same lock.
    let (k, changed) = cortex_m::interrupt::free(|cs| {
        let (k, changed, off) = CW.borrow(cs).borrow_mut().sync(active, dot, dash, duc, duc_generation);
        if off {
            output(false);
        }
        (k, changed)
    });
    if changed {
        cortex_m::peripheral::NVIC::pend(embassy_stm32::interrupt::TIM7);
        // TIM7 (priority 2, above thread mode) is taken right after the pend, so it steps the
        // keyer on these inputs before the key path reads its mirror. The mirror is the keyer as
        // that step left it, not the copy from before it (T-B10-51: with a latched first dot, the
        // copy before the step had no mark yet; the key path saw CWX released with nothing sent
        // and ended the key 10 us into the mark).
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        *cw = cortex_m::interrupt::free(|cs| CW.borrow(cs).borrow().keyer());
    } else {
        *cw = k;
    }
}

/// The board's unkey (BoardRf::unkey, the fault entry's included): the keyer stops and the output
/// goes off now, under the lock; the generation it bumps makes any step on an older copy write
/// nothing (gate's (2)).
pub fn force_off() {
    cortex_m::interrupt::free(|cs| {
        if CW.borrow(cs).borrow_mut().force_off() {
            output(false);
        }
    });
}

/// TIM7's interrupt: copy in, one keyer step, copy out with the output (only if nothing changed
/// meanwhile), then the next edge's wait programmed (at most MAX_WAIT_US). Bounded; no loop.
pub fn on_tick() {
    let t = embassy_stm32::pac::TIM7;
    t.sr().write(|w| w.set_uif(false));
    let snap = cortex_m::interrupt::free(|cs| CW.borrow(cs).borrow().snapshot());
    let now = crate::now().as_micros();
    let (k, on, next) = g7250_safety::cw_timer::step(&snap, now);
    cortex_m::interrupt::free(|cs| {
        if let Some(o) = CW.borrow(cs).borrow_mut().commit(&snap, k, on) {
            output(o);
        }
    });
    if let Some(n) = next {
        let wait = n.saturating_sub(now).clamp(1, MAX_WAIT_US);
        t.cnt().write(|w| w.set_cnt(0));
        t.arr().write(|w| w.set_arr(wait as u16));
        t.cr1().modify(|w| w.set_cen(true));
    }
}
