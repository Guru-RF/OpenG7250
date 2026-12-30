// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! What runs while the radio idles (emulator time.advance; power): each task counts its wakes and
//! the time it is busy after each; once a second the main task turns the counts into the rates of
//! the last whole second, read with GET_STATS (wakes_*_per_s, busy_*_us_per_s). Interrupts that
//! wake the core without waking a task (DMA, EXTI with no waiter) are not counted.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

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

/// The net task's busy stretch (keyed 48's P4-c): its start, µs (embassy time, low 32 bits),
/// while one is open. A stretch opens at each pass's start and closes at the next pass's executor
/// round or at a sleep, so the other tasks' turns at the round are not the net task's; the
/// roll splits a stretch still open at it. So each second gets only its own part, and
/// busy_net_us_ps stays at or under 1 000 000 (emu's 4a77bf73 run: 2 252 767, a whole stretch
/// without a sleep noted in the second it ended in). Awaits inside a pass (a reconfiguration,
/// relink, the yield before the sleep) stay in the stretch, as interrupts do.
static NET_FROM: AtomicU32 = AtomicU32::new(0);
static NET_OPEN: AtomicBool = AtomicBool::new(false);
/// The last roll, µs (low 32 bits), once one has run: the window of the rates.
static ROLL_AT: AtomicU32 = AtomicU32::new(0);
static ROLLED: AtomicBool = AtomicBool::new(false);
/// The rolls so far (wrapping): a new value is a new window of rates (mgmt::KeyedLines).
static ROLLS: AtomicU32 = AtomicU32::new(0);

/// The roll count: it changes at each [`roll`].
pub fn rolls() -> u32 {
    ROLLS.load(Relaxed)
}

/// The clock in µs, low 32 bits: differences up to about 71 minutes.
fn now_us() -> u32 {
    crate::now().as_micros() as u32
}

/// The net task's busy stretch starts now (a pass's start, after its executor round). Out of
/// line, the clock read inside: one copy, not one per call site (the flash budget).
#[inline(never)]
pub fn net_busy_start() {
    NET_FROM.store(now_us(), Relaxed);
    NET_OPEN.store(true, Relaxed);
}

/// The net task's busy stretch, if open, ends now (before an executor round).
#[inline(never)]
pub fn net_busy_stop() {
    if NET_OPEN.swap(false, Relaxed) {
        BUSY_US[Task::Net as usize].fetch_add(now_us().wrapping_sub(NET_FROM.load(Relaxed)), Relaxed);
    }
}

/// The net task goes to sleep now: its stretch ends, and one wake is counted.
#[inline(never)]
pub fn net_sleep() {
    net_busy_stop();
    WAKES[Task::Net as usize].fetch_add(1, Relaxed);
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
    /// The DUC FIFO push's time under the DUC lock, interrupts on since M2' (a thread-mode
    /// lock): the sum in the second, and the longest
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
    /// DRDY services by rx.rs DrdyHandler, up to two an EXTI15_10 entry (keyed 48's M3;
    /// [`drdy_served`]).
    DrdyServes = 12,
    /// The window these counts cover, us: the time from the roll before to this one (the main
    /// task's 1 s Ticker, late by up to a long net pass, so a window can be longer or shorter than
    /// 1 s; 0 at the first roll). Every per-second count of the row but busy_net_us_ps is a raw
    /// count over it (gate on emu's T-B10-58 run on 943d0290: drdy_serves_ps 48992 at 48 000
    /// edges a second; openg7250's (b)).
    WindowUs = 13,
    /// DRDY edges shed past the service's budget in a 1 ms slice or the vector's cap (DL1; rx.rs
    /// DrdyHandler; fpga_gate::drdy_admit): each a loss of B11.7, counted where the stream resumes.
    DrdyShed = 14,
}
pub const NETS: usize = g7250_radio::mgmt::PASSES;
const _: () = assert!(Net::DrdyShed as usize + 1 == NETS);

static NET: [AtomicU32; NETS] = [const { AtomicU32::new(0) }; NETS];
static LAST_NET: [AtomicU32; NETS] = [const { AtomicU32::new(0) }; NETS];

/// One DRDY edge shed past the budget (DL1; rx.rs DrdyHandler, in EXTI15_10). Inlined, as
/// drdy_served.
#[inline(always)]
pub fn drdy_shed() {
    NET[Net::DrdyShed as usize].fetch_add(1, Relaxed);
}

/// One DRDY service (rx.rs DrdyHandler, in EXTI15_10; keyed 48's M3). Inlined: the DRDY
/// service makes no calls out of it. Its only writer is that handler, which does not nest with
/// itself; roll's swap in the main task is atomic.
#[inline(always)]
pub fn drdy_served() {
    NET[Net::DrdyServes as usize].fetch_add(1, Relaxed);
}

/// `n` more of the net loop's count `c` in this second.
pub fn count(c: Net, n: u64) {
    NET[c as usize].fetch_add(n.min(u32::MAX as u64) as u32, Relaxed);
}

