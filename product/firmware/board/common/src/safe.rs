// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Applies the safe-state table of `g7250-safety` with raw GPIO writes.

use crate::pac;
use crate::pac::gpio::vals::{Moder, Ot, Ospeedr, Pupdr};
use g7250_safety::safe_state::{Action, Port, RESET_PLAN, RESET_PORTS, SAFE_STATE};

fn gpio(p: Port) -> pac::gpio::Gpio {
    match p {
        Port::A => pac::GPIOA,
        Port::B => pac::GPIOB,
        Port::C => pac::GPIOC,
        Port::D => pac::GPIOD,
        Port::E => pac::GPIOE,
        Port::F => pac::GPIOF,
        Port::G => pac::GPIOG,
        Port::H => pac::GPIOH,
    }
}

/// A transmission is keyed, the CW hang delay included (set by the application every pass;
/// 0088 (a): the arm opens nothing): the TX path check, also its samples during flash work, is
/// not made (A3.6b).
pub static TX_OPEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A TX-side pin is away from its safe level (fw review M3): set by the key sequence just
/// before it moves the first pin ([`pins_out`]), cleared by the unkey sequence once the last one
/// is back ([`pins_back`]). The check stays paused through the unkey tail of A3.9a, after the
/// source has ended, and from the key edge, before the application's next pass sets `TX_OPEN`.
pub static PINS_OUT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The key sequence is about to move the first TX-side pin.
pub fn pins_out() {
    PINS_OUT.store(true, core::sync::atomic::Ordering::SeqCst);
}

/// The unkey sequence put the last TX-side pin back at its safe level.
pub fn pins_back() {
    PINS_OUT.store(false, core::sync::atomic::Ordering::SeqCst);
}

/// The board's side of the A3.9a key and unkey sequences (g7250_safety::keyseq; M4 S2-2), run by
/// `keyseq::run_key` and `run_unkey`. A key step writes its pins (`keyseq::key_level_writes` for
/// the facts in force, `keyseq::IN_FORCE`); `run_key` takes no step while those facts are
/// incomplete (FactsPending), which they are in every release and measurement build, so there
/// nothing moves. The steps' bus parts (the PA DAC, chain A's frame, the FPGA) are the app's
/// (main.rs `BoardSequence`). An unkey step puts its pins back at their safe levels
/// (`keyseq::safe_level_writes`), and `pins_back` re-applies the whole safe state, which ends
/// the TX path check's pause.
pub struct KeySequence;

impl g7250_safety::keyseq::SeqActuator for KeySequence {
    fn pins_out(&mut self) {
        pins_out();
    }
    fn pins_back(&mut self) {
        reassert();
    }
    fn key_step(&mut self, s: g7250_safety::keyseq::KeyStep) -> bool {
        for (port, pin, high) in g7250_safety::keyseq::key_level_writes(&g7250_safety::keyseq::IN_FORCE, s) {
            drive(port, pin, high);
        }
        true
    }
    fn unkey_step(&mut self, s: g7250_safety::keyseq::UnkeyStep) {
        for (port, pin, high) in g7250_safety::keyseq::safe_level_writes(s) {
            drive(port, pin, high);
        }
    }
    /// A3.9a item 1c (0131): PB14 low, its safe level, at once. The bias channels' 0 writes are
    /// the PA DAC owner's (board/app/src/pa_dac.rs), after this.
    fn bias_safe(&mut self) {
        for (port, pin, high) in g7250_safety::keyseq::bias_safe_writes() {
            drive(port, pin, high);
        }
    }
}

/// A3.6 "Stall while keyed" (0147 (b); KH1): PB14 low now, the drive and the bias at VrefL
/// ([HIS] HIS 85 "RESET and RF out (KH1)", his/next 458f9882: a step that puts the bias and the
/// drive at VrefL, not shown to be an RF-off step). The same writes as the key sequence's bias
/// safe step (keyseq::bias_safe_writes); no other pin. For the backstop on the safety executor,
/// under openg7250's coordination (this file is fw-m3's).
pub fn bias_safe_now() {
    for (port, pin, high) in g7250_safety::keyseq::bias_safe_writes() {
        drive(port, pin, high);
    }
}

