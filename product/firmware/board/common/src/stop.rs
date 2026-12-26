// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Unexpected stop of the firmware (A3.6; 0075, 0078), in the boot stage and the application:
//! every processor fault vector (HardFault, MemManage, BusFault, UsageFault) and the panic path
//! end here. In this order: a stack pointer of known value (the old one is not trusted), the RF
//! control pins at their safe levels by the same code as at reset (`safe::apply_at_reset`, which
//! writes every register it needs and reads none it relies on), the commanded-reset word cleared
//! by one write, the log line `restart: processor fault <kind>` or `restart: stop <code>` where it
//! can, then a software reset, without waiting for the watchdog. `board/check-fault-vectors.py`
//! checks in each ELF that every fault vector points here.
//!
//! Residuals (0075 point 5, 0078): a fault inside this path before the clear is a lockup, ended
//! by the processor watchdog. A fault or a panic while the log line is written enters the path a
//! second time: that entry resets at once, without the line (`ENTERED`), so the path never
//! recurses. A fault raised while FAULTMASK is set (a tolerant read of kept RAM or flash) cannot
//! be taken at all: a lockup; persist.rs keeps such reads out of steady running.

use core::sync::atomic::{AtomicUsize, Ordering};

unsafe extern "C" {
    /// The top of the stack (cortex-m-rt), the value the core loads at reset.
    static _stack_start: u32;
}

/// The uptime for the log line, ms: the application registers its time; the boot stage uses
/// the cycle counter since its start.
static UPTIME: AtomicUsize = AtomicUsize::new(0);

pub fn set_uptime(f: fn() -> u32) {
    UPTIME.store(f as usize, Ordering::Relaxed);
}

fn uptime() -> u32 {
    match UPTIME.load(Ordering::Relaxed) {
        0 => crate::safe::us_since_boot_stage() / 1000,
        p => {
            // SAFETY: only `set_uptime` stores here, a `fn() -> u32`.
            let f = unsafe { core::mem::transmute::<usize, fn() -> u32>(p) };
            f()
        }
    }
}

macro_rules! fault_vector {
    ($name:ident, $vector:literal) => {
        /// A processor fault vector (A3.6 "Unexpected stop of the firmware"): a stack of known
        /// value first, then the pins, then [`fault_entry`] with the vector number.
        /// On a flash word of its own with its literal (`.fault_text` in the memory scripts).
        ///
        /// # Safety
        /// Never called by code: the processor enters it as an exception handler (the vector
        /// table), with any stack; it sets its own stack first and does not return.
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        #[unsafe(link_section = concat!(".text.g7250_fault_vector_", stringify!($vector)))]
        pub unsafe extern "C" fn $name() -> ! {
            core::arch::naked_asm!(
                "ldr r0, ={stack}",
                "msr msp, r0",
                "bl {pins}",
                "movs r0, #{vector}",
                "b.w {entry}",
                stack = sym _stack_start,
                pins = sym g7250_fault_pins,
                vector = const $vector,
                entry = sym fault_entry,
            )
        }
    };
}

fault_vector!(HardFault, 3);
fault_vector!(MemoryManagement, 4);
fault_vector!(BusFault, 5);
fault_vector!(UsageFault, 6);

/// The pins of A3.6 at their safe levels: the reset-time code, inlined here, straight-line and
/// returning, so that `board/check-safe-margin.py` bounds this path as it does the reset path.
/// From the start of a flash word (`.fault_text` in the memory scripts).
#[unsafe(no_mangle)]
#[inline(never)]
#[unsafe(link_section = ".text.g7250_fault_pins")]
pub extern "C" fn g7250_fault_pins() {
    crate::safe::apply_at_reset();
}

/// The kind of the log line (0075 point 2), from the vector and the SCB fault status registers
/// (g7250_safety::kept::fault_kind).
fn kind(vector: u32) -> &'static str {
    // SAFETY: reads of the SCB fault status registers.
    let (hfsr, cfsr) = unsafe { (core::ptr::read_volatile(0xE000_ED2C as *const u32), core::ptr::read_volatile(0xE000_ED28 as *const u32)) };
    g7250_safety::kept::fault_kind(vector, hfsr, cfsr)
}

/// The path entered once per run (g7250_safety::kept::StopGuard): a second entry, a fault or a
/// panic inside the first one's log write, resets at once with no log line.
static ENTERED: g7250_safety::kept::StopGuard = g7250_safety::kept::StopGuard::new();

/// After the pins ([`g7250_fault_pins`], called by the vector's entry).
extern "C" fn fault_entry(vector: u32) -> ! {
    crate::persist::clear_commanded();
    if !ENTERED.first() {
        reset_now();
    }
    finish(format_args!("restart: processor fault {}", kind(vector)))
}

/// The firmware's own stop (a panic, a failed assertion): `code` lower-case letters, digits and
/// hyphens, at most 16 characters (0075 point 2).
pub fn stop(code: &'static str) -> ! {
    stop_with(code, true)
}

/// A3.6 "Stall while keyed" (0147 (b)): the same stop, `restart: stop keyed-stall`, without the
/// pins. The backstop has put PB14 low (the drive and the bias at VrefL) just before; the
/// relays, SEND and chain A stay as they are until the start's safe state, as 0147 asks (no relay
/// moved while the FPGA's transmit enable may be set). Gate's condition (1): one shared function,
/// only apply_at_reset behind the flag.
pub fn stop_keyed_stall() -> ! {
    stop_with(g7250_safety::kept::KEYED_STALL_STOP, false)
}

/// [`stop`], the RF control pins set by apply_at_reset only with `pins`; the commanded word, the
/// log line and the reset are the same code either way.
fn stop_with(code: &'static str, pins: bool) -> ! {
    if pins {
        crate::safe::apply_at_reset();
    }
    cortex_m::interrupt::disable();
    crate::persist::clear_commanded();
    if !ENTERED.first() {
        reset_now();
    }
    finish(format_args!("restart: stop {}", code))
}

/// A second entry of the path: the pins are already safe; reset without the log line.
fn reset_now() -> ! {
    cortex_m::asm::dsb();
    cortex_m::peripheral::SCB::sys_reset()
}

fn finish(line: core::fmt::Arguments<'_>) -> ! {
    let up = uptime();
    crate::logmem::last(|r| r.log(up, line));
    cortex_m::asm::dsb();
    cortex_m::peripheral::SCB::sys_reset()
}
