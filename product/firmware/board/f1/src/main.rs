// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! F1 test image ([HIS] HIS 90 step 4): the minimal image the vendor bootloader is to start at
//! 0x08020000 in the drill F1, by SWD, only with ON8ST's go. Never a product image: no image
//! header, no store, no slot, no network, no update path.
//!
//! What it does, and nothing else:
//! - the safe state of HIS 85 within 20 us of the first instruction (`__pre_init`, as the boot
//!   stage; PH9 high from reset is part of it), held and checked once a second;
//! - then, still in `__pre_init`: VTOR and PRIMASK as the vendor bootloader left them saved,
//!   interrupts off, VTOR set to this image's table (gate review 21 W1 (a));
//! - what the vendor bootloader left (HIS 90 F1-Q3/F1-Q4: PWR_CR3, RCC_CR/CFGR/CSR, the reset
//!   flags read without clearing them, VTOR and PRIMASK as saved, CCR, NVIC_ISER, the IWDG), read
//!   before anything it reports is changed;
//! - the clock on HSI 64 MHz and USART1 TX on PB6 for the report (the Main debug console, HIS 90
//!   step 4); PB7 (RX) is not touched;
//! - once a second `f1: alive n` and a RAM counter, [`G7250_F1_COUNTER`], for a read over SWD;
//! - the watchdog only reloaded (harmless while it does not run), never started.
//! No other pin, no supply write (PWR_CR3 is reported, not written), no flash write. A processor
//! fault or a panic takes the A3.6 path of the boot stage (pins, a log line, a reset).
//! The report lines: g7250_safety::f1 (host-tested).
#![no_std]
#![no_main]

use core::fmt::Write as _;
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_rt::entry;
use g7250_board::{console, early_init, println, safe, wdg};
use g7250_safety::f1;

/// VTOR and PRIMASK as the vendor bootloader left them, saved by [`__pre_init`] before it sets
/// its own (gate review 21 W1 (a)): word 0 VTOR, word 1 PRIMASK. In `.uninit` (not cleared by the
/// RAM set-up), 8-aligned and written once as one 64-bit word (`strd`): the AXI SRAM's ECC word is
/// 64 bits, and this RAM may never have been written since power-up.
#[repr(C, align(8))]
struct Saved([u32; 2]);
#[unsafe(link_section = ".uninit.G7250_F1_SAVED")]
static mut G7250_F1_SAVED: core::mem::MaybeUninit<Saved> = core::mem::MaybeUninit::uninit();

/// The safe state first, within 20 us of the first instruction (A3.6; 0045), as the boot stage.
/// Then, still before the RAM set-up and with nothing of the vendor's run on the way (gate review
/// 21 W1 (a)): VTOR and PRIMASK saved into [`G7250_F1_SAVED`], interrupts off (`cpsid i`), and
/// VTOR set to this image's table, so that no interrupt or fault from here on runs vendor code.
/// Straight-line, every address from movw/movt (no literal pool): `board/check-safe-margin.py`
/// checks and bounds this path in the built ELF.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __pre_init() {
    safe::apply_at_reset();
    // SAFETY: core registers (SCB VTOR at 0xE000ED08, PRIMASK) and one store into the static
    // above, before main; nothing else runs.
    unsafe {
        core::arch::asm!(
            "mrs {p}, primask",
            "cpsid i",
            "movw {a}, #0xED08",
            "movt {a}, #0xE000",
            "ldr {v}, [{a}]",
            "movw {t}, #{lo}",
            "movt {t}, #{hi}",
            "str {t}, [{a}]",
            "dsb",
            "isb",
            "movw {a}, :lower16:{saved}",
            "movt {a}, :upper16:{saved}",
            "strd {v}, {p}, [{a}]",
            p = out(reg) _,
            a = out(reg) _,
            v = out(reg) _,
            t = out(reg) _,
            lo = const (TABLE & 0xFFFF),
            hi = const (TABLE >> 16),
            saved = sym G7250_F1_SAVED,
            options(nostack, preserves_flags),
        );
    }
}

/// This image's vector table: the start of its range (memory.x, build.rs).
const TABLE: u32 = g7250_layout::BOOT_STAGE.start;
// VTOR alignment: the table size rounded up to a power of two (1024 bytes for this vector count).
const _: () = assert!(TABLE == 0x0802_0000 && TABLE % 1024 == 0);

/// Seconds since start, for a read over SWD at this symbol's address (printed at start).
#[unsafe(no_mangle)]
pub static G7250_F1_COUNTER: AtomicU32 = AtomicU32::new(0);

#[entry]
fn main() -> ! {
    // What the previous stage left, before anything it reports is changed. VTOR and PRIMASK as
    // __pre_init saved them before it set its own; the rest read here.
    // SAFETY: written whole by __pre_init before main (one strd), never written again.
    let saved = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(G7250_F1_SAVED)).assume_init() };
    let s = g7250_board::start_state::capture();
    let rsr = g7250_board::pac::RCC.rsr().read().0;
    // Interrupts off, SysTick and the NVIC cleared, the safe state without the TX path pins; then
    // the whole safe state at once, the TX path pins too (gate review 21 W1), not after a second.
    // This image's rule only: the boot stage and the application never re-apply the TX path pins
    // after reset (A3.6b; 0066 addendum), so that their TX path check sees a change.
    early_init();
    safe::apply();
    console::clocks_hsi();
    console::init();
    let start = f1::Start {
        pwr_cr3: s.pwr_cr3,
        rcc_cr: s.rcc_cr,
        rcc_cfgr: s.rcc_cfgr,
        rcc_csr: s.rcc_csr,
        rcc_rsr: rsr,
        iwdg_pr: s.iwdg_pr,
        iwdg_rlr: s.iwdg_rlr,
        vtor: saved.0[0],
        primask: saved.0[1] & 1 != 0,
        ccr: s.ccr,
        nvic_iser: s.nvic_iser,
    };
    println!("");
    println!("{}", f1::Banner(env!("G7250_REV")));
    let _ = write!(console::Console, "{}", f1::StartLines(&start));
    println!("{}", f1::Counter(core::ptr::addr_of!(G7250_F1_COUNTER) as u32));
    loop {
        // One second in steps of 10 ms, the watchdog reloaded at each (it may run from the
        // option bytes, with an unknown timeout).
        for _ in 0..100 {
            wdg::refresh();
            cortex_m::asm::delay(console::CORE_HZ / 100);
        }
        let n = G7250_F1_COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let held = safe::holds();
        if !held {
            safe::apply();
        }
        println!("{}", f1::Alive { n, safe: held });
    }
}

/// A stop (A3.6; 0075), as the boot stage: pins, `restart: stop panic`, a reset. No panic text.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    g7250_board::stop::stop("panic")
}