/// One rising edge of SPI1 chain A's latch PA11 (idle high; [HIS] HIS 85), for the relays' frame
/// (M4 S2-5): called by the SPI1 owner once the frame has left SPI1, under its lock (interrupts enabled).
/// PA10 is not touched: chain A's outputs stay as the safe state or the key sequence holds them.
/// Named only as the latch argument of `spi1::shift_then` in main.rs, so it never latches a byte
/// other than its own frame (fw-m2's review, F4; crates/layout/tests/forbidden.rs).
pub fn chain_a_latch_pulse() {
    use g7250_safety::safe_state::CHAIN_A_LATCH;
    drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, false);
    cortex_m::asm::delay(64); // 1 us at 64 MHz
    drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, true);
}

/// Whether the TX path check (and its samples during flash work) is paused now
/// (g7250_safety::txpath::paused).
pub fn tx_check_paused() -> bool {
    g7250_safety::txpath::paused(TX_OPEN.load(core::sync::atomic::Ordering::Relaxed), PINS_OUT.load(core::sync::atomic::Ordering::SeqCst))
}

/// An `RF_PATH_TEST` test state stands (0125 (a); measurement build only): chain A latched with
/// PA10 enabled and the T/R lines at the requested levels, unkeyed, PB14 held low. The TX path
/// check (A3.6b), its flash-wait samples included, then judges PB14 and the bias channels only
/// (g7250_safety::txpath::judged_in_rf_path_test). Set by the board's outputs before the first
/// pin moves, cleared after the last one is back.
#[cfg(feature = "measurement")]
static RF_PATH_TEST: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A test state begins (`true`, before any pin moves) or has ended (`false`, every pin back).
#[cfg(feature = "measurement")]
pub fn set_rf_path_test(on: bool) {
    RF_PATH_TEST.store(on, core::sync::atomic::Ordering::SeqCst);
}

/// `RF_PATH_TEST` (measurement build): chain A's latch PA11 to `high` (idle high; a rising edge
/// latches; [HIS] HIS 85).
#[cfg(feature = "measurement")]
pub fn rf_path_chain_a_latch(high: bool) {
    use g7250_safety::safe_state::CHAIN_A_LATCH;
    drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, high);
}

/// `RF_PATH_TEST`: chain A's outputs enabled (PA10 low) or disabled (PA10 high, its safe level).
#[cfg(feature = "measurement")]
pub fn rf_path_chain_a_enabled(on: bool) {
    use g7250_safety::safe_state::CHAIN_A_OE;
    drive(CHAIN_A_OE.0, CHAIN_A_OE.1, !on);
}

/// `RF_PATH_TEST`: the T/R lines at their transmit levels (`tx`; [HIS] HIS 85 PROBABLE) or their
/// receive levels (the safe state's, VERIFIED).
#[cfg(feature = "measurement")]
pub fn rf_path_tr_lines(tx: bool) {
    use g7250_safety::safe_state::{TR_LINES, TR_TX_LEVELS, TX_PATH_PINS};
    for (k, &(port, pin)) in TR_LINES.iter().enumerate() {
        let rx = TX_PATH_PINS.iter().find(|p| p.0 == port && p.1 == pin).is_some_and(|p| p.2);
        drive(port, pin, if tx { TR_TX_LEVELS[k] } else { rx });
    }
}

/// `RF_PATH_TEST` (0127): ATU strobe `i` (0 PD13, 1 PG2, 2 PG5) to `high` (inactive high, a
/// rising edge latches; [HIS] HIS 85). Any other `i` drives nothing.
#[cfg(feature = "measurement")]
pub fn rf_path_atu_strobe(i: usize, high: bool) {
    if let Some(&(port, pin)) = g7250_safety::safe_state::ATU_STROBES.get(i) {
        drive(port, pin, high);
    }
}

/// `RF_PATH_TEST`'s end: every output of Table A3-6b at its safe level, in its order (PB14 last).
#[cfg(feature = "measurement")]
pub fn rf_path_tx_path_safe() {
    for (port, pin, high) in g7250_safety::safe_state::TX_PATH_PINS {
        drive(port, pin, high);
    }
}

/// Whether an `RF_PATH_TEST` test state stands; never in a release build.
#[inline(always)]
pub fn rf_path_test() -> bool {
    #[cfg(feature = "measurement")]
    return RF_PATH_TEST.load(core::sync::atomic::Ordering::SeqCst);
    #[cfg(not(feature = "measurement"))]
    false
}

/// Whether the TX path check judges `(port, pin)` now: always, except the T/R lines and chain A's
/// output enable during an `RF_PATH_TEST` test state (0125 (a); A3.6b's exception).
#[inline(always)]
pub(crate) fn tx_path_judged(port: Port, pin: u8) -> bool {
    !rf_path_test() || g7250_safety::txpath::judged_in_rf_path_test((port, pin))
}