/// The DUC FIFO push under its lock (interrupts on, M2') in this second: its cycles, and the longest.
static DUC_LOCK_CYCLES: AtomicU32 = AtomicU32::new(0);
static DUC_LOCK_MAX: AtomicU32 = AtomicU32::new(0);

/// One DUC FIFO push took `cycles` under DUC's lock (p2.rs; openg7250 on emu's tr15, when the
/// lock was a critical section and the payload's copy delayed the DRDY service; since M2' the
/// lock keeps interrupts on, and the figure stays for one run).
pub fn duc_lock(cycles: u32) {
    DUC_LOCK_CYCLES.fetch_add(cycles, Relaxed);
    DUC_LOCK_MAX.fetch_max(cycles, Relaxed);
}

/// EXTI15_10's entry time and its cycles in this second (ExtiEnter, ExtiLeave).
static EXTI_ENTER: AtomicU32 = AtomicU32::new(0);
static EXTI_CYCLES: AtomicU32 = AtomicU32::new(0);

/// Bound first to EXTI15_10 (net.rs), before the DRDY handler: the vector's entry time. Reads the
/// cycle counter (the load line's EXTI15_10 time and DL1's whole-vector time, rx.rs dl1_leave) only; no pending
/// bit, mask or line is touched, so DrdyHandler's first look at line 10 is as before.
pub struct ExtiEnter;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for ExtiEnter {
    unsafe fn on_interrupt() {
        // DL1: the vector's time counts from here too, in these cycles (rx.rs dl1_entry_us and
        // dl1_leave; no TIM6 read of its own).
        EXTI_ENTER.store(g7250_board::flash::cycles_now(), Relaxed);
    }
}

/// ExtiEnter's cycle counter read in this entry (DL1's vector time, rx.rs dl1_entry_us).
#[inline(always)]
pub fn exti_enter_cycles() -> u32 {
    EXTI_ENTER.load(Relaxed)
}

/// Bound last to EXTI15_10 (net.rs), after Ch394IntHandler: one entry and its cycles. A second
/// at 64 MHz is 64e6 cycles, inside a u32.
pub struct ExtiLeave;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for ExtiLeave {
    unsafe fn on_interrupt() {
        let c = g7250_board::flash::cycles_now().wrapping_sub(EXTI_ENTER.load(Relaxed));
        EXTI_CYCLES.fetch_add(c, Relaxed);
        WAKES[Task::Exti as usize].fetch_add(1, Relaxed);
        // DL1: the whole entry's time to the slice's, shed entries included, in the same cycles
        // (rx.rs dl1_leave).
        crate::rx::dl1_leave(c);
    }
}

/// Once a second (the main task): the counts of the second that ended become the
/// rates; the net task's busy time as its share of the window since the last roll (P4-c).
pub fn roll() {
    const PER_US: u32 = g7250_board::console::CORE_HZ / 1_000_000;
    let now_us = now_us();
    // The net task's stretch still open: its part up to now in this second, the rest in the next.
    if NET_OPEN.load(Relaxed) {
        BUSY_US[Task::Net as usize].fetch_add(now_us.wrapping_sub(NET_FROM.load(Relaxed)), Relaxed);
        NET_FROM.store(now_us, Relaxed);
    }
    let window = if ROLLED.swap(true, Relaxed) { now_us.wrapping_sub(ROLL_AT.load(Relaxed)) } else { 0 };
    ROLL_AT.store(now_us, Relaxed);
    let net = BUSY_US[Task::Net as usize].load(Relaxed);
    BUSY_US[Task::Net as usize].store(g7250_radio::mgmt::busy_per_s(net, window), Relaxed);
    let cycles = EXTI_CYCLES.swap(0, Relaxed);
    BUSY_US[Task::Exti as usize].store(cycles / PER_US, Relaxed);
    // The DUC push's sum rounded down, its longest up (never shown shorter than it was).
    NET[Net::DucLockUs as usize].store(DUC_LOCK_CYCLES.swap(0, Relaxed) / PER_US, Relaxed);
    NET[Net::DucLockMaxUs as usize].store(DUC_LOCK_MAX.swap(0, Relaxed).div_ceil(PER_US), Relaxed);
    NET[Net::WindowUs as usize].store(window, Relaxed);
    for i in 0..TASKS {
        LAST_WAKES[i].store(WAKES[i].swap(0, Relaxed), Relaxed);
        LAST_BUSY_US[i].store(BUSY_US[i].swap(0, Relaxed), Relaxed);
    }
    for i in 0..NETS {
        LAST_NET[i].store(NET[i].swap(0, Relaxed), Relaxed);
    }
    // Last: a reader that sees the new count sees the new rates.
    ROLLS.fetch_add(1, Relaxed);
}

/// The net loop's counts of the last whole second ([`Net`]).
pub fn net_rates() -> [u32; NETS] {
    core::array::from_fn(|i| LAST_NET[i].load(Relaxed))
}

/// The rates of the last whole second: (wakes, busy us) per task.
pub fn rates() -> [(u32, u32); TASKS] {
    core::array::from_fn(|i| (LAST_WAKES[i].load(Relaxed), LAST_BUSY_US[i].load(Relaxed)))
}
