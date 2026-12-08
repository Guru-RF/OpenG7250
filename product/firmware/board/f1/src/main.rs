// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! F1 test image ([HIS] HIS 90 step 4): the minimal image the vendor bootloader is to start at
//! 0x08020000 in the drill F1, by SWD, only with ON8ST's go. Never a product image: no image
//! header, no store, no slot, no network, no update path.
//!
//! What it does, and nothing else:
//! - the safe state of HIS 85 within 20 us of the first instruction (`__pre_init`, as the boot
//!   stage; PH9 high from reset is part of it), held and checked once a second;
//! - what the vendor bootloader left (HIS 90 F1-Q3/F1-Q4: PWR_CR3, RCC_CR/CFGR/CSR, the reset
//!   flags read without clearing them, VTOR as left, PRIMASK, CCR, NVIC_ISER, the IWDG), read
//!   before anything is changed;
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

/// The safe state first, within 20 us of the first instruction (A3.6; 0045), as the boot stage.
/// `board/check-safe-margin.py` checks this path in the built ELF.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __pre_init() {
    safe::apply_at_reset();
}

/// Seconds since start, for a read over SWD at this symbol's address (printed at start).
#[unsafe(no_mangle)]
pub static G7250_F1_COUNTER: AtomicU32 = AtomicU32::new(0);

#[entry]
fn main() -> ! {
    // What the previous stage left, before anything is changed. VTOR too: this image's reset
    // handler does not set it (no `set-vtor`, Cargo.toml).
    let s = g7250_board::start_state::capture();
    let rsr = g7250_board::pac::RCC.rsr().read().0;
    // Our vector table from here on.
    // SAFETY: VTOR is a core register; the table is at the image's start (memory.x).
    unsafe { (*cortex_m::peripheral::SCB::PTR).vtor.write(g7250_layout::BOOT_STAGE.start) };
    // Interrupts off, SysTick and the NVIC cleared, the safe state again (the same pins).
    early_init();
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
        vtor: s.vtor,
        primask: s.primask,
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