/// The register base address of a port, for the flash wait loop's samples. Crate-private, as
/// every function here that takes a port and pin (crates/layout/tests/forbidden.rs).
pub(crate) fn gpio_base(p: Port) -> u32 {
    gpio(p).as_ptr() as u32
}

fn enable_gpio_clocks() {
    pac::RCC.ahb4enr().modify(|w| {
        w.set_gpioaen(true);
        w.set_gpioben(true);
        w.set_gpiocen(true);
        w.set_gpioden(true);
        w.set_gpioeen(true);
        w.set_gpiofen(true);
        w.set_gpiogen(true);
        w.set_gpiohen(true);
    });
    // Read back so the clock is running before the first GPIO access.
    let _ = pac::RCC.ahb4enr().read();
}

/// Drive one pin as a push-pull output. The level is written first, so the pin never shows
/// the opposite level when it becomes an output. Private: other crates move RF pins only through
/// the safe-state functions here and, in a measurement build, the `rf_path_*` ones, each of
/// which drives one fixed set of pins (crates/layout/tests/forbidden.rs).
fn drive(port: Port, pin: u8, high: bool) {
    let g = gpio(port);
    let n = pin as usize;
    g.bsrr().write(|w| if high { w.set_bs(n, true) } else { w.set_br(n, true) });
    // The configuration's read-modify-writes in one short critical section: a caller in thread
    // mode (the relays' latch pulse, the key sequence) can be preempted by the TX path check's
    // reassert on the same port, which a write of a stale read would undo (fw-m2's review of
    // 4a88615, R1). The level above is one atomic BSRR write.
    cortex_m::interrupt::free(|_| {
        g.otyper().modify(|w| w.set_ot(n, Ot::PUSH_PULL));
        g.pupdr().modify(|w| w.set_pupdr(n, Pupdr::FLOATING));
        g.ospeedr().modify(|w| w.set_ospeedr(n, Ospeedr::LOW_SPEED));
        g.moder().modify(|w| w.set_moder(n, Moder::OUTPUT));
    });
}

/// Input with the internal pull-up. The pull-up is set first, while the pin is still in its
/// reset (analog) mode, so the pin is never a floating input and is never driven. Crate-private:
/// another crate could take PB14 or a T/R line off its safe level with it (fw-m2's review of
/// e66f9e4; crates/layout/tests/forbidden.rs).
pub(crate) fn input_pull_up(port: Port, pin: u8) {
    let g = gpio(port);
    let n = pin as usize;
    // Output register high as well: should anything ever switch the pin to an output, it drives
    // the idle level, not low.
    g.bsrr().write(|w| w.set_bs(n, true));
    // The configuration's read-modify-writes in one short critical section, as in `drive`.
    cortex_m::interrupt::free(|_| {
        g.pupdr().modify(|w| w.set_pupdr(n, Pupdr::PULL_UP));
        g.moder().modify(|w| w.set_moder(n, Moder::INPUT));
    });
}

/// The safe state at reset (0045; A3.6): called from the boot stage's `__pre_init`, before the
/// RAM is initialised and before any clock, peripheral or console set-up. GPIO clocks on, then
/// one step per port from [`RESET_PLAN`], unrolled, so the code is straight-line with constant
/// masks: about 17 register reads and 23 writes. It uses only the stack and flash constants (no
/// static: `.data` and `.bss` are not set up yet). `board/check-safe-margin.py` checks the
/// bound of 20 us on the built boot stage. [`apply`] follows in `early_init` and sets the rest.
/// Inlined into `__pre_init`, so that the path has no call frame of its own.
#[inline(always)]
pub fn apply_at_reset() {
    // GPIOA-GPIOH clock enables, AHB4ENR bits 0-7 (RM0468); read back before the first access.
    pac::RCC.ahb4enr().modify(|w| w.0 |= 0xFF);
    let _ = pac::RCC.ahb4enr().read();
    reset_step::<0>();
    reset_step::<1>();
    reset_step::<2>();
    reset_step::<3>();
    reset_step::<4>();
    reset_step::<5>();
    reset_step::<6>();
    reset_step::<7>();
}

