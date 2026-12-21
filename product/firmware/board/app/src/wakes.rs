// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! What runs while the radio idles (emulator time.advance; power): each task counts its wakes and
//! the time it is busy after each; once a second the main task turns the counts into the rates of
//! the last whole second, read with GET_STATS (wakes_*_per_s, busy_*_us_per_s). Interrupts that
//! wake the core without waking a task (DMA, EXTI with no waiter) are not counted.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The tasks counted.
#[derive(Clone, Copy)]
pub enum Task {
    Net = 0,
    TxPath = 1,
    Watchdog = 2,
    Console = 3,
    Main = 4,
    /// EXTI15_10: not a task, the vector of the DRDY service and the CH394 INT# (ExtiEnter and
    /// ExtiLeave around its handlers; openg7250's P0 on emu's keyed 48 run).
    Exti = 5,
}
pub const TASKS: usize = 6;
const _: () = assert!(TASKS == g7250_radio::mgmt::LOADS);

static WAKES: [AtomicU32; TASKS] = [const { AtomicU32::new(0) }; TASKS];
static BUSY_US: [AtomicU32; TASKS] = [const { AtomicU32::new(0) }; TASKS];
/// The last whole second: wakes and busy microseconds per task.
static LAST_WAKES: [AtomicU32; TASKS] = [const { AtomicU32::new(0) }; TASKS];
static LAST_BUSY_US: [AtomicU32; TASKS] = [const { AtomicU32::new(0) }; TASKS];

/// A task woke and was busy `busy_us` until its next wait.
pub fn note(t: Task, busy_us: u64) {
    WAKES[t as usize].fetch_add(1, Relaxed);
    BUSY_US[t as usize].fetch_add(busy_us.min(u32::MAX as u64) as u32, Relaxed);
}

/// The net loop's own counts (mgmt::PASS_NAMES, in its order): passes, checks of 1027 and 1029
/// (read_hp), DDC0 slots, DDC0 packets sent, and the busy microseconds of the tick, the
/// management requests and the DUC I&Q datagrams (emu's T-B10-55 run on 1c2f46b2).
#[derive(Clone, Copy)]
pub enum Net {
    Passes = 0,
    Checks = 1,
    Slots = 2,
    Ddc0Sent = 3,
    TickUs = 4,
    MgmtUs = 5,
    DucIqUs = 6,
    /// The DUC FIFO push's time with interrupts off: the sum in the second, and the longest
    /// ([`duc_lock`]; set at [`roll`] from cycles).
    DucLockUs = 7,
    DucLockMaxUs = 8,
    /// Bytes over SPI6 to and from the CH394, every transfer of net.rs CsDevice (keyed 48's
    /// P4-b: at 16 MHz each byte is 0.5 us of wire).
    SpiBytes = 9,
    /// The keyed 1 ms status packets' time (p2.rs status_keyed; P4-b).
    StatusKeyedUs = 10,
    /// The passes' own time, as each pass ends (net.rs pass_end; P4-b): passes that leave by
    /// continue before their end are not in it, as in the long-pass line (fw-m2's I2).
    PassUs = 11,
}
pub const NETS: usize = g7250_radio::mgmt::PASSES;
const _: () = assert!(Net::PassUs as usize + 1 == NETS);

static NET: [AtomicU32; NETS] = [const { AtomicU32::new(0) }; NETS];
static LAST_NET: [AtomicU32; NETS] = [const { AtomicU32::new(0) }; NETS];

/// `n` more of the net loop's count `c` in this second.
pub fn count(c: Net, n: u64) {
    NET[c as usize].fetch_add(n.min(u32::MAX as u64) as u32, Relaxed);
}

/// The DUC FIFO push under its lock (interrupts off) in this second: its cycles, and the longest.
static DUC_LOCK_CYCLES: AtomicU32 = AtomicU32::new(0);
static DUC_LOCK_MAX: AtomicU32 = AtomicU32::new(0);

/// One DUC FIFO push with interrupts off took `cycles` (p2.rs, inside DUC's lock; openg7250 on
/// emu's tr15: the payload's copy delays the DRDY service).
pub fn duc_lock(cycles: u32) {
    DUC_LOCK_CYCLES.fetch_add(cycles, Relaxed);
    DUC_LOCK_MAX.fetch_max(cycles, Relaxed);
}

/// EXTI15_10's entry time and its cycles in this second (ExtiEnter, ExtiLeave).
static EXTI_ENTER: AtomicU32 = AtomicU32::new(0);
static EXTI_CYCLES: AtomicU32 = AtomicU32::new(0);

/// Bound first to EXTI15_10 (net.rs), before the DRDY handler: the vector's entry time. Reads the
/// cycle counter only; no pending bit, mask or line is touched, so DrdyHandler's first look at
/// line 10 is as before.
pub struct ExtiEnter;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for ExtiEnter {
    unsafe fn on_interrupt() {
        EXTI_ENTER.store(g7250_board::flash::cycles_now(), Relaxed);
    }
}

/// Bound last to EXTI15_10 (net.rs), after DrdyAfterEmbassy: one entry and its cycles. A second
/// at 64 MHz is 64e6 cycles, inside a u32.
pub struct ExtiLeave;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for ExtiLeave {
    unsafe fn on_interrupt() {
        let c = g7250_board::flash::cycles_now().wrapping_sub(EXTI_ENTER.load(Relaxed));
        EXTI_CYCLES.fetch_add(c, Relaxed);
        WAKES[Task::Exti as usize].fetch_add(1, Relaxed);
    }
}

/// Once a second (the main task): the counts of the second that ended become the rates.
pub fn roll() {
    const PER_US: u32 = g7250_board::console::CORE_HZ / 1_000_000;
    let cycles = EXTI_CYCLES.swap(0, Relaxed);
    BUSY_US[Task::Exti as usize].store(cycles / PER_US, Relaxed);
    // The DUC push's sum rounded down, its longest up (never shown shorter than it was).
    NET[Net::DucLockUs as usize].store(DUC_LOCK_CYCLES.swap(0, Relaxed) / PER_US, Relaxed);
    NET[Net::DucLockMaxUs as usize].store(DUC_LOCK_MAX.swap(0, Relaxed).div_ceil(PER_US), Relaxed);
    for i in 0..TASKS {
        LAST_WAKES[i].store(WAKES[i].swap(0, Relaxed), Relaxed);
        LAST_BUSY_US[i].store(BUSY_US[i].swap(0, Relaxed), Relaxed);
    }
    for i in 0..NETS {
        LAST_NET[i].store(NET[i].swap(0, Relaxed), Relaxed);
    }
}

/// The net loop's counts of the last whole second ([`Net`]).
pub fn net_rates() -> [u32; NETS] {
    core::array::from_fn(|i| LAST_NET[i].load(Relaxed))
}

/// The rates of the last whole second: (wakes, busy us) per task.
pub fn rates() -> [(u32, u32); TASKS] {
    core::array::from_fn(|i| (LAST_WAKES[i].load(Relaxed), LAST_BUSY_US[i].load(Relaxed)))
}