#[inline(always)]
fn reset_step<const I: usize>() {
    if I >= RESET_PORTS {
        return;
    }
    let s = RESET_PLAN[I];
    let g = gpio(s.port);
    g.bsrr().write_value(pac::gpio::regs::Bsrr(s.bsrr));
    if s.otyper_clear != 0 {
        g.otyper().modify(|w| w.0 &= !s.otyper_clear);
    }
    if s.pupdr_clear != 0 {
        g.pupdr().modify(|w| w.0 = (w.0 & !s.pupdr_clear) | s.pupdr_set);
    }
    g.moder().modify(|w| w.0 = (w.0 & !s.moder_clear) | s.moder_set);
}

/// Apply the whole safe state, in table order.
pub fn apply() {
    enable_gpio_clocks();
    for r in SAFE_STATE {
        match r.action {
            Action::DriveHigh => drive(r.port, r.pin, true),
            Action::DriveLow => drive(r.port, r.pin, false),
            Action::InputPullUp => input_pull_up(r.port, r.pin),
            Action::LeaveUntouched => {}
        }
    }
}

/// The safe state without the TX path check's pins (Table A3-6): what the start-up paths after
/// the boot stage's reset-time set-up (0045) apply. Between that set-up and the first TX path
/// check no code writes those pins or their configuration (A3.6b; 0066 addendum), so that a pin
/// found wrong is seen by the check, not quietly put back.
pub fn apply_except_tx_path() {
    enable_gpio_clocks();
    for r in SAFE_STATE.iter().filter(|r| !is_tx_path(r.port, r.pin)) {
        match r.action {
            Action::DriveHigh => drive(r.port, r.pin, true),
            Action::DriveLow => drive(r.port, r.pin, false),
            Action::InputPullUp => input_pull_up(r.port, r.pin),
            Action::LeaveUntouched => {}
        }
    }
}

/// As [`reassert`], without the TX path check's pins (start-up, see [`apply_except_tx_path`]).
pub fn reassert_except_tx_path() {
    for r in SAFE_STATE.iter().filter(|r| r.is_safety() && !is_tx_path(r.port, r.pin)) {
        match r.action {
            Action::DriveHigh => drive(r.port, r.pin, true),
            Action::DriveLow => drive(r.port, r.pin, false),
            Action::InputPullUp => input_pull_up(r.port, r.pin),
            Action::LeaveUntouched => {}
        }
    }
}

fn is_tx_path(port: Port, pin: u8) -> bool {
    g7250_safety::txpath::PINS.iter().any(|p| p.0 == port && p.1 == pin)
}

/// The boot stage's TX path check (A3.6b; 0066 addendum: from at most 100 ms after the boot
/// stage's first instruction, every 5 ms): polled from the boot stage's long loops (console
/// waits, flash reads, the image CRC, the store scan) through [`boot_poll`]; a no-op in the
/// application, whose check runs on its own executor.
struct BootCheck {
    on: bool,
    check: g7250_safety::txpath::Check,
    last_cyc: u32,
    first_us: Option<u32>,
    fault: Option<u8>,
    seen: Option<u8>,
}

static BOOT: cortex_m::interrupt::Mutex<core::cell::RefCell<BootCheck>> =
    cortex_m::interrupt::Mutex::new(core::cell::RefCell::new(BootCheck { on: false, check: g7250_safety::txpath::Check::new(), last_cyc: 0, first_us: None, fault: None, seen: None }));

fn cyc() -> u32 {
    // SAFETY: a read of DWT CYCCNT.
    unsafe { core::ptr::read_volatile(0xE000_1004 as *const u32) }
}

fn pin_index(m: &g7250_safety::txpath::Mismatch) -> u8 {
    let k = g7250_safety::txpath::PINS.iter().position(|p| p.0 == m.port && p.1 == m.pin).unwrap_or(0) as u8;
    if matches!(m.what, g7250_safety::txpath::Comparison::PinLevel) { k } else { k | 0x80 }
}

/// The boot stage starts its TX path check (after [`start_cycle_count`]) and makes the first.
pub fn boot_check_start() {
    cortex_m::interrupt::free(|cs| BOOT.borrow(cs).borrow_mut().on = true);
    boot_check_now();
}

/// A check of the boot stage if 5 ms have passed since the last one (cheap otherwise).
#[inline]
pub fn boot_poll() {
    let due = cortex_m::interrupt::free(|cs| {
        let b = BOOT.borrow(cs).borrow();
        b.on && cyc().wrapping_sub(b.last_cyc) >= (g7250_safety::txpath::PERIOD_MS as u32 - 1) * (crate::console::CORE_HZ / 1000)
    });
    if due {
        boot_check_now();
    }
}

/// Set while a boot-stage check runs (its fault line prints through the console, whose wait loop
/// polls again): no nested check.
static IN_CHECK: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn boot_check_now() {
    if IN_CHECK.swap(true, core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    boot_check_inner();
    IN_CHECK.store(false, core::sync::atomic::Ordering::Relaxed);
}

fn boot_check_inner() {
    let now_cyc = cyc();
    let now_ms = (now_cyc / (crate::console::CORE_HZ / 1000)) as u64;
    let seen = tx_path_mismatch();
    let hit = cortex_m::interrupt::free(|cs| {
        let mut b = BOOT.borrow(cs).borrow_mut();
        if !b.on {
            return None;
        }
        b.last_cyc = now_cyc;
        if b.first_us.is_none() {
            b.first_us = Some(now_cyc / (crate::console::CORE_HZ / 1_000_000));
        }
        b.seen = seen.as_ref().map(pin_index);
        let r = b.check.observe(now_ms, false, seen);
        match r {
            Some(m) if b.fault.is_none() => {
                b.fault = Some(pin_index(&m));
                Some(m)
            }
            _ => None,
        }
    });
    if let Some(m) = hit {
        // The fault, raised here in the boot stage (0066 addendum: within 120 ms of its first
        // instruction): the safe state again, the fault line on the boot stage's console, and
        // the handover carries it to the application (TX_PATH_NOT_BLOCKED, logged there).
        reassert();
        let what = match m.what {
            g7250_safety::txpath::Comparison::Configuration => "configuration (mode or output register) not the safe state",
            g7250_safety::txpath::Comparison::PinLevel => "pin level (input register) not the safe level",
            g7250_safety::txpath::Comparison::DacValue(_) => "PA DAC value last written not 0",
        };
        crate::println!("boot: FAULT TX path not blocked: P{:?}{} {}; safe state set again (TX_PATH_NOT_BLOCKED)", m.port, m.pin, what);
    }
}

/// The boot stage, just before the jump: the check ends here and its state goes to the
/// application (persist::write_handover).
pub fn boot_check_handover(reset: crate::reset::Flags, unexpected_stop: bool) {
    boot_check_now();
    let h = cortex_m::interrupt::free(|cs| {
        let mut b = BOOT.borrow(cs).borrow_mut();
        b.on = false;
        crate::persist::Handover {
            first_check_us: b.first_us.unwrap_or(0),
            fault: b.fault,
            open: b.check.run_since().and_then(|s| b.seen.map(|i| (i, s as u32))),
            reset,
            unexpected_stop,
        }
    });
    crate::persist::write_handover(&h);
}

/// Start the DWT cycle counter at 0: the boot stage's first step, so that the application can
/// measure the time from the boot stage's start to its first TX path check (A3.6b: at most
/// 100 ms; 0066 addendum). SYSCLK is HSI 64 MHz in both stages.
pub fn start_cycle_count() {
    use core::ptr::{read_volatile as rd, write_volatile as wr};
    // SAFETY: core debug registers (ARMv7-M DEMCR, DWT), always present on the Cortex-M7.
    unsafe {
        wr(0xE000_EDFC as *mut u32, rd(0xE000_EDFC as *const u32) | (1 << 24));
        wr(0xE000_1FB0 as *mut u32, 0xC5AC_CE55);
        wr(0xE000_1004 as *mut u32, 0);
        wr(0xE000_1000 as *mut u32, rd(0xE000_1000 as *const u32) | 1);
    }
}

/// Microseconds since [`start_cycle_count`] (wraps after 67 s).
pub fn us_since_boot_stage() -> u32 {
    // SAFETY: a read of DWT CYCCNT.
    unsafe { core::ptr::read_volatile(0xE000_1004 as *const u32) / (crate::console::CORE_HZ / 1_000_000) }
}

/// Re-apply the safe state proper (RF and power pins) without touching the parts that drivers
/// have taken out of reset (CH394, codec). Used whenever not transmitting.
pub fn reassert() {
    for r in SAFE_STATE.iter().filter(|r| r.is_safety()) {
        match r.action {
            Action::DriveHigh => drive(r.port, r.pin, true),
            Action::DriveLow => drive(r.port, r.pin, false),
            Action::InputPullUp => input_pull_up(r.port, r.pin),
            Action::LeaveUntouched => {}
        }
    }
    // Every TX-side pin is at its safe level again: the check runs (PINS_OUT; fw review M3).
    pins_back();
}

/// The TX path check's reading (A3.6b; g7250_safety::txpath): the first TX-side pin whose MCU
/// configuration (push-pull output, output register at the safe level) or input register (the
/// level at the pin) differs from the safe state.
pub fn tx_path_mismatch() -> Option<g7250_safety::txpath::Mismatch> {
    use g7250_safety::txpath::{Comparison, Mismatch, PINS, bias_mismatch};
    // PA bias channels 2, 7, 8: the value last written (no read-back; Table A3-6).
    let last = [0, 1, 2].map(|i| DAC_BIAS_LAST[i].load(core::sync::atomic::Ordering::Relaxed));
    if let Some(ch) = bias_mismatch(last) {
        let (port, pin, _) = PINS[5]; // the DAC's RESET pin, PB14
        return Some(Mismatch { port, pin, what: Comparison::DacValue(ch) });
    }
    for (port, pin, high) in PINS {
        if !tx_path_judged(port, pin) {
            continue;
        }
        let g = gpio(port);
        let n = pin as usize;
        let config = g.moder().read().moder(n) == Moder::OUTPUT
            && g.otyper().read().ot(n) == Ot::PUSH_PULL
            && (g.odr().read().odr(n) == pac::gpio::vals::Odr::HIGH) == high;
        if !config {
            return Some(Mismatch { port, pin, what: Comparison::Configuration });
        }
        if (g.idr().read().idr(n) == pac::gpio::vals::Idr::HIGH) != high {
            return Some(Mismatch { port, pin, what: Comparison::PinLevel });
        }
    }
    None
}

/// The values last written to PA DAC channels 2, 7, 8 (g7250_safety::txpath::BIAS_CHANNELS).
/// The PA DAC's one driver (board/app/src/pa_dac.rs, M4 S2-3) writes only channel 1, the drive,
/// and never these channels, so they stay 0 (and RESET, held low whenever not keyed, keeps every
/// output at VrefL). A bias write, when it comes with the key steps, MUST go through a path that
/// stores every value it writes here, since the TX path check reads them (fw-m2's review, F1).
pub static DAC_BIAS_LAST: [core::sync::atomic::AtomicU16; 3] = [const { core::sync::atomic::AtomicU16::new(0) }; 3];

/// The watchdog task's hold check (fw review F5): the safety pins of
/// g7250_safety::safe_state::watchdog_checks, with the key sequence's own pins left out while
/// `paused` ([`tx_check_paused`]).
pub fn holds_for_watchdog(paused: bool) -> bool {
    SAFE_STATE.iter().filter(|r| g7250_safety::safe_state::watchdog_checks(r, paused)).all(rule_holds)
}

/// Put back the pins of [`holds_for_watchdog`] while `paused`: the key sequence's pins and the
/// TX-side ones are not touched, and PINS_OUT stays as it is. Unpaused, the caller uses
/// [`reassert`].
pub fn reassert_for_watchdog_paused() {
    for r in SAFE_STATE.iter().filter(|r| g7250_safety::safe_state::watchdog_checks(r, true)) {
        match r.action {
            Action::DriveHigh => drive(r.port, r.pin, true),
            Action::DriveLow => drive(r.port, r.pin, false),
            Action::InputPullUp => input_pull_up(r.port, r.pin),
            Action::LeaveUntouched => {}
        }
    }
}

/// The safety pins other than the TX-side ones of the TX path check (A3.6b has its own time
/// filter for those): output at the safe level, or input with pull-up.
pub fn holds_except_tx_path() -> bool {
    SAFE_STATE
        .iter()
        .filter(|r| r.is_safety() && !g7250_safety::txpath::PINS.iter().any(|p| p.0 == r.port && p.1 == r.pin))
        .all(rule_holds)
}

/// Self-check: every driven RF and power pin of the table is an output at its safe level. Used
/// at start-up and periodically; a failure is a class 2 fault (0007 sub-decision 5).
pub fn holds() -> bool {
    SAFE_STATE.iter().filter(|r| r.is_safety()).all(rule_holds)
}

fn rule_holds(r: &g7250_safety::safe_state::PinRule) -> bool {
    {
        let g = gpio(r.port);
        let n = r.pin as usize;
        let out = g.moder().read().moder(n) == Moder::OUTPUT;
        let level = g.odr().read().odr(n) == pac::gpio::vals::Odr::HIGH;
        match r.action {
            Action::DriveHigh => out && level,
            Action::DriveLow => out && !level,
            Action::InputPullUp => g.moder().read().moder(n) == Moder::INPUT && g.pupdr().read().pupdr(n) == Pupdr::PULL_UP,
            Action::LeaveUntouched => true,
        }
    }
}
